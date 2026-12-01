// SPDX-License-Identifier: MIT

//! Per-request scope of a core route: the declared action, the "was authorized"
//! mark and the lazily opened transaction.
//!
//! The route builder ([`crate::authz::router::CoreRouter`]) wraps every route in
//! [`scope_middleware`]. The extractors ([`TenantCtx`](super::TenantCtx),
//! [`UserCtx`](crate::auth::UserCtx)) authorize the declared action and mark
//! the scope. After the handler ran, the middleware
//!
//! * commits the transaction on a successful response and rolls it back on any
//!   error status (the core owns the transaction, modules never commit);
//! * turns a *successful* response into `500` when nothing authorized the
//!   request, i.e. a handler forgot the extractor (the isolation and role tests would flag the
//!   route as well).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::extract::Request;
use axum::http::request::Parts;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use flur_module_api::{Action, ApiError, TenantTx};
use tokio::sync::OnceCell;

/// Scope of one request to a core route.
#[derive(Debug)]
pub struct RouteScope {
    action: Action,
    authorized: AtomicBool,
    pub(crate) tx: OnceCell<TenantTx>,
}

impl RouteScope {
    fn new(action: Action) -> Self {
        Self {
            action,
            authorized: AtomicBool::new(false),
            tx: OnceCell::new(),
        }
    }

    /// The action the route declared.
    #[must_use]
    pub fn action(&self) -> Action {
        self.action
    }

    /// Records that the declared action was authorized.
    pub fn mark_authorized(&self) {
        self.authorized.store(true, Ordering::Release);
    }

    fn is_authorized(&self) -> bool {
        self.authorized.load(Ordering::Acquire)
    }

    /// The scope the middleware attached to the request.
    ///
    /// # Errors
    /// Internal error when the route was not built with the core route builder.
    pub fn from_parts(parts: &Parts) -> Result<Arc<Self>, ApiError> {
        parts.extensions.get::<Arc<Self>>().cloned().ok_or_else(|| {
            ApiError::internal("core extractor used on a route not built by CoreRouter")
        })
    }
}

/// The middleware every core route is wrapped in.
pub async fn scope_middleware(action: Action, mut request: Request, next: Next) -> Response {
    let scope = Arc::new(RouteScope::new(action));
    request.extensions_mut().insert(Arc::clone(&scope));
    let response = next.run(request).await;
    finalize(&scope, response).await
}

async fn finalize(scope: &RouteScope, response: Response) -> Response {
    let success = !(response.status().is_client_error() || response.status().is_server_error());
    let unauthorized = success && !scope.is_authorized();
    if let Some(tx) = scope.tx.get() {
        if success && !unauthorized {
            if let Err(error) = tx.commit().await {
                return ApiError::internal(&format!("commit failed: {error}")).into_response();
            }
        } else if let Err(error) = tx.rollback().await {
            tracing::warn!(%error, "rollback failed");
        }
    }
    if unauthorized {
        return ApiError::internal("route handled a request without authorizing it")
            .into_response();
    }
    response
}
