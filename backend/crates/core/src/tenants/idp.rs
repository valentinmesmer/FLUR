// SPDX-License-Identifier: MIT

//! The Authentik client (ADR-003): registration links and account locks.
//!
//! The IdP is invite-only. When the holder of a valid FLUR invitation asks for
//! an account, FLUR creates one single-use, short-lived Authentik invitation
//! that fixes the e-mail address, and hands out its enrollment link. Nothing of
//! it is stored.
//!
//! Account locks (rule I11): FLUR deactivates a user and marks it with the user attribute
//! `flur_locked`; only marked users are ever reactivated. The OIDC subject is the Authentik
//! user id (`sub_mode: user_id`). Base URL and application slug come from `OIDC_ISSUER`
//! (`<base>/application/o/<slug>/`); the only extra setting is
//! `AUTHENTIK_API_TOKEN`.

use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use flur_module_api::ApiError;
use reqwest::Url;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use uuid::Uuid;

/// Enrollment flow of the reference setup.
const ENROLLMENT_FLOW: &str = "default-enrollment-flow";
/// Lifetime of an Authentik invitation.
const LINK_MINUTES: i64 = 60;

/// Client of the IdP's API; unconfigured without a token.
#[derive(Clone, Default)]
pub struct Idp(Option<Arc<Authentik>>);

struct Authentik {
    http: reqwest::Client,
    base: Url,
    app_slug: String,
    token: String,
}

#[derive(Deserialize)]
struct Pk {
    pk: Uuid,
}

/// User attribute marking an account FLUR has locked.
const LOCK_ATTRIBUTE: &str = "flur_locked";

#[derive(Deserialize)]
struct User {
    pk: i64,
    is_active: bool,
    is_superuser: bool,
    #[serde(default)]
    groups_obj: Vec<Group>,
    #[serde(default)]
    attributes: Map<String, Value>,
}

#[derive(Deserialize)]
struct Group {
    name: String,
}

#[derive(Deserialize)]
struct Page {
    pagination: Pagination,
    results: Vec<User>,
}

#[derive(Deserialize)]
struct Pagination {
    /// Number of the next page, 0 on the last one.
    next: u32,
}

/// An account FLUR has locked.
pub(crate) struct LockedUser {
    /// Authentik user id (= OIDC subject).
    pub(crate) pk: i64,
    attributes: Map<String, Value>,
}

/// Platform admins and accounts someone else deactivated are not FLUR's to lock.
fn lockable(user: &User, admin_group: &str) -> bool {
    user.is_active
        && !user.is_superuser
        && user
            .groups_obj
            .iter()
            .all(|group| group.name != admin_group)
}

/// Splits an Authentik issuer into the base URL and the application slug.
fn parse_issuer(issuer: &str) -> Option<(Url, String)> {
    let (base, rest) = issuer.split_once("/application/o/")?;
    let slug = rest.trim_end_matches('/');
    if slug.is_empty() || slug.contains('/') {
        return None;
    }
    Some((Url::parse(&format!("{base}/")).ok()?, slug.to_owned()))
}

/// The enrollment link of one Authentik invitation. `next` brings the new user
/// back to FLUR through the application's launch URL (Authentik only follows
/// relative targets).
fn enrollment_url(base: &Url, app_slug: &str, invitation: Uuid) -> Option<Url> {
    let mut url = base.join(&format!("if/flow/{ENROLLMENT_FLOW}/")).ok()?;
    let next = base.join(&format!("application/launch/{app_slug}/")).ok()?;
    url.query_pairs_mut()
        .append_pair("itoken", &invitation.to_string())
        .append_pair("next", next.path());
    Some(url)
}

/// The single error of a registration that cannot be offered; the reason is only logged.
fn unavailable() -> ApiError {
    ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "registration_unavailable")
}

impl Idp {
    /// Configured when both the issuer is an Authentik one and a token is set.
    #[must_use]
    pub fn new(issuer: Option<&str>, token: Option<&str>) -> Self {
        let (Some(issuer), Some(token)) = (issuer, token) else {
            return Self::default();
        };
        let Some((base, app_slug)) = parse_issuer(issuer) else {
            tracing::warn!("AUTHENTIK_API_TOKEN is set but OIDC_ISSUER is not an Authentik issuer");
            return Self::default();
        };
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build();
        match http {
            Ok(http) => Self(Some(Arc::new(Authentik {
                http,
                base,
                app_slug,
                token: token.to_owned(),
            }))),
            Err(error) => {
                tracing::error!(%error, "cannot build the IdP client");
                Self::default()
            }
        }
    }

    /// Whether the API is configured.
    pub(crate) fn is_configured(&self) -> bool {
        self.0.is_some()
    }

    fn client(&self) -> anyhow::Result<&Authentik> {
        self.0
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("the IdP is not configured"))
    }

    /// Deactivates the user unless it is not [`lockable`] or gone; `true` if it did.
    pub(crate) async fn lock(&self, pk: i64, admin_group: &str) -> anyhow::Result<bool> {
        let idp = self.client()?;
        let response = idp
            .http
            .get(idp.user_url(pk)?)
            .bearer_auth(&idp.token)
            .send()
            .await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(false);
        }
        let mut user: User = response.error_for_status()?.json().await?;
        if !lockable(&user, admin_group) {
            return Ok(false);
        }
        user.attributes
            .insert(LOCK_ATTRIBUTE.to_owned(), Value::Bool(true));
        idp.set_active(pk, false, &user.attributes).await?;
        Ok(true)
    }

    /// The accounts FLUR has locked.
    pub(crate) async fn locked(&self) -> anyhow::Result<Vec<LockedUser>> {
        let idp = self.client()?;
        let filter = json!({ LOCK_ATTRIBUTE: true }).to_string();
        let mut users = Vec::new();
        let mut page = 1;
        while page != 0 {
            let mut url = idp.base.join("api/v3/core/users/")?;
            url.query_pairs_mut()
                .append_pair("attributes", &filter)
                .append_pair("page", &page.to_string());
            let found: Page = idp
                .http
                .get(url)
                .bearer_auth(&idp.token)
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            users.extend(found.results.into_iter().map(|user| LockedUser {
                pk: user.pk,
                attributes: user.attributes,
            }));
            page = found.pagination.next;
        }
        Ok(users)
    }

    /// Reactivates an account FLUR has locked and removes the mark.
    pub(crate) async fn unlock(&self, mut user: LockedUser) -> anyhow::Result<()> {
        user.attributes.remove(LOCK_ATTRIBUTE);
        self.client()?
            .set_active(user.pk, true, &user.attributes)
            .await
    }

    /// Creates a single-use IdP invitation for `email` and returns its enrollment link.
    ///
    /// # Errors
    /// `503 registration_unavailable` without configuration or when the IdP fails.
    pub(crate) async fn registration_url(
        &self,
        email: &str,
        name: &str,
        now: DateTime<Utc>,
    ) -> Result<String, ApiError> {
        let Some(idp) = &self.0 else {
            return Err(unavailable());
        };
        idp.create(email, name, now).await.map_err(|error| {
            tracing::error!(%error, "creating the IdP invitation failed");
            unavailable()
        })
    }
}

impl Authentik {
    fn user_url(&self, pk: i64) -> anyhow::Result<Url> {
        Ok(self.base.join(&format!("api/v3/core/users/{pk}/"))?)
    }

    async fn set_active(
        &self,
        pk: i64,
        active: bool,
        attributes: &Map<String, Value>,
    ) -> anyhow::Result<()> {
        self.http
            .patch(self.user_url(pk)?)
            .bearer_auth(&self.token)
            .json(&json!({ "is_active": active, "attributes": attributes }))
            .send()
            .await?
            .error_for_status()?;
        Ok(())
    }

    async fn create(&self, email: &str, name: &str, now: DateTime<Utc>) -> anyhow::Result<String> {
        let flow: Pk = self
            .http
            .get(
                self.base
                    .join(&format!("api/v3/flows/instances/{ENROLLMENT_FLOW}/"))?,
            )
            .bearer_auth(&self.token)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let invitation: Pk = self
            .http
            .post(self.base.join("api/v3/stages/invitation/invitations/")?)
            .bearer_auth(&self.token)
            .json(&json!({
                "name": format!("flur-{}", Uuid::new_v4().simple()),
                "expires": now + chrono::Duration::minutes(LINK_MINUTES),
                "single_use": true,
                "flow": flow.pk,
                "fixed_data": { "email": email, "name": name },
            }))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        enrollment_url(&self.base, &self.app_slug, invitation.pk)
            .map(String::from)
            .ok_or_else(|| anyhow::anyhow!("invalid IdP base URL"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case("http://localhost:9000/application/o/flur/", Some(("http://localhost:9000/", "flur")))]
    #[case("https://id.example/auth/application/o/wg", Some(("https://id.example/auth/", "wg")))]
    #[case("https://id.example/realms/flur", None)]
    #[case("https://id.example/application/o/", None)]
    fn the_issuer_names_base_and_application(
        #[case] issuer: &str,
        #[case] expected: Option<(&str, &str)>,
    ) {
        let parsed = parse_issuer(issuer);
        let parsed = parsed.as_ref().map(|(b, s)| (b.as_str(), s.as_str()));
        assert_eq!(parsed, expected);
    }

    #[test]
    fn the_enrollment_link_returns_through_the_application() {
        let (base, slug) = parse_issuer("https://id.example/auth/application/o/wg/").unwrap();
        let url = enrollment_url(&base, &slug, Uuid::nil()).unwrap();
        assert_eq!(
            url.as_str(),
            "https://id.example/auth/if/flow/default-enrollment-flow/\
             ?itoken=00000000-0000-0000-0000-000000000000&next=%2Fauth%2Fapplication%2Flaunch%2Fwg%2F"
        );
    }

    #[rstest]
    #[case(true, false, "residents", true)]
    #[case(false, false, "residents", false)]
    #[case(true, true, "residents", false)]
    #[case(true, false, "flur-admins", false)]
    fn platform_admins_and_inactive_accounts_are_left_alone(
        #[case] is_active: bool,
        #[case] is_superuser: bool,
        #[case] group: &str,
        #[case] expected: bool,
    ) {
        let user = User {
            pk: 1,
            is_active,
            is_superuser,
            groups_obj: vec![Group {
                name: group.to_owned(),
            }],
            attributes: Map::new(),
        };
        assert_eq!(lockable(&user, "flur-admins"), expected);
    }

    #[tokio::test]
    async fn without_a_token_registration_is_unavailable() {
        let idp = Idp::new(Some("http://localhost:9000/application/o/flur/"), None);
        let error = idp
            .registration_url("a@b.example", "A", Utc::now())
            .await
            .unwrap_err();
        assert_eq!(error.status(), StatusCode::SERVICE_UNAVAILABLE);
    }
}
