// SPDX-License-Identifier: MIT

//! Logging and request correlation (concept doc `observability`).
//!
//! * `tracing` with JSON output in production (`FLUR_LOG_FORMAT=json`), pretty in development.
//! * Every request gets a `request_id` (incoming `X-Request-Id` or a generated
//!   UUID); it is returned in the response header and recorded on the request span.
//! * One `info` line per request with `route`, `status` and `duration_ms`. The
//!   span declares the further fields (`tenant_id`, `instance_id`, `module_type`,
//!   `principal_kind`, `actor_id`) so that later layers can record them.
//! * Never log secrets, tokens, bodies or personal data – IDs only.

use std::time::Duration;

use axum::Router;
use axum::extract::MatchedPath;
use axum::http::{HeaderName, HeaderValue, Request, Response};
use tower_http::request_id::{
    MakeRequestId, PropagateRequestIdLayer, RequestId, SetRequestIdLayer,
};
use tower_http::trace::TraceLayer;
use tracing::Span;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use crate::config::LogFormat;

/// Name of the correlation header.
pub const REQUEST_ID_HEADER: &str = "x-request-id";

/// Installs the global tracing subscriber. Call once at startup.
///
/// The filter comes from `RUST_LOG` (default `info`).
pub fn init(format: LogFormat) {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let registry = tracing_subscriber::registry().with(filter);
    match format {
        LogFormat::Json => registry
            .with(
                tracing_subscriber::fmt::layer()
                    .json()
                    .with_current_span(true)
                    .with_span_list(false),
            )
            .init(),
        LogFormat::Pretty => registry.with(tracing_subscriber::fmt::layer()).init(),
    }
}

/// Generates a UUID v4 request id when the client sent none.
#[derive(Clone, Copy, Debug, Default)]
pub struct UuidRequestId;

impl MakeRequestId for UuidRequestId {
    fn make_request_id<B>(&mut self, _request: &Request<B>) -> Option<RequestId> {
        let id = uuid::Uuid::new_v4().to_string();
        HeaderValue::from_str(&id).ok().map(RequestId::new)
    }
}

/// Wraps `router` with request-id assignment/propagation and request tracing.
pub fn layer_router(router: Router) -> Router {
    let header = HeaderName::from_static(REQUEST_ID_HEADER);
    router
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(|request: &Request<_>| {
                    let request_id = request
                        .headers()
                        .get(REQUEST_ID_HEADER)
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("-");
                    let route = request
                        .extensions()
                        .get::<MatchedPath>()
                        .map_or_else(|| request.uri().path(), MatchedPath::as_str);
                    tracing::info_span!(
                        "request",
                        request_id,
                        method = %request.method(),
                        route,
                        status = tracing::field::Empty,
                        duration_ms = tracing::field::Empty,
                        tenant_id = tracing::field::Empty,
                        instance_id = tracing::field::Empty,
                        module_type = tracing::field::Empty,
                        principal_kind = tracing::field::Empty,
                        actor_id = tracing::field::Empty,
                    )
                })
                .on_response(|response: &Response<_>, latency: Duration, span: &Span| {
                    span.record("status", response.status().as_u16());
                    span.record("duration_ms", latency.as_millis() as u64);
                    tracing::info!("request finished");
                }),
        )
        .layer(PropagateRequestIdLayer::new(header.clone()))
        .layer(SetRequestIdLayer::new(header, UuidRequestId))
}
