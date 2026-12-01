// SPDX-License-Identifier: MIT

//! FLUR core. Skeleton created by T01; each core area is added by its task as
//! `pub mod <area>;` below (append-only) and contributes its router in
//! [`routes`].

pub mod audit;
pub mod auth;
pub mod authz;
pub mod cache;
pub mod events;
pub mod hooks;
pub mod http;
pub mod instances;
pub mod jobs;
pub mod kiosk;
pub mod residents;
pub mod routes;
pub mod secrets;
pub mod tenancy;
pub mod tenants;
pub mod views;
