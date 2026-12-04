// SPDX-License-Identifier: MIT

//! HTTP routes of the Bring! module (concept doc `module-bring`).
//!
//! Every route declares its [`Action`] (rule P1). Reads of the list are cached
//! for 10 seconds under `flur:bring:list:{instance_id}` (rule BR5); every write
//! evicts that entry, publishes `instance.data_changed` and writes an audit row.
//! Items are addressed by name in the request body, never in the path (names may
//! contain any character), and compared case-insensitively (rule BR4): the routes
//! look the stored name up first and send that one to Bring!.

use std::time::Duration;

use axum::http::StatusCode;
use flur_module_api::{
    Action, ApiError, ApiJson, CacheStoreExt, HelperCtx, HelperRouter, HelperRoutes, InstanceCtx,
    InstanceId, ModuleRouter, ModuleRoutes, Problem, TenantId, ValidationErrors, cache_key,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::BringModule;
use crate::config::{Config, is_plausible_email};
use crate::integration::{
    BringClient, BringConnection, BringError, Item, ItemName, ListContents, ListInfo, Session,
};

/// Lifetime of a cached list (rule BR5).
pub const LIST_CACHE_TTL: Duration = Duration::from_secs(10);

/// Body of `POST /items`.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AddItem {
    /// Item name, 1–100 characters.
    pub name: String,
    /// Specification tags, joined with `", "` at Bring! (rule BR3).
    #[serde(default)]
    pub specification: Vec<String>,
}

/// Body of `POST /items/purchased` and `POST /items/restore`.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ItemRef {
    /// Item name, compared case-insensitively (rule BR4).
    pub name: String,
}

/// Body of `PUT /items/specification`.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetSpecification {
    /// Item name, compared case-insensitively (rule BR4).
    pub name: String,
    /// The new specification tags.
    #[serde(default)]
    pub specification: Vec<String>,
}

/// Body of `POST /module-types/bring/helpers/lists`.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ListsRequest {
    /// The instance whose `password` secret is used; the value never travels in the request.
    #[schema(value_type = String)]
    pub instance_id: InstanceId,
    /// E-mail address of the Bring! account.
    pub email: String,
}

/// Routes mounted under an instance.
#[must_use]
pub fn instance_routes(client: BringClient) -> ModuleRoutes<BringModule> {
    let (read, add, purchase, restore, specify) = (
        client.clone(),
        client.clone(),
        client.clone(),
        client.clone(),
        client,
    );
    ModuleRouter::<BringModule>::new()
        .get("/list", Action::Read, move |ctx: InstanceCtx<Config>| {
            list(ctx, read.clone())
        })
        .post(
            "/items",
            Action::Act,
            move |ctx: InstanceCtx<Config>, ApiJson(body): ApiJson<AddItem>| {
                add_item(ctx, add.clone(), body)
            },
        )
        .post(
            "/items/purchased",
            Action::Act,
            move |ctx: InstanceCtx<Config>, ApiJson(body): ApiJson<ItemRef>| {
                mark_purchased(ctx, purchase.clone(), body)
            },
        )
        .post(
            "/items/restore",
            Action::Act,
            move |ctx: InstanceCtx<Config>, ApiJson(body): ApiJson<ItemRef>| {
                restore_item(ctx, restore.clone(), body)
            },
        )
        .put(
            "/items/specification",
            Action::Act,
            move |ctx: InstanceCtx<Config>, ApiJson(body): ApiJson<SetSpecification>| {
                set_specification(ctx, specify.clone(), body)
            },
        )
        .build()
}

/// Config helper under `/module-types/bring/helpers/`: `POST /lists` (Manage).
#[must_use]
pub fn helper_routes(client: BringClient) -> HelperRoutes {
    HelperRouter::new()
        .post(
            "/lists",
            move |ctx: HelperCtx, ApiJson(body): ApiJson<ListsRequest>| {
                lists(ctx, client.clone(), body)
            },
        )
        .build()
}

fn list_key(instance: InstanceId) -> String {
    cache_key(&["bring", "list", &instance.to_string()])
}

/// Name of the instance secret that holds the Bring! password.
pub const PASSWORD_SECRET: &str = "password";

/// The password has not been set (yet) for the instance: `409 secret_missing`.
fn secret_missing() -> ApiError {
    ApiError::conflict("secret_missing")
}

/// Cache key of the session of one Bring! account of the flat (rule BR1): the
/// e-mail only as SHA-256, so it never appears in Redis keys.
fn token_key(tenant: TenantId, email: &str) -> String {
    let digest = Sha256::digest(email.trim().to_lowercase().as_bytes());
    let hash: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    cache_key(&["bring", "token", &tenant.to_string(), &hash])
}

/// A connection to the instance's Bring! account, password from the instance secret (S4).
/// The session comes from the sealed token cache when present (rule BR1).
struct Connected {
    conn: BringConnection,
    /// Token the connection started with; `None` after a miss.
    cached_token: Option<String>,
}

async fn connect(ctx: &InstanceCtx<Config>, client: &BringClient) -> Result<Connected, ApiError> {
    let config = ctx.config();
    let password = ctx
        .secret(PASSWORD_SECRET)
        .await?
        .ok_or_else(secret_missing)?;
    let key = token_key(ctx.tenant_id(), &config.email);
    let session = ctx
        .cache()
        .get_sealed(ctx.tenant_id(), &key)
        .await
        .and_then(|json| serde_json::from_str::<Session>(&json).ok());
    Ok(Connected {
        cached_token: session.as_ref().map(|s| s.access_token().to_owned()),
        conn: BringConnection::new(client.clone(), config.email.clone(), password, session),
    })
}

impl Connected {
    /// Caches a session that is new (login or re-login) for `expires_in` − 60 s (rule BR1).
    async fn remember(&mut self, ctx: &InstanceCtx<Config>) {
        let Some(session) = self.conn.session() else {
            return;
        };
        if self.cached_token.as_deref() == Some(session.access_token()) {
            return;
        }
        let token = session.access_token().to_owned();
        let ttl = session.cache_ttl();
        if ttl.is_zero() {
            return;
        }
        if let Ok(json) = serde_json::to_string(session) {
            let key = token_key(ctx.tenant_id(), &ctx.config().email);
            ctx.cache()
                .set_sealed(ctx.tenant_id(), &key, &json, ttl)
                .await;
            self.cached_token = Some(token);
        }
    }
}

/// Writes change the list at Bring!: evict the cached list first, then publish and audit (BR5).
async fn after_write(ctx: &InstanceCtx<Config>, action: &str) -> Result<(), ApiError> {
    ctx.cache().delete(&list_key(ctx.instance_id())).await;
    ctx.publish_data_changed();
    ctx.audit(action, None, None).await
}

/// The list as the widget sees it: `recently` only with `show_recently` (BR5 keeps the full list cached).
fn visible(mut contents: ListContents, config: &Config) -> ListContents {
    if !config.show_recently {
        contents.recently.clear();
    }
    contents
}

fn item_name(raw: &str) -> Result<ItemName, ApiError> {
    ItemName::parse(raw).map_err(|_| ValidationErrors::single("name", "invalid_format").into())
}

/// The name as Bring! stores it (rule BR4: the request name is only a lookup key).
fn stored_name(item: &Item) -> Result<ItemName, BringError> {
    ItemName::parse(&item.name).map_err(|_| BringError::BadResponse)
}

#[utoipa::path(
    get,
    path = "/list",
    operation_id = "bringGetList",
    responses(
        (status = 200, description = "The list; cached for 10 seconds", body = ListContents),
        (status = 403, description = "Not allowed", body = Problem),
        (status = 502, description = "Bring! unavailable or login failed (integration_unavailable, bring_auth_failed)", body = Problem),
    ),
    tag = "bring"
)]
async fn list(
    ctx: InstanceCtx<Config>,
    client: BringClient,
) -> Result<ApiJson<ListContents>, ApiError> {
    let key = list_key(ctx.instance_id());
    let contents = match ctx.cache().get_json::<ListContents>(&key).await {
        Some(cached) => cached,
        None => {
            let mut link = connect(&ctx, &client).await?;
            let fresh = link.conn.list(ctx.config().list_uuid).await?;
            link.remember(&ctx).await;
            ctx.cache().set_json(&key, &fresh, LIST_CACHE_TTL).await;
            fresh
        }
    };
    Ok(ApiJson(visible(contents, ctx.config())))
}

#[utoipa::path(
    post,
    path = "/items",
    operation_id = "bringAddItem",
    request_body = AddItem,
    responses(
        (status = 204, description = "Item added"),
        (status = 403, description = "Not allowed", body = Problem),
        (status = 422, description = "Validation failed", body = Problem),
        (status = 502, description = "Bring! unavailable or login failed", body = Problem),
    ),
    tag = "bring"
)]
async fn add_item(
    ctx: InstanceCtx<Config>,
    client: BringClient,
    body: AddItem,
) -> Result<StatusCode, ApiError> {
    let name = item_name(&body.name)?;
    let mut link = connect(&ctx, &client).await?;
    link.conn
        .add_item(ctx.config().list_uuid, &name, &body.specification)
        .await?;
    link.remember(&ctx).await;
    after_write(&ctx, "bring.item.added").await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/items/purchased",
    operation_id = "bringMarkPurchased",
    request_body = ItemRef,
    responses(
        (status = 204, description = "Item moved to the recently bought list"),
        (status = 403, description = "Not allowed", body = Problem),
        (status = 404, description = "No such item", body = Problem),
        (status = 422, description = "Validation failed", body = Problem),
        (status = 502, description = "Bring! unavailable or login failed", body = Problem),
    ),
    tag = "bring"
)]
async fn mark_purchased(
    ctx: InstanceCtx<Config>,
    client: BringClient,
    body: ItemRef,
) -> Result<StatusCode, ApiError> {
    let wanted = item_name(&body.name)?;
    let list_uuid = ctx.config().list_uuid;
    let mut link = connect(&ctx, &client).await?;
    let contents = link.conn.list(list_uuid).await?;
    link.remember(&ctx).await;
    let item = contents
        .find_purchase(wanted.as_str())
        .ok_or_else(ApiError::not_found)?;
    link.conn
        .mark_purchased(list_uuid, &stored_name(item)?)
        .await?;
    link.remember(&ctx).await;
    after_write(&ctx, "bring.item.purchased").await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/items/restore",
    operation_id = "bringRestoreItem",
    request_body = ItemRef,
    responses(
        (status = 204, description = "Item moved back to the to-buy list"),
        (status = 403, description = "Not allowed", body = Problem),
        (status = 404, description = "No such item", body = Problem),
        (status = 422, description = "Validation failed", body = Problem),
        (status = 502, description = "Bring! unavailable or login failed", body = Problem),
    ),
    tag = "bring"
)]
async fn restore_item(
    ctx: InstanceCtx<Config>,
    client: BringClient,
    body: ItemRef,
) -> Result<StatusCode, ApiError> {
    let wanted = item_name(&body.name)?;
    let list_uuid = ctx.config().list_uuid;
    let mut link = connect(&ctx, &client).await?;
    let contents = link.conn.list(list_uuid).await?;
    link.remember(&ctx).await;
    let item = contents
        .find_recently(wanted.as_str())
        .ok_or_else(ApiError::not_found)?;
    link.conn.restore(list_uuid, &stored_name(item)?).await?;
    link.remember(&ctx).await;
    after_write(&ctx, "bring.item.restored").await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    put,
    path = "/items/specification",
    operation_id = "bringSetSpecification",
    request_body = SetSpecification,
    responses(
        (status = 204, description = "Specification replaced"),
        (status = 403, description = "Not allowed", body = Problem),
        (status = 404, description = "No such item", body = Problem),
        (status = 422, description = "Validation failed", body = Problem),
        (status = 502, description = "Bring! unavailable or login failed", body = Problem),
    ),
    tag = "bring"
)]
async fn set_specification(
    ctx: InstanceCtx<Config>,
    client: BringClient,
    body: SetSpecification,
) -> Result<StatusCode, ApiError> {
    let wanted = item_name(&body.name)?;
    let list_uuid = ctx.config().list_uuid;
    let mut link = connect(&ctx, &client).await?;
    let contents = link.conn.list(list_uuid).await?;
    link.remember(&ctx).await;
    let item = contents
        .find_purchase(wanted.as_str())
        .ok_or_else(ApiError::not_found)?;
    link.conn
        .set_specification(list_uuid, &stored_name(item)?, &body.specification)
        .await?;
    link.remember(&ctx).await;
    after_write(&ctx, "bring.item.specification_changed").await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Golden case BG2 for the helper: wrong credentials are `502 bring_auth_failed`.
#[utoipa::path(
    post,
    path = "/helpers/lists",
    operation_id = "bringListAccountLists",
    request_body = ListsRequest,
    responses(
        (status = 200, description = "The lists of the Bring! account", body = [ListInfo]),
        (status = 403, description = "Not a manager", body = Problem),
        (status = 422, description = "Validation failed", body = Problem),
        (status = 502, description = "Bring! unavailable or login failed (bring_auth_failed)", body = Problem),
    ),
    tag = "bring"
)]
async fn lists(
    ctx: HelperCtx,
    client: BringClient,
    body: ListsRequest,
) -> Result<ApiJson<Vec<ListInfo>>, ApiError> {
    if !is_plausible_email(&body.email) {
        return Err(ValidationErrors::single("email", "invalid_format").into());
    }
    let password = ctx
        .secrets()
        .get(body.instance_id, PASSWORD_SECRET)
        .await?
        .ok_or_else(secret_missing)?;
    let mut conn = BringConnection::new(client, body.email, password, None);
    Ok(ApiJson(conn.lists().await?))
}

/// The module's routes as an OpenAPI document. Instance paths are relative to
/// the instance mount point; helper paths start with `/helpers` and are
/// relative to the module type's mount point (`flur-server` merges both).
#[derive(utoipa::OpenApi)]
#[openapi(
    paths(list, add_item, mark_purchased, restore_item, set_specification, lists),
    components(schemas(
        AddItem,
        ItemRef,
        SetSpecification,
        ListsRequest,
        ListContents,
        Item,
        ListInfo
    ))
)]
struct Doc;

/// OpenAPI description of the module's routes.
#[must_use]
pub fn openapi() -> utoipa::openapi::OpenApi {
    <Doc as utoipa::OpenApi>::openapi()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Names may contain spaces, slashes and umlauts: they travel in the body, never in the path.
    #[test]
    fn item_names_travel_in_the_body() {
        let body: ItemRef =
            serde_json::from_str(r#"{"name":"Seife (Honig-Milch/ neutral)"}"#).expect("valid body");
        assert_eq!(
            item_name(&body.name).expect("valid name").as_str(),
            "Seife (Honig-Milch/ neutral)"
        );
        let paths = serde_json::to_string(&openapi().paths).expect("paths");
        assert!(!paths.contains("{name}"));
    }
}
