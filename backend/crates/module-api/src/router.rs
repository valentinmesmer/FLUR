// SPDX-License-Identifier: MIT

//! Route builders that make an authorization action mandatory (rules P1, MS4).
//!
//! [`ModuleRouter`] is the only way for a module to define instance routes.
//! Every route method takes an action as a required argument, so a route
//! without an action does not compile:
//!
//! ```
//! # use flur_module_api::*;
//! # use flur_module_api::doc_support::DocModule;
//! async fn list() -> &'static str { "ok" }
//!
//! // With an action: compiles.
//! let routes = ModuleRouter::<DocModule>::new()
//!     .get("/items", Action::Read, list)
//!     .build();
//! assert_eq!(routes.inventory().len(), 1);
//! ```
//!
//! ```compile_fail
//! # use flur_module_api::*;
//! # use flur_module_api::doc_support::DocModule;
//! async fn list() -> &'static str { "ok" }
//!
//! // No action: does not compile.
//! let routes = ModuleRouter::<DocModule>::new().get("/items", list).build();
//! ```
//!
//! At request time a per-route layer builds the [`InstanceCtx`] from the
//! [`InstanceEnv`] the core put into the request extensions, determines the
//! declared action, calls the injected authorizer and only then invokes the handler. Handlers
//! take [`InstanceCtx<M::Config>`] as an extractor and never check roles.

use std::marker::PhantomData;

use axum::Router;
use axum::extract::Request;
use axum::handler::Handler;
use axum::http::Method;
use axum::middleware::{Next, from_fn};
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodFilter, MethodRouter, on};
use serde::de::DeserializeOwned;

use crate::authz::Action;
use crate::context::{HelperCtx, InstanceCtx, InstanceEnv, TenantContext};
use crate::error::ApiError;
use crate::module::Module;

/// One registered route, as listed in route inventories (used by the generated
/// isolation and role tests in `unit tests`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteInfo {
    /// HTTP method.
    pub method: Method,
    /// Path relative to the mount point (`/items/{id}`).
    pub path: String,
    /// The declared authorization requirement.
    pub action: Action,
}

/// The routes of one module, ready to be mounted by the core under
/// `/api/v1/tenants/{tenant_id}/instances/{instance_id}/`.
pub struct ModuleRoutes<M: Module> {
    router: Router,
    inventory: Vec<RouteInfo>,
    _module: PhantomData<fn() -> M>,
}

impl<M: Module> ModuleRoutes<M> {
    /// No routes (a module without HTTP endpoints, e.g. a pure widget module).
    #[must_use]
    pub fn empty() -> Self {
        Self {
            router: Router::new(),
            inventory: Vec::new(),
            _module: PhantomData,
        }
    }

    /// The declared routes with their actions.
    #[must_use]
    pub fn inventory(&self) -> &[RouteInfo] {
        &self.inventory
    }

    /// The axum router (for mounting and for tests).
    pub fn into_router(self) -> Router {
        self.router
    }

    /// Router and inventory.
    pub fn into_parts(self) -> (Router, Vec<RouteInfo>) {
        (self.router, self.inventory)
    }
}

/// Builder for instance routes. Every route needs an action.
///
/// The `action` argument is an [`Action`] (`Action::Read`, `Action::Act`, …).
///
/// Registering the same method and path twice panics at startup.
pub struct ModuleRouter<M: Module> {
    routes: Vec<(String, MethodRouter)>,
    inventory: Vec<RouteInfo>,
    _module: PhantomData<fn() -> M>,
}

impl<M: Module> Default for ModuleRouter<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M: Module> ModuleRouter<M> {
    /// An empty builder.
    #[must_use]
    pub fn new() -> Self {
        Self {
            routes: Vec::new(),
            inventory: Vec::new(),
            _module: PhantomData,
        }
    }

    /// Registers a `GET` route.
    #[must_use]
    pub fn get<H, T>(self, path: &str, action: Action, handler: H) -> Self
    where
        H: Handler<T, ()>,
        T: 'static,
    {
        self.add(Method::GET, MethodFilter::GET, path, action, handler)
    }

    /// Registers a `POST` route.
    #[must_use]
    pub fn post<H, T>(self, path: &str, action: Action, handler: H) -> Self
    where
        H: Handler<T, ()>,
        T: 'static,
    {
        self.add(Method::POST, MethodFilter::POST, path, action, handler)
    }

    /// Registers a `PUT` route.
    #[must_use]
    pub fn put<H, T>(self, path: &str, action: Action, handler: H) -> Self
    where
        H: Handler<T, ()>,
        T: 'static,
    {
        self.add(Method::PUT, MethodFilter::PUT, path, action, handler)
    }

    /// Registers a `PATCH` route.
    #[must_use]
    pub fn patch<H, T>(self, path: &str, action: Action, handler: H) -> Self
    where
        H: Handler<T, ()>,
        T: 'static,
    {
        self.add(Method::PATCH, MethodFilter::PATCH, path, action, handler)
    }

    /// Registers a `DELETE` route.
    #[must_use]
    pub fn delete<H, T>(self, path: &str, action: Action, handler: H) -> Self
    where
        H: Handler<T, ()>,
        T: 'static,
    {
        self.add(Method::DELETE, MethodFilter::DELETE, path, action, handler)
    }

    fn add<H, T>(
        mut self,
        method: Method,
        filter: MethodFilter,
        path: &str,
        action: Action,
        handler: H,
    ) -> Self
    where
        H: Handler<T, ()>,
        T: 'static,
    {
        assert!(
            path.starts_with('/'),
            "route path `{path}` must start with `/`"
        );
        self.inventory.push(RouteInfo {
            method,
            path: path.to_owned(),
            action,
        });
        let single: MethodRouter =
            on(filter, handler).route_layer(from_fn(move |request: Request, next: Next| {
                enforce::<M::Config>(action, request, next)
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
    pub fn build(self) -> ModuleRoutes<M> {
        let router = self
            .routes
            .into_iter()
            .fold(Router::new(), |router, (path, methods)| {
                router.route(&path, methods)
            });
        ModuleRoutes {
            router,
            inventory: self.inventory,
            _module: PhantomData,
        }
    }
}

/// Per-route layer: build the context, authorize the declared action, then run the handler.
async fn enforce<C>(action: Action, request: Request, next: Next) -> Response
where
    C: DeserializeOwned + Send + Sync + 'static,
{
    match enforce_inner::<C>(action, request).await {
        Ok(request) => next.run(request).await,
        Err(error) => error.into_response(),
    }
}

async fn enforce_inner<C>(action: Action, request: Request) -> Result<Request, ApiError>
where
    C: DeserializeOwned + Send + Sync + 'static,
{
    let (mut parts, body) = request.into_parts();
    let env = parts
        .extensions
        .get::<InstanceEnv>()
        .cloned()
        .ok_or_else(|| ApiError::internal("module route reached without InstanceEnv"))?;
    let ctx = InstanceCtx::<C>::from_env(&env)?;

    ctx.authorize(&action)?;

    parts.extensions.insert(ctx);
    Ok(Request::from_parts(parts, body))
}

/// The routes of a module's config helpers, mounted under
/// `/api/v1/tenants/{tenant_id}/module-types/{type}/helpers/`.
pub struct HelperRoutes {
    router: Router,
    inventory: Vec<RouteInfo>,
}

impl HelperRoutes {
    /// The declared routes (all `Manage`).
    #[must_use]
    pub fn inventory(&self) -> &[RouteInfo] {
        &self.inventory
    }

    /// The axum router.
    pub fn into_router(self) -> Router {
        self.router
    }
}

/// Builder for config helper routes (e.g. station search for the MVG config
/// form). Helpers are always `Manage`; there is no action argument to forget.
/// Handlers take [`HelperCtx`].
#[derive(Default)]
pub struct HelperRouter {
    routes: Vec<(String, MethodRouter)>,
    inventory: Vec<RouteInfo>,
}

impl HelperRouter {
    /// An empty builder.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a `GET` helper.
    #[must_use]
    pub fn get<H, T>(self, path: &str, handler: H) -> Self
    where
        H: Handler<T, ()>,
        T: 'static,
    {
        self.add(Method::GET, MethodFilter::GET, path, handler)
    }

    /// Registers a `POST` helper.
    #[must_use]
    pub fn post<H, T>(self, path: &str, handler: H) -> Self
    where
        H: Handler<T, ()>,
        T: 'static,
    {
        self.add(Method::POST, MethodFilter::POST, path, handler)
    }

    fn add<H, T>(mut self, method: Method, filter: MethodFilter, path: &str, handler: H) -> Self
    where
        H: Handler<T, ()>,
        T: 'static,
    {
        assert!(
            path.starts_with('/'),
            "route path `{path}` must start with `/`"
        );
        self.inventory.push(RouteInfo {
            method,
            path: path.to_owned(),
            action: Action::Manage,
        });
        let single: MethodRouter = on(filter, handler).route_layer(from_fn(enforce_helper));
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
    pub fn build(self) -> HelperRoutes {
        let router = self
            .routes
            .into_iter()
            .fold(Router::new(), |router, (path, methods)| {
                router.route(&path, methods)
            });
        HelperRoutes {
            router,
            inventory: self.inventory,
        }
    }
}

async fn enforce_helper(mut request: Request, next: Next) -> Response {
    let Some(tenant) = request.extensions().get::<TenantContext>().cloned() else {
        return ApiError::internal("helper route reached without TenantContext").into_response();
    };
    if let Err(error) = tenant.authorize(&Action::Manage) {
        return error.into_response();
    }
    request.extensions_mut().insert(HelperCtx::new(tenant));
    next.run(request).await
}
