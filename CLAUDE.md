# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

A Rust CLI that runs the same set of timed operations against PostgreSQL and SQLite and compares them. Async Rust on Tokio, SQLx runtime query API (`sqlx::query` / `sqlx::query_as`, no compile-time macros, so no `DATABASE_URL` is needed to build). Edition 2024, so it needs Rust 1.85+.

## Commands

```bash
cargo run --release              # SQLite in-memory only; always --release for real numbers
cargo build --release
cargo test                       # one unit test, in statistics.rs; needs no database
cargo test test_statistics       # run a single test by name
cargo clippy
cargo fmt
```

Configuration is by environment variable only. Nothing loads a `.env` file (there is no dotenv crate); `.env.example` is documentation. Pass variables inline:

```bash
POSTGRES_URL="postgres://postgres:postgres@localhost/benchmark" cargo run --release

ITERATIONS=10 INSERT_COUNT=10000 ENABLE_COMPLEX_QUERIES=true \
USER_COUNT=5000 PRODUCT_COUNT=2000 ORDER_COUNT=10000 cargo run --release
```

The full variable list and defaults are in `src/config.rs` (`BenchmarkConfig::from_env`) and the README table. An unparseable value silently falls back to the default. `select_range_size` is not configurable: it is always `INSERT_COUNT / 10`.

For an on-disk SQLite database, the file must already exist or the URL must ask for it to be created: `SQLITE_URL='sqlite:./benchmark.db?mode=rwc'`. A plain `sqlite:./benchmark.db` fails with "unable to open database file" on a fresh checkout.

Every run overwrites `benchmark_results.json` and `benchmark_results.csv` in the current directory.

## Safety: what a run does to the database

- The complex benchmark creates tables named `users`, `products` and `orders` and drops them with `DROP TABLE IF EXISTS ... CASCADE` on Postgres. The basic benchmark does the same with `benchmark_data`. Only point `POSTGRES_URL` at a throwaway database.
- `BenchmarkConfig::print` prints `POSTGRES_URL` in full, password included.
- Teardown runs only on success. Every step uses `?`, so a failure midway leaves the tables behind, and because setup is `CREATE TABLE IF NOT EXISTS`, the next run starts with the leftover rows.

## Architecture

`main.rs` loads `BenchmarkConfig`, builds one `BenchmarkRunner`, and calls `runner.run_all(&db)` once per backend (Postgres only if `POSTGRES_URL` is set and connects; SQLite always). Each call returns `Vec<BenchmarkResult>`; `main` keeps them in a `HashMap<String, Vec<BenchmarkResult>>` keyed by the display name and hands them to `Reporter` for console tables, comparison, JSON and CSV.

- `database.rs`: the `Database` trait. All backend-specific SQL lives behind it; `benchmark.rs` only sees `&dyn Database`.
- `postgres.rs`, `sqlite.rs`: near line-for-line copies that differ in placeholder syntax (`$1` vs `?`), column types, and pool size. A change to one almost always needs the same change in the other.
- `benchmark.rs`: owns the timing loops and the setup/reset between iterations. Operation names are string literals here (`"INSERT (batched)"`, `"JOIN"`, ...) and are the join key for everything in `report.rs`.
- `statistics.rs`: turns `Vec<Duration>` into millisecond stats. Percentiles are nearest-rank and std dev is the population form, so at the default 5 iterations p95 and p99 both equal max.
- `data_generator.rs`: fake users/products/orders for the complex benchmark. Order foreign keys are random ids in `1..=count`, which assumes the parent tables hold exactly `USER_COUNT` and `PRODUCT_COUNT` rows with ids starting at 1.

SQLite uses `max_connections(1)` because each connection to `sqlite::memory:` is a separate empty database; raising it breaks the in-memory default. Postgres has a pool of 10 but all queries run sequentially.

### Adding an operation

1. Add the method to the `Database` trait in `database.rs`.
2. Implement it in both `postgres.rs` and `sqlite.rs`.
3. Add a timing loop in `run_basic_benchmarks` or `run_complex_benchmarks` in `benchmark.rs`, in the same position for every backend.

Console, JSON and CSV output pick the new result up automatically.

### Adding a database

Create a module implementing `Database`, then wire it into `main.rs` by hand: `main` has a separate block per backend, and `Reporter::print_comparison` is hardcoded to the `"PostgreSQL"` and `"SQLite"` keys. MySQL is half-prepared only: the sqlx `mysql` feature is compiled in and `MYSQL_URL` is read into the config and printed, but there is no `mysql.rs` and nothing runs against it.

## What the benchmarks actually measure

The operation labels promise more than the code does. Know this before interpreting or "fixing" numbers:

- **INSERT (batched)** is not batched. `insert_batch_sized` issues one `INSERT` per row with no transaction and no multi-row statement; `INSERT_BATCH_SIZE` only changes how the loop is chunked and has no effect on the SQL. `insert_batch` in the trait is unused.
- **SELECT ALL** and **SELECT RANGE** are `SELECT COUNT(*)`; no rows are fetched.
- **UPDATE** runs on the same `id <= N` rows every iteration, prepending `'Updated: '` each time.
- **DELETE** only deletes rows on the first iteration. It deletes `id <= N`, then re-inserts a full set that gets new, higher ids, so later iterations match nothing. The mean is dominated by no-op deletes.
- **INSERT Products** does not reset between iterations, so the table grows to `ITERATIONS x PRODUCT_COUNT` during that loop. The orders loop resets it afterwards, but only when `ITERATIONS > 1`.
- **AGGREGATE** uses `fetch_one` on a `GROUP BY` query, so it reads only the first group, and it swallows any error with `unwrap_or((0,))`.
- **Throughput** is `records / mean seconds`, but for every SELECT, AGGREGATE, JOIN and ANALYTICS result `records_processed` is set to the iteration count, so those throughput figures and the "Records" column are not meaningful.
- `Reporter::print_comparison` pairs Postgres and SQLite results by position (`zip`), not by operation name. The JSON/CSV export iterates a `HashMap`, so which database comes first varies between runs.
