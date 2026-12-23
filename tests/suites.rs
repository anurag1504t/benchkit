//! End-to-end runs of the suites and experiments against real databases.
//! SQLite tests always run. PostgreSQL tests run only when `POSTGRES_URL` is
//! set, and must point at a throwaway database.

use benchkit::benchmark::BenchmarkRunner;
use benchkit::config::BenchmarkConfig;
use benchkit::experiments::{self, Ctx};
use benchkit::postgres::PostgresDb;
use benchkit::result::BenchmarkResult;
use benchkit::sqlite::SqliteDb;
use std::collections::BTreeMap;

fn small_config() -> BenchmarkConfig {
    BenchmarkConfig {
        iterations: 2,
        warmup: 1,
        insert_count: 200,
        insert_batch_size: 30,
        update_batch_size: 20,
        delete_batch_size: 10,
        enable_complex_queries: true,
        user_count: 40,
        product_count: 20,
        order_count: 80,
        ..BenchmarkConfig::default()
    }
}

fn records(results: &[BenchmarkResult]) -> BTreeMap<String, usize> {
    results
        .iter()
        .map(|r| (r.operation.clone(), r.records_processed))
        .collect()
}

#[tokio::test]
async fn sqlite_suites_process_the_expected_rows() {
    let config = small_config();
    let db = SqliteDb::new("sqlite::memory:").await.unwrap();
    let results = BenchmarkRunner::new(config.clone())
        .run_all(&db)
        .await
        .unwrap();

    let operations: Vec<&str> = results.iter().map(|r| r.operation.as_str()).collect();
    assert_eq!(
        operations,
        [
            "INSERT (batched)",
            "SELECT ALL",
            "SELECT RANGE",
            "UPDATE",
            "DELETE",
            "INSERT Users",
            "INSERT Products",
            "INSERT Orders",
            "AGGREGATE",
            "JOIN",
            "ANALYTICS",
        ]
    );
    assert!(results.iter().all(|r| r.iterations == config.iterations));
    assert!(results.iter().all(|r| r.database == "SQLite (memory)"));

    let records = records(&results);
    assert_eq!(records["INSERT (batched)"], 200);
    assert_eq!(records["SELECT ALL"], 200);
    assert_eq!(records["SELECT RANGE"], 20);
    assert_eq!(records["UPDATE"], 20);
    assert_eq!(records["DELETE"], 10);
    assert_eq!(records["INSERT Users"], 40);
    assert_eq!(records["INSERT Products"], 20);
    assert_eq!(records["INSERT Orders"], 80);
    assert!((1..=6).contains(&records["AGGREGATE"]));
    assert!((1..=80).contains(&records["JOIN"]));
    assert!((1..=40).contains(&records["ANALYTICS"]));
}

#[tokio::test]
async fn sqlite_file_database_is_created() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fresh.db");
    let config = BenchmarkConfig {
        enable_complex_queries: false,
        ..small_config()
    };

    let db = SqliteDb::new(&format!("sqlite:{}", path.display()))
        .await
        .unwrap();
    let results = BenchmarkRunner::new(config).run_all(&db).await.unwrap();

    assert!(path.exists());
    assert!(results.iter().all(|r| r.database == "SQLite (file)"));
}

/// Both databases must be given the same data and return the same rows.
#[tokio::test]
async fn postgres_processes_the_same_rows_as_sqlite() {
    let Ok(url) = std::env::var("POSTGRES_URL") else {
        eprintln!("POSTGRES_URL not set; skipping");
        return;
    };
    let runner = BenchmarkRunner::new(small_config());

    let sqlite = SqliteDb::new("sqlite::memory:").await.unwrap();
    let postgres = PostgresDb::new(&url).await.unwrap();

    let sqlite_results = runner.run_all(&sqlite).await.unwrap();
    let postgres_results = runner.run_all(&postgres).await.unwrap();

    assert_eq!(records(&postgres_results), records(&sqlite_results));
}

/// Every experiment runs on whatever is available, labels its results with
/// its own name, and inserts or returns at least one row per measurement.
#[tokio::test]
async fn experiments_run_and_label_their_results() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx {
        config: BenchmarkConfig {
            postgres_url: std::env::var("POSTGRES_URL").ok(),
            ..small_config()
        },
        work_dir: dir.path().to_path_buf(),
    };

    for experiment in experiments::all() {
        let results = experiment.run(&ctx).await.unwrap();

        assert!(
            !results.is_empty(),
            "{} returned nothing",
            experiment.name()
        );
        for result in &results {
            assert_eq!(result.suite, experiment.name());
            assert_eq!(result.iterations, ctx.config.iterations);
            assert!(result.records_processed > 0, "{}", result.operation);
        }
    }
}
