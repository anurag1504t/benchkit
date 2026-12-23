//! What does a durable commit cost? Inserts rows one per transaction under
//! each durability setting the two databases offer, so the time is almost
//! entirely commit overhead.

use super::{Ctx, Experiment};
use crate::measure::{Plan, measure};
use crate::result::BenchmarkResult;
use anyhow::Result;
use async_trait::async_trait;
use sqlx::sqlite::{SqliteJournalMode, SqlitePool, SqliteSynchronous};
use sqlx::{PgPool, Postgres, Sqlite};

pub struct Durability;

const SUITE: &str = "durability";
/// One commit per row is slow by design; more rows only add waiting.
const MAX_ROWS: usize = 1000;

macro_rules! commits {
    ($name:ident, $db:ty, $insert_one:literal) => {
        /// Inserts `rows` rows, each in its own implicit transaction.
        async fn $name(pool: &sqlx::Pool<$db>, rows: usize) -> Result<usize> {
            for i in 0..rows {
                sqlx::query($insert_one)
                    .bind(format!("Record {}", i))
                    .bind(i as i32)
                    .execute(pool)
                    .await?;
            }
            Ok(rows)
        }
    };
}

commits!(
    pg_commits,
    Postgres,
    "INSERT INTO benchkit_exp_durability (name, value) VALUES ($1, $2)"
);
commits!(
    sqlite_commits,
    Sqlite,
    "INSERT INTO benchkit_exp_durability (name, value) VALUES (?, ?)"
);

async fn pg_reset(pool: &PgPool, unlogged: bool) -> Result<()> {
    sqlx::query("DROP TABLE IF EXISTS benchkit_exp_durability")
        .execute(pool)
        .await?;
    sqlx::query(&format!(
        "CREATE {} TABLE benchkit_exp_durability (
            id SERIAL PRIMARY KEY,
            name VARCHAR(255) NOT NULL,
            value INTEGER NOT NULL
        )",
        if unlogged { "UNLOGGED" } else { "" }
    ))
    .execute(pool)
    .await?;
    Ok(())
}

async fn sqlite_reset(pool: &SqlitePool) -> Result<()> {
    sqlx::query("DROP TABLE IF EXISTS benchkit_exp_durability")
        .execute(pool)
        .await?;
    sqlx::query(
        "CREATE TABLE benchkit_exp_durability (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            value INTEGER NOT NULL
        )",
    )
    .execute(pool)
    .await?;
    Ok(())
}

async fn sqlite_variant(
    pool: &SqlitePool,
    database: &str,
    label: &str,
    plan: Plan,
    rows: usize,
) -> Result<BenchmarkResult> {
    sqlite_reset(pool).await?;
    let timing = measure(
        plan,
        label,
        async || sqlite_commits(pool, rows).await,
        async || sqlite_reset(pool).await,
    )
    .await?;
    sqlx::query("DROP TABLE IF EXISTS benchkit_exp_durability")
        .execute(pool)
        .await?;
    Ok(BenchmarkResult::new(SUITE, label, database, timing))
}

#[async_trait(?Send)]
impl Experiment for Durability {
    fn name(&self) -> &'static str {
        SUITE
    }

    fn description(&self) -> &'static str {
        "Cost of one commit per row under each durability setting"
    }

    async fn run(&self, ctx: &Ctx) -> Result<Vec<BenchmarkResult>> {
        let plan = ctx.plan();
        let rows = ctx.config.insert_count.min(MAX_ROWS);
        let mut results = Vec::new();

        // (label, session settings, unlogged table)
        const PG_VARIANTS: [(&str, &[&str], bool); 3] = [
            (
                "synchronous_commit=on",
                &["SET synchronous_commit = on"],
                false,
            ),
            (
                "synchronous_commit=off",
                &["SET synchronous_commit = off"],
                false,
            ),
            ("unlogged table", &["SET synchronous_commit = on"], true),
        ];

        println!("\n--- PostgreSQL ---");
        for (label, session_sql, unlogged) in PG_VARIANTS {
            let Some(pool) = ctx.postgres_with(1, session_sql).await? else {
                println!("PostgreSQL not configured; skipping");
                break;
            };

            pg_reset(&pool, unlogged).await?;
            let timing = measure(
                plan,
                label,
                async || pg_commits(&pool, rows).await,
                async || pg_reset(&pool, unlogged).await,
            )
            .await?;
            sqlx::query("DROP TABLE IF EXISTS benchkit_exp_durability")
                .execute(&pool)
                .await?;

            results.push(
                BenchmarkResult::new(SUITE, label, "PostgreSQL", timing)
                    .with_param("unlogged", unlogged),
            );
        }

        println!("\n--- SQLite (memory) ---");
        let pool = ctx.sqlite_memory().await?;
        results.push(sqlite_variant(&pool, "SQLite (memory)", "in memory", plan, rows).await?);

        println!("\n--- SQLite (file) ---");
        let journal_modes = [
            ("DELETE", SqliteJournalMode::Delete),
            ("WAL", SqliteJournalMode::Wal),
        ];
        let synchronous_modes = [
            ("OFF", SqliteSynchronous::Off),
            ("NORMAL", SqliteSynchronous::Normal),
            ("FULL", SqliteSynchronous::Full),
        ];
        for (journal_name, journal_mode) in journal_modes {
            for (synchronous_name, synchronous) in synchronous_modes {
                let label = format!("journal={} synchronous={}", journal_name, synchronous_name);
                let pool = ctx
                    .sqlite_file("durability.db", journal_mode, synchronous, 1)
                    .await?;
                results.push(
                    sqlite_variant(&pool, "SQLite (file)", &label, plan, rows)
                        .await?
                        .with_param("journal_mode", journal_name)
                        .with_param("synchronous", synchronous_name),
                );
                pool.close().await;
            }
        }

        Ok(results)
    }
}
