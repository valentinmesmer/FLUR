// SPDX-License-Identifier: MIT

//! `flur-server` entry point.
//!
//! * `flur-server` / `flur-server serve` – migrate, then serve (default);
//! * `flur-server openapi` – print the OpenAPI specification to stdout;
//! * `flur-server rotate-secrets --from OLD --to NEW` – re-encrypt all tenant secrets
//!   (keys base64; or `SECRETS_KEY_OLD` / `SECRETS_KEY_NEW` in the environment).

use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tokio::net::TcpListener;

use flur_core::jobs::{JobRunner, builtin};
use flur_core::secrets::{Secrets, SecretsKey};
use flur_core::tenants::account_lock;
use flur_module_api::SystemClock;
use flur_server::config::Config;
use flur_server::state::AppState;
use flur_server::{app, migrate, modules, openapi, telemetry};
use uuid::Uuid;

#[tokio::main]
async fn main() -> ExitCode {
    let command = std::env::args().nth(1);
    let result = match command.as_deref() {
        None | Some("serve") => serve().await,
        Some("openapi") => print_openapi(),
        Some("rotate-secrets") => rotate_secrets().await,
        Some(other) => {
            eprintln!(
                "unknown command `{other}`; usage: flur-server [serve|openapi|rotate-secrets]"
            );
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn print_openapi() -> anyhow::Result<()> {
    println!("{}", openapi::spec_json()?);
    Ok(())
}

/// `--name VALUE` of the command line, else the environment variable.
fn key_argument(name: &str, env: &str) -> anyhow::Result<String> {
    let mut args = std::env::args().skip(2);
    while let Some(arg) = args.next() {
        if arg == name {
            return args.next().with_context(|| format!("{name} needs a value"));
        }
    }
    std::env::var(env).with_context(|| format!("pass {name} <base64 key> or set {env}"))
}

async fn rotate_secrets() -> anyhow::Result<()> {
    let config = Config::from_env()?;
    let from = SecretsKey::from_base64(&key_argument("--from", "SECRETS_KEY_OLD")?)?;
    let to = SecretsKey::from_base64(&key_argument("--to", "SECRETS_KEY_NEW")?)?;
    let db = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(5))
        .connect(config.database_url.expose())
        .await
        .context("connecting with the application role")?;
    let rotated = Secrets::rotate(&db, &from, &to)
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    println!("re-encrypted {rotated} secret(s); set SECRETS_KEY to the new key and restart");
    Ok(())
}

async fn serve() -> anyhow::Result<()> {
    let config = Config::from_env()?;
    telemetry::init(config.log_format);
    if let Some(key) = &config.secrets_key {
        SecretsKey::from_base64(key.expose()).context("SECRETS_KEY")?;
    }

    let registry = modules::restrict(modules::registry(), config.enabled_modules.as_deref())?;
    if let Err((module, required)) = registry.check_requirements() {
        anyhow::bail!(
            "module `{module}` requires `{required}`, which is not enabled (FLUR_ENABLED_MODULES)"
        );
    }
    let migrators = migrate::Migrators::new(&registry);

    migrate::run(config.database_migration_url.expose(), &migrators).await?;
    tracing::info!(modules = ?registry.types(), "migrations applied");

    // A runaway statement or an abandoned transaction must not hold a connection (and its
    // locks) for long: backstop for the 15 s request timeout.
    let db_options = config
        .database_url
        .expose()
        .parse::<PgConnectOptions>()
        .context("parsing the application database URL")?
        .options([
            ("statement_timeout", "10s"),
            ("idle_in_transaction_session_timeout", "20s"),
        ]);
    let db = PgPoolOptions::new()
        .max_connections(config.database_pool_size)
        .acquire_timeout(Duration::from_secs(5))
        .connect_with(db_options)
        .await
        .context("connecting with the application role")?;

    let bind = config.bind;
    let state = AppState::new(Arc::new(config), db.clone(), registry, migrators);
    state
        .instances
        .sync_module_types()
        .await
        .context("registering module types")?;

    // Realtime: this instance subscribes before it accepts connections (RT1, RT4).
    let events = state.events.clone();
    let _subscriber = events.start_subscriber().await;

    // Scheduled jobs: every instance runs the loops; leases pick one runner per run.
    let mut runner = JobRunner::new(db, Arc::new(SystemClock), Uuid::new_v4().to_string());
    builtin::register(&mut runner)?;
    account_lock::register(
        &mut runner,
        state.idp.clone(),
        state.config.oidc.admin_group.clone(),
    )?;
    runner.register_module_jobs(Arc::new(state.instances.clone()))?;
    let runner = Arc::new(runner);
    tokio::spawn(Arc::clone(&runner).run(events.shutdown_receiver()));

    // Shutdown order (SC8): end the realtime streams and the loops first, then
    // let in-flight requests drain.
    tokio::spawn({
        let events = events.clone();
        async move {
            app::shutdown_signal().await;
            events.close();
        }
    });

    let listener = TcpListener::bind(bind)
        .await
        .with_context(|| format!("binding {bind}"))?;
    tracing::info!(%bind, "listening");

    app::serve(listener, app::router(state)).await?;
    tracing::info!("stopped");
    Ok(())
}
