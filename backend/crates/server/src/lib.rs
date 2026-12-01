// SPDX-License-Identifier: MIT

//! FLUR backend server: configuration, router assembly, module registry,
//! migrations, health endpoints, startup and shutdown.

pub mod app;
pub mod config;
pub mod health;
pub mod migrate;
pub mod modules;
pub mod openapi;
pub mod state;
pub mod telemetry;
