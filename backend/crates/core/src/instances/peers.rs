// SPDX-License-Identifier: MIT

//! Reading the data of a required module (rule MS2a, concept doc `module-system`).
//!
//! The core dispatches a `GET` in-process to the oldest enabled instance of the required type,
//! exactly like the mount does for a request, in the caller's [`TenantContext`] (same principal,
//! same transaction). The peer's router authorizes its own route action. A module can only reach
//! the types it declared in `Module::REQUIRES`.

use async_trait::async_trait;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use flur_module_api::{ApiError, InstanceId, ModuleRegistry, PeerReader, TenantContext};
use serde_json::Value;
use tower::ServiceExt;

use super::store;

/// The production [`PeerReader`], backed by the registry.
#[derive(Clone)]
pub struct RegistryPeers {
    registry: ModuleRegistry,
}

impl RegistryPeers {
    /// Peers among the types of `registry`.
    #[must_use]
    pub fn new(registry: ModuleRegistry) -> Self {
        Self { registry }
    }

    /// The oldest enabled instance of `peer_type` (type enabled by the platform too).
    async fn oldest(
        ctx: &TenantContext,
        peer_type: &str,
    ) -> Result<Option<store::InstanceRow>, ApiError> {
        let mut conn = ctx.tx().await?;
        let rows = store::enabled_of_types(&mut conn, &[peer_type.to_owned()]).await?;
        Ok(rows.into_iter().next())
    }
}

#[async_trait]
impl PeerReader for RegistryPeers {
    async fn get(
        &self,
        ctx: &TenantContext,
        caller: InstanceId,
        peer_type: &str,
        path: &str,
    ) -> Result<Option<Value>, ApiError> {
        let caller_type = {
            let mut conn = ctx.tx().await?;
            store::get(&mut conn, caller).await?
        }
        .map(|row| row.instance.module_type)
        .ok_or_else(ApiError::not_found)?;
        let allowed = self
            .registry
            .get(&caller_type)
            .is_some_and(|descriptor| descriptor.requires().contains(&peer_type));
        if !allowed {
            return Err(ApiError::internal(&format!(
                "module `{caller_type}` does not require `{peer_type}`"
            )));
        }
        let Some(row) = Self::oldest(ctx, peer_type).await? else {
            return Ok(None);
        };
        let descriptor = self
            .registry
            .get(peer_type)
            .ok_or_else(ApiError::module_type_disabled)?;
        let env = crate::instances::config::migrate(descriptor, row.config_version, row.config)
            .map(|config| flur_module_api::InstanceEnv {
                tenant: ctx.clone(),
                instance_id: row.id,
                config: std::sync::Arc::new(config),
            })?;

        let mut request = Request::get(path)
            .body(Body::empty())
            .map_err(|_| ApiError::internal("peer path is not a valid URI"))?;
        request.extensions_mut().insert(env);
        let response = descriptor
            .router()
            .oneshot(request)
            .await
            .unwrap_or_else(|never| match never {});
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), 16 * 1024 * 1024)
            .await
            .map_err(|e| ApiError::internal(&e))?;
        if status == StatusCode::NOT_FOUND {
            return Err(ApiError::not_found());
        }
        if status == StatusCode::FORBIDDEN {
            return Err(ApiError::forbidden());
        }
        if !status.is_success() {
            return Err(ApiError::internal(&format!(
                "`{peer_type}` answered {status} to GET {path}"
            )));
        }
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| ApiError::internal(&e))
    }

    async fn exists(&self, ctx: &TenantContext, peer_type: &str) -> Result<bool, ApiError> {
        Ok(Self::oldest(ctx, peer_type).await?.is_some())
    }
}
