// SPDX-License-Identifier: MIT

//! Route builder of the core: every route declares its [`Action`] (rule P1).
//!
//! The counterpart of `ModuleRouter` for routes the core owns. The action is a
//! required argument, the declared routes are collected in an inventory (used
//! by the generated isolation and role tests), and every route is wrapped in
//! the scope middleware that commits or rolls back the request transaction.
//!
//! ```ignore
//! CoreRouter::<S>::new()
//!     .get("/me", Action::Read, me)
//!     .put("/tenants/{tenant_id}/instances/{id}", Action::Manage, update_instance)
//!     .build()
//! ```
//!
//! Handlers take [`TenantCtx`](crate::tenancy::TenantCtx) (tenant routes) or
//! [`UserCtx`](crate::auth::UserCtx) (self and platform routes) **as their
//! first argument**: the extractor authenticates, resolves the tenant (404),
//! authorizes the declared action (403) and only then lets the body be parsed.

use axum::Router;
use axum::extract::Request;
use axum::handler::Handler;
use axum::http::Method;
use axum::middleware::{Next, from_fn};
use axum::routing::{MethodFilter, MethodRouter, on, post};
use flur_module_api::{Action, RouteInfo};

use crate::tenancy::scope::scope_middleware;

/// A route that is reachable without credentials (declared with
/// [`CoreRouter::public_post`]). Listed apart from the authorized routes so the
/// generated security tests, which expect `401` without credentials, do not
/// call it; a test of the owning area covers it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicRouteInfo {
    /// HTTP method.
    pub method: Method,
    /// Path relative to `/api/v1`.
    pub path: String,
}

/// The routes of one core area together with their inventory.
pub struct CoreRoutes<S> {
    router: Router<S>,
    inventory: Vec<RouteInfo>,
    public: Vec<PublicRouteInfo>,
}

impl<S: Clone + Send + Sync + 'static> CoreRoutes<S> {
    /// No routes.
    #[must_use]
    pub fn new() -> Self {
        Self {
            router: Router::new(),
            inventory: Vec::new(),
            public: Vec::new(),
        }
    }

    /// Combines two areas.
    #[must_use]
    pub fn merge(mut self, other: Self) -> Self {
        self.router = self.router.merge(other.router);
        self.inventory.extend(other.inventory);
        self.public.extend(other.public);
        self
    }

    /// The routes declared public (reachable without credentials).
    #[must_use]
    pub fn public_inventory(&self) -> &[PublicRouteInfo] {
        &self.public
    }

    /// The declared routes with their actions (paths relative to `/api/v1`).
    #[must_use]
    pub fn inventory(&self) -> &[RouteInfo] {
        &self.inventory
    }

    /// The axum router.
    pub fn into_router(self) -> Router<S> {
        self.router
    }

    /// Router and inventory.
    pub fn into_parts(self) -> (Router<S>, Vec<RouteInfo>) {
        (self.router, self.inventory)
    }
}

impl<S: Clone + Send + Sync + 'static> Default for CoreRoutes<S> {
    fn default() -> Self {
        Self::new()
    }
}

/// Builder for core routes. Every route needs an action.
///
/// Registering the same method and path twice panics at startup.
pub struct CoreRouter<S> {
    routes: Vec<(String, MethodRouter<S>)>,
    inventory: Vec<RouteInfo>,
    public: Vec<PublicRouteInfo>,
}

impl<S: Clone + Send + Sync + 'static> Default for CoreRouter<S> {
    fn default() -> Self {
        Self::new()
    }
}

macro_rules! method {
    ($(#[$doc:meta])* $name:ident, $method:ident) => {
        $(#[$doc])*
        #[must_use]
        pub fn $name<H, T>(self, path: &str, action: Action, handler: H) -> Self
        where
            H: Handler<T, S>,
            T: 'static,
        {
            self.add(Method::$method, MethodFilter::$method, path, action, handler)
        }
    };
}

impl<S: Clone + Send + Sync + 'static> CoreRouter<S> {
    /// An empty builder.
    #[must_use]
    pub fn new() -> Self {
        Self {
            routes: Vec::new(),
            inventory: Vec::new(),
            public: Vec::new(),
        }
    }

    /// Registers a public `POST` route: no credentials, no action, no request
    /// transaction. Only for flows that cannot authenticate yet (kiosk pairing);
    /// the handler is responsible for its own abuse protection. The route is
    /// listed in [`CoreRoutes::public_inventory`].
    #[must_use]
    pub fn public_post<H, T>(mut self, path: &str, handler: H) -> Self
    where
        H: Handler<T, S>,
        T: 'static,
    {
        assert!(
            path.starts_with('/'),
            "route path `{path}` must start with `/`"
        );
        assert!(
            !path.starts_with("/tenants/"),
            "a public route cannot live under a tenant"
        );
        self.public.push(PublicRouteInfo {
            method: Method::POST,
            path: path.to_owned(),
        });
        self.routes.push((path.to_owned(), post(handler)));
        self
    }

    method!(
        /// Registers a `GET` route.
        get,
        GET
    );
    method!(
        /// Registers a `POST` route.
        post,
        POST
    );
    method!(
        /// Registers a `PUT` route.
        put,
        PUT
    );
    method!(
        /// Registers a `PATCH` route.
        patch,
        PATCH
    );
    method!(
        /// Registers a `DELETE` route.
        delete,
        DELETE
    );

    fn add<H, T>(
        mut self,
        method: Method,
        filter: MethodFilter,
        path: &str,
        action: Action,
        handler: H,
    ) -> Self
    where
        H: Handler<T, S>,
        T: 'static,
    {
        assert!(
            path.starts_with('/'),
            "route path `{path}` must start with `/`"
        );
        assert!(
            !path.starts_with("/tenants/") || path.starts_with("/tenants/{tenant_id}"),
            "tenant route `{path}` must be `/tenants/{{tenant_id}}/…` (the isolation tests rely on it)"
        );
        self.inventory.push(RouteInfo {
            method,
            path: path.to_owned(),
            action,
        });
        let single: MethodRouter<S> =
            on(filter, handler).route_layer(from_fn(move |request: Request, next: Next| {
                scope_middleware(action, request, next)
            }));
        match self
            .routes
            .iter_mut()
            .find(|(existing, _)| existing == path)
        {
            Some((_, router)) => {
                let merged = std::mem::take(router).merge(single);
                *router = merged;
            }
            None => self.routes.push((path.to_owned(), single)),
        }
        self
    }

    /// Finishes the builder.
    #[must_use]
    pub fn build(self) -> CoreRoutes<S> {
        let router = self
            .routes
            .into_iter()
            .fold(Router::new(), |router, (path, methods)| {
                router.route(&path, methods)
            });
        CoreRoutes {
            router,
            inventory: self.inventory,
            public: self.public,
        }
    }
}
