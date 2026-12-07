// SPDX-License-Identifier: MIT

//! HTTP routes of the shopping module (concept doc `module-shopping`).
//!
//! Every route declares its [`Action`] (rule P1). Reading is `Read`; the list belongs to the flat,
//! so adding, ticking and deleting are `Act` for everybody. Every write publishes
//! `instance.data_changed` and writes an audit row.

use std::collections::HashMap;

use axum::extract::Path;
use axum::http::StatusCode;
use flur_module_api::{
    Action, ApiError, ApiJson, InstanceCtx, ModuleRouter, ModuleRoutes, Problem, ResidentId,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::ShoppingModule;
use crate::config::Config;
use crate::domain::check_name;
use crate::store::{self, Row};

/// One item of the list.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct Item {
    /// Item id.
    pub id: Uuid,
    /// What to buy.
    pub name: String,
    /// The item is ticked off.
    pub done: bool,
    /// Who ticked it off (display name), `None` while to buy or when nobody in particular did.
    pub bought_by: Option<String>,
}

/// Display names of the residents of the tenant, also those who moved out.
type Names = HashMap<ResidentId, String>;

async fn names(ctx: &InstanceCtx<Config>) -> Result<Names, ApiError> {
    Ok(ctx
        .residents()
        .list()
        .await?
        .into_iter()
        .map(|resident| (resident.id, resident.display_name))
        .collect())
}

fn item(row: Row, names: &Names) -> Item {
    Item {
        id: row.id,
        name: row.name,
        done: row.done_on.is_some(),
        bought_by: row.bought_by.and_then(|id| names.get(&id).cloned()),
    }
}

/// Response of `GET /items`.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct List {
    /// The items still to buy and those ticked off today, alphabetical.
    pub items: Vec<Item>,
}

/// Body of `POST /items`.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewItem {
    /// What to buy, 1–100 characters.
    pub name: String,
}

/// Body of `PATCH /items/{id}`.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ItemChange {
    /// Tick the item off (`true`) or back (`false`).
    pub done: bool,
}

/// Routes mounted under an instance.
#[must_use]
pub fn instance_routes() -> ModuleRoutes<ShoppingModule> {
    ModuleRouter::<ShoppingModule>::new()
        .get("/items", Action::Read, list)
        .post("/items", Action::Act, create)
        .patch("/items/{id}", Action::Act, update)
        .delete("/items/{id}", Action::Act, remove)
        .build()
}

/// Rule SH3.
#[utoipa::path(
    get,
    path = "/items",
    operation_id = "shoppingListItems",
    responses(
        (status = 200, description = "The items to buy and those ticked off today", body = List),
        (status = 403, description = "Not allowed", body = Problem),
    ),
    tag = "shopping"
)]
async fn list(ctx: InstanceCtx<Config>) -> Result<ApiJson<List>, ApiError> {
    let rows = {
        let mut conn = ctx.tx().await?;
        store::list(&mut conn, ctx.instance_id(), ctx.today()).await?
    };
    let names = names(&ctx).await?;
    Ok(ApiJson(List {
        items: rows.into_iter().map(|row| item(row, &names)).collect(),
    }))
}

/// Rules SH1 and SH2.
#[utoipa::path(
    post,
    path = "/items",
    operation_id = "shoppingCreateItem",
    request_body = NewItem,
    responses(
        (status = 201, description = "The new item, or the one still to buy with that name", body = Item),
        (status = 403, description = "Not allowed", body = Problem),
        (status = 422, description = "Invalid name", body = Problem),
    ),
    tag = "shopping"
)]
async fn create(
    ctx: InstanceCtx<Config>,
    ApiJson(body): ApiJson<NewItem>,
) -> Result<(StatusCode, ApiJson<Item>), ApiError> {
    let name = check_name(&body.name)?;
    let (row, added) = {
        let mut conn = ctx.tx().await?;
        let instance = ctx.instance_id();
        store::prune(&mut conn, instance, ctx.today()).await?;
        match store::find_open(&mut conn, instance, &name).await? {
            Some(row) => (row, false),
            None => (
                store::insert(&mut conn, ctx.tenant_id(), instance, &name).await?,
                true,
            ),
        }
    };
    if added {
        ctx.audit("shopping.item.added", Some(row.id), None).await?;
        ctx.publish_data_changed();
    }
    Ok((StatusCode::CREATED, ApiJson(item(row, &HashMap::new()))))
}

/// Rule SH3.
#[utoipa::path(
    patch,
    path = "/items/{id}",
    operation_id = "shoppingUpdateItem",
    params(("id" = Uuid, Path, description = "Item id")),
    request_body = ItemChange,
    responses(
        (status = 200, description = "The changed item", body = Item),
        (status = 403, description = "Not allowed", body = Problem),
        (status = 404, description = "No such item", body = Problem),
    ),
    tag = "shopping"
)]
async fn update(
    ctx: InstanceCtx<Config>,
    Path(id): Path<Uuid>,
    ApiJson(change): ApiJson<ItemChange>,
) -> Result<ApiJson<Item>, ApiError> {
    let today = ctx.today();
    let row = {
        let mut conn = ctx.tx().await?;
        let instance = ctx.instance_id();
        let current = store::get(&mut conn, instance, id)
            .await?
            .ok_or_else(ApiError::not_found)?;
        // An item that is ticked already keeps its day.
        let done_on = change.done.then(|| current.done_on.unwrap_or(today));
        // Whoever ticks an item off bought it; a repeated tick keeps the first buyer.
        let bought_by = if change.done {
            current.bought_by.or_else(|| ctx.actor().resident())
        } else {
            None
        };
        store::prune(&mut conn, instance, today).await?;
        store::set_done(&mut conn, instance, id, done_on, bought_by)
            .await?
            .ok_or_else(ApiError::not_found)?
    };
    let action = if change.done {
        "shopping.item.ticked"
    } else {
        "shopping.item.unticked"
    };
    ctx.audit(action, Some(id), None).await?;
    ctx.publish_data_changed();
    let names = names(&ctx).await?;
    Ok(ApiJson(item(row, &names)))
}

/// Rule SH3.
#[utoipa::path(
    delete,
    path = "/items/{id}",
    operation_id = "shoppingDeleteItem",
    params(("id" = Uuid, Path, description = "Item id")),
    responses(
        (status = 204, description = "The item is gone"),
        (status = 403, description = "Not allowed", body = Problem),
        (status = 404, description = "No such item", body = Problem),
    ),
    tag = "shopping"
)]
async fn remove(ctx: InstanceCtx<Config>, Path(id): Path<Uuid>) -> Result<StatusCode, ApiError> {
    {
        let mut conn = ctx.tx().await?;
        let instance = ctx.instance_id();
        store::prune(&mut conn, instance, ctx.today()).await?;
        if !store::delete(&mut conn, instance, id).await? {
            return Err(ApiError::not_found());
        }
    }
    ctx.audit("shopping.item.removed", Some(id), None).await?;
    ctx.publish_data_changed();
    Ok(StatusCode::NO_CONTENT)
}

#[derive(utoipa::OpenApi)]
#[openapi(
    paths(list, create, update, remove),
    components(schemas(List, Item, NewItem, ItemChange))
)]
struct Doc;

/// OpenAPI description of the module's routes.
#[must_use]
pub fn openapi() -> utoipa::openapi::OpenApi {
    <Doc as utoipa::OpenApi>::openapi()
}
