# benchkit

A small Rust CLI that runs the same set of timed operations against PostgreSQL and SQLite and reports the results side by side.

It is a learning project, not a rigorous benchmark. Read [What the benchmarks measure](#what-the-benchmarks-measure) before drawing conclusions from the numbers.

## Features

- Basic operations on a single table: batched insert, full fetch, range fetch, update, delete
- Optional multi-table workload (users, products, orders) with join, aggregation and analytics queries
- Each operation runs several times; reports mean, median, min, max, p95, p99 and standard deviation
- Colour-coded terminal tables, plus JSON and CSV export

## Prerequisites

- Rust 1.85 or newer (the crate uses edition 2024)
- PostgreSQL, optional. Without it only SQLite runs. SQLite itself is bundled.

## Quick start

Run with defaults (SQLite in memory only):

```bash
cargo run --release
```

Compare against PostgreSQL:

```bash
createdb benchmark
POSTGRES_URL="postgres://postgres:postgres@localhost/benchmark" cargo run --release
```

> **Use a throwaway database.** The tool drops and recreates tables named `benchmark_data`, `users`, `products` and `orders`, the last three with `DROP TABLE ... CASCADE`, at the start and again at the end of a run.

Change the workload:

```bash
ITERATIONS=10 INSERT_COUNT=10000 cargo run --release
```

Add the multi-table workload:

```bash
ENABLE_COMPLEX_QUERIES=true USER_COUNT=5000 PRODUCT_COUNT=2000 ORDER_COUNT=10000 \
cargo run --release
```

Use an on-disk SQLite database (the file is created if it does not exist):

```bash
SQLITE_URL=sqlite:./benchmark.db cargo run --release
```

## Configuration

All settings are environment variables. The tool does not read a `.env` file; `.env.example` only documents the variables. Counts must be whole numbers of 1 or more; anything else prints a warning and uses the default.

| Variable | Description | Default |
|----------|-------------|---------|
| `ITERATIONS` | Times each operation is run | 5 |
| `INSERT_COUNT` | Rows inserted into the basic table | 1000 |
| `INSERT_BATCH_SIZE` | Rows per multi-row `INSERT` statement (capped at 10000) | 100 |
| `UPDATE_BATCH_SIZE` | Rows updated (`id <= N`) | 50 |
| `DELETE_BATCH_SIZE` | Rows deleted (`id <= N`) | 50 |
| `ENABLE_COMPLEX_QUERIES` | Run the multi-table workload (`true` or `1`) | false |
| `USER_COUNT` | Users in the multi-table workload | 1000 |
| `PRODUCT_COUNT` | Products in the multi-table workload | 500 |
| `ORDER_COUNT` | Orders in the multi-table workload | 2000 |
| `POSTGRES_URL` | PostgreSQL connection string | unset (Postgres skipped) |
| `SQLITE_URL` | SQLite connection string | `sqlite::memory:` |

The range query always covers `INSERT_COUNT / 10` rows.

## Output

- Terminal: a results table per database, then a comparison when both ran
- `benchmark_results.json` and `benchmark_results.csv` in the current directory, overwritten on every run

Times are in milliseconds.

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

Both databases are loaded with identical data: the multi-table workload is generated from a fixed seed, so it is also the same on every run.

Things to keep in mind when reading the numbers:

- The comparison is not like for like. SQLite runs in-process, by default in memory. PostgreSQL is a separate server reached over a socket, so every statement is a round trip and every write is a durable commit. That, not query execution, is most of the gap on the small write operations, and it is why the single-row `INSERT Users` step is so much slower than the batched insert.
- All statements run one at a time on a single connection. Nothing here measures concurrency.
- The tables are small and have no indexes beyond the primary keys.
- Percentiles use nearest rank. With the default 5 iterations, p95 and p99 both equal the maximum.
- There is no warm-up run, so the first iteration often includes cache effects.

## Example results

One local run with `ENABLE_COMPLEX_QUERIES=true` and otherwise default settings: SQLite in memory, PostgreSQL 16 in a Docker container on the same laptop. Mean times in milliseconds:

| Operation | Records | PostgreSQL | SQLite |
|-----------|--------:|-----------:|-------:|
| INSERT (batched) | 1000 | 12.65 | 0.61 |
| SELECT ALL | 1000 | 1.17 | 1.07 |
| SELECT RANGE | 100 | 0.54 | 0.11 |
| UPDATE | 50 | 0.72 | 0.03 |
| DELETE | 50 | 0.66 | 0.05 |
| INSERT Users | 1000 | 314.23 | 31.86 |
| INSERT Products | 500 | 174.26 | 16.01 |
| INSERT Orders | 2000 | 696.17 | 63.43 |
| AGGREGATE | 6 | 0.63 | 0.11 |
| JOIN | 1707 | 1.29 | 2.44 |
| ANALYTICS | 867 | 1.68 | 2.57 |

These illustrate the output, with the caveats above. They are not a statement about which database is faster.

## Project layout

- `src/database.rs`: the `Database` trait every backend implements
- `src/postgres.rs`, `src/sqlite.rs`: the two backends
- `src/benchmark.rs`: timing loops and setup between iterations
- `src/statistics.rs`: summary statistics
- `src/data_generator.rs`: fake data for the multi-table workload
- `src/config.rs`: environment variable parsing
- `src/report.rs`: terminal tables, JSON and CSV export
- `src/main.rs`: entry point

To add an operation, add a method to the `Database` trait, implement it in both backends, and add a timing loop in `benchmark.rs`.

## Development

```bash
cargo test
cargo clippy
cargo fmt
```

## License

MIT. See [LICENSE](LICENSE).
