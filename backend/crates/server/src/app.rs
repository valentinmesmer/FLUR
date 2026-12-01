// SPDX-License-Identifier: MIT

//! Router assembly and server loop.

use std::time::Duration;

use axum::Router;
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use flur_module_api::ApiError;
use tokio::net::TcpListener;

use flur_core::http::problem;

use crate::state::AppState;
use crate::{health, openapi, telemetry};

/// Longest a request may take until its response starts. Streams (SSE) answer immediately
/// with their headers, so the limit never cuts a running stream.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

/// Builds the complete application router.
///
/// * `/health`, `/ready` – operations endpoints;
/// * `/api/v1/openapi.json` and the core routes nested at `/api/v1`;
/// * problem-JSON fallbacks for unknown routes and methods;
/// * a request timeout ([`REQUEST_TIMEOUT`], 503 `request_timeout`) inside the layers below. It
///   wraps the core's commit/rollback, so a timed-out request drops its transaction (rollback);
/// * request id and tracing layers around everything.
pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/openapi.json", get(openapi::serve))
        .merge(
            flur_core::routes::all::<AppState>()
                .merge(health::routes())
                .into_router(),
        );

    let app = Router::new()
        .route("/health", get(health::health))
        .route("/ready", get(health::ready))
        .nest("/api/v1", api)
        .fallback(problem::not_found)
        .method_not_allowed_fallback(problem::method_not_allowed)
        .with_state(state);

    telemetry::layer_router(limited(app, REQUEST_TIMEOUT))
}

/// Answers `503 request_timeout` (problem JSON) when the inner router takes longer than `limit`.
/// The dropped future drops the request transaction, which rolls back.
fn limited(router: Router, limit: Duration) -> Router {
    router.layer(middleware::from_fn_with_state(limit, timeout))
}

async fn timeout(State(limit): State<Duration>, request: Request, next: Next) -> Response {
    match tokio::time::timeout(limit, next.run(request)).await {
        Ok(response) => response,
        Err(_) => {
            tracing::warn!(limit_ms = limit.as_millis() as u64, "request timed out");
            ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "request_timeout")
                .with_detail("The request took too long.")
                .into_response()
        }
    }
}

/// Serves `app` on `listener` until SIGINT/SIGTERM, then drains in-flight requests.
///
/// # Errors
/// I/O errors of the server loop.
pub async fn serve(listener: TcpListener, app: Router) -> std::io::Result<()> {
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
}

/// Resolves on SIGINT or SIGTERM. Used by the server loop and, to end the
/// realtime streams first (SC8), by `main`.
pub async fn shutdown_signal() {
    let ctrl_c = async {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("shutdown signal received, draining");
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use tower::ServiceExt;

    use super::*;

    async fn status_after(delay: Duration) -> (StatusCode, String) {
        let app = limited(
            Router::new().route(
                "/slow",
                get(move || async move {
                    tokio::time::sleep(delay).await;
                    "done"
                }),
            ),
            Duration::from_millis(50),
        );
        let response = app
            .oneshot(Request::get("/slow").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, String::from_utf8(bytes.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn a_slow_request_answers_503_request_timeout() {
        let (status, body) = status_after(Duration::from_secs(5)).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert!(body.contains("\"code\":\"request_timeout\""), "{body}");
    }

    #[tokio::test]
    async fn a_fast_request_passes() {
        let (status, body) = status_after(Duration::ZERO).await;
        assert_eq!((status, body.as_str()), (StatusCode::OK, "done"));
    }
}
