mod benchmark;
mod config;
mod data_generator;
mod database;
mod postgres;
mod report;
mod sqlite;
mod statistics;

use anyhow::Result;
use benchmark::BenchmarkRunner;
use colored::*;
use config::BenchmarkConfig;
use report::Reporter;
use std::collections::BTreeMap;

#[tokio::main]
async fn main() -> Result<()> {
    println!("{}", "=".repeat(80));
    println!("              DATABASE BENCHMARK TOOL");
    println!("{}\n", "=".repeat(80));

    // Load configuration from environment
    let config = BenchmarkConfig::from_env();
    config.print();

    let runner = BenchmarkRunner::new(config.clone());
    // Ordered map, so console and export output is in the same order every run
    let mut all_results = BTreeMap::new();

    // Run PostgreSQL benchmark if configured
    if let Some(postgres_url) = &config.postgres_url {
        println!("{}\n", "POSTGRESQL BENCHMARK".bright_green().bold());
        println!("{}", "=".repeat(80));

        match postgres::PostgresDb::new(postgres_url).await {
            Ok(postgres_db) => {
                let postgres_results = runner.run_all(&postgres_db).await?;
                Reporter::print_results(&postgres_results);
                all_results.insert("PostgreSQL".to_string(), postgres_results);
            }
            Err(e) => {
                eprintln!("Failed to connect to PostgreSQL: {}", e);
                eprintln!("Skipping PostgreSQL benchmark.\n");
            }
        }
    } else {
        println!("PostgreSQL URL not configured (set POSTGRES_URL environment variable)");
        println!("Skipping PostgreSQL benchmark.\n");
    }

    // Run SQLite benchmark
    println!("\n{}\n", "SQLITE BENCHMARK".bright_green().bold());
    println!("{}", "=".repeat(80));

    let sqlite_db = sqlite::SqliteDb::new(&config.sqlite_url).await?;
    let sqlite_results = runner.run_all(&sqlite_db).await?;
    Reporter::print_results(&sqlite_results);
    all_results.insert("SQLite".to_string(), sqlite_results);

    // Print comparisons if we have multiple databases
    if all_results.len() > 1 {
        // Simple comparison (for PostgreSQL vs SQLite)
        if let (Some(pg_results), Some(sqlite_results)) =
            (all_results.get("PostgreSQL"), all_results.get("SQLite"))
        {
            Reporter::print_comparison(pg_results, sqlite_results);
        }

        // Detailed comparison across all databases
        Reporter::print_detailed_comparison(&all_results);
    }

    // Export results
    let all_results_flat: Vec<_> = all_results
        .values()
        .flat_map(|v| v.iter())
        .cloned()
        .collect();

    // Export JSON
    let json = Reporter::export_json(&all_results_flat);
    if std::fs::write("benchmark_results.json", json).is_ok() {
        println!(
            "\n{} benchmark_results.json",
            "✓ Results exported to:".green()
        );
    }

    // Export CSV
    let csv = Reporter::export_csv(&all_results_flat);
    if std::fs::write("benchmark_results.csv", csv).is_ok() {
        println!("{} benchmark_results.csv", "✓ Results exported to:".green());
    }

    println!(
        "\n{}",
        "Benchmark completed successfully!".bright_green().bold()
    );

    Ok(())
}
