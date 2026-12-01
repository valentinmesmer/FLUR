// SPDX-License-Identifier: MIT

//! HTTP routes of the MVG module (concept doc `module-mvg`).
//!
//! Every route declares its [`Action`] (rule P1); the handlers never check
//! roles. The normalized departures of a stop are cached in Redis under
//! `flur:mvg:{global_id}:{transport_types}` and shared by all tenants (public data, rule MV5).
//! The per-instance filters are applied on read, so instances with different
//! configs share one upstream call.

use std::time::Duration;

use chrono::{DateTime, Utc};
use flur_module_api::{
    Action, ApiError, ApiJson, ApiQuery, CacheStoreExt, HelperCtx, HelperRouter, HelperRoutes,
    InstanceCtx, ModuleRouter, ModuleRoutes, Problem, ValidationErrors, cache_key,
};
use serde::{Deserialize, Serialize};

use crate::MvgModule;
use crate::config::{Config, TransportType};
use crate::domain::{Departure, DepartureView, Direction, is_fresh, select_departures};
use crate::integration::{GlobalId, MvgClient, Station, StationQuery};

/// Redis lifetime beyond `refresh_seconds`: keeps the last snapshot available
/// as the stale fallback when MVG fails (rule MV5).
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
pub struct DeparturesResponse {
    /// When the shown departures were fetched from MVG.
    pub fetched_at: DateTime<Utc>,
    /// `true` when MVG could not be asked and the last snapshot is shown (MG3).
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
pub fn instance_routes(client: MvgClient) -> ModuleRoutes<MvgModule> {
    ModuleRouter::<MvgModule>::new()
        .get(
            "/departures",
            Action::Read,
            move |ctx: InstanceCtx<Config>| departures(ctx, client.clone()),
        )
        .build()
}

/// Config helpers under `/module-types/mvg/helpers/`: `GET /stations?q=` (Manage).
#[must_use]
pub fn helper_routes(client: MvgClient) -> HelperRoutes {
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

/// Golden cases MG3 and MG4 (rule MV5).
#[utoipa::path(
    get,
    path = "/departures",
    operation_id = "mvgGetDepartures",
    responses(
        (status = 200, description = "Departures of the configured stop", body = DeparturesResponse),
        (status = 403, description = "Not allowed", body = Problem),
        (status = 502, description = "MVG unavailable and no snapshot cached (integration_unavailable)", body = Problem),
    ),
    tag = "mvg"
)]
async fn departures(
    ctx: InstanceCtx<Config>,
    client: MvgClient,
) -> Result<ApiJson<DeparturesResponse>, ApiError> {
    let config = ctx.config();
    let stop = GlobalId::parse(&config.station.global_id).map_err(|e| ApiError::internal(&e))?;
    // The upstream is asked per transport type set, so the snapshot is too.
    let types = config.transport_types_param();
    let key = cache_key(&["mvg", stop.as_str(), &types]);
    let now = ctx.clock().now();

    let cached: Option<CachedDepartures> = ctx.cache().get_json(&key).await;
    if let Some(entry) = cached
        .as_ref()
        .filter(|entry| is_fresh(entry.fetched_at, now, config.refresh_seconds))
    {
        return Ok(ApiJson(respond(config, entry, false)));
    }

    match client.departures(&stop, &types).await {
        Ok(departures) => {
            let entry = CachedDepartures {
                fetched_at: now,
                departures,
            };
            ctx.cache()
                .set_json(&key, &entry, cache_ttl(config.refresh_seconds))
                .await;
            Ok(ApiJson(respond(config, &entry, false)))
        }
        Err(error) => match cached {
            // MG3: upstream failed, the last snapshot is shown as stale.
            Some(entry) => Ok(ApiJson(respond(config, &entry, true))),
            // MG4: nothing to fall back to (502 integration_unavailable).
            None => Err(error.into()),
        },
    }
}

#[utoipa::path(
    get,
    path = "/helpers/stations",
    operation_id = "mvgSearchStations",
    params(StationsQuery),
    responses(
        (status = 200, description = "Matching stops", body = [Station]),
        (status = 403, description = "Not a manager", body = Problem),
        (status = 422, description = "Invalid search text", body = Problem),
        (status = 502, description = "MVG unavailable (integration_unavailable)", body = Problem),
    ),
    tag = "mvg"
)]
async fn stations(
    query: StationsQuery,
    client: MvgClient,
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
