# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

benchkit: a Rust CLI that runs the same timed workloads against PostgreSQL and SQLite and compares them. There are two kinds of workload: the **standard suites** (`basic`, `complex`), written once against a `Database` trait, and **experiments**, each a focused measurement that talks to the drivers directly. Async Rust on Tokio, SQLx runtime query API (no compile-time macros, so no `DATABASE_URL` is needed to build). Edition 2024 and async closures, so it needs Rust 1.85+.

## Commands

```bash
cargo run --release                                  # standard suites, SQLite in memory only
cargo run --release -- --complex --iterations 10     # flags; every flag is also an env var
cargo run --release -- list                          # list experiments
cargo run --release -- experiment insert-strategies  # run one; or `experiment --all`
cargo run --release -- --help

cargo test                                   # SQLite only
cargo test sqlite_suites                     # a single test by name
cargo clippy --all-targets -- -D warnings    # CI fails on warnings
cargo fmt                                    # CI runs `cargo fmt --check`
```

Configuration lives in `src/config.rs` as a clap struct: each setting is a `--flag` with an `env = "NAME"` fallback, marked `global = true` so it works before or after a subcommand. Nothing loads a `.env` file; `.env.example` is documentation. Invalid values are a hard error.

## Testing against PostgreSQL

Tests that need PostgreSQL run only when `POSTGRES_URL` is set, and skip otherwise. They share tables, so run them single-threaded.

Other projects on this machine run their own Postgres containers on fixed ports (55432 has been taken before). Let Docker pick a free port and read it back, and check the container actually started before using the URL:

```bash
docker run -d --rm --name benchkit-test-pg -e POSTGRES_PASSWORD=postgres \
  -e POSTGRES_DB=benchmark -p 127.0.0.1::5432 postgres:16-alpine
PORT=$(docker port benchkit-test-pg 5432/tcp | cut -d: -f2)
POSTGRES_URL=postgres://postgres:postgres@localhost:$PORT/benchmark \
  cargo test -- --test-threads=1
docker stop benchkit-test-pg
```

Never point `POSTGRES_URL` at a container this project did not start.

## Where to get trustworthy numbers

Local timings are only as good as the machine is idle; this laptop is often running several other builds. Use local runs to check correctness (row counts, no errors) and the **Benchmark** workflow (`.github/workflows/benchmark.yml`) for numbers that go into the README or a write-up. It runs on `workflow_dispatch` and on any push to a `bench/**` branch, and uploads `results/` as an artifact:

```bash
git push origin HEAD:bench/some-label
gh run watch
gh run download --name benchmark-results --dir /path/outside/the/repo
```

### Findings document

`docs/findings.md` and the "What it found" section of the README quote figures from `docs/results/<commit>/`, the downloaded artifact of a Benchmark run. `scripts/findings.py` computes every figure from those files and writes both the Markdown and the HTML fragment used as the report's `--intro`. To refresh the findings, download a new run into `docs/results/<short commit>/`, rerun the script, read its printed ledger, and update the five README bullets by hand from that ledger. Never edit a figure in `docs/findings.md` directly, and check that the prose around each figure is still true: the script recomputes numbers, not conclusions.

## Safety: what a run does to the database

Every table the tool touches is prefixed `benchkit_` (`benchkit_data`, `benchkit_users`, `benchkit_products`, `benchkit_orders`, and `benchkit_exp_*` for experiments). The suites drop them before a run, to clear leftovers from an interrupted one, and again afterwards whether or not the run succeeded. Keep the prefix on any new table.

Connection URLs are printed through `config::redact_url`, which masks the password; use it anywhere a URL is shown.

## Architecture

`main.rs` parses `Cli` and dispatches to `run_suites` or `run_experiments`. Both produce a flat `Vec<BenchmarkResult>` in run order and hand it to `Reporter` (`report.rs`) for console tables, the comparison, and JSON/CSV export. The crate is a library (`lib.rs`) plus a thin binary so that `tests/suites.rs` can drive everything end to end.

- `measure.rs`: `measure(plan, label, op, between)` is the only timing loop. It runs warm-ups, then timed iterations, calling the untimed `between` step after every run but the last. `op` returns the number of rows it wrote, changed or fetched; if two timed runs return different counts, `measure` fails, because they did not do the same work.
- `result.rs`: `BenchmarkResult` has `suite`, `operation`, `database`, free-form `params` (use `with_param` for anything that distinguishes a variant, numeric where possible so it can be charted), records per run, statistics and throughput.
- `database.rs`, `postgres.rs`, `sqlite.rs`: the `Database` trait and its two implementations, used only by the standard suites. The implementations are near line-for-line copies that differ in placeholder syntax (`$1` vs `?`), column and decoded integer types (`i32` vs `i64`) and pool size; a change to one almost always needs the same change in the other.
- `benchmark.rs`: `BenchmarkRunner` runs the `basic` and `complex` suites through `measure`, with `reset_basic` / `reset_complex` as the `between` steps.
- `experiments/`: see below.
- `statistics.rs`: millisecond stats. Percentiles are nearest-rank and std dev is the population form, so at 5 iterations p95 and p99 both equal max.
- `data_generator.rs`: seeded fake data, identical for every backend and every run (use `fake_with_rng(&mut self.rng)`, never plain `.fake()`).
- `html_report.rs` + `report_template.html`: `benchkit report` embeds the results as JSON in the template (`include_str!`), and plain JavaScript in the template draws everything. A suite whose results all carry `_axis` and `_series` params (set by `BenchmarkResult::on_axis`) becomes small line charts, one panel per series; `_metric = throughput` charts records per second instead of time. Any other suite becomes a dot plot on a log axis. Colours are assigned per database name in order of first appearance, from an eight-slot palette validated for colour-blind separation; only the first three slots are safe together in these chart types, so keep the number of distinct database labels at three or fewer. To change the charts, edit the template and preview it without recompiling:

  ```bash
  cargo run -- report path/to/*.json --out /tmp/preview.html
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" --headless=new \
    --window-size=1100,3000 --screenshot=/tmp/preview.png file:///tmp/preview.html
  ```
- `report.rs`: all output pairs results by `(suite, operation, database)` name, never by position, and works for any number of databases.

The suites' SQLite pool uses `max_connections(1)` with idle timeout and max lifetime disabled, because each connection to `sqlite::memory:` is a separate empty database; a second or recycled connection would see no tables.

### Adding an experiment

1. Create `src/experiments/<name>.rs` with a unit struct implementing `Experiment` (`name`, `description`, `run`). Copy the shape of `insert_strategies.rs`.
2. Register it in `experiments::all()` in `experiments/mod.rs`, and add a row to the Experiments table in the README.
3. Open connections through `Ctx` (`postgres(max_connections)`, `sqlite_memory()`, `sqlite_file(name, journal_mode, synchronous, max_connections)`), not from URLs directly. `ctx.postgres` returns `None` when PostgreSQL is not configured: skip it, and still run the SQLite parts.
4. Own your tables: prefix them `benchkit_exp_`, and drop them before returning.
5. Time everything through `measure`, and give every result `suite = self.name()`, a readable `operation`, a `database` label from the fixed set `"PostgreSQL"`, `"SQLite (memory)"`, `"SQLite (file)"`, and `params` for the variant.

When the same strategy runs on both drivers, write it once in a `macro_rules!` taking the sqlx driver type and the driver-specific SQL as literals (see `common_strategies!`); generic functions over `sqlx::Database` need unreadable bounds. `QueryBuilder` emits the right placeholders for either driver.

`tests/suites.rs::experiments_run_and_label_their_results` runs every registered experiment with a small config and checks those rules, so a new experiment is covered without a new test. Keep experiments fast at small `--insert-count`.

### Adding an operation to a standard suite

1. Add the method to the `Database` trait; have it return the rows it processed.
2. Implement it in both `postgres.rs` and `sqlite.rs`.
3. Add a `measure` call in `run_basic` or `run_complex`. If the operation changes table contents, pass a `between` step that restores them.
4. Add the expected row count to `sqlite_suites_process_the_expected_rows`.

### Adding a database

Create a module implementing `Database`, add its sqlx feature in `Cargo.toml` and its URL to `BenchmarkConfig`, and push it onto the `databases` list in `run_suites`. The reporter needs no change. Experiments are per-driver, so each one needs its own support added.

## Invariants the benchmarks rely on

These were all bugs once; keep them true.

- **Same work every iteration.** Insert steps start each run from an empty table. UPDATE is idempotent (`description` is derived from `name`). DELETE rebuilds the table between runs, because `id <= N` only matches while ids start at 1. `measure` enforces equal row counts, but it cannot see work that differs while the count stays the same.
- **Ids start at 1 and tables hold exactly one copy of the data** when the query benchmarks run. Order foreign keys are generated as random ids in `1..=USER_COUNT` / `1..=PRODUCT_COUNT`.
- **Queries fetch rows**, they do not `COUNT(*)`. Row counts must be identical across backends for the same config; `postgres_processes_the_same_rows_as_sqlite` checks this.
- **`INSERT (batched)`** is a multi-row `INSERT` per batch, capped at `MAX_ROWS_PER_INSERT` to stay under the bind parameter limits. The complex inserts are deliberately single-row statements; the README documents the difference.
