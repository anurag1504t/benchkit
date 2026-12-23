use crate::benchmark::BenchmarkResult;
use colored::*;

pub struct Reporter;

impl Reporter {
    pub fn print_results(results: &[BenchmarkResult]) {
        if results.is_empty() {
            return;
        }

        println!("\n{}", "=".repeat(140).bright_blue());
        println!("{}", "BENCHMARK RESULTS".bright_green().bold());
        println!("{}", "=".repeat(140).bright_blue());

        let db_name = &results[0].database;
        println!(
            "\n{}: {} iterations per operation\n",
            "Database".bold(),
            db_name.yellow()
        );

        println!(
            "{:<20} {:<10} {:<12} {:<12} {:<12} {:<12} {:<12} {:<12} {:<12}",
            "Operation".bold(),
            "Records".bold(),
            "Mean (ms)".bold(),
            "Median (ms)".bold(),
            "Min (ms)".bold(),
            "Max (ms)".bold(),
            "P95 (ms)".bold(),
            "P99 (ms)".bold(),
            "StdDev (ms)".bold()
        );
        println!("{}", "-".repeat(140));

        for result in results {
            println!(
                "{:<20} {:<10} {:<12.2} {:<12.2} {:<12.2} {:<12.2} {:<12.2} {:<12.2} {:<12.2}",
                result.operation.cyan(),
                result.records_processed,
                result.statistics.mean,
                result.statistics.median,
                result.statistics.min,
                result.statistics.max,
                result.statistics.p95,
                result.statistics.p99,
                result.statistics.std_dev,
            );
        }

        println!("{}", "=".repeat(140).bright_blue());
        println!("\n{}", "THROUGHPUT (records/second)".bright_green().bold());
        println!("{}", "-".repeat(140));

        for result in results {
            if result.throughput > 0.0 {
                println!(
                    "{:<20} {:<20.2} records/sec",
                    result.operation.cyan(),
                    result.throughput
                );
            }
        }

        println!("{}", "=".repeat(140).bright_blue());
    }

    pub fn print_comparison(
        postgres_results: &[BenchmarkResult],
        sqlite_results: &[BenchmarkResult],
    ) {
        println!("\n{}", "=".repeat(120).bright_magenta());
        println!(
            "{}",
            "PERFORMANCE COMPARISON (Mean Times)".bright_green().bold()
        );
        println!("{}", "=".repeat(120).bright_magenta());

        println!(
            "\n{:<20} {:<15} {:<15} {:<15} {:<30}",
            "Operation".bold(),
            "PostgreSQL".bold(),
            "SQLite".bold(),
            "Difference".bold(),
            "Winner".bold()
        );
        println!("{}", "-".repeat(120));

        for pg_result in postgres_results {
            // Pair results by operation name, not by position
            let Some(sqlite_result) = sqlite_results
                .iter()
                .find(|r| r.operation == pg_result.operation)
            else {
                continue;
            };

            let pg_mean = pg_result.statistics.mean;
            let sqlite_mean = sqlite_result.statistics.mean;

            let (faster, speedup) = if pg_mean < sqlite_mean {
                ("PostgreSQL".green(), sqlite_mean / pg_mean)
            } else {
                ("SQLite".green(), pg_mean / sqlite_mean)
            };

            let diff = (pg_mean - sqlite_mean).abs() / pg_mean.min(sqlite_mean) * 100.0;

            println!(
                "{:<20} {:<15.2} {:<15.2} {:<15} {:<30}",
                pg_result.operation.cyan(),
                pg_mean,
                sqlite_mean,
                format!("{:.1}%", diff),
                format!("{} ({:.2}x faster)", faster, speedup)
            );
        }

        println!("{}", "=".repeat(120).bright_magenta());
    }

    pub fn print_detailed_comparison(
        results_by_db: &std::collections::BTreeMap<String, Vec<BenchmarkResult>>,
    ) {
        println!("\n{}", "=".repeat(140).bright_magenta());
        println!(
            "{}",
            "DETAILED PERFORMANCE COMPARISON".bright_green().bold()
        );
        println!("{}", "=".repeat(140).bright_magenta());

        // Get all unique operations
        let mut operations = std::collections::HashSet::new();
        for results in results_by_db.values() {
            for result in results {
                operations.insert(result.operation.clone());
            }
        }

        let mut operations: Vec<_> = operations.into_iter().collect();
        operations.sort();

        for operation in &operations {
            println!("\n{}", format!("Operation: {}", operation).yellow().bold());
            println!("{}", "-".repeat(140));

            println!(
                "{:<15} {:<12} {:<12} {:<12} {:<12} {:<12} {:<12}",
                "Database".bold(),
                "Mean (ms)".bold(),
                "Median (ms)".bold(),
                "Min (ms)".bold(),
                "Max (ms)".bold(),
                "P95 (ms)".bold(),
                "P99 (ms)".bold()
            );

            for (db_name, results) in results_by_db {
                if let Some(result) = results.iter().find(|r| &r.operation == operation) {
                    println!(
                        "{:<15} {:<12.2} {:<12.2} {:<12.2} {:<12.2} {:<12.2} {:<12.2}",
                        db_name.yellow(),
                        result.statistics.mean,
                        result.statistics.median,
                        result.statistics.min,
                        result.statistics.max,
                        result.statistics.p95,
                        result.statistics.p99,
                    );
                }
            }
        }

        println!("\n{}", "=".repeat(140).bright_magenta());
    }

    pub fn export_json(results: &[BenchmarkResult]) -> String {
        serde_json::to_string_pretty(results).unwrap_or_else(|_| "{}".to_string())
    }

    pub fn export_csv(results: &[BenchmarkResult]) -> String {
        let mut csv = String::from(
            "Database,Operation,Iterations,Records,Mean_ms,Median_ms,Min_ms,Max_ms,P95_ms,P99_ms,StdDev_ms,Throughput_rec_per_sec\n",
        );

        for result in results {
            csv.push_str(&format!(
                "{},{},{},{},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2}\n",
                result.database,
                result.operation,
                result.iterations,
                result.records_processed,
                result.statistics.mean,
                result.statistics.median,
                result.statistics.min,
                result.statistics.max,
                result.statistics.p95,
                result.statistics.p99,
                result.statistics.std_dev,
                result.throughput,
            ));
        }

        csv
    }
}
