# bring

A Bring! shopping list: one instance is one Bring! list of one Bring! account. The list lives at Bring!; FLUR shows and edits it.

- **Concept:** [module-bring](../../../support/docs/concept/module-bring.md).
- **Status:** config, API client, routes, the Redis list cache (10 s), the `secret_missing` answer and events are implemented (T08, T16). The encrypted Redis token cache (BR1) uses the sealed cache methods of the module API (CA4). The widget and the config form are implemented in the frontend (T22).

## Configuration

`CONFIG_VERSION = 1`. Unknown fields are rejected. Complete example: [`examples/config.yaml`](examples/config.yaml) (checked by `tests/integration.rs`).

| Field | Type | Rules |
|---|---|---|
| `email` | string | e-mail address of the Bring! account |
| `list_uuid` | UUID | the Bring! list, picked in the form via the lists helper |
| `show_recently` | bool, default `false` | also show recently bought items |

The Bring! password is not a config field: it is the instance secret `password` (`Module::SECRETS`), set on the instance page; without it the module answers `409 secret_missing` (BG4). `Config::default()` is a form starting point and intentionally not valid yet (no sensible default for an account). Validation errors: `email` → `invalid_format`, `list_uuid` → `required`.

## Code map

| File | Content |
|---|---|
| `src/config.rs` | `Config`, `Config::validate` |
| `src/integration.rs` | `BringClient` (login), `BringConnection` (lists, list, add, purchased, restore, specification; re-login on 401), specification helpers (BR3), name matching (BR4), `BringError` |
| `tests/fixtures/` | anonymized recordings: `login.json`, `lists.json`, `list.json` |

## Behaviour

- Login `POST bringauth` with e-mail and the decrypted password (BR1). A `Session` can be cached by the caller (`Session::cache_ttl` is `expires_in` − 60 s) and passed back into a new `BringConnection`.
- A 401 on a request logs in once more and retries once (BR2); a 401 right after a fresh login, or a rejected login, is `AuthFailed` → `502 bring_auth_failed` (BR6).
- Specifications are sent as `", "`-joined string and exposed as list (BR3); tags may not contain commas. Names are compared case-insensitively (BR4, `ListContents::find_purchase`/`find_recently`).
- Names and specifications travel in the form body; URLs contain only the constant base URL and UUIDs. Redirects are not followed, the timeout is 5 s, errors never contain URLs, tokens, passwords or upstream bodies.

## Privacy

Sent to `api.getbring.com`: the account e-mail and password (login only), the list UUID and the item names and specifications you enter. The password is decrypted in memory only for the login and never logged. FLUR identifies itself with `User-Agent: flur/<version> (+<repository URL>)`. Bring!'s own application key (a client identifier published in their web app, not a credential) is sent as `X-BRING-API-KEY`.
