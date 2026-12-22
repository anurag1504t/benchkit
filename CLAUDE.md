# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

A Rust CLI that runs the same set of timed operations against PostgreSQL and SQLite and compares them. Async Rust on Tokio, SQLx runtime query API (`sqlx::query` / `sqlx::query_as`, no compile-time macros, so no `DATABASE_URL` is needed to build). Edition 2024, so it needs Rust 1.85+.

## Commands

```bash
cargo run --release              # SQLite in-memory only; always --release for real numbers
cargo build --release
cargo test                       # unit tests in statistics.rs and config.rs; need no database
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

The full variable list and defaults are in `src/config.rs` (`BenchmarkConfig::from_env`) and the README table. Counts must be whole numbers >= 1; anything else prints a warning to stderr and uses the default. `select_range_size` is not configurable: it is always `INSERT_COUNT / 10`.

`SqliteDb::new` sets `create_if_missing`, so `SQLITE_URL=sqlite:./benchmark.db` works on a fresh checkout.

Every run overwrites `benchmark_results.json` and `benchmark_results.csv` in the current directory.

## Safety: what a run does to the database

The tool drops and recreates tables named `benchmark_data`, `users`, `products` and `orders` (the last three with `DROP TABLE IF EXISTS ... CASCADE` on Postgres). `run_all` drops them before the run, to clear leftovers from an interrupted one, and again afterwards whether or not the run succeeded. Only point `POSTGRES_URL` at a throwaway database.

To test the Postgres backend without a local server, start a temporary container and stop it afterwards:

```bash
docker run -d --rm --name benchkit-test-pg -e POSTGRES_PASSWORD=postgres \
  -e POSTGRES_DB=benchmark -p 55432:5432 postgres:16-alpine
POSTGRES_URL=postgres://postgres:postgres@localhost:55432/benchmark \
  ENABLE_COMPLEX_QUERIES=true cargo run --release
docker stop benchkit-test-pg
```

Connection URLs are printed through `config::redact_url`, which masks the password; use it for any new place a URL is shown.

## Architecture

`main.rs` loads `BenchmarkConfig`, builds one `BenchmarkRunner`, and calls `runner.run_all(&db)` once per backend (Postgres only if `POSTGRES_URL` is set and connects; SQLite always). Each call returns `Vec<BenchmarkResult>`; `main` keeps them in a `BTreeMap<String, Vec<BenchmarkResult>>` keyed by the display name (ordered, so output and exports are in the same order every run) and hands them to `Reporter` for console tables, comparison, JSON and CSV.

- `database.rs`: the `Database` trait. All backend-specific SQL lives behind it; `benchmark.rs` only sees `&dyn Database`.
- `postgres.rs`, `sqlite.rs`: near line-for-line copies that differ in placeholder syntax (`$1` vs `?`), column and decoded integer types (`i32` vs `i64`), and pool size. A change to one almost always needs the same change in the other.
- `benchmark.rs`: owns the timing loops and the reset between iterations (`reset_basic`, `reset_complex`). Every query method returns the number of rows it wrote, changed or fetched, and that count becomes `records_processed`, which throughput is derived from. Operation names are string literals here (`"INSERT (batched)"`, `"JOIN"`, ...) and are the join key for everything in `report.rs`.
- `statistics.rs`: turns `Vec<Duration>` into millisecond stats. Percentiles are nearest-rank and std dev is the population form, so at the default 5 iterations p95 and p99 both equal max.
- `data_generator.rs`: fake users/products/orders for the complex benchmark, generated from a fixed seed so every backend and every run gets identical data (use `fake_with_rng(&mut self.rng)`, never plain `.fake()`). Order foreign keys are random ids in `1..=count`, which assumes the parent tables hold exactly `USER_COUNT` and `PRODUCT_COUNT` rows with ids starting at 1.

SQLite uses `max_connections(1)` with idle timeout and max lifetime disabled, because each connection to `sqlite::memory:` is a separate empty database; a second or recycled connection would see no tables. Postgres has a pool of 10 but all queries run sequentially.

### Adding an operation

1. Add the method to the `Database` trait in `database.rs`.
2. Implement it in both `postgres.rs` and `sqlite.rs`.
3. Add a timing loop in `run_basic_benchmarks` or `run_complex_benchmarks` in `benchmark.rs`. If the operation changes table contents, reset between iterations so each one does the same work and later benchmarks see the expected rows.

Console, JSON and CSV output pick the new result up automatically.

### Adding a database

Create a module implementing `Database`, add its sqlx feature in `Cargo.toml` and its URL to `BenchmarkConfig`, then wire it into `main.rs` by hand: `main` has a separate block per backend, and `Reporter::print_comparison` is a two-way table hardcoded to the `"PostgreSQL"` and `"SQLite"` keys (`print_detailed_comparison` handles any number).

## Invariants the benchmarks rely on

These were all bugs once; keep them true when changing `benchmark.rs` or a backend.

- **Same work every iteration.** Insert loops start each iteration from an empty table. UPDATE is idempotent (`description` is derived from `name`). DELETE rebuilds the table between iterations, because `id <= N` only matches while ids start at 1; re-inserting without dropping the table gives new, higher ids and later iterations would delete nothing.
- **Ids start at 1 and tables hold exactly one copy of the data** when the query benchmarks run. Order foreign keys are generated as random ids in `1..=USER_COUNT` / `1..=PRODUCT_COUNT`.
- **Queries fetch rows**, they do not `COUNT(*)`. The row count must be identical across backends for the same config; a mismatch means the data or the SQL has diverged.
- **`INSERT (batched)`** is a multi-row `INSERT` per batch via `sqlx::QueryBuilder::push_values`, capped at `MAX_ROWS_PER_INSERT` to stay under the bind parameter limits. The complex inserts (`insert_users` etc.) are deliberately single-row statements; the README documents the difference.
- **Results are paired by operation name**, never by position.
