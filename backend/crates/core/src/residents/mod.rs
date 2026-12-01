// SPDX-License-Identifier: MIT

//! Residents and occupancy (concept doc `residents`, T11).
//!
//! * [`domain`] – pure rules (occupancy, E1/E5).
//! * [`repo`] – SQL on the request transaction (RLS scopes every row).
//! * [`service`] – residency flows: move-in with `residency_guard`, move-out; audit in the same transaction. The `on_*` hooks
//!   are dispatched by the caller after commit.
//! * [`read`] – `ResidentsReader` for modules.
//! * [`routes`] – the HTTP endpoints.

pub mod domain;
pub mod read;
pub mod repo;
pub mod routes;
pub mod service;
