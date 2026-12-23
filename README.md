# benchkit

A small Rust CLI that runs the same set of timed operations against PostgreSQL and SQLite and reports the results side by side.

It is a learning project, not a rigorous benchmark. Read [What the benchmarks measure](#what-the-benchmarks-measure) before drawing conclusions from the numbers.

## What it found

From one run on a 4-core GitHub Actions runner, medians of 10 timed runs. The full write-up, with caveats, is in [docs/findings.md](docs/findings.md); the raw results are in [docs/results](docs/results).

- **How you write matters more than which database you use.** Loading 10,000 rows into PostgreSQL took 4.36 s one statement at a time and 15.8 ms with `COPY`. On-disk SQLite went from 2.27 s to 8.97 ms with 1,000-row statements.
- **Most of a small PostgreSQL statement is the round trip.** A primary-key lookup cost 310 µs and a durable single-row commit 487 µs. An in-process SQLite commit in WAL mode cost 101 to 283 µs depending on the sync setting.
- **An index is worth two orders of magnitude; the engine is not.** A 100-row range scan over a million rows took 48.6 ms (PostgreSQL) and 46.8 ms (SQLite) without an index, and 0.602 ms and 0.425 ms with one.
- **PostgreSQL wins when a query returns many rows.** Fetching 10,000 rows took 6.28 ms against SQLite's 29.3 ms, and a three-table join 1.95 ms against 6.15 ms.
- **SQLite writes do not scale with clients.** From 1 to 16 clients PostgreSQL write throughput rose 3.1x and SQLite's 1.2x. SQLite was still ahead at 16 clients on this machine, so this run does not show where they cross.

## Features

- **Standard suites** on both databases: batched insert, full fetch, range fetch, update, delete, and an optional multi-table suite with join, aggregation and analytics queries
- **Experiments** that answer one question each, for example how much the insert strategy matters
- Warm-up runs, then several timed runs per operation; reports mean, median, min, max, p95, p99 and standard deviation
- Colour-coded terminal tables, JSON and CSV export, and a self-contained HTML report with charts
- A GitHub Actions workflow that runs everything on a clean machine

## Prerequisites

- Rust 1.85 or newer (the crate uses edition 2024)
- PostgreSQL, optional. Without it only SQLite runs. SQLite itself is bundled.

## Quick start

Run the standard suites with defaults (SQLite in memory only):

```bash
cargo run --release
```

Compare against PostgreSQL:

```bash
createdb benchmark
cargo run --release -- --postgres-url postgres://postgres:postgres@localhost/benchmark
```

> **Use a throwaway database.** The tool drops and recreates tables whose names start with `benchkit_`, at the start and again at the end of a run.

Change the workload, and add the multi-table suite:

```bash
cargo run --release -- --iterations 10 --insert-count 10000
cargo run --release -- --complex --user-count 5000 --product-count 2000 --order-count 10000
```

Use an on-disk SQLite database (the file is created if it does not exist):

```bash
cargo run --release -- --sqlite-url sqlite:./benchmark.db
```

Run experiments:

```bash
cargo run --release -- list
cargo run --release -- experiment insert-strategies
cargo run --release -- experiment --all
```

Turn the results into an HTML report:

```bash
cargo run --release -- report --out report.html
```

## Configuration

Every setting is a command-line flag and an environment variable; the flag wins. `benchkit --help` lists them all. The tool does not read a `.env` file; `.env.example` only documents the variables. An invalid value is an error, not a silent default.

| Flag | Variable | Description | Default |
|------|----------|-------------|---------|
| `--iterations` | `ITERATIONS` | Timed runs per operation | 5 |
| `--warmup` | `WARMUP` | Untimed runs before the timed ones | 1 |
| `--insert-count` | `INSERT_COUNT` | Rows inserted into the basic table | 1000 |
| `--insert-batch-size` | `INSERT_BATCH_SIZE` | Rows per multi-row `INSERT` statement (capped at 10000) | 100 |
| `--update-batch-size` | `UPDATE_BATCH_SIZE` | Rows updated (`id <= N`) | 50 |
| `--delete-batch-size` | `DELETE_BATCH_SIZE` | Rows deleted (`id <= N`) | 50 |
| `--complex` | `ENABLE_COMPLEX_QUERIES` | Run the multi-table suite | off |
| `--user-count` | `USER_COUNT` | Users in the multi-table suite | 1000 |
| `--product-count` | `PRODUCT_COUNT` | Products in the multi-table suite | 500 |
| `--order-count` | `ORDER_COUNT` | Orders in the multi-table suite | 2000 |
| `--postgres-url` | `POSTGRES_URL` | PostgreSQL connection string | unset (Postgres skipped) |
| `--sqlite-url` | `SQLITE_URL` | SQLite connection string for the standard suites | `sqlite::memory:` |
| `--output-dir` | `OUTPUT_DIR` | Where the result files are written | `.` |

The range query always covers a tenth of the basic table.

## Output

- Terminal: a results table per database, then a side-by-side comparison of median times when more than one ran
- `benchmark_results.json` and `.csv` for the standard suites, `experiment_results.json` and `.csv` for experiments, in the output directory and overwritten on every run

Each result carries its suite, operation, database, any parameters (such as `batch_size`), the number of records one run processed, the statistics in milliseconds, and throughput in records per second.

### HTML report

`benchkit report` reads the JSON result files (by default the two in the output directory; or name any number of files) and writes one HTML file with no external dependencies. Suites are drawn as dot plots on a log scale, with whiskers from the fastest to the slowest run. Experiments that vary one number, such as table size or client count, are drawn as small line charts. Every chart has a table of its figures, hover and keyboard tooltips, and light and dark themes.

| Flag | Description |
|------|-------------|
| `--out` | Output file (default `report.html`) |
| `--title` | Report title |
| `--machine` | Text file describing the machine, shown at the bottom |
| `--intro` | File with an HTML fragment to place above the charts, for commentary |

## What the benchmarks measure

| Label | What runs | "Records" |
|-------|-----------|-----------|
| `INSERT (batched)` | Multi-row `INSERT` statements of `INSERT_BATCH_SIZE` rows into an empty table, each statement its own transaction | rows inserted |
| `SELECT ALL` | Fetches every row of the table | rows fetched |
| `SELECT RANGE` | Fetches the rows in a range of an unindexed column (a tenth of the table) | rows fetched |
| `UPDATE` | One statement updating `id <= UPDATE_BATCH_SIZE`; the same rows and the same work every iteration | rows updated |
| `DELETE` | One statement deleting `id <= DELETE_BATCH_SIZE`; the table is rebuilt between iterations | rows deleted |
| `INSERT Users` / `Products` / `Orders` | One single-row `INSERT` per record into an empty table, each its own transaction | rows inserted |
| `AGGREGATE` | Count and sum of products per category | groups fetched |
| `JOIN` | Orders joined to users and products with a filter on each | rows fetched |
| `ANALYTICS` | Per-user order count, total spend and average product price | rows fetched |

Throughput is records divided by the mean time.

Results name the database and where it stored its data: `PostgreSQL`, `SQLite (memory)` or `SQLite (file)`.

Both databases are loaded with identical data: the multi-table workload is generated from a fixed seed, so it is also the same on every run.

Things to keep in mind when reading the numbers:

- The comparison is not like for like. SQLite runs in-process, by default in memory. PostgreSQL is a separate server reached over a socket, so every statement is a round trip and every write is a durable commit. That, not query execution, is most of the gap on the small write operations, and it is why the single-row `INSERT Users` step is so much slower than the batched insert.
- All statements run one at a time on a single connection. Nothing here measures concurrency.
- The tables are small and have no indexes beyond the primary keys.
- Percentiles use nearest rank. With the default 5 iterations, p95 and p99 both equal the maximum.
- Timings depend on what else the machine is doing. For numbers worth quoting, use the Benchmark workflow or an otherwise idle machine.

## Experiments

| Name | Question |
|------|----------|
| `insert-strategies` | How much does the way rows are inserted matter? Compares one statement per row, the same inside a single transaction, multi-row statements of 10, 100 and 1000 rows, and on PostgreSQL `UNNEST` arrays and `COPY`. SQLite is measured both in memory and on disk (WAL, `synchronous=FULL`). |

| `durability` | What does a durable commit cost? Inserts one row per transaction under each setting: PostgreSQL with `synchronous_commit` on and off and with an unlogged table; SQLite in memory and on disk with every combination of `journal_mode` (DELETE, WAL) and `synchronous` (OFF, NORMAL, FULL). Capped at 1000 rows. |
| `scaling` | How do queries slow down as a table grows 100x, and what does an index buy? Times primary-key lookups, a full-table sum, a 100-row range scan and a top-10 query on tables of 1x, 10x and 100x `--insert-count` rows, before and after indexing the filtered column. |
| `concurrency` | What happens when several clients work at once? Splits a fixed batch of single-row operations across 1, 2, 4, 8 and 16 clients, for read-only, read-mostly (one write in ten) and write-only mixes. SQLite runs on disk in WAL mode. |

Experiments use `--iterations`, `--warmup` and `--insert-count`, create their own tables (prefixed `benchkit_exp_`) and remove them afterwards. On-disk SQLite databases live in a temporary directory that is deleted after the run.

## Running on a clean machine

The **Benchmark** workflow (`.github/workflows/benchmark.yml`) runs the suites and every experiment on a GitHub Actions runner against a PostgreSQL 16 service, and uploads the JSON and CSV results, the HTML report and a description of the machine. Start it from the Actions tab, or push a branch named `bench/<anything>`.

## Project layout

- `src/database.rs`: the `Database` trait the standard suites run against
- `src/postgres.rs`, `src/sqlite.rs`: the two backends
- `src/benchmark.rs`: the standard suites
- `src/measure.rs`: the timing loop every measurement goes through
- `src/experiments/`: one file per experiment, registered in `mod.rs`
- `src/result.rs`, `src/statistics.rs`: result records and summary statistics
- `src/data_generator.rs`: seeded fake data for the multi-table suite
- `src/config.rs`: command-line and environment configuration
- `src/report.rs`: terminal tables, JSON and CSV export
- `src/html_report.rs`, `src/report_template.html`: the HTML report
- `src/main.rs`: entry point; `tests/suites.rs`: end-to-end tests

## Development

```bash
cargo test                # SQLite only
cargo clippy --all-targets -- -D warnings
cargo fmt
```

Set `POSTGRES_URL` to a throwaway database to include the PostgreSQL tests, and add `-- --test-threads=1` because they share tables. CI does this on every pull request.

## License

MIT. See [LICENSE](LICENSE).
