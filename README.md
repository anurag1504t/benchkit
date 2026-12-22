# benchkit

A small Rust CLI that runs the same set of timed operations against PostgreSQL and SQLite and reports the results side by side.

It is a learning project, not a rigorous benchmark. Read [What the benchmarks measure](#what-the-benchmarks-measure) before drawing conclusions from the numbers.

## Features

- Basic operations on a single table: insert, count, range count, update, delete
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

> **Use a throwaway database.** The tool creates and drops tables named `benchmark_data`, `users`, `products` and `orders`, the last three with `DROP TABLE ... CASCADE`. It also prints the connection URL, password included, to the terminal.

Change the workload:

```bash
ITERATIONS=10 INSERT_COUNT=10000 cargo run --release
```

Add the multi-table workload:

```bash
ENABLE_COMPLEX_QUERIES=true USER_COUNT=5000 PRODUCT_COUNT=2000 ORDER_COUNT=10000 \
cargo run --release
```

Use an on-disk SQLite database. `?mode=rwc` creates the file if it does not exist; without it the run fails with "unable to open database file":

```bash
SQLITE_URL='sqlite:./benchmark.db?mode=rwc' cargo run --release
```

## Configuration

All settings are environment variables. The tool does not read a `.env` file; `.env.example` only documents the variables. A value that fails to parse falls back to its default without a warning.

| Variable | Description | Default |
|----------|-------------|---------|
| `ITERATIONS` | Times each operation is run | 5 |
| `INSERT_COUNT` | Rows inserted into the basic table | 1000 |
| `INSERT_BATCH_SIZE` | Loop chunk size for inserts (does not change the SQL, see below) | 100 |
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

The operation names in the output are broader than what the code does today.

| Label | What actually runs |
|-------|--------------------|
| `INSERT (batched)` | One `INSERT` statement per row, each in its own implicit transaction. There are no multi-row inserts and no explicit transaction, so `INSERT_BATCH_SIZE` has no effect on the SQL. |
| `SELECT ALL` | `SELECT COUNT(*)` on the table. No rows are fetched. |
| `SELECT RANGE` | `SELECT COUNT(*)` with a range filter on an unindexed column. |
| `UPDATE` | One statement updating `id <= N`. Every iteration updates the same rows. |
| `DELETE` | One statement deleting `id <= N`. Only the first iteration deletes anything: the rows re-inserted afterwards get new, higher ids, so later iterations match nothing and pull the mean down. |
| `INSERT Users` / `Products` / `Orders` | One `INSERT` per row. The products table is not reset between iterations, so it grows during that step. |
| `AGGREGATE` | A `GROUP BY` count that reads only the first group. |
| `JOIN`, `ANALYTICS` | A three-table join count, and a count over a grouped join subquery. |

Other things to keep in mind:

- The comparison is not like for like. SQLite runs in-process, by default in memory. PostgreSQL is a separate server reached over a socket, and every statement is a round trip plus a durable commit. Most of the gap in the insert numbers is that, not query execution speed.
- Throughput is `records / mean time`. For the count and query operations the "records" value is the iteration count, so their throughput figures and "Records" column carry no meaning.
- Percentiles use nearest rank. With the default 5 iterations, p95 and p99 both equal the maximum.
- There is no warm-up run, and the first iteration often includes connection and cache effects.

## Example results

One local run with default settings, PostgreSQL on localhost and SQLite in memory. Mean times in milliseconds:

| Operation | PostgreSQL | SQLite |
|-----------|-----------:|-------:|
| INSERT (batched), 1000 rows | 767.46 | 36.38 |
| SELECT ALL | 14.25 | 0.05 |
| SELECT RANGE | 9.47 | 0.08 |
| UPDATE, 50 rows | 12.10 | 0.07 |
| DELETE, 50 rows | 1.33 | 0.03 |

These illustrate the output, with all the caveats above. They are not a statement about which database is faster.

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
