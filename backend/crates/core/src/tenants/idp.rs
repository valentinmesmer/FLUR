// SPDX-License-Identifier: MIT

//! The Authentik client (ADR-003): registration links.
//!
//! The IdP is invite-only. When the holder of a valid FLUR invitation asks for
//! an account, FLUR creates one single-use, short-lived Authentik invitation
//! that fixes the e-mail address, and hands out its enrollment link. Nothing of
//! it is stored. Base URL and application slug come from `OIDC_ISSUER`
//! (`<base>/application/o/<slug>/`); the only extra setting is `AUTHENTIK_API_TOKEN`.

use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use flur_module_api::ApiError;
use reqwest::Url;
use serde::Deserialize;
use serde_json::json;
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
