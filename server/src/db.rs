//! Connecting, and applying this server's migrations. The legacy tables come
//! from the repository's own `migrations/` (applied by `docker/apply-migrations.sh`
//! or `scripts/migrate.sh`); these are the ones the server adds, applied in
//! order, each in a transaction, recorded in `server.migration`.

use std::time::Duration;

use anyhow::{Context, Result};
use sqlx::{postgres::PgPoolOptions, PgPool};

pub const MIGRATIONS: &[(&str, &str)] = &[
    ("20261115000000_foundation", include_str!("../migrations/20261115000000_foundation.sql")),
    ("20261115000100_stock_and_agents", include_str!("../migrations/20261115000100_stock_and_agents.sql")),
    ("20261115000200_storefront", include_str!("../migrations/20261115000200_storefront.sql")),
    ("20261115000300_site_health", include_str!("../migrations/20261115000300_site_health.sql")),
    ("20261115000400_theme_templates", include_str!("../migrations/20261115000400_theme_templates.sql")),
    ("20261115000500_source_cutover", include_str!("../migrations/20261115000500_source_cutover.sql")),
    ("20261116000000_thank_you_page", include_str!("../migrations/20261116000000_thank_you_page.sql")),
    ("20261116000100_theme_assets", include_str!("../migrations/20261116000100_theme_assets.sql")),
    ("20261116000200_domain_mode", include_str!("../migrations/20261116000200_domain_mode.sql")),
    ("20261117000000_utc_timestamps", include_str!("../migrations/20261117000000_utc_timestamps.sql")),
    ("20261118000000_payments", include_str!("../migrations/20261118000000_payments.sql")),
    ("20261119000000_source_archive", include_str!("../migrations/20261119000000_source_archive.sql")),
    ("20261120000000_office_phone", include_str!("../migrations/20261120000000_office_phone.sql")),
    ("20261120000100_domain_form_mode", include_str!("../migrations/20261120000100_domain_form_mode.sql")),
];

pub async fn connect(url: &str) -> Result<PgPool> {
    PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(10))
        .connect(url)
        .await
        .context("connect to the database")
}

/// Applies what hasn't been applied. Returns the names it applied.
pub async fn migrate(pool: &PgPool) -> Result<Vec<String>> {
    let mut conn = pool.acquire().await?;
    // One server migrates at a time.
    sqlx::query("SELECT pg_advisory_lock(7204115)").execute(&mut *conn).await?;
    let result = run(&mut conn).await;
    let _ = sqlx::query("SELECT pg_advisory_unlock(7204115)").execute(&mut *conn).await;
    result
}

async fn run(conn: &mut sqlx::PgConnection) -> Result<Vec<String>> {
    sqlx::query("CREATE SCHEMA IF NOT EXISTS server").execute(&mut *conn).await?;
    sqlx::query("CREATE TABLE IF NOT EXISTS server.migration (name text PRIMARY KEY, applied_at timestamptz NOT NULL DEFAULT now())")
        .execute(&mut *conn)
        .await?;
    let mut applied = Vec::new();
    for (name, sql) in MIGRATIONS {
        let done: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM server.migration WHERE name = $1)")
            .bind(name)
            .fetch_one(&mut *conn)
            .await?;
        if done {
            continue;
        }
        let mut tx = sqlx::Connection::begin(&mut *conn).await?;
        sqlx::raw_sql(sql).execute(&mut *tx).await.with_context(|| format!("migration {name}"))?;
        sqlx::query("INSERT INTO server.migration (name) VALUES ($1)").bind(name).execute(&mut *tx).await?;
        tx.commit().await?;
        applied.push((*name).to_string());
    }
    // The designs that ship with the server (added when missing).
    crate::modules::storefront::themes::seed_builtin(&mut *conn).await.context("seed the built-in themes")?;
    Ok(applied)
}
