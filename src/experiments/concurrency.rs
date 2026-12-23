//! What happens when several clients work at once? Splits a fixed number of
//! operations across 1 to 16 concurrent clients and times how long the whole
//! batch takes, for three read/write mixes. SQLite allows one writer at a
//! time; PostgreSQL does not have that limit.

use super::{Ctx, Experiment};
use crate::measure::{Plan, measure, no_reset};
use crate::result::BenchmarkResult;
use anyhow::Result;
use async_trait::async_trait;
use sqlx::sqlite::{SqliteJournalMode, SqliteSynchronous};

pub struct Concurrency;

const SUITE: &str = "concurrency";
const CLIENTS: [usize; 5] = [1, 2, 4, 8, 16];
const MAX_CLIENTS: u32 = 16;

/// (name, every n-th operation is a write; 0 means never)
const MIXES: [(&str, usize); 3] = [("read-only", 0), ("read-mostly", 10), ("write-only", 1)];

macro_rules! concurrency {
    ($db:ty, $int:ty, $create:literal, $fill:literal, $select:literal, $update:literal) => {
        pub async fn load(pool: &sqlx::Pool<$db>, rows: usize) -> Result<()> {
            drop_table(pool).await?;
            sqlx::query($create).execute(pool).await?;
            sqlx::query($fill).bind(rows as i64).execute(pool).await?;
            Ok(())
        }

        pub async fn drop_table(pool: &sqlx::Pool<$db>) -> Result<()> {
            sqlx::query("DROP TABLE IF EXISTS benchkit_exp_concurrency")
                .execute(pool)
                .await?;
            Ok(())
        }

        /// One client: `ops` single-row operations on its own sequence of
        /// ids. Every statement is its own transaction.
        async fn client(
            pool: sqlx::Pool<$db>,
            client: usize,
            ops: usize,
            rows: usize,
            write_every: usize,
        ) -> Result<usize> {
            for i in 0..ops {
                let id = ((client * 104_729 + i * 7_919) % rows + 1) as $int;
                if write_every != 0 && i % write_every == 0 {
                    sqlx::query($update).bind(id).execute(&pool).await?;
                } else {
                    let _row: ($int, String, $int) =
                        sqlx::query_as($select).bind(id).fetch_one(&pool).await?;
                }
            }
            Ok(ops)
        }

        /// Runs `total_ops` operations split evenly across `clients` tasks
        /// and waits for all of them.
        async fn run_clients(
            pool: &sqlx::Pool<$db>,
            clients: usize,
            total_ops: usize,
            rows: usize,
            write_every: usize,
        ) -> Result<usize> {
            let per_client = total_ops / clients;
            let handles: Vec<_> = (0..clients)
                .map(|c| tokio::spawn(client(pool.clone(), c, per_client, rows, write_every)))
                .collect();

            let mut done = 0;
            for handle in handles {
                done += handle.await??;
            }
            Ok(done)
        }

        pub async fn run(
            pool: &sqlx::Pool<$db>,
            database: &str,
            plan: Plan,
            rows: usize,
            total_ops: usize,
        ) -> Result<Vec<BenchmarkResult>> {
            let mut results = Vec::new();
            println!("\n--- {} ---", database);
            load(pool, rows).await?;

            for (mix, write_every) in MIXES {
                for clients in CLIENTS {
                    let label = format!("{} @ {} clients", mix, clients);
                    let timing = measure(
                        plan,
                        &label,
                        async || run_clients(pool, clients, total_ops, rows, write_every).await,
                        no_reset,
                    )
                    .await?;
                    results.push(
                        BenchmarkResult::new(SUITE, &label, database, timing)
                            .with_param("mix", mix)
                            .with_param("_metric", "throughput")
                            .on_axis("clients", clients, mix),
                    );
                }
            }

            drop_table(pool).await?;
            Ok(results)
        }
    };
}

mod pg {
    use super::*;

    concurrency!(
        sqlx::Postgres,
        i32,
        "CREATE TABLE benchkit_exp_concurrency (
            id SERIAL PRIMARY KEY,
            name VARCHAR(255) NOT NULL,
            value INTEGER NOT NULL
        )",
        "INSERT INTO benchkit_exp_concurrency (name, value)
         SELECT 'Record ' || g, g FROM generate_series(0::bigint, $1 - 1) AS g",
        "SELECT id, name, value FROM benchkit_exp_concurrency WHERE id = $1",
        "UPDATE benchkit_exp_concurrency SET value = value + 1 WHERE id = $1"
    );
}

mod lite {
    use super::*;

    concurrency!(
        sqlx::Sqlite,
        i64,
        "CREATE TABLE benchkit_exp_concurrency (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            value INTEGER NOT NULL
        )",
        "WITH RECURSIVE seq(g) AS (
            SELECT 0 UNION ALL SELECT g + 1 FROM seq WHERE g < ?1 - 1
         )
         INSERT INTO benchkit_exp_concurrency (name, value)
         SELECT 'Record ' || g, g FROM seq",
        "SELECT id, name, value FROM benchkit_exp_concurrency WHERE id = ?",
        "UPDATE benchkit_exp_concurrency SET value = value + 1 WHERE id = ?"
    );
}

#[async_trait(?Send)]
impl Experiment for Concurrency {
    fn name(&self) -> &'static str {
        SUITE
    }

    fn description(&self) -> &'static str {
        "A fixed batch of operations split across 1 to 16 concurrent clients"
    }

    async fn run(&self, ctx: &Ctx) -> Result<Vec<BenchmarkResult>> {
        let plan = ctx.plan();
        let rows = ctx.config.insert_count;
        // Divisible by every client count, so each run does the same work
        let total_ops = (rows * 2).next_multiple_of(16);
        let mut results = Vec::new();

        if let Some(pool) = ctx.postgres(MAX_CLIENTS).await? {
            results.extend(pg::run(&pool, "PostgreSQL", plan, rows, total_ops).await?);
        }

        // WAL lets readers run alongside the single writer, and
        // synchronous=NORMAL is the usual setting to pair with it
        let pool = ctx
            .sqlite_file(
                "concurrency.db",
                SqliteJournalMode::Wal,
                SqliteSynchronous::Normal,
                MAX_CLIENTS,
            )
            .await?;
        results.extend(lite::run(&pool, "SQLite (file)", plan, rows, total_ops).await?);

        Ok(results)
    }
}
