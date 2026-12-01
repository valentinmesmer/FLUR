// SPDX-License-Identifier: MIT

//! Pagination types (`?page=1&page_size=50`, max 200 → `{ items, page, page_size, total }`).
//!
//! Defined in `flur-module-api` (modules paginate too); re-exported for core code.

pub use flur_module_api::{DEFAULT_PAGE_SIZE, MAX_PAGE_SIZE, Page, PageParams};
