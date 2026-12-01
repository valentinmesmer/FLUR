// SPDX-License-Identifier: MIT

//! HTTP plumbing of the core: problem JSON responses and pagination.
//!
//! The error type itself ([`flur_module_api::ApiError`]) and the pagination
//! types live in `flur-module-api` because modules need them too and may not
//! depend on the core; they are re-exported here so core code has one import path.

pub mod pagination;
pub mod problem;
