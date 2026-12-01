// SPDX-License-Identifier: MIT

//! Instance secrets: write-only credential store of one module instance
//! (concept doc `secrets`, rules S1–S5).
//!
//! ```text
//! PUT …/instances/{id}/secrets/{name} {value} ──► encrypt(tenant, instance, name) ──► instance_secret
//! ctx.secret(name)  ──decrypt──► value (memory only, redacted Debug)
//! ```
//!
//! The names an instance can hold are declared by its module type
//! (`Module::SECRETS`). No response, log line or audit row ever contains a
//! value: the endpoints return names and timestamps only, [`SecretValue`] has a
//! redacted `Debug`, and the audit trail records the secret *action* without
//! payload. The routes live with the instance area (`instances::secrets`).

pub mod crypto;

use std::sync::Arc;

use async_trait::async_trait;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use flur_module_api::{
    ApiError, InstanceId, SecretValue, SecretsReader, TenantId, TenantTx, ValidationErrors,
};
use serde::Deserialize;
use sqlx::{FromRow, PgConnection, PgPool};
use utoipa::ToSchema;

pub use crypto::{DecryptError, InvalidKey, NONCE_LEN, SecretsKey};

/// Largest accepted secret value in bytes.
pub const MAX_VALUE_BYTES: usize = 4096;

/// The secret store. Cheap to clone; lives in the application state.
#[derive(Clone, Debug, Default)]
pub struct Secrets {
    key: Option<Arc<SecretsKey>>,
}

/// Body of `PUT …/secrets/{name}`.
#[derive(Deserialize, ToSchema)]
pub struct PutSecret {
    /// The plain value (write-only).
    pub value: String,
}

impl std::fmt::Debug for PutSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PutSecret")
            .field("value", &"<redacted>")
            .finish()
    }
}

#[derive(FromRow)]
struct SecretRow {
    name: String,
    nonce: Vec<u8>,
    ciphertext: Vec<u8>,
}

#[derive(FromRow)]
struct RotationRow {
    instance_id: InstanceId,
    name: String,
    nonce: Vec<u8>,
    ciphertext: Vec<u8>,
}

/// The text the ciphertext is bound to besides the tenant: instance and name.
fn binding(instance: InstanceId, name: &str) -> String {
    format!("{instance}/{name}")
}

fn db(error: &sqlx::Error) -> ApiError {
    ApiError::internal(error)
}

impl Secrets {
    /// A store using `key` (`None` when `SECRETS_KEY` is not configured; reads
    /// and writes then fail with `503 secrets_unavailable`).
    #[must_use]
    pub fn new(key: Option<SecretsKey>) -> Self {
        Self {
            key: key.map(Arc::new),
        }
    }

    fn key(&self) -> Result<&SecretsKey, ApiError> {
        self.key.as_deref().ok_or_else(|| {
            ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "secrets_unavailable")
                .with_detail("SECRETS_KEY is not configured")
        })
    }

    /// The reader handed to module contexts, bound to one transaction.
    #[must_use]
    pub fn reader(&self, tenant_id: TenantId, tx: TenantTx) -> Arc<dyn SecretsReader> {
        Arc::new(TxSecrets {
            secrets: self.clone(),
            tenant_id,
            tx,
        })
    }

    /// The decrypted value.
    ///
    /// # Errors
    /// Database errors, missing key, undecryptable row.
    pub async fn get(
        &self,
        conn: &mut PgConnection,
        tenant_id: TenantId,
        instance: InstanceId,
        name: &str,
    ) -> Result<Option<SecretValue>, ApiError> {
        let key = self.key()?;
        let row: Option<SecretRow> = sqlx::query_as(
            "select name, nonce, ciphertext from instance_secret \
             where instance_id = $1 and name = $2",
        )
        .bind(instance)
        .bind(name)
        .fetch_optional(conn)
        .await
        .map_err(|e| db(&e))?;
        row.map(|row| {
            key.decrypt(
                tenant_id,
                &binding(instance, &row.name),
                &row.nonce,
                &row.ciphertext,
            )
            .map(SecretValue::new)
            .map_err(|_| ApiError::internal("stored secret does not decrypt"))
        })
        .transpose()
    }

    /// Stores or replaces a secret. The caller has checked that the module
    /// declares `name`.
    ///
    /// # Errors
    /// Validation of the value, missing key, database errors.
    pub async fn put(
        &self,
        conn: &mut PgConnection,
        tenant_id: TenantId,
        instance: InstanceId,
        name: &str,
        value: &str,
    ) -> Result<DateTime<Utc>, ApiError> {
        if value.is_empty() || value.len() > MAX_VALUE_BYTES {
            return Err(ValidationErrors::single("value", "invalid").into());
        }
        let (nonce, ciphertext) = self
            .key()?
            .encrypt(tenant_id, &binding(instance, name), value);
        sqlx::query_scalar(
            "insert into instance_secret (tenant_id, instance_id, name, nonce, ciphertext) \
             values ($1, $2, $3, $4, $5) \
             on conflict (instance_id, name) do update \
               set nonce = excluded.nonce, ciphertext = excluded.ciphertext, updated_at = now() \
             returning updated_at",
        )
        .bind(tenant_id)
        .bind(instance)
        .bind(name)
        .bind(nonce.as_slice())
        .bind(ciphertext)
        .fetch_one(conn)
        .await
        .map_err(|e| db(&e))
    }

    /// The names that are set for `instance`, with their last write.
    ///
    /// # Errors
    /// Database errors.
    pub async fn list(
        &self,
        conn: &mut PgConnection,
        instance: InstanceId,
    ) -> Result<Vec<(String, DateTime<Utc>)>, ApiError> {
        sqlx::query_as("select name, updated_at from instance_secret where instance_id = $1")
            .bind(instance)
            .fetch_all(conn)
            .await
            .map_err(|e| db(&e))
    }

    /// Deletes a secret.
    ///
    /// # Errors
    /// `404 not_found` when it is not set, database errors.
    pub async fn delete(
        &self,
        conn: &mut PgConnection,
        instance: InstanceId,
        name: &str,
    ) -> Result<(), ApiError> {
        let deleted =
            sqlx::query("delete from instance_secret where instance_id = $1 and name = $2")
                .bind(instance)
                .bind(name)
                .execute(conn)
                .await
                .map_err(|e| db(&e))?
                .rows_affected();
        if deleted == 0 {
            return Err(ApiError::not_found());
        }
        Ok(())
    }

    /// Re-encrypts every secret of every tenant from `from` to `to` in one
    /// transaction (rule S5; `flur-server rotate-secrets`). Returns the number
    /// of rows. All or nothing: one undecryptable row aborts the rotation.
    ///
    /// # Errors
    /// Database errors, rows that do not decrypt with `from`.
    pub async fn rotate(
        pool: &PgPool,
        from: &SecretsKey,
        to: &SecretsKey,
    ) -> Result<u64, ApiError> {
        let tenants: Vec<TenantId> = sqlx::query_scalar("select id from tenant order by id")
            .fetch_all(pool)
            .await
            .map_err(|e| db(&e))?;
        let mut tx = pool.begin().await.map_err(|e| db(&e))?;
        let mut rotated = 0_u64;
        for tenant_id in tenants {
            sqlx::query("select set_config('app.tenant_id', $1, true)")
                .bind(tenant_id.to_string())
                .execute(&mut *tx)
                .await
                .map_err(|e| db(&e))?;
            let rows: Vec<RotationRow> = sqlx::query_as(
                "select instance_id, name, nonce, ciphertext from instance_secret \
                 order by instance_id, name",
            )
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| db(&e))?;
            for row in rows {
                let label = binding(row.instance_id, &row.name);
                let plain = from
                    .decrypt(tenant_id, &label, &row.nonce, &row.ciphertext)
                    .map_err(|_| {
                        ApiError::internal(&format!(
                            "secret `{label}` of tenant {tenant_id} does not decrypt with the old key",
                        ))
                    })?;
                let (nonce, ciphertext) = to.encrypt(tenant_id, &label, &plain);
                sqlx::query(
                    "update instance_secret set nonce = $1, ciphertext = $2 \
                     where instance_id = $3 and name = $4",
                )
                .bind(nonce.as_slice())
                .bind(ciphertext)
                .bind(row.instance_id)
                .bind(&row.name)
                .execute(&mut *tx)
                .await
                .map_err(|e| db(&e))?;
                rotated += 1;
            }
        }
        tx.commit().await.map_err(|e| db(&e))?;
        Ok(rotated)
    }
}

/// [`SecretsReader`] bound to a request's transaction.
struct TxSecrets {
    secrets: Secrets,
    tenant_id: TenantId,
    tx: TenantTx,
}

#[async_trait]
impl SecretsReader for TxSecrets {
    async fn get(&self, instance: InstanceId, name: &str) -> Result<Option<SecretValue>, ApiError> {
        let mut conn = self.tx.conn().await?;
        self.secrets
            .get(&mut conn, self.tenant_id, instance, name)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ciphertext_is_bound_to_instance_and_name() {
        let key = SecretsKey::from_base64("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=").unwrap();
        let tenant = TenantId::new();
        let (a, b) = (InstanceId::new(), InstanceId::new());
        let (nonce, ciphertext) = key.encrypt(tenant, &binding(a, "password"), "hunter2");
        assert_eq!(
            key.decrypt(tenant, &binding(a, "password"), &nonce, &ciphertext)
                .unwrap(),
            "hunter2"
        );
        assert!(
            key.decrypt(tenant, &binding(b, "password"), &nonce, &ciphertext)
                .is_err()
        );
        assert!(
            key.decrypt(tenant, &binding(a, "token"), &nonce, &ciphertext)
                .is_err()
        );
    }
}
