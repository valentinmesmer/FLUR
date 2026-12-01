// SPDX-License-Identifier: MIT

//! Client for the Bring! REST API (rules BR1–BR4, BR6).
//!
//! [`BringClient`] is the stateless HTTP layer; [`BringConnection`] adds the
//! credentials and the access token and implements the re-login on 401 (BR2).
//! Where the token is cached (Redis, encrypted, BR1) is decided by the routes
//! (T16): a connection can be started with a cached [`Session`] and hands the
//! current one back with [`BringConnection::session`].
//!
//! URLs are built from the constant base URL and **UUIDs** only; names and
//! specifications travel in the form body, never in a URL.

use std::fmt;
use std::time::Duration;

use flur_module_api::{ApiError, SecretValue, ValidationErrors};
use reqwest::{Method, RequestBuilder, Response, StatusCode, Url};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Production base URL of the Bring! REST API.
pub const BRING_BASE_URL: &str = "https://api.getbring.com/rest/v2/";

/// Upstream timeout.
pub const TIMEOUT: Duration = Duration::from_secs(5);

/// Safety margin subtracted from `expires_in` when deciding how long a token may be cached (BR1).
pub const TOKEN_TTL_MARGIN: Duration = Duration::from_secs(60);

/// Application key that Bring!'s own web client sends with every request.
/// It identifies the client application, not the user, and is published in
/// the client; it is not a credential.
const CLIENT_API_KEY: &str = "cof4Nc6D8saplXjE3h3HXqHH8m7VU2i1Gs0g85Sp";

const MAX_NAME_CHARS: usize = 100;
const MAX_SPEC_ENTRIES: usize = 10;
const MAX_SPEC_CHARS: usize = 50;

/// Failure talking to Bring!. Never carries URLs, tokens, credentials or upstream bodies.
#[derive(Debug, thiserror::Error)]
pub enum BringError {
    /// The item name or specification cannot be represented at Bring! (nothing was sent).
    #[error("invalid item data")]
    InvalidInput,
    /// Bring! rejected the credentials (BR6).
    #[error("Bring! rejected the credentials")]
    AuthFailed,
    /// Network error, timeout or non-success status.
    #[error("Bring! is unavailable")]
    Unavailable,
    /// The answer was not in the expected format.
    #[error("Bring! returned an unexpected response")]
    BadResponse,
}

impl From<BringError> for ApiError {
    /// `AuthFailed` is `502 bring_auth_failed` (BR6); everything else `502 integration_unavailable`.
    fn from(error: BringError) -> Self {
        match error {
            BringError::InvalidInput => {
                ApiError::validation_failed(&ValidationErrors::single("specification", "invalid"))
            }
            BringError::AuthFailed => {
                ApiError::new(reqwest::StatusCode::BAD_GATEWAY, "bring_auth_failed")
                    .with_detail(error.to_string())
            }
            BringError::Unavailable | BringError::BadResponse => {
                ApiError::integration_unavailable()
            }
        }
    }
}

/// An item name that is safe to send (1–100 characters, no control characters).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemName(String);

/// The item name is empty, overlong or contains control characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("invalid item name")]
pub struct InvalidItemName;

impl ItemName {
    /// Validates and trims a name.
    ///
    /// # Errors
    /// [`InvalidItemName`] for empty, overlong or control-character input.
    pub fn parse(value: &str) -> Result<Self, InvalidItemName> {
        let value = value.trim();
        if value.is_empty()
            || value.chars().count() > MAX_NAME_CHARS
            || value.chars().any(char::is_control)
        {
            return Err(InvalidItemName);
        }
        Ok(Self(value.to_owned()))
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The specification list cannot be represented at Bring!.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("invalid specification")]
pub struct InvalidSpecification;

/// Joins specification tags into Bring!'s single string (rule BR3): `["1 kg", "organic"]` → `"1 kg, organic"`.
///
/// # Errors
/// [`InvalidSpecification`] if a tag is empty, contains a comma or control character, or the
/// list is too long. (A comma inside a tag would split it on the way back.)
pub fn join_specification(tags: &[String]) -> Result<String, InvalidSpecification> {
    if tags.len() > MAX_SPEC_ENTRIES {
        return Err(InvalidSpecification);
    }
    for tag in tags {
        let tag = tag.trim();
        if tag.is_empty()
            || tag.chars().count() > MAX_SPEC_CHARS
            || tag.contains(',')
            || tag.chars().any(char::is_control)
        {
            return Err(InvalidSpecification);
        }
    }
    Ok(tags.iter().map(|t| t.trim()).collect::<Vec<_>>().join(", "))
}

/// Splits Bring!'s specification string into tags (rule BR3); the inverse of [`join_specification`].
#[must_use]
pub fn split_specification(specification: &str) -> Vec<String> {
    specification
        .split(',')
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Item names are compared case-insensitively (rule BR4).
#[must_use]
pub fn names_match(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// An item of a Bring! list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Item {
    /// Item name as stored at Bring!.
    pub name: String,
    /// Specification tags (rule BR3).
    pub specification: Vec<String>,
}

/// Both lists of one Bring! list UUID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ListContents {
    /// Items still to buy.
    pub purchase: Vec<Item>,
    /// Recently bought items.
    pub recently: Vec<Item>,
}

impl ListContents {
    /// The item to buy with that name, compared case-insensitively (rule BR4).
    #[must_use]
    pub fn find_purchase(&self, name: &str) -> Option<&Item> {
        self.purchase.iter().find(|i| names_match(&i.name, name))
    }

    /// The recently bought item with that name, compared case-insensitively (rule BR4).
    #[must_use]
    pub fn find_recently(&self, name: &str) -> Option<&Item> {
        self.recently.iter().find(|i| names_match(&i.name, name))
    }
}

/// A list of the account (config helper).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ListInfo {
    /// List UUID, ready for `list_uuid`.
    pub list_uuid: Uuid,
    /// List name.
    pub name: String,
}

/// An authenticated session (rule BR1). Serializable so that the routes can cache it (encrypted).
#[derive(Clone, Serialize, Deserialize)]
pub struct Session {
    access_token: String,
    user_uuid: Uuid,
    expires_in: u64,
}

impl Session {
    /// Rebuilds a session from cached parts.
    #[must_use]
    pub fn new(access_token: String, user_uuid: Uuid, expires_in: Duration) -> Self {
        Self {
            access_token,
            user_uuid,
            expires_in: expires_in.as_secs(),
        }
    }

    /// The bearer token (handle like a secret: never log it).
    #[must_use]
    pub fn access_token(&self) -> &str {
        &self.access_token
    }

    /// Lifetime reported by Bring! at login.
    #[must_use]
    pub fn expires_in(&self) -> Duration {
        Duration::from_secs(self.expires_in)
    }

    /// How long the token may be cached: `expires_in` − 60 s (rule BR1).
    #[must_use]
    pub fn cache_ttl(&self) -> Duration {
        self.expires_in().saturating_sub(TOKEN_TTL_MARGIN)
    }
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("access_token", &"<redacted>")
            .field("user_uuid", &self.user_uuid)
            .field("expires_in", &self.expires_in)
            .finish()
    }
}

/// Stateless HTTP layer.
#[derive(Debug, Clone)]
pub struct BringClient {
    http: reqwest::Client,
    base: Url,
}

impl Default for BringClient {
    fn default() -> Self {
        Self::new()
    }
}

impl BringClient {
    /// Client for the production API.
    ///
    /// # Panics
    /// Never in practice: the constant base URL parses.
    #[must_use]
    pub fn new() -> Self {
        Self::with_base_url(BRING_BASE_URL.parse().expect("constant URL"))
    }

    /// Client for another base URL (tests with a mock server).
    ///
    /// # Panics
    /// If the TLS backend cannot be initialised.
    #[must_use]
    pub fn with_base_url(mut base: Url) -> Self {
        if !base.path().ends_with('/') {
            base.set_path(&format!("{}/", base.path()));
        }
        let http = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!(
                "flur/",
                env!("CARGO_PKG_VERSION"),
                " (+",
                env!("CARGO_PKG_REPOSITORY"),
                ")"
            ))
            .build()
            .expect("HTTP client");
        Self { http, base }
    }

    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        // `path` is built from literals and `Uuid`s only.
        let url = self.base.join(path).expect("literal path");
        self.http
            .request(method, url)
            .header("X-BRING-API-KEY", CLIENT_API_KEY)
            .header("X-BRING-CLIENT", "webApp")
            .header("X-BRING-APPLICATION", "bring")
            .header("X-BRING-COUNTRY", "DE")
            .header("Accept", "application/json")
    }

    /// Logs in (rule BR1).
    ///
    /// # Errors
    /// [`BringError::AuthFailed`] if Bring! rejects the credentials (rule BR6), otherwise
    /// [`BringError::Unavailable`] / [`BringError::BadResponse`].
    pub async fn login(&self, email: &str, password: &SecretValue) -> Result<Session, BringError> {
        let response = self
            .request(Method::POST, "bringauth")
            .form(&[("email", email), ("password", password.expose())])
            .send()
            .await
            .map_err(transport_error)?;
        match response.status() {
            status if status.is_success() => {}
            StatusCode::BAD_REQUEST | StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                return Err(BringError::AuthFailed);
            }
            status => {
                tracing::warn!(%status, "Bring! login failed");
                return Err(BringError::Unavailable);
            }
        }
        let raw: RawLogin = response.json().await.map_err(decode_error)?;
        Ok(Session {
            access_token: raw.access_token,
            user_uuid: raw.uuid,
            expires_in: raw.expires_in,
        })
    }
}

fn transport_error(error: reqwest::Error) -> BringError {
    tracing::warn!(timeout = error.is_timeout(), "Bring! request failed");
    BringError::Unavailable
}

fn decode_error(error: reqwest::Error) -> BringError {
    tracing::warn!(decode = error.is_decode(), "Bring! response not readable");
    BringError::BadResponse
}

/// Credentials plus session: every call logs in lazily and re-logs in once on 401 (rule BR2).
pub struct BringConnection {
    client: BringClient,
    email: String,
    password: SecretValue,
    session: Option<Session>,
}

impl fmt::Debug for BringConnection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BringConnection")
            .field("session", &self.session)
            .finish_non_exhaustive()
    }
}

impl BringConnection {
    /// Creates a connection; pass a cached `session` to avoid a login.
    #[must_use]
    pub fn new(
        client: BringClient,
        email: impl Into<String>,
        password: SecretValue,
        session: Option<Session>,
    ) -> Self {
        Self {
            client,
            email: email.into(),
            password,
            session,
        }
    }

    /// The current session, for caching after a call (it changes after a re-login).
    #[must_use]
    pub fn session(&self) -> Option<&Session> {
        self.session.as_ref()
    }

    /// The lists of the account (config helper).
    ///
    /// # Errors
    /// [`BringError`].
    pub async fn lists(&mut self) -> Result<Vec<ListInfo>, BringError> {
        let response = self
            .send(|client, session| {
                client.request(
                    Method::GET,
                    &format!("bringusers/{}/lists", session.user_uuid.hyphenated()),
                )
            })
            .await?;
        let raw: RawLists = response.json().await.map_err(decode_error)?;
        Ok(raw
            .lists
            .into_iter()
            .map(|l| ListInfo {
                list_uuid: l.list_uuid,
                name: l.name,
            })
            .collect())
    }

    /// Both lists of a Bring! list.
    ///
    /// # Errors
    /// [`BringError`].
    pub async fn list(&mut self, list: Uuid) -> Result<ListContents, BringError> {
        let response = self
            .send(|client, _| client.request(Method::GET, &list_path(list)))
            .await?;
        let raw: RawList = response.json().await.map_err(decode_error)?;
        let (purchase, recently) = match raw.items {
            Some(items) => (items.purchase, items.recently),
            None => (raw.purchase, raw.recently),
        };
        Ok(ListContents {
            purchase: purchase.into_iter().map(RawItem::into_item).collect(),
            recently: recently.into_iter().map(RawItem::into_item).collect(),
        })
    }

    /// Adds an item to the "to buy" list (or updates it if present).
    ///
    /// # Errors
    /// [`BringError`].
    pub async fn add_item(
        &mut self,
        list: Uuid,
        name: &ItemName,
        specification: &[String],
    ) -> Result<(), BringError> {
        let spec = join_specification(specification).map_err(|_| BringError::InvalidInput)?;
        self.write(
            list,
            [("purchase", name.as_str()), ("specification", &spec)],
        )
        .await
    }

    /// Moves an item to the "recently bought" list.
    ///
    /// # Errors
    /// [`BringError`].
    pub async fn mark_purchased(&mut self, list: Uuid, name: &ItemName) -> Result<(), BringError> {
        self.write(list, [("recently", name.as_str())]).await
    }

    /// Moves an item from "recently bought" back to "to buy".
    ///
    /// # Errors
    /// [`BringError`].
    pub async fn restore(&mut self, list: Uuid, name: &ItemName) -> Result<(), BringError> {
        self.write(list, [("purchase", name.as_str())]).await
    }

    /// Replaces the specification of an item on the "to buy" list.
    ///
    /// # Errors
    /// [`BringError`].
    pub async fn set_specification(
        &mut self,
        list: Uuid,
        name: &ItemName,
        specification: &[String],
    ) -> Result<(), BringError> {
        self.add_item(list, name, specification).await
    }

    /// `PUT bringlists/{uuid}` with the form fields Bring! expects; unset fields are sent empty.
    async fn write<const N: usize>(
        &mut self,
        list: Uuid,
        fields: [(&'static str, &str); N],
    ) -> Result<(), BringError> {
        let mut form: Vec<(&str, &str)> = vec![
            ("purchase", ""),
            ("recently", ""),
            ("specification", ""),
            ("remove", ""),
            ("sender", "null"),
        ];
        for (key, value) in fields {
            if let Some(slot) = form.iter_mut().find(|(k, _)| *k == key) {
                slot.1 = value;
            }
        }
        self.send(|client, _| client.request(Method::PUT, &list_path(list)).form(&form))
            .await
            .map(|_| ())
    }

    /// Sends an authenticated request. Logs in if there is no session; on 401 logs in once
    /// more and retries once (rule BR2). A second 401 means the credentials are wrong.
    async fn send(
        &mut self,
        build: impl Fn(&BringClient, &Session) -> RequestBuilder,
    ) -> Result<Response, BringError> {
        let mut fresh_login = false;
        loop {
            if self.session.is_none() {
                self.session = Some(self.client.login(&self.email, &self.password).await?);
                fresh_login = true;
            }
            let session = self.session.as_ref().expect("session was just ensured");
            let response = build(&self.client, session)
                .bearer_auth(session.access_token())
                .send()
                .await
                .map_err(transport_error)?;
            let status = response.status();
            if status == StatusCode::UNAUTHORIZED {
                self.session = None;
                if fresh_login {
                    return Err(BringError::AuthFailed);
                }
                continue;
            }
            if !status.is_success() {
                tracing::warn!(%status, "Bring! answered with an error status");
                return Err(BringError::Unavailable);
            }
            return Ok(response);
        }
    }
}

fn list_path(list: Uuid) -> String {
    format!("bringlists/{}", list.hyphenated())
}

#[derive(Debug, Deserialize)]
struct RawLogin {
    uuid: Uuid,
    access_token: String,
    expires_in: u64,
}

#[derive(Debug, Deserialize)]
struct RawLists {
    lists: Vec<RawListInfo>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawListInfo {
    list_uuid: Uuid,
    name: String,
}

#[derive(Debug, Deserialize)]
struct RawList {
    #[serde(default)]
    purchase: Vec<RawItem>,
    #[serde(default)]
    recently: Vec<RawItem>,
    items: Option<RawItems>,
}

#[derive(Debug, Deserialize)]
struct RawItems {
    #[serde(default)]
    purchase: Vec<RawItem>,
    #[serde(default)]
    recently: Vec<RawItem>,
}

#[derive(Debug, Deserialize)]
struct RawItem {
    name: String,
    #[serde(default)]
    specification: String,
}

impl RawItem {
    fn into_item(self) -> Item {
        Item {
            name: self.name,
            specification: split_specification(&self.specification),
        }
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    /// BG3: `["1 kg", "organic"]` is sent as `"1 kg, organic"`; BR3 round trip.
    #[test]
    fn bg3_specification_is_joined_with_comma_space() {
        let tags = vec!["1 kg".to_owned(), "organic".to_owned()];
        assert_eq!(join_specification(&tags).unwrap(), "1 kg, organic");
        assert_eq!(split_specification("1 kg, organic"), tags);
        assert_eq!(join_specification(&[]).unwrap(), "");
        assert!(split_specification("").is_empty());
        assert_eq!(split_specification(" a ,, b "), ["a", "b"]);
    }

    #[rstest]
    #[case(vec!["a,b"])]
    #[case(vec![""])]
    #[case(vec!["  "])]
    #[case(vec!["a\nb"])]
    fn bad_tags_are_rejected(#[case] tags: Vec<&str>) {
        let tags: Vec<String> = tags.into_iter().map(str::to_owned).collect();
        assert_eq!(join_specification(&tags), Err(InvalidSpecification));
    }

    #[test]
    fn too_many_or_too_long_tags_are_rejected() {
        let many: Vec<String> = (0..11).map(|i| i.to_string()).collect();
        assert!(join_specification(&many).is_err());
        assert!(join_specification(&["x".repeat(51)]).is_err());
        assert!(join_specification(&["x".repeat(50)]).is_ok());
    }

    #[test]
    fn br4_names_compare_case_insensitively() {
        assert!(names_match("Milch", "milch"));
        assert!(names_match(" Äpfel ", "äpfel"));
        assert!(!names_match("Milch", "Milchreis"));
        let list = ListContents {
            purchase: vec![Item {
                name: "Milch".to_owned(),
                specification: vec![],
            }],
            recently: vec![],
        };
        assert!(list.find_purchase("MILCH").is_some());
        assert!(list.find_recently("milch").is_none());
    }

    #[rstest]
    #[case("Milch", true)]
    #[case("  Milch  ", true)]
    #[case("", false)]
    #[case("a\tb", false)]
    fn item_name_validation(#[case] name: &str, #[case] valid: bool) {
        assert_eq!(ItemName::parse(name).is_ok(), valid);
    }

    #[test]
    fn overlong_item_name_is_rejected() {
        assert!(ItemName::parse(&"x".repeat(101)).is_err());
    }

    #[test]
    fn cache_ttl_subtracts_the_margin() {
        let session = Session::new("t".into(), Uuid::nil(), Duration::from_secs(3600));
        assert_eq!(session.cache_ttl(), Duration::from_secs(3540));
        let short = Session::new("t".into(), Uuid::nil(), Duration::from_secs(30));
        assert_eq!(short.cache_ttl(), Duration::ZERO);
    }

    #[test]
    fn session_debug_hides_the_token() {
        let session = Session::new("super-secret".into(), Uuid::nil(), Duration::from_secs(1));
        assert!(!format!("{session:?}").contains("super-secret"));
    }

    #[test]
    fn errors_map_to_problem_codes() {
        let auth: ApiError = BringError::AuthFailed.into();
        assert_eq!(auth.status().as_u16(), 502);
        assert_eq!(auth.code(), "bring_auth_failed");
        let down: ApiError = BringError::Unavailable.into();
        assert_eq!(down.code(), "integration_unavailable");
    }
}
