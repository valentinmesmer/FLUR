// SPDX-License-Identifier: MIT

//! Mounting of module routers.
//!
//! ```text
//! /tenants/{t}/instances/{id}/<rest>            instance_route
//!    TenantCtx (authenticate, tenant 404, Read) ─► load instance ─► 404 instance_disabled
//!    ─► 404 module_type_disabled ─► migrate config ─► InstanceEnv in extensions
//!    ─► module router (authorizes the route's declared action) ─► response
//!
//! /tenants/{t}/module-types/{type}/helpers/<rest>   helper_route (Manage)
//! ```
//!
//! The module handler shares the request's transaction (`TenantContext`), so
//! the scope middleware commits after a success and rolls back on any error status.

use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Extension, Path, Request, State};
use axum::http::{Extensions, Uri};
use axum::response::Response;
use flur_module_api::{ApiError, InstanceId};
use tower::ServiceExt;

use super::{Instances, store};
use crate::http::problem;
use crate::tenancy::TenantCtx;
use crate::tenancy::scope::RouteScope;

/// `/api/v1`-relative path of the module part: `/<rest>?<query>`.
fn rewritten_uri(original: &Uri, rest: &str) -> Result<Uri, ApiError> {
    let mut target = format!("/{rest}");
    if let Some(query) = original.query() {
        target.push('?');
        target.push_str(query);
    }
    target
        .parse()
        .map_err(|_| ApiError::internal("rewritten module path is not a valid URI"))
}

/// Fresh extensions for the module router. The mount's own path parameters (`tenant_id`,
/// `instance_id`, `rest`) must not leak in: axum appends the module route's parameters to them,
/// which breaks `Path<T>` in module handlers (wrong number of path arguments, 500).
fn module_extensions<T: Clone + Send + Sync + 'static>(value: T) -> Extensions {
    let mut extensions = Extensions::new();
    extensions.insert(value);
    extensions
}

async fn dispatch(router: axum::Router, request: Request<Body>) -> Response {
    // Unknown paths and methods inside a module answer like everywhere else: problem JSON.
    let router = router
        .fallback(problem::not_found)
        .method_not_allowed_fallback(problem::method_not_allowed);
    match router.oneshot(request).await {
        Ok(response) => response,
        Err(never) => match never {},
    }
}

/// Dispatches a request to the module router of an instance.
pub async fn instance_route(
    ctx: TenantCtx,
    State(instances): State<Instances>,
    Extension(scope): Extension<Arc<RouteScope>>,
    Path((_, raw_id, rest)): Path<(String, String, String)>,
    request: Request<Body>,
) -> Result<Response, ApiError> {
    let id: InstanceId = super::parse_instance_id(&raw_id)?;
    let row = {
        let mut conn = ctx.tx().await?;
        store::get(&mut conn, id).await?
    }
    .ok_or_else(ApiError::not_found)?;

    // Not compiled in / filtered by FLUR_ENABLED_MODULES, or disabled by the platform.
    let descriptor = instances
        .descriptor(&row.instance.module_type)
        .filter(|_| row.type_enabled)
        .cloned()
        .ok_or_else(ApiError::module_type_disabled)?;
    if !row.instance.enabled {
        return Err(ApiError::instance_disabled());
    }

    let tenant = instances.tenant_context(&ctx, &scope).await?;
    let env = instances.env_for(&descriptor, &row.instance, &tenant.tenant)?;

    let (mut parts, body) = request.into_parts();
    parts.uri = rewritten_uri(&parts.uri, &rest)?;
    parts.extensions = module_extensions(env);
    let response = dispatch(descriptor.router(), Request::from_parts(parts, body)).await;
    // Commit here (not in the scope middleware) so that the events the module
    // queued are delivered only after the commit (RT1).
    let success = !(response.status().is_client_error() || response.status().is_server_error());
    instances.factory.finish(&tenant, success).await?;
    Ok(response)
}

/// Dispatches a request to the config helpers of a module type (always `Manage`).
pub async fn helper_route(
    ctx: TenantCtx,
    State(instances): State<Instances>,
    Extension(scope): Extension<Arc<RouteScope>>,
    Path((_, module_type, rest)): Path<(String, String, String)>,
    request: Request<Body>,
) -> Result<Response, ApiError> {
    let descriptor = instances
        .descriptor(&module_type)
        .cloned()
        .ok_or_else(ApiError::not_found)?;
    {
        let mut conn = ctx.tx().await?;
        if store::type_enabled(&mut conn, &module_type).await? != Some(true) {
            return Err(ApiError::module_type_disabled());
        }
    }
    let router = descriptor
        .helpers_router()
        .ok_or_else(ApiError::not_found)?;
    let tenant = instances.tenant_context(&ctx, &scope).await?;

    let (mut parts, body) = request.into_parts();
    parts.uri = rewritten_uri(&parts.uri, &rest)?;
    parts.extensions = module_extensions(tenant.tenant.clone());
    let response = dispatch(router, Request::from_parts(parts, body)).await;
    let success = !(response.status().is_client_error() || response.status().is_server_error());
    instances.factory.finish(&tenant, success).await?;
    Ok(response)
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::extract::Path;
    use axum::http::StatusCode;
    use axum::routing::post;
    use uuid::Uuid;

    use super::*;

    /// A module handler reads its own `{id}` with `Path<Uuid>` although the mount has parameters.
    #[tokio::test]
    async fn module_handlers_see_only_their_own_path_parameters() {
        let module = Router::new().route(
            "/assignments/{id}/complete",
            post(|Path(id): Path<Uuid>| async move { id.to_string() }),
        );
        let id = Uuid::new_v4();
        let mount = Router::new().route(
            "/tenants/{tenant_id}/instances/{instance_id}/{*rest}",
            post(
                move |Path((_, _, rest)): Path<(String, String, String)>,
                      request: Request<Body>| {
                    let module = module.clone();
                    async move {
                        let (mut parts, body) = request.into_parts();
                        parts.uri = rewritten_uri(&parts.uri, &rest).unwrap();
                        parts.extensions = module_extensions(());
                        dispatch(module, Request::from_parts(parts, body)).await
                    }
                },
            ),
        );
        let request = Request::post(format!("/tenants/t/instances/i/assignments/{id}/complete"))
            .body(Body::empty())
            .unwrap();
        let response = mount.oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }
}
