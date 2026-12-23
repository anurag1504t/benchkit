//! How do queries slow down as a table grows, and what does an index buy?
//! Loads tables of three sizes and times the same queries on each, before
//! and after indexing the filtered column.

use super::{Ctx, Experiment};
use crate::measure::{Plan, measure, no_reset};
use crate::result::BenchmarkResult;
use anyhow::Result;
use async_trait::async_trait;
use sqlx::sqlite::{SqliteJournalMode, SqliteSynchronous};

pub struct Scaling;

const SUITE: &str = "scaling";
const LOOKUPS: usize = 100;
const RANGE: i64 = 100;

/// The whole experiment for one sqlx driver. `$int` is the Rust type the
/// driver decodes an integer column to; `$fill` loads `$1`/`?1` rows
/// server-side, with `value` a permutation of `0..rows` so that the rows a
/// range scan wants are scattered through the table.
macro_rules! scaling {
    ($db:ty, $int:ty, $create:literal, $fill:literal, $by_id:literal, $range:literal) => {
        type Row = ($int, String, $int, Option<String>);

        async fn load(pool: &sqlx::Pool<$db>, rows: usize) -> Result<()> {
            drop_table(pool).await?;
            sqlx::query($create).execute(pool).await?;
            sqlx::query($fill).bind(rows as i64).execute(pool).await?;
            Ok(())
        }

        pub async fn drop_table(pool: &sqlx::Pool<$db>) -> Result<()> {
            sqlx::query("DROP TABLE IF EXISTS benchkit_exp_scaling")
                .execute(pool)
                .await?;
            Ok(())
        }

        async fn point_lookups(pool: &sqlx::Pool<$db>, rows: usize) -> Result<usize> {
            let mut found = 0;
            for k in 0..LOOKUPS {
                let id = (k * 7919 % rows + 1) as $int;
                let _row: Row = sqlx::query_as($by_id).bind(id).fetch_one(pool).await?;
                found += 1;
            }
            Ok(found)
        }

        async fn range_scan(pool: &sqlx::Pool<$db>) -> Result<usize> {
            let rows: Vec<Row> = sqlx::query_as($range)
                .bind(0 as $int)
                .bind(RANGE as $int)
                .fetch_all(pool)
                .await?;
            Ok(rows.len())
        }

        async fn top_ten(pool: &sqlx::Pool<$db>) -> Result<usize> {
            let rows: Vec<Row> = sqlx::query_as(
                "SELECT id, name, value, description FROM benchkit_exp_scaling
                 ORDER BY value DESC LIMIT 10",
            )
            .fetch_all(pool)
            .await?;
            Ok(rows.len())
        }

        /// Reads every row; reports the table size as the records processed.
        async fn sum_all(pool: &sqlx::Pool<$db>, rows: usize) -> Result<usize> {
            let _sum: (Option<i64>,) =
                sqlx::query_as("SELECT CAST(SUM(value) AS BIGINT) FROM benchkit_exp_scaling")
                    .fetch_one(pool)
                    .await?;
            Ok(rows)
        }

        pub async fn run(
            pool: &sqlx::Pool<$db>,
            database: &str,
            plan: Plan,
            sizes: &[usize],
        ) -> Result<Vec<BenchmarkResult>> {
            let mut results = Vec::new();

            for &rows in sizes {
                println!("\nLoading {} rows into {}...", rows, database);
                load(pool, rows).await?;

                let mut record = |series: &str, indexed: bool, timing| {
                    let label = format!("{} @ {} rows", series, rows);
                    results.push(
                        BenchmarkResult::new(SUITE, &label, database, timing)
                            .with_param("indexed", indexed)
                            .on_axis("rows", rows, series),
                    );
                };

                let label = format!("point lookup x{}", LOOKUPS);
                let timing = measure(
                    plan,
                    &label,
                    async || point_lookups(pool, rows).await,
                    no_reset,
                )
                .await?;
                record(&label, true, timing);

                let timing = measure(
                    plan,
                    "sum over all rows",
                    async || sum_all(pool, rows).await,
                    no_reset,
                )
                .await?;
                record("sum over all rows", false, timing);

                let timing = measure(
                    plan,
                    "range scan (no index)",
                    async || range_scan(pool).await,
                    no_reset,
                )
                .await?;
                record("range scan (no index)", false, timing);

                let timing = measure(
                    plan,
                    "top 10 (no index)",
                    async || top_ten(pool).await,
                    no_reset,
                )
                .await?;
                record("top 10 (no index)", false, timing);

                sqlx::query(
                    "CREATE INDEX benchkit_exp_scaling_value ON benchkit_exp_scaling (value)",
                )
                .execute(pool)
                .await?;
                sqlx::query("ANALYZE").execute(pool).await?;

                let timing = measure(
                    plan,
                    "range scan (indexed)",
                    async || range_scan(pool).await,
                    no_reset,
                )
                .await?;
                record("range scan (indexed)", true, timing);

                let timing = measure(
                    plan,
                    "top 10 (indexed)",
                    async || top_ten(pool).await,
                    no_reset,
                )
                .await?;
                record("top 10 (indexed)", true, timing);
            }

            drop_table(pool).await?;
            Ok(results)
        }
    };
}

mod pg {
    use super::*;

    scaling!(
        sqlx::Postgres,
        i32,
        "CREATE TABLE benchkit_exp_scaling (
            id SERIAL PRIMARY KEY,
            name VARCHAR(255) NOT NULL,
            value INTEGER NOT NULL,
            description TEXT
        )",
        "INSERT INTO benchkit_exp_scaling (name, value, description)
         SELECT 'Record ' || g, (g * 7919) % $1, 'Description for record ' || g
         FROM generate_series(0::bigint, $1 - 1) AS g",
        "SELECT id, name, value, description FROM benchkit_exp_scaling WHERE id = $1",
        "SELECT id, name, value, description FROM benchkit_exp_scaling
         WHERE value >= $1 AND value < $2"
    );
}

mod lite {
    use super::*;

    scaling!(
        sqlx::Sqlite,
        i64,
        "CREATE TABLE benchkit_exp_scaling (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            value INTEGER NOT NULL,
            description TEXT
        )",
        "WITH RECURSIVE seq(g) AS (
            SELECT 0 UNION ALL SELECT g + 1 FROM seq WHERE g < ?1 - 1
         )
         INSERT INTO benchkit_exp_scaling (name, value, description)
         SELECT 'Record ' || g, (g * 7919) % ?1, 'Description for record ' || g FROM seq",
        "SELECT id, name, value, description FROM benchkit_exp_scaling WHERE id = ?",
        "SELECT id, name, value, description FROM benchkit_exp_scaling
         WHERE value >= ? AND value < ?"
    );
}

#[async_trait(?Send)]
impl Experiment for Scaling {
    fn name(&self) -> &'static str {
        SUITE
    }

    fn description(&self) -> &'static str {
        "Query time as a table grows 100x, with and without an index"
    }

    async fn run(&self, ctx: &Ctx) -> Result<Vec<BenchmarkResult>> {
        let plan = ctx.plan();
        let base = ctx.config.insert_count;
        let sizes = [base, base * 10, base * 100];
        let mut results = Vec::new();

        if let Some(pool) = ctx.postgres(1).await? {
            results.extend(pg::run(&pool, "PostgreSQL", plan, &sizes).await?);
        }

        let pool = ctx
            .sqlite_file(
                "scaling.db",
                SqliteJournalMode::Wal,
                SqliteSynchronous::Normal,
                1,
            )
            .await?;
        results.extend(lite::run(&pool, "SQLite (file)", plan, &sizes).await?);

        Ok(results)
    }
}
