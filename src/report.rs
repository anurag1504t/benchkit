use crate::result::BenchmarkResult;
use anyhow::{Context, Result};
use colored::*;
use std::path::Path;

pub struct Reporter;

/// Values in the order they first appear, without duplicates.
fn distinct<'a>(values: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut seen = Vec::new();
    for value in values {
        if !seen.contains(&value) {
            seen.push(value);
        }
    }
    seen
}

fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

impl Reporter {
    /// Prints one table per database with the full statistics, then the
    /// throughput of each operation.
    pub fn print_results(results: &[BenchmarkResult]) {
        for database in distinct(results.iter().map(|r| r.database.as_str())) {
            let rows: Vec<_> = results.iter().filter(|r| r.database == database).collect();

            println!("\n{}", "=".repeat(160).bright_blue());
            println!(
                "{} {}",
                "BENCHMARK RESULTS:".bright_green().bold(),
                database.yellow()
            );
            println!("{}", "=".repeat(160).bright_blue());

            println!(
                "{:<40} {:<10} {:<12} {:<12} {:<12} {:<12} {:<12} {:<12} {:<12} {:<14}",
                "Operation".bold(),
                "Records".bold(),
                "Mean (ms)".bold(),
                "Median (ms)".bold(),
                "Min (ms)".bold(),
                "Max (ms)".bold(),
                "P95 (ms)".bold(),
                "P99 (ms)".bold(),
                "StdDev (ms)".bold(),
                "Records/sec".bold()
            );
            println!("{}", "-".repeat(160));

            for result in rows {
                println!(
                    "{:<40} {:<10} {:<12.2} {:<12.2} {:<12.2} {:<12.2} {:<12.2} {:<12.2} {:<12.2} {:<14.0}",
                    result.operation.cyan(),
                    result.records_processed,
                    result.statistics.mean,
                    result.statistics.median,
                    result.statistics.min,
                    result.statistics.max,
                    result.statistics.p95,
                    result.statistics.p99,
                    result.statistics.std_dev,
                    result.throughput,
                );
            }
        }
        println!("{}", "=".repeat(160).bright_blue());
    }

    /// Prints median times side by side for every database that ran, pairing
    /// results by suite and operation name. Does nothing with fewer than two
    /// databases.
    pub fn print_comparison(results: &[BenchmarkResult]) {
        let databases = distinct(results.iter().map(|r| r.database.as_str()));
        if databases.len() < 2 {
            return;
        }
        let width = 40 + 18 * databases.len() + 36;

        println!("\n{}", "=".repeat(width).bright_magenta());
        println!(
            "{}",
            "PERFORMANCE COMPARISON (median ms)".bright_green().bold()
        );
        println!("{}", "=".repeat(width).bright_magenta());

        for suite in distinct(results.iter().map(|r| r.suite.as_str())) {
            let in_suite: Vec<_> = results.iter().filter(|r| r.suite == suite).collect();

            println!("\n{}", format!("Suite: {}", suite).yellow().bold());
            print!("{:<40}", "Operation".bold());
            for database in &databases {
                print!("{:<18}", database.bold());
            }
            println!("{}", "Fastest".bold());
            println!("{}", "-".repeat(width));

            for operation in distinct(in_suite.iter().map(|r| r.operation.as_str())) {
                let medians: Vec<Option<f64>> = databases
                    .iter()
                    .map(|database| {
                        in_suite
                            .iter()
                            .find(|r| r.operation == operation && r.database == *database)
                            .map(|r| r.statistics.median)
                    })
                    .collect();

                print!("{:<40}", operation.cyan());
                for median in &medians {
                    match median {
                        Some(median) => print!("{:<18.3}", median),
                        None => print!("{:<18}", "-"),
                    }
                }

                let mut ranked: Vec<(&str, f64)> = databases
                    .iter()
                    .zip(&medians)
                    .filter_map(|(database, median)| median.map(|median| (*database, median)))
                    .collect();
                ranked.sort_by(|a, b| a.1.total_cmp(&b.1));

                match ranked.as_slice() {
                    [best, next, ..] if best.1 > 0.0 => println!(
                        "{} ({:.2}x faster than {})",
                        best.0.green(),
                        next.1 / best.1,
                        next.0
                    ),
                    _ => println!("-"),
                }
            }
        }

        println!("{}", "=".repeat(width).bright_magenta());
    }

    pub fn export_json(results: &[BenchmarkResult]) -> String {
        serde_json::to_string_pretty(results).unwrap_or_else(|_| "[]".to_string())
    }

    pub fn export_csv(results: &[BenchmarkResult]) -> String {
        let mut csv = String::from(
            "Suite,Database,Operation,Params,Iterations,Records,Mean_ms,Median_ms,Min_ms,Max_ms,P95_ms,P99_ms,StdDev_ms,Throughput_rec_per_sec\n",
        );

        for result in results {
            let params = result
                .params
                .iter()
                .filter(|(key, _)| !key.starts_with('_'))
                .map(|(key, value)| format!("{}={}", key, value))
                .collect::<Vec<_>>()
                .join(";");

            csv.push_str(&format!(
                "{},{},{},{},{},{},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.2}\n",
                csv_field(&result.suite),
                csv_field(&result.database),
                csv_field(&result.operation),
                csv_field(&params),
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

    /// Writes `<stem>.json` and `<stem>.csv` into `dir`, creating it if needed.
    pub fn write_exports(dir: &Path, stem: &str, results: &[BenchmarkResult]) -> Result<()> {
        std::fs::create_dir_all(dir)
            .with_context(|| format!("cannot create output directory {}", dir.display()))?;

        for (extension, contents) in [
            ("json", Self::export_json(results)),
            ("csv", Self::export_csv(results)),
        ] {
            let path = dir.join(format!("{}.{}", stem, extension));
            std::fs::write(&path, contents)
                .with_context(|| format!("cannot write {}", path.display()))?;
            println!("{} {}", "✓ Results exported to:".green(), path.display());
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_fields_are_quoted_when_needed() {
        assert_eq!(csv_field("plain"), "plain");
        assert_eq!(csv_field("a,b"), "\"a,b\"");
        assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
    }
}
