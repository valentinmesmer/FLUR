// SPDX-License-Identifier: MIT

//! HTTP routes of the transit module (concept doc `module-transit`).
//!
//! Every route declares its [`Action`] (rule P1); the handlers never check
//! roles. The normalized departures of a stop are cached in Redis under
//! `flur:transit:{stop_id}:{transport_types}` and shared by all tenants (public data, rule TR5).
//! The per-instance filters are applied on read, so instances with different
//! configs share one upstream call.

use std::time::Duration;

use chrono::{DateTime, Utc};
use flur_module_api::{
    Action, ApiError, ApiJson, ApiQuery, CacheStore, CacheStoreExt, HelperCtx, HelperRouter,
    HelperRoutes, InstanceCtx, ModuleRouter, ModuleRoutes, Problem, ValidationErrors, cache_key,
};
use serde::{Deserialize, Serialize};

use crate::TransitModule;
use crate::config::{Config, TransportType};
use crate::domain::{Departure, DepartureView, Direction, is_fresh, select_departures};
use crate::integration::{Station, StationQuery, StopId, TransitClient};

/// Redis lifetime beyond `refresh_seconds`: keeps the last snapshot available
/// as the stale fallback when Transitous fails (rule TR5).
pub const STALE_GRACE: Duration = Duration::from_secs(600);

/// What is cached per stop.
#[derive(Debug, Serialize, Deserialize)]
pub struct CachedDepartures {
    /// When the upstream was asked.
    pub fetched_at: DateTime<Utc>,
    /// All normalized departures of the stop (filters are applied per instance).
    pub departures: Vec<Departure>,
}

/// Response of `GET /departures`.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = TransitDeparturesResponse)]
pub struct DeparturesResponse {
    /// When the shown departures were fetched from Transitous.
    pub fetched_at: DateTime<Utc>,
    /// `true` when Transitous could not be asked and the last snapshot is shown (TG2, TG3).
    pub stale: bool,
    /// Departures of the stop, filtered by transport type, ordered by realtime departure.
    pub departures: Vec<DepartureView>,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
struct StationsQuery {
    q: String,
}

/// Routes mounted under an instance: `GET /departures` (Read).
#[must_use]
pub fn instance_routes(client: TransitClient) -> ModuleRoutes<TransitModule> {
    ModuleRouter::<TransitModule>::new()
        .get(
            "/departures",
            Action::Read,
            move |ctx: InstanceCtx<Config>| departures(ctx, client.clone()),
        )
        .build()
}

/// Config helpers under `/module-types/transit/helpers/`: `GET /stations?q=` (Manage).
#[must_use]
pub fn helper_routes(client: TransitClient) -> HelperRoutes {
    HelperRouter::new()
        .get(
            "/stations",
            move |_ctx: HelperCtx, ApiQuery(query): ApiQuery<StationsQuery>| {
                stations(query, client.clone())
            },
        )
        .build()
}

/// Cache lifetime of a snapshot: the refresh interval plus the stale grace.
fn cache_ttl(refresh_seconds: u32) -> Duration {
    Duration::from_secs(u64::from(refresh_seconds)) + STALE_GRACE
}

fn respond(config: &Config, entry: &CachedDepartures, stale: bool) -> DeparturesResponse {
    DeparturesResponse {
        fetched_at: entry.fetched_at,
        stale,
        departures: select_departures(&entry.departures, config),
    }
}

/// Golden cases TG2 and TG3 (rule TR5).
#[utoipa::path(
    get,
    path = "/departures",
    operation_id = "transitGetDepartures",
    responses(
        (status = 200, description = "Departures of the configured stop", body = DeparturesResponse),
        (status = 403, description = "Not allowed", body = Problem),
        (status = 502, description = "Transitous unavailable and no snapshot cached (integration_unavailable)", body = Problem),
    ),
    tag = "transit"
)]
async fn departures(
    ctx: InstanceCtx<Config>,
    client: TransitClient,
) -> Result<ApiJson<DeparturesResponse>, ApiError> {
    let board = load_board(ctx.config(), &client, ctx.cache(), ctx.clock().now()).await?;
    Ok(ApiJson(board))
}

/// The departures of the configured stop: from the cache while fresh, else from Transitous;
/// the last snapshot (stale) when Transitous fails (rule TR5).
async fn load_board(
    config: &Config,
    client: &TransitClient,
    cache: &dyn CacheStore,
    now: DateTime<Utc>,
) -> Result<DeparturesResponse, ApiError> {
    let stop = StopId::parse(&config.station.id).map_err(|e| ApiError::internal(&e))?;
    // The upstream is asked per transport type set, so the snapshot is too.
    let types = config.transport_types_param();
    let key = cache_key(&["transit", stop.as_str(), &types]);

    let cached: Option<CachedDepartures> = cache.get_json(&key).await;
    if let Some(entry) = cached
        .as_ref()
        .filter(|entry| is_fresh(entry.fetched_at, now, config.refresh_seconds))
    {
        return Ok(respond(config, entry, false));
    }

    match client.departures(&stop, &config.motis_modes_param()).await {
        Ok(departures) => {
            let entry = CachedDepartures {
                fetched_at: now,
                departures,
            };
            cache
                .set_json(&key, &entry, cache_ttl(config.refresh_seconds))
                .await;
            Ok(respond(config, &entry, false))
        }
        Err(error) => match cached {
            // TG2: upstream failed, the last snapshot is shown as stale.
            Some(entry) => Ok(respond(config, &entry, true)),
            // TG3: nothing to fall back to (502 integration_unavailable).
            None => Err(error.into()),
        },
    }
}

#[utoipa::path(
    get,
    path = "/helpers/stations",
    operation_id = "transitSearchStations",
    params(StationsQuery),
    responses(
        (status = 200, description = "Matching stops", body = [Station]),
        (status = 403, description = "Not a manager", body = Problem),
        (status = 422, description = "Invalid search text", body = Problem),
        (status = 502, description = "Transitous unavailable (integration_unavailable)", body = Problem),
    ),
    tag = "transit"
)]
async fn stations(
    query: StationsQuery,
    client: TransitClient,
) -> Result<ApiJson<Vec<Station>>, ApiError> {
    let query = StationQuery::parse(&query.q)
        .map_err(|_| ValidationErrors::single("q", "invalid_format"))?;
    Ok(ApiJson(client.search_stations(&query).await?))
}

/// The module's routes as an OpenAPI document. Instance paths are relative to
/// the instance mount point; helper paths start with `/helpers` and are
/// relative to the module type's mount point (`flur-server` merges both).
#[derive(utoipa::OpenApi)]
#[openapi(
    paths(departures, stations),
    components(schemas(DeparturesResponse, DepartureView, Direction, Station, TransportType))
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
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;
    use chrono::TimeZone;
    use serde_json::{Value, json};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;
    use crate::config::Grouping;

    /// In-memory stand-in for the Redis cache.
    #[derive(Default)]
    struct MemCache(Mutex<HashMap<String, Vec<u8>>>);

    #[async_trait]
    impl CacheStore for MemCache {
        async fn get(&self, key: &str) -> Option<Vec<u8>> {
            self.0.lock().unwrap().get(key).cloned()
        }
        async fn set(&self, key: &str, value: &[u8], _ttl: Duration) {
            self.0
                .lock()
                .unwrap()
                .insert(key.to_owned(), value.to_vec());
        }
        async fn delete(&self, key: &str) {
            self.0.lock().unwrap().remove(key);
        }
    }

    /// What the mock answers: status and JSON body.
    type Answer = (u16, Value);

    /// A local HTTP server standing in for Transitous. It records request lines and headers.
    struct Mock {
        base: Url,
        requests: Arc<Mutex<Vec<String>>>,
        answer: Arc<Mutex<Answer>>,
    }

    type Url = reqwest::Url;

    impl Mock {
        async fn start(status: u16, body: Value) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base: Url = format!("http://{}", listener.local_addr().unwrap())
                .parse()
                .unwrap();
            let requests = Arc::new(Mutex::new(Vec::new()));
            let answer = Arc::new(Mutex::new((status, body)));
            let (log, current) = (requests.clone(), answer.clone());
            tokio::spawn(async move {
                loop {
                    let Ok((mut socket, _)) = listener.accept().await else {
                        return;
                    };
                    let (log, current) = (log.clone(), current.clone());
                    tokio::spawn(async move {
                        let mut buffer = Vec::new();
                        let mut chunk = [0_u8; 1024];
                        while !buffer.windows(4).any(|w| w == b"\r\n\r\n") {
                            match socket.read(&mut chunk).await {
                                Ok(0) | Err(_) => return,
                                Ok(n) => buffer.extend_from_slice(&chunk[..n]),
                            }
                        }
                        log.lock()
                            .unwrap()
                            .push(String::from_utf8_lossy(&buffer).into_owned());
                        let (status, body) = current.lock().unwrap().clone();
                        let body = body.to_string();
                        let response = format!(
                            "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\n\
                             content-length: {}\r\nconnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = socket.write_all(response.as_bytes()).await;
                    });
                }
            });
            Self {
                base,
                requests,
                answer,
            }
        }

        fn client(&self) -> TransitClient {
            TransitClient::with_base_url(self.base.clone())
        }

        fn answer(&self, status: u16, body: Value) {
            *self.answer.lock().unwrap() = (status, body);
        }

        fn request_count(&self) -> usize {
            self.requests.lock().unwrap().len()
        }

        /// Query parameters of the last request, as the server decoded them.
        fn last_query(&self) -> Vec<(String, String)> {
            let log = self.requests.lock().unwrap();
            let line = log.last().unwrap().lines().next().unwrap().to_owned();
            let target = line.split(' ').nth(1).unwrap().to_owned();
            let url: Url = format!("http://h{target}").parse().unwrap();
            url.query_pairs()
                .map(|(k, v)| (k.into_owned(), v.into_owned()))
                .collect()
        }
    }

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, 12, 8, 0, 0).unwrap()
    }

    /// One MOTIS stop time; `minute` is the scheduled minute after 08:00 UTC.
    fn stop_time(mode: &str, line: &str, minute: u32) -> Value {
        let at = format!("2026-11-12T08:{minute:02}:00Z");
        json!({
            "place": { "departure": at, "scheduledDeparture": at },
            "mode": mode,
            "realTime": true,
            "headsign": "Ziel",
            "displayName": line,
            "cancelled": false,
            "tripCancelled": false,
        })
    }

    fn stop_times(entries: Vec<Value>) -> Value {
        json!({ "stopTimes": entries, "place": {} })
    }

    async fn board(
        mock: &Mock,
        config: &Config,
        cache: &MemCache,
        at: DateTime<Utc>,
    ) -> Result<DeparturesResponse, ApiError> {
        load_board(config, &mock.client(), cache, at).await
    }

    /// TG1: 45 matching departures → the next 30.
    #[tokio::test]
    async fn tg1_returns_the_board_size() {
        let entries = (0..45).map(|m| stop_time("SUBWAY", "U2", m)).collect();
        let mock = Mock::start(200, stop_times(entries)).await;
        let response = board(&mock, &Config::sample(), &MemCache::default(), now())
            .await
            .unwrap();
        assert_eq!(response.departures.len(), 30);
        assert!(!response.stale);
        let query = mock.last_query();
        assert!(query.contains(&("mode".into(), "SUBWAY".into())));
        assert!(query.contains(&("n".into(), "40".into())));
        assert!(query.contains(&("language".into(), "de".into())));
    }

    /// The upstream sees `User-Agent: flur/<version> (+<repository>)` (Transitous policy: contact URL).
    #[tokio::test]
    async fn sends_the_user_agent() {
        let mock = Mock::start(200, stop_times(vec![])).await;
        board(&mock, &Config::sample(), &MemCache::default(), now())
            .await
            .unwrap();
        // The request is lowercased for the header-name match, hence the lowercase repository URL.
        let request = mock.requests.lock().unwrap()[0].to_lowercase();
        assert!(request.contains(concat!(
            "user-agent: flur/",
            env!("CARGO_PKG_VERSION"),
            " (+https://github.com/valentinmesmer/flur)"
        )));
    }

    /// TG2: upstream error with a cached snapshot → stale; a fresh snapshot is not refetched.
    #[tokio::test]
    async fn tg2_upstream_error_with_cache_is_stale() {
        let mock = Mock::start(200, stop_times(vec![stop_time("SUBWAY", "U2", 1)])).await;
        let (config, cache) = (Config::sample(), MemCache::default());
        board(&mock, &config, &cache, now()).await.unwrap();

        let again = board(&mock, &config, &cache, now()).await.unwrap();
        assert_eq!((mock.request_count(), again.stale), (1, false));

        mock.answer(500, json!({ "error": "secret upstream detail" }));
        let later = now() + chrono::Duration::seconds(60);
        let stale = board(&mock, &config, &cache, later).await.unwrap();
        assert!(stale.stale);
        assert_eq!(stale.departures.len(), 1);
        assert_eq!(stale.fetched_at, now());
    }

    /// TG3: upstream error without cache → 502 `integration_unavailable`; the body is not passed on.
    #[tokio::test]
    async fn tg3_upstream_error_without_cache_is_502() {
        let mock = Mock::start(500, json!({ "error": "secret upstream detail" })).await;
        let error = board(&mock, &Config::sample(), &MemCache::default(), now())
            .await
            .unwrap_err();
        assert_eq!(error.status().as_u16(), 502);
        assert_eq!(error.code(), "integration_unavailable");
        assert!(!format!("{error:?}").contains("secret upstream detail"));
    }

    /// An unreadable body counts as an upstream failure as well.
    #[tokio::test]
    async fn unreadable_body_is_502() {
        let mock = Mock::start(200, json!("nonsense")).await;
        let error = board(&mock, &Config::sample(), &MemCache::default(), now())
            .await
            .unwrap_err();
        assert_eq!(error.code(), "integration_unavailable");
    }

    /// TG4: injection in `station.id` and in the search text stays one encoded value.
    #[tokio::test]
    async fn tg4_injection_stays_encoded() {
        let mock = Mock::start(200, stop_times(vec![])).await;
        let mut config = Config::sample();
        config.station.id = "x&mode=EVIL#frag".to_owned();
        board(&mock, &config, &MemCache::default(), now())
            .await
            .unwrap();
        let query = mock.last_query();
        let names: Vec<&str> = query.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(names, ["stopId", "n", "mode", "language"]);
        assert!(query.contains(&("stopId".into(), "x&mode=EVIL#frag".into())));
        assert!(query.contains(&("mode".into(), "SUBWAY".into())));

        let search = Mock::start(200, json!([])).await;
        let text = StationQuery::parse("a&b=c#").unwrap();
        search.client().search_stations(&text).await.unwrap();
        let query = search.last_query();
        let names: Vec<&str> = query.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(names, ["text", "type", "language"]);
        assert!(query.contains(&("text".into(), "a&b=c#".into())));
        assert!(query.contains(&("type".into(), "STOP".into())));
    }

    /// TG6: grouped, a busy bus line keeps its cap and leaves room for the U-Bahn.
    #[tokio::test]
    async fn tg6_grouping_applies_to_the_fetched_board() {
        let mut entries: Vec<Value> = (0..14).map(|m| stop_time("BUS", "54", m)).collect();
        entries.push(stop_time("SUBWAY", "U2", 30));
        let mock = Mock::start(200, stop_times(entries)).await;
        let config = Config {
            transport_types: vec![TransportType::Ubahn, TransportType::Bus],
            grouping: Grouping::TypeDirection,
            ..Config::sample()
        };
        let response = board(&mock, &config, &MemCache::default(), now())
            .await
            .unwrap();
        assert_eq!(response.departures.len(), crate::domain::GROUP_SIZE + 1);
        assert_eq!(response.departures.last().unwrap().line, "U2");
        assert!(
            mock.last_query()
                .contains(&("mode".into(), "BUS,SUBWAY".into()))
        );
    }

    /// TG9, TG10, TG12, TG13: normalization of delay, cancellation, realtime and direction.
    #[tokio::test]
    async fn normalizes_stop_times() {
        let delayed = json!({
            "place": {
                "departure": "2026-11-12T08:13:00+00:00",
                "scheduledDeparture": "2026-11-12T08:10:00+00:00",
                "alerts": [{ "headerText": "Weichenstörung" }, {}],
            },
            "mode": "REGIONAL_RAIL", "realTime": true, "headsign": "Nürnberg Hbf",
            "displayName": "RE 5", "directionId": "1",
        });
        let trip_cancelled = json!({
            "place": { "departure": "2026-11-12T08:20:00Z", "scheduledDeparture": "2026-11-12T08:20:00Z" },
            "mode": "BUS", "realTime": true, "headsign": "X", "displayName": "5",
            "cancelled": false, "tripCancelled": true,
        });
        let timetable = json!({
            "place": { "departure": "2026-11-12T08:30:00Z", "scheduledDeparture": "2026-11-12T08:25:00Z" },
            "mode": "TRAM", "realTime": false, "headsign": "Y", "displayName": "T1",
        });
        let unknown = stop_time("ROCKET", "R", 40);
        let mock = Mock::start(
            200,
            stop_times(vec![delayed, trip_cancelled, timetable, unknown]),
        )
        .await;
        let config = Config {
            transport_types: vec![TransportType::Bahn, TransportType::Bus, TransportType::Tram],
            ..Config::sample()
        };
        let response = board(&mock, &config, &MemCache::default(), now())
            .await
            .unwrap();
        // TG11: the unknown mode is dropped.
        assert_eq!(response.departures.len(), 3);

        let [re, bus, tram] = &response.departures[..] else {
            panic!("three departures");
        };
        assert_eq!((re.delay_minutes, re.delayed, re.realtime), (3, true, true));
        assert_eq!(re.direction, Some(crate::domain::Direction::Return));
        assert_eq!(re.messages, ["Weichenstörung"]);
        assert_eq!(re.transport_type, TransportType::Bahn);
        // TG10: `tripCancelled` alone cancels.
        assert!(bus.cancelled);
        assert_eq!(bus.direction, None);
        // TG12: timetable-only times pass through as such; no delay is invented.
        assert!(!tram.realtime);
        assert_eq!((tram.delay_minutes, tram.delayed), (0, false));
        assert_eq!(tram.realtime_at, tram.planned_at);
    }

    /// Types MOTIS does not know are not asked for; without any, Transitous is not called.
    #[tokio::test]
    async fn no_upstream_call_without_a_motis_mode() {
        let mock = Mock::start(200, stop_times(vec![stop_time("BUS", "5", 1)])).await;
        let config = Config {
            transport_types: vec![TransportType::Sev],
            ..Config::sample()
        };
        let response = board(&mock, &config, &MemCache::default(), now())
            .await
            .unwrap();
        assert!(response.departures.is_empty());
        assert_eq!(mock.request_count(), 0);
    }

    /// The stop search returns id, name, default area and known modes only.
    #[tokio::test]
    async fn stop_search_maps_matches() {
        let mock = Mock::start(
            200,
            json!([
                { "type": "STOP", "id": "de-DELFI_de:09162:6", "name": "Marienplatz",
                  "areas": [{ "name": "Bayern", "default": false },
                            { "name": "München", "default": true }],
                  "modes": ["SUBWAY", "ROCKET", "TRAM"] },
                { "type": "ADDRESS", "id": "a", "name": "Straße" },
                { "type": "STOP", "id": "bad\nid", "name": "Kaputt" },
            ]),
        )
        .await;
        let hits = mock
            .client()
            .search_stations(&StationQuery::parse("Marien").unwrap())
            .await
            .unwrap();
        assert_eq!(
            hits,
            [Station {
                id: "de-DELFI_de:09162:6".to_owned(),
                name: "Marienplatz".to_owned(),
                place: "München".to_owned(),
                transport_types: vec![TransportType::Ubahn, TransportType::Tram],
            }]
        );
    }
}
