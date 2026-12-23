//! How should rows be inserted? Compares one statement per row (with and
//! without an enclosing transaction), multi-row statements of several sizes,
//! and PostgreSQL's array and COPY paths.

use super::{Ctx, Experiment};
use crate::measure::{Plan, measure};
use crate::result::BenchmarkResult;
use anyhow::Result;
use async_trait::async_trait;
use sqlx::QueryBuilder;
use sqlx::sqlite::{SqliteJournalMode, SqliteSynchronous};

pub struct InsertStrategies;

const SUITE: &str = "insert-strategies";
const TABLE: &str = "benchkit_exp_insert";
const BATCH_SIZES: [usize; 3] = [10, 100, 1000];

fn name(i: usize) -> String {
    format!("Record {}", i)
}

fn description(i: usize) -> String {
    format!("Description for record {}", i)
}

/// The strategies both databases support, generated once per sqlx driver. The
/// single-row statement and the table definition are passed in because their
/// syntax differs.
macro_rules! common_strategies {
    ($db:ty, $insert_one:literal, $create:literal) => {
        pub async fn reset(pool: &sqlx::Pool<$db>) -> Result<()> {
            drop_table(pool).await?;
            sqlx::query($create).execute(pool).await?;
            Ok(())
        }

        pub async fn drop_table(pool: &sqlx::Pool<$db>) -> Result<()> {
            sqlx::query(&format!("DROP TABLE IF EXISTS {}", TABLE))
                .execute(pool)
                .await?;
            Ok(())
        }

        async fn rows_autocommit(pool: &sqlx::Pool<$db>, rows: usize) -> Result<usize> {
            for i in 0..rows {
                sqlx::query($insert_one)
                    .bind(name(i))
                    .bind(i as i32)
                    .bind(description(i))
                    .execute(pool)
                    .await?;
            }
            Ok(rows)
        }

        async fn rows_one_transaction(pool: &sqlx::Pool<$db>, rows: usize) -> Result<usize> {
            let mut tx = pool.begin().await?;
            for i in 0..rows {
                sqlx::query($insert_one)
                    .bind(name(i))
                    .bind(i as i32)
                    .bind(description(i))
                    .execute(&mut *tx)
                    .await?;
            }
            tx.commit().await?;
            Ok(rows)
        }

        async fn multi_row(pool: &sqlx::Pool<$db>, rows: usize, batch: usize) -> Result<usize> {
            for start in (0..rows).step_by(batch) {
                let end = (start + batch).min(rows);
                let mut builder = QueryBuilder::<$db>::new(format!(
                    "INSERT INTO {} (name, value, description) ",
                    TABLE
                ));
                builder.push_values(start..end, |mut row, i| {
                    row.push_bind(name(i))
                        .push_bind(i as i32)
                        .push_bind(description(i));
                });
                builder.build().execute(pool).await?;
            }
            Ok(rows)
        }

        pub async fn run_common(
            pool: &sqlx::Pool<$db>,
            database: &str,
            plan: Plan,
            rows: usize,
        ) -> Result<Vec<BenchmarkResult>> {
            let mut results = Vec::new();
            reset(pool).await?;

            let timing = measure(
                plan,
                "row per statement",
                async || rows_autocommit(pool, rows).await,
                async || reset(pool).await,
            )
            .await?;
            results.push(
                BenchmarkResult::new(SUITE, "row per statement", database, timing)
                    .with_param("strategy", "row-autocommit"),
            );
            reset(pool).await?;

            let timing = measure(
                plan,
                "rows in one transaction",
                async || rows_one_transaction(pool, rows).await,
                async || reset(pool).await,
            )
            .await?;
            results.push(
                BenchmarkResult::new(SUITE, "rows in one transaction", database, timing)
                    .with_param("strategy", "row-transaction"),
            );
            reset(pool).await?;

            for batch in BATCH_SIZES {
                if batch > rows {
                    continue;
                }
                let label = format!("multi-row x{}", batch);
                let timing = measure(
                    plan,
                    &label,
                    async || multi_row(pool, rows, batch).await,
                    async || reset(pool).await,
                )
                .await?;
                results.push(
                    BenchmarkResult::new(SUITE, &label, database, timing)
                        .with_param("strategy", "multi-row")
                        .on_axis("batch_size", batch, "multi-row"),
                );
                reset(pool).await?;
            }

            Ok(results)
        }
    };
}

mod pg {
    use super::*;
    use sqlx::postgres::{PgPool, PgPoolCopyExt};
    use std::fmt::Write;

    common_strategies!(
        sqlx::Postgres,
        "INSERT INTO benchkit_exp_insert (name, value, description) VALUES ($1, $2, $3)",
        "CREATE TABLE benchkit_exp_insert (
            id SERIAL PRIMARY KEY,
            name VARCHAR(255) NOT NULL,
            value INTEGER NOT NULL,
            description TEXT
        )"
    );

    /// One statement, three array parameters, any number of rows.
    pub async fn unnest(pool: &PgPool, rows: usize) -> Result<usize> {
        let names: Vec<String> = (0..rows).map(name).collect();
        let values: Vec<i32> = (0..rows).map(|i| i as i32).collect();
        let descriptions: Vec<String> = (0..rows).map(description).collect();

        sqlx::query(
            "INSERT INTO benchkit_exp_insert (name, value, description)
             SELECT * FROM UNNEST($1::text[], $2::int4[], $3::text[])",
        )
        .bind(names)
        .bind(values)
        .bind(descriptions)
        .execute(pool)
        .await?;
        Ok(rows)
    }

    /// The bulk-load protocol.
    pub async fn copy(pool: &PgPool, rows: usize) -> Result<usize> {
        let mut data = String::new();
        for i in 0..rows {
            writeln!(data, "{},{},{}", name(i), i, description(i))?;
        }

        let mut sink = pool
            .copy_in_raw(
                "COPY benchkit_exp_insert (name, value, description) FROM STDIN (FORMAT csv)",
            )
            .await?;
        sink.send(data.as_bytes()).await?;
        sink.finish().await?;
        Ok(rows)
    }
}

mod lite {
    use super::*;

    common_strategies!(
        sqlx::Sqlite,
        "INSERT INTO benchkit_exp_insert (name, value, description) VALUES (?, ?, ?)",
        "CREATE TABLE benchkit_exp_insert (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            value INTEGER NOT NULL,
            description TEXT
        )"
    );
}

#[async_trait(?Send)]
impl Experiment for InsertStrategies {
    fn name(&self) -> &'static str {
        SUITE
    }

    fn description(&self) -> &'static str {
        "Row-at-a-time vs transaction vs multi-row vs COPY inserts"
    }

    async fn run(&self, ctx: &Ctx) -> Result<Vec<BenchmarkResult>> {
        let plan = ctx.plan();
        let rows = ctx.config.insert_count;
        let mut results = Vec::new();

        if let Some(pool) = ctx.postgres(1).await? {
            let database = "PostgreSQL";
            println!("\n--- {} ---", database);
            results.extend(pg::run_common(&pool, database, plan, rows).await?);

            let timing = measure(
                plan,
                "UNNEST arrays",
                async || pg::unnest(&pool, rows).await,
                async || pg::reset(&pool).await,
            )
            .await?;
            results.push(
                BenchmarkResult::new(SUITE, "UNNEST arrays", database, timing)
                    .with_param("strategy", "unnest"),
            );
            pg::reset(&pool).await?;

            let timing = measure(
                plan,
                "COPY",
                async || pg::copy(&pool, rows).await,
                async || pg::reset(&pool).await,
            )
            .await?;
            results.push(
                BenchmarkResult::new(SUITE, "COPY", database, timing)
                    .with_param("strategy", "copy"),
            );
            pg::drop_table(&pool).await?;
        }

        let database = "SQLite (memory)";
        println!("\n--- {} ---", database);
        let pool = ctx.sqlite_memory().await?;
        results.extend(lite::run_common(&pool, database, plan, rows).await?);
        lite::drop_table(&pool).await?;

        // WAL with synchronous=FULL syncs on every commit, the closest match
        // to PostgreSQL's default durability
        let database = "SQLite (file)";
        println!("\n--- {} ---", database);
        let pool = ctx
            .sqlite_file(
                "insert_strategies.db",
                SqliteJournalMode::Wal,
                SqliteSynchronous::Full,
                1,
            )
            .await?;
        results.extend(lite::run_common(&pool, database, plan, rows).await?);
        lite::drop_table(&pool).await?;

        Ok(results)
    }
}
