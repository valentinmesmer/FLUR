// SPDX-License-Identifier: MIT

//! Assembly of the core's API routes.
//!
//! The server nests this router at `/api/v1`, so paths here are relative
//! (`/me`, `/tenants/{tenant_id}/…`, `/admin/…`). Each core area exposes
//! `pub fn routes<S>() -> CoreRoutes<S>` (built with
//! [`CoreRouter`](crate::authz::router::CoreRouter), which makes the action of
//! every route mandatory) and is merged in [`all`] (append-only: one
//! `.merge(<area>::routes())` line per area). Areas that need services bound
//! their state type (`where Svc: FromRef<S>`), which the server's `AppState`
//! satisfies. Fallbacks (problem JSON for unknown routes and methods) are set
//! once by the server.

use axum::Router;
use flur_module_api::RouteInfo;

use std::sync::Arc;

use sqlx::PgPool;

use crate::auth::{self, Authenticator};
use crate::authz::router::{CoreRoutes, PublicRouteInfo};
use crate::cache::ratelimit::RateLimiter;
use crate::events::{self, EventHub};
use crate::instances::{self, Instances};
use crate::kiosk;
use crate::residents;
use crate::secrets::Secrets;
use crate::tenancy::Tenancy;
use crate::tenants::idp::Idp;
use crate::tenants::{self, ResidentsProvider};
use crate::views;

/// All core routes with their inventory.
#[must_use]
pub fn all<S>() -> CoreRoutes<S>
where
    S: Clone + Send + Sync + 'static,
    Authenticator: axum::extract::FromRef<S>,
    Tenancy: axum::extract::FromRef<S>,
    Instances: axum::extract::FromRef<S>,
    Secrets: axum::extract::FromRef<S>,
    EventHub: axum::extract::FromRef<S>,
    PgPool: axum::extract::FromRef<S>,
    RateLimiter: axum::extract::FromRef<S>,
    Idp: axum::extract::FromRef<S>,
    Arc<dyn ResidentsProvider>: axum::extract::FromRef<S>,
{
    CoreRoutes::new()
        .merge(auth::me::routes())
        .merge(residents::routes::routes())
        .merge(tenants::routes())
        .merge(events::routes())
        .merge(instances::routes())
        .merge(views::routes())
        .merge(kiosk::routes())
    // .merge(<area>::routes())   <- append here
}

/// The core routes (relative to `/api/v1`).
pub fn routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    Authenticator: axum::extract::FromRef<S>,
    Tenancy: axum::extract::FromRef<S>,
    Instances: axum::extract::FromRef<S>,
    Secrets: axum::extract::FromRef<S>,
    EventHub: axum::extract::FromRef<S>,
    PgPool: axum::extract::FromRef<S>,
    RateLimiter: axum::extract::FromRef<S>,
    Idp: axum::extract::FromRef<S>,
    Arc<dyn ResidentsProvider>: axum::extract::FromRef<S>,
{
    all().into_router()
}

/// The declared routes of the core with their actions (for the generated
/// isolation and role tests in `unit tests`).
#[must_use]
pub fn inventory() -> Vec<RouteInfo> {
    inventories().0
}

/// The routes reachable without credentials (kiosk pairing, invitation registration). They are not part
/// of [`inventory`], whose routes all answer `401` anonymously.
#[must_use]
pub fn public_inventory() -> Vec<PublicRouteInfo> {
    inventories().1
}

fn inventories() -> (Vec<RouteInfo>, Vec<PublicRouteInfo>) {
    #[derive(Clone)]
    struct Unit;
    impl axum::extract::FromRef<Unit> for Authenticator {
        fn from_ref(_: &Unit) -> Self {
            unreachable!("inventory only inspects the declarations")
        }
    }
    impl axum::extract::FromRef<Unit> for Instances {
        fn from_ref(_: &Unit) -> Self {
            unreachable!("inventory only inspects the declarations")
        }
    }
    impl axum::extract::FromRef<Unit> for Secrets {
        fn from_ref(_: &Unit) -> Self {
            unreachable!("inventory only inspects the declarations")
        }
    }
    impl axum::extract::FromRef<Unit> for Tenancy {
        fn from_ref(_: &Unit) -> Self {
            unreachable!("inventory only inspects the declarations")
        }
    }
    impl axum::extract::FromRef<Unit> for EventHub {
        fn from_ref(_: &Unit) -> Self {
            unreachable!("inventory only inspects the declarations")
        }
    }
    impl axum::extract::FromRef<Unit> for RateLimiter {
        fn from_ref(_: &Unit) -> Self {
            unreachable!("inventory only inspects the declarations")
        }
    }
    impl axum::extract::FromRef<Unit> for Idp {
        fn from_ref(_: &Unit) -> Self {
            unreachable!("inventory only inspects the declarations")
        }
    }
    impl axum::extract::FromRef<Unit> for PgPool {
        fn from_ref(_: &Unit) -> Self {
            unreachable!("inventory only inspects the declarations")
        }
    }
    impl axum::extract::FromRef<Unit> for Arc<dyn ResidentsProvider> {
        fn from_ref(_: &Unit) -> Self {
            unreachable!("inventory only inspects the declarations")
        }
    }
    let routes = all::<Unit>();
    (
        routes.inventory().to_vec(),
        routes.public_inventory().to_vec(),
    )
}
