// SPDX-License-Identifier: MIT

//! HTTP routes of the weather module (concept doc `module-weather`).
//!
//! Every route declares its [`Action`] (rule P1); the handlers never check roles. The
//! normalized snapshot of a place is cached in Redis under
//! `flur:weather:{lat}:{lon}:{tz}` and shared by all tenants (public data, rule WE3). The
//! view (next hours, days, active warnings) is derived on read.

use std::time::Duration;

use chrono::{DateTime, NaiveDate, Utc};
use flur_module_api::{
    Action, ApiError, ApiJson, ApiQuery, CacheStore, CacheStoreExt, HelperCtx, HelperRouter,
    HelperRoutes, InstanceCtx, ModuleRouter, ModuleRoutes, Problem, TenantTz, ValidationErrors,
    cache_key,
};
use serde::{Deserialize, Serialize};

use crate::WeatherModule;
use crate::config::Config;
use crate::domain::{
    Alert, Condition, Current, Day, Hour, Severity, Snapshot, build_view, is_fresh,
};
use crate::integration::{Coordinates, Place, PlaceQuery, WeatherClient, WeatherError};

/// Redis lifetime beyond `refresh_seconds`: keeps the last snapshot available as the stale
/// fallback when Bright Sky fails (rule WE3).
pub const STALE_GRACE: Duration = Duration::from_secs(3600);

/// Response of `GET /weather`.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct WeatherResponse {
    /// When the shown data was fetched from Bright Sky.
    pub fetched_at: DateTime<Utc>,
    /// `true` when Bright Sky could not be asked and the last snapshot is shown (WG3).
    pub stale: bool,
    /// The latest observation.
    pub current: Current,
    /// The next 24 hours, starting with the running hour.
    pub hours: Vec<Hour>,
    /// Today and the next three days.
    pub days: Vec<Day>,
    /// Warnings that have not expired, the most severe first.
    pub alerts: Vec<Alert>,
}

/// Routes mounted under an instance: `GET /weather` (Read).
#[must_use]
pub fn instance_routes(client: WeatherClient) -> ModuleRoutes<WeatherModule> {
    ModuleRouter::<WeatherModule>::new()
        .get("/weather", Action::Read, move |ctx: InstanceCtx<Config>| {
            weather(ctx, client.clone())
        })
        .build()
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
struct PlacesQuery {
    q: String,
}

/// Config helpers under `/module-types/weather/helpers/`: `GET /places?q=` (Manage, rule WE7).
#[must_use]
pub fn helper_routes(client: WeatherClient) -> HelperRoutes {
    HelperRouter::new()
        .get(
            "/places",
            move |_ctx: HelperCtx, ApiQuery(query): ApiQuery<PlacesQuery>| {
                places(query, client.clone())
            },
        )
        .build()
}

/// Cache lifetime of a snapshot: the refresh interval plus the stale grace.
fn cache_ttl(refresh_seconds: u32) -> Duration {
    Duration::from_secs(u64::from(refresh_seconds)) + STALE_GRACE
}

/// The snapshot of a place and whether it is stale (rule WE3): a fresh cached one, else a new
/// fetch (cached), else on upstream error the last cached one marked stale.
///
/// # Errors
/// [`WeatherError`] when the upstream fails and nothing is cached (WG4).
pub async fn resolve(
    cache: &dyn CacheStore,
    client: &WeatherClient,
    place: &Coordinates,
    tz: TenantTz,
    now: DateTime<Utc>,
    refresh_seconds: u32,
) -> Result<(Snapshot, bool), WeatherError> {
    let key = cache_key(&["weather", place.latitude(), place.longitude(), tz.name()]);
    let cached: Option<Snapshot> = cache.get_json(&key).await;
    if let Some(snapshot) = cached
        .as_ref()
        .filter(|snapshot| is_fresh(snapshot.fetched_at, now, refresh_seconds))
    {
        return Ok((snapshot.clone(), false));
    }

    let today: NaiveDate = tz.local_date(now);
    match client.fetch(place, tz, today).await {
        Ok(fetched) => {
            let snapshot = Snapshot {
                fetched_at: now,
                current: fetched.current,
                hours: fetched.hours,
                alerts: fetched.alerts,
            };
            cache
                .set_json(&key, &snapshot, cache_ttl(refresh_seconds))
                .await;
            Ok((snapshot, false))
        }
        // WG3: the upstream failed, the last snapshot is shown as stale.
        // WG4: nothing to fall back to, the error is passed on.
        Err(error) => cached.map(|snapshot| (snapshot, true)).ok_or(error),
    }
}

/// Golden cases WG3 and WG4 (rule WE3).
#[utoipa::path(
    get,
    path = "/weather",
    operation_id = "weatherGetWeather",
    responses(
        (status = 200, description = "Weather of the configured place", body = WeatherResponse),
        (status = 403, description = "Not allowed", body = Problem),
        (status = 502, description = "Weather service unavailable and no snapshot cached (integration_unavailable)", body = Problem),
    ),
    tag = "weather"
)]
async fn weather(
    ctx: InstanceCtx<Config>,
    client: WeatherClient,
) -> Result<ApiJson<WeatherResponse>, ApiError> {
    let config = ctx.config();
    let place = config
        .coordinates()
        .ok_or_else(|| ApiError::internal("stored coordinates are out of range"))?;
    let now = ctx.clock().now();
    let tz = ctx.time_zone();

    let (snapshot, stale) = resolve(
        ctx.cache(),
        &client,
        &place,
        tz,
        now,
        config.refresh_seconds,
    )
    .await?;
    let view = build_view(&snapshot, now, tz);
    Ok(ApiJson(WeatherResponse {
        fetched_at: snapshot.fetched_at,
        stale,
        current: view.current,
        hours: view.hours,
        days: view.days,
        alerts: view.alerts,
    }))
}

#[utoipa::path(
    get,
    path = "/helpers/places",
    operation_id = "weatherSearchPlaces",
    params(PlacesQuery),
    responses(
        (status = 200, description = "Matching places with rounded coordinates", body = [Place]),
        (status = 403, description = "Not a manager", body = Problem),
        (status = 422, description = "Invalid search text", body = Problem),
        (status = 502, description = "Geocoder unavailable (integration_unavailable)", body = Problem),
    ),
    tag = "weather"
)]
async fn places(
    query: PlacesQuery,
    client: WeatherClient,
) -> Result<ApiJson<Vec<Place>>, ApiError> {
    let query =
        PlaceQuery::parse(&query.q).map_err(|_| ValidationErrors::single("q", "invalid_format"))?;
    Ok(ApiJson(client.search_places(&query).await?))
}

/// The module's routes as an OpenAPI document. Instance paths are relative to the instance mount
/// point; helper paths start with `/helpers` and are relative to the module type's mount point
/// (`flur-server` merges both).
#[derive(utoipa::OpenApi)]
#[openapi(
    paths(weather, places),
    components(schemas(WeatherResponse, Current, Hour, Day, Alert, Condition, Severity, Place))
)]
struct Doc;

/// OpenAPI description of the module's routes.
#[must_use]
pub fn openapi() -> utoipa::openapi::OpenApi {
    <Doc as utoipa::OpenApi>::openapi()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;
    use axum::extract::{RawQuery, State};
    use axum::http::{StatusCode, header};
    use axum::response::IntoResponse;
    use axum::routing::get;
    use chrono::TimeZone;

    use super::*;

    const CURRENT: &str = include_str!("../tests/fixtures/current_weather.json");
    const FORECAST: &str = include_str!("../tests/fixtures/weather.json");
    const ALERTS: &str = include_str!("../tests/fixtures/alerts.json");

    #[derive(Default)]
    struct Upstream {
        calls: AtomicUsize,
        fail_current: AtomicBool,
        fail_alerts: AtomicBool,
        queries: Mutex<Vec<String>>,
    }

    impl Upstream {
        fn answer(
            &self,
            query: Option<String>,
            body: &'static str,
            fail: bool,
        ) -> impl IntoResponse + use<> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.queries.lock().unwrap().push(query.unwrap_or_default());
            let status = if fail {
                StatusCode::INTERNAL_SERVER_ERROR
            } else {
                StatusCode::OK
            };
            (status, [(header::CONTENT_TYPE, "application/json")], body)
        }
    }

    /// A local stand-in for Bright Sky that serves the recorded fixtures.
    async fn serve(upstream: Arc<Upstream>) -> WeatherClient {
        let app = axum::Router::new()
            .route(
                "/current_weather",
                get(|State(u): State<Arc<Upstream>>, RawQuery(q)| async move {
                    let fail = u.fail_current.load(Ordering::SeqCst);
                    u.answer(q, CURRENT, fail)
                }),
            )
            .route(
                "/weather",
                get(|State(u): State<Arc<Upstream>>, RawQuery(q)| async move {
                    let fail = u.fail_current.load(Ordering::SeqCst);
                    u.answer(q, FORECAST, fail)
                }),
            )
            .route(
                "/alerts",
                get(|State(u): State<Arc<Upstream>>, RawQuery(q)| async move {
                    let fail = u.fail_alerts.load(Ordering::SeqCst);
                    u.answer(q, ALERTS, fail)
                }),
            )
            .with_state(upstream);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        WeatherClient::with_base_url(format!("http://{addr}/").parse().unwrap())
    }

    #[derive(Default)]
    struct MemoryCache(Mutex<HashMap<String, Vec<u8>>>);

    #[async_trait]
    impl CacheStore for MemoryCache {
        async fn get(&self, key: &str) -> Option<Vec<u8>> {
            self.0.lock().unwrap().get(key).cloned()
        }
        async fn set(&self, key: &str, value: &[u8], _: Duration) {
            self.0
                .lock()
                .unwrap()
                .insert(key.to_owned(), value.to_vec());
        }
        async fn delete(&self, key: &str) {
            self.0.lock().unwrap().remove(key);
        }
    }

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 7, 14, 5, 0).unwrap()
    }

    fn place() -> Coordinates {
        Coordinates::new(48.1371, 11.5754).unwrap()
    }

    fn berlin() -> TenantTz {
        TenantTz::parse("Europe/Berlin").unwrap()
    }

    #[tokio::test]
    async fn a_miss_fetches_caches_and_asks_with_rounded_coordinates() {
        let upstream = Arc::new(Upstream::default());
        let client = serve(upstream.clone()).await;
        let cache = MemoryCache::default();

        let (snapshot, stale) = resolve(&cache, &client, &place(), berlin(), now(), 600)
            .await
            .unwrap();
        assert!(!stale);
        assert_eq!(snapshot.fetched_at, now());
        assert_eq!(snapshot.hours.len(), 6);
        assert_eq!(snapshot.alerts.len(), 1);
        assert_eq!(snapshot.current.temperature, Some(-2.0));

        // WG1: every upstream call carries the rounded place and the flat's zone.
        let queries = upstream.queries.lock().unwrap().clone();
        assert_eq!(queries.len(), 3);
        for query in &queries {
            assert!(
                query.contains("lat=48.14&lon=11.58&tz=Europe%2FBerlin"),
                "{query}"
            );
        }
        assert!(
            queries
                .iter()
                .any(|q| q.contains("date=2026-12-07&last_date=2026-12-10"))
        );
    }

    #[tokio::test]
    async fn a_fresh_snapshot_does_not_ask_the_upstream_again() {
        let upstream = Arc::new(Upstream::default());
        let client = serve(upstream.clone()).await;
        let cache = MemoryCache::default();
        resolve(&cache, &client, &place(), berlin(), now(), 600)
            .await
            .unwrap();
        let calls = upstream.calls.load(Ordering::SeqCst);

        let later = now() + chrono::Duration::seconds(599);
        let (_, stale) = resolve(&cache, &client, &place(), berlin(), later, 600)
            .await
            .unwrap();
        assert!(!stale);
        assert_eq!(upstream.calls.load(Ordering::SeqCst), calls);

        // Once it is no longer fresh the upstream is asked again.
        let later = now() + chrono::Duration::seconds(600);
        resolve(&cache, &client, &place(), berlin(), later, 600)
            .await
            .unwrap();
        assert_eq!(upstream.calls.load(Ordering::SeqCst), calls * 2);
    }

    /// WG3: upstream down, a snapshot exists.
    #[tokio::test]
    async fn wg3_upstream_error_serves_the_last_snapshot_as_stale() {
        let upstream = Arc::new(Upstream::default());
        let client = serve(upstream.clone()).await;
        let cache = MemoryCache::default();
        resolve(&cache, &client, &place(), berlin(), now(), 600)
            .await
            .unwrap();

        upstream.fail_current.store(true, Ordering::SeqCst);
        let later = now() + chrono::Duration::minutes(30);
        let (snapshot, stale) = resolve(&cache, &client, &place(), berlin(), later, 600)
            .await
            .unwrap();
        assert!(stale);
        assert_eq!(snapshot.fetched_at, now());
    }

    /// WG4: upstream down, nothing cached.
    #[tokio::test]
    async fn wg4_upstream_error_without_a_snapshot_fails() {
        let upstream = Arc::new(Upstream::default());
        upstream.fail_current.store(true, Ordering::SeqCst);
        let client = serve(upstream).await;
        let result = resolve(
            &MemoryCache::default(),
            &client,
            &place(),
            berlin(),
            now(),
            600,
        )
        .await;
        assert!(matches!(result, Err(WeatherError::Unavailable)));
    }

    /// WG5: a failing warning service does not hide the weather.
    #[tokio::test]
    async fn wg5_failing_alerts_yield_no_alerts_but_no_error() {
        let upstream = Arc::new(Upstream::default());
        upstream.fail_alerts.store(true, Ordering::SeqCst);
        let client = serve(upstream).await;
        let (snapshot, stale) = resolve(
            &MemoryCache::default(),
            &client,
            &place(),
            berlin(),
            now(),
            600,
        )
        .await
        .unwrap();
        assert!(!stale);
        assert!(snapshot.alerts.is_empty());
        assert_eq!(snapshot.hours.len(), 6);
    }

    #[tokio::test]
    async fn an_unreachable_service_is_unavailable() {
        // Nothing listens on port 1.
        let client = WeatherClient::with_base_url("http://127.0.0.1:1/".parse().unwrap());
        let result = resolve(
            &MemoryCache::default(),
            &client,
            &place(),
            berlin(),
            now(),
            600,
        )
        .await;
        assert!(matches!(result, Err(WeatherError::Unavailable)));
    }

    #[tokio::test]
    async fn snapshots_of_different_places_do_not_mix() {
        let upstream = Arc::new(Upstream::default());
        let client = serve(upstream.clone()).await;
        let cache = MemoryCache::default();
        resolve(&cache, &client, &place(), berlin(), now(), 600)
            .await
            .unwrap();
        let calls = upstream.calls.load(Ordering::SeqCst);
        let hamburg = Coordinates::new(53.55, 10.0).unwrap();
        resolve(&cache, &client, &hamburg, berlin(), now(), 600)
            .await
            .unwrap();
        assert_eq!(upstream.calls.load(Ordering::SeqCst), calls * 2);
    }
}
