// SPDX-License-Identifier: MIT

//! [`ResidentsReader`] of the module contract, bound to one request transaction.
//! Modules and other core areas read residents only through it.

use std::sync::Arc;

use async_trait::async_trait;
use chrono::NaiveDate;
use flur_module_api::{ApiError, ResidentId, ResidentSummary, ResidentsReader, TenantTx};

use super::repo::{self, ResidentRow};
use crate::tenancy::TenantCtx;
use crate::tenants::ResidentsProvider;

/// Readers over one tenant transaction (RLS active through `app.tenant_id`).
#[derive(Clone)]
pub struct TenantReaders {
    tx: TenantTx,
}

impl TenantReaders {
    /// Binds the readers to the request's transaction.
    #[must_use]
    pub fn new(tx: TenantTx) -> Self {
        Self { tx }
    }
}

fn summary(row: &ResidentRow) -> ResidentSummary {
    ResidentSummary {
        id: row.id,
        display_name: row.display_name(),
        entry_date: row.entry_date,
        exit_date: row.exit_date,
        birth_date: row.birth_date,
    }
}

#[async_trait]
impl ResidentsReader for TenantReaders {
    async fn list(&self) -> Result<Vec<ResidentSummary>, ApiError> {
        let mut conn = self.tx.conn().await?;
        let rows = repo::list_residents(&mut conn, None).await?;
        Ok(rows.iter().map(summary).collect())
    }

    async fn active_on(&self, date: NaiveDate) -> Result<Vec<ResidentSummary>, ApiError> {
        let mut conn = self.tx.conn().await?;
        let rows = repo::list_residents(&mut conn, Some(date)).await?;
        Ok(rows.iter().map(summary).collect())
    }

    async fn get(&self, id: ResidentId) -> Result<Option<ResidentSummary>, ApiError> {
        let mut conn = self.tx.conn().await?;
        Ok(repo::get_resident(&mut conn, id)
            .await?
            .as_ref()
            .map(summary))
    }
}

/// The production [`ResidentsProvider`]: the residents of the request's tenant,
/// read through the request's transaction.
#[derive(Clone, Copy, Debug, Default)]
pub struct CoreResidents;

#[async_trait]
impl ResidentsProvider for CoreResidents {
    async fn reader(&self, ctx: &TenantCtx) -> Result<Arc<dyn ResidentsReader>, ApiError> {
        Ok(Arc::new(TenantReaders::new(ctx.tx_handle().await?)))
    }
}
