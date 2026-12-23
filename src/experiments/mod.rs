//! Experiments: focused measurements that go beyond the standard suites.
//!
//! An experiment owns its tables (prefixed `benchkit_exp_`) and opens its own
//! connections through [`Ctx`], so it can pick pool sizes, storage modes and
//! durability settings. Each lives in its own file and is registered in
//! [`all`].

pub mod concurrency;
pub mod durability;
pub mod insert_strategies;
pub mod scaling;

use crate::config::BenchmarkConfig;
use crate::measure::Plan;
use crate::result::BenchmarkResult;
use anyhow::{Context, Result};
use async_trait::async_trait;
use sqlx::postgres::{PgPool, PgPoolOptions};
use sqlx::sqlite::{
    SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions, SqliteSynchronous,
};
use std::path::PathBuf;
use std::time::Duration;

/// What an experiment needs from the outside world.
pub struct Ctx {
    pub config: BenchmarkConfig,
    /// Scratch directory for on-disk SQLite databases; removed after the run
    pub work_dir: PathBuf,
}

impl Ctx {
    pub fn plan(&self) -> Plan {
        self.config.plan()
    }

    /// A PostgreSQL pool, or `None` when `POSTGRES_URL` is not set. A URL that
    /// is set but unreachable is an error, not a skip.
    pub async fn postgres(&self, max_connections: u32) -> Result<Option<PgPool>> {
        let Some(url) = &self.config.postgres_url else {
            return Ok(None);
        };

        let pool = PgPoolOptions::new()
            .max_connections(max_connections)
            .connect(url)
            .await
            .context("cannot connect to PostgreSQL")?;
        Ok(Some(pool))
    }

    /// Like [`Ctx::postgres`], and runs `session_sql` on every new connection,
    /// for per-session settings such as `SET synchronous_commit = off`.
    pub async fn postgres_with(
        &self,
        max_connections: u32,
        session_sql: &'static [&'static str],
    ) -> Result<Option<PgPool>> {
        let Some(url) = &self.config.postgres_url else {
            return Ok(None);
        };

        let pool = PgPoolOptions::new()
            .max_connections(max_connections)
            .after_connect(move |conn, _meta| {
                Box::pin(async move {
                    for sql in session_sql {
                        sqlx::query(sql).execute(&mut *conn).await?;
                    }
                    Ok(())
                })
            })
            .connect(url)
            .await
            .context("cannot connect to PostgreSQL")?;
        Ok(Some(pool))
    }

    /// A fresh in-memory SQLite database. One connection only: every
    /// connection to `:memory:` is a separate database.
    pub async fn sqlite_memory(&self) -> Result<SqlitePool> {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect_with(SqliteConnectOptions::new().in_memory(true))
            .await?;
        Ok(pool)
    }

    /// A fresh on-disk SQLite database in the work directory. Any existing
    /// file of the same name is replaced.
    pub async fn sqlite_file(
        &self,
        name: &str,
        journal_mode: SqliteJournalMode,
        synchronous: SqliteSynchronous,
        max_connections: u32,
    ) -> Result<SqlitePool> {
        let path = self.work_dir.join(name);
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let _ = std::fs::remove_file(format!("{}{}", path.display(), suffix));
        }

        let options = SqliteConnectOptions::new()
            .filename(&path)
            .create_if_missing(true)
            .journal_mode(journal_mode)
            .synchronous(synchronous)
            .busy_timeout(Duration::from_secs(30));

        let pool = SqlitePoolOptions::new()
            .max_connections(max_connections)
            .connect_with(options)
            .await
            .with_context(|| format!("cannot open SQLite database {}", path.display()))?;
        Ok(pool)
    }
}

#[async_trait(?Send)]
pub trait Experiment {
    /// Name used on the command line and as the `suite` of every result
    fn name(&self) -> &'static str;

    /// One line for `benchkit list`
    fn description(&self) -> &'static str;

    /// Runs against every database that is available and returns all results.
    /// Must leave no tables behind.
    async fn run(&self, ctx: &Ctx) -> Result<Vec<BenchmarkResult>>;
}

/// Every experiment, in the order `--all` runs them.
pub fn all() -> Vec<Box<dyn Experiment>> {
    vec![
        Box::new(insert_strategies::InsertStrategies),
        Box::new(durability::Durability),
        Box::new(scaling::Scaling),
        Box::new(concurrency::Concurrency),
    ]
}
