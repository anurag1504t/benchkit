use crate::config::BenchmarkConfig;
use crate::data_generator::{DataGenerator, ProductRecord, UserRecord};
use crate::database::Database;
use crate::statistics::Statistics;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkResult {
    pub operation: String,
    pub database: String,
    pub iterations: usize,
    /// Rows written, changed or fetched by one iteration
    pub records_processed: usize,
    pub statistics: Statistics,
    pub throughput: f64, // average records per second
}

impl BenchmarkResult {
    pub fn new(operation: &str, database: &str, durations: Vec<Duration>, records: usize) -> Self {
        let iterations = durations.len();
        let stats = Statistics::from_durations(durations);
        let throughput = if stats.mean > 0.0 {
            records as f64 / (stats.mean / 1000.0)
        } else {
            0.0
        };

        Self {
            operation: operation.to_string(),
            database: database.to_string(),
            iterations,
            records_processed: records,
            statistics: stats,
            throughput,
        }
    }
}

fn ms(duration: &Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

pub struct BenchmarkRunner {
    config: BenchmarkConfig,
}

impl BenchmarkRunner {
    pub fn new(config: BenchmarkConfig) -> Self {
        Self { config }
    }

    /// Runs every benchmark, then drops the benchmark tables whether or not
    /// the run succeeded.
    pub async fn run_all(&self, db: &dyn Database) -> Result<Vec<BenchmarkResult>> {
        let outcome = self.run_benchmarks(db).await;

        println!("Cleaning up...");
        let cleanup = self.drop_tables(db).await;

        let results = outcome?;
        cleanup?;
        Ok(results)
    }

    async fn drop_tables(&self, db: &dyn Database) -> Result<()> {
        db.teardown().await?;
        if self.config.enable_complex_queries {
            db.teardown_complex().await?;
        }
        Ok(())
    }

    async fn run_benchmarks(&self, db: &dyn Database) -> Result<Vec<BenchmarkResult>> {
        let mut results = Vec::new();

        // Drop anything an earlier, interrupted run left behind
        println!("Setting up database...");
        self.drop_tables(db).await?;
        db.setup().await?;

        results.extend(self.run_basic_benchmarks(db).await?);

        if self.config.enable_complex_queries {
            println!("\n{}", "Running complex query benchmarks...".to_uppercase());
            results.extend(self.run_complex_benchmarks(db).await?);
        }

        Ok(results)
    }

    /// Empties the basic table and fills it with `insert_count` rows, ids from 1.
    async fn reset_basic(&self, db: &dyn Database, refill: bool) -> Result<()> {
        db.teardown().await?;
        db.setup().await?;
        if refill {
            db.insert_batch_sized(self.config.insert_count, self.config.insert_batch_size)
                .await?;
        }
        Ok(())
    }

    async fn run_basic_benchmarks(&self, db: &dyn Database) -> Result<Vec<BenchmarkResult>> {
        let mut results = Vec::new();
        let iterations = self.config.iterations;
        let last = iterations - 1;

        // Insert benchmark: each iteration starts from an empty table
        println!("Running INSERT benchmark ({} iterations)...", iterations);
        let mut durations = Vec::new();
        for i in 0..iterations {
            print!("  Iteration {}/{}...", i + 1, iterations);
            let start = Instant::now();
            db.insert_batch_sized(self.config.insert_count, self.config.insert_batch_size)
                .await?;
            durations.push(start.elapsed());
            println!(" {:.2}ms", ms(durations.last().unwrap()));

            if i < last {
                self.reset_basic(db, false).await?;
            }
        }
        results.push(BenchmarkResult::new(
            "INSERT (batched)",
            db.name(),
            durations,
            self.config.insert_count,
        ));

        // Select all benchmark
        println!(
            "Running SELECT ALL benchmark ({} iterations)...",
            iterations
        );
        let mut durations = Vec::new();
        let mut rows = 0;
        for i in 0..iterations {
            print!("  Iteration {}/{}...", i + 1, iterations);
            let start = Instant::now();
            rows = db.select_all().await?;
            durations.push(start.elapsed());
            println!(" {:.2}ms (rows: {})", ms(durations.last().unwrap()), rows);
        }
        results.push(BenchmarkResult::new(
            "SELECT ALL",
            db.name(),
            durations,
            rows,
        ));

        // Select range benchmark
        println!(
            "Running SELECT RANGE benchmark ({} iterations)...",
            iterations
        );
        let mut durations = Vec::new();
        let mut rows = 0;
        for i in 0..iterations {
            print!("  Iteration {}/{}...", i + 1, iterations);
            let start = Instant::now();
            rows = db
                .select_range(0, self.config.select_range_size as i32)
                .await?;
            durations.push(start.elapsed());
            println!(" {:.2}ms (rows: {})", ms(durations.last().unwrap()), rows);
        }
        results.push(BenchmarkResult::new(
            "SELECT RANGE",
            db.name(),
            durations,
            rows,
        ));

        // Update benchmark: the statement is idempotent, so every iteration
        // touches the same rows and does the same work
        println!("Running UPDATE benchmark ({} iterations)...", iterations);
        let mut durations = Vec::new();
        let mut rows = 0;
        for i in 0..iterations {
            print!("  Iteration {}/{}...", i + 1, iterations);
            let start = Instant::now();
            rows = db.update_batch(self.config.update_batch_size).await?;
            durations.push(start.elapsed());
            println!(" {:.2}ms (rows: {})", ms(durations.last().unwrap()), rows);
        }
        results.push(BenchmarkResult::new("UPDATE", db.name(), durations, rows));

        // Delete benchmark: rebuild the table between iterations so the ids
        // start from 1 again and every iteration deletes the same rows
        println!("Running DELETE benchmark ({} iterations)...", iterations);
        let mut durations = Vec::new();
        let mut rows = 0;
        for i in 0..iterations {
            print!("  Iteration {}/{}...", i + 1, iterations);
            let start = Instant::now();
            rows = db.delete_batch(self.config.delete_batch_size).await?;
            durations.push(start.elapsed());
            println!(" {:.2}ms (rows: {})", ms(durations.last().unwrap()), rows);

            if i < last {
                self.reset_basic(db, true).await?;
            }
        }
        results.push(BenchmarkResult::new("DELETE", db.name(), durations, rows));

        Ok(results)
    }

    /// Recreates the complex tables empty, then loads the given parent rows.
    async fn reset_complex(
        &self,
        db: &dyn Database,
        users: Option<&[UserRecord]>,
        products: Option<&[ProductRecord]>,
    ) -> Result<()> {
        db.teardown_complex().await?;
        db.setup_complex().await?;
        if let Some(users) = users {
            db.insert_users(users).await?;
        }
        if let Some(products) = products {
            db.insert_products(products).await?;
        }
        Ok(())
    }

    async fn run_complex_benchmarks(&self, db: &dyn Database) -> Result<Vec<BenchmarkResult>> {
        let mut results = Vec::new();
        let mut data_gen = DataGenerator::new();
        let iterations = self.config.iterations;
        let last = iterations - 1;

        println!("Setting up complex schema...");
        db.setup_complex().await?;

        // Generate test data
        println!("Generating test data...");
        let users = data_gen.generate_users(self.config.user_count);
        let products = data_gen.generate_products(self.config.product_count);
        let orders = data_gen.generate_orders(
            self.config.order_count,
            self.config.user_count as i32,
            self.config.product_count as i32,
        );

        // Each insert loop resets between iterations so that every iteration
        // inserts into an empty table, and the tables end up holding exactly
        // one copy of the data with ids starting at 1 (orders rely on that).
        println!("Inserting users ({} iterations)...", iterations);
        let mut durations = Vec::new();
        for i in 0..iterations {
            print!("  Iteration {}/{}...", i + 1, iterations);
            let start = Instant::now();
            db.insert_users(&users).await?;
            durations.push(start.elapsed());
            println!(" {:.2}ms", ms(durations.last().unwrap()));

            if i < last {
                self.reset_complex(db, None, None).await?;
            }
        }
        results.push(BenchmarkResult::new(
            "INSERT Users",
            db.name(),
            durations,
            self.config.user_count,
        ));

        println!("Inserting products ({} iterations)...", iterations);
        let mut durations = Vec::new();
        for i in 0..iterations {
            print!("  Iteration {}/{}...", i + 1, iterations);
            let start = Instant::now();
            db.insert_products(&products).await?;
            durations.push(start.elapsed());
            println!(" {:.2}ms", ms(durations.last().unwrap()));

            if i < last {
                self.reset_complex(db, Some(&users), None).await?;
            }
        }
        results.push(BenchmarkResult::new(
            "INSERT Products",
            db.name(),
            durations,
            self.config.product_count,
        ));

        println!("Inserting orders ({} iterations)...", iterations);
        let mut durations = Vec::new();
        for i in 0..iterations {
            print!("  Iteration {}/{}...", i + 1, iterations);
            let start = Instant::now();
            db.insert_orders(&orders).await?;
            durations.push(start.elapsed());
            println!(" {:.2}ms", ms(durations.last().unwrap()));

            if i < last {
                self.reset_complex(db, Some(&users), Some(&products))
                    .await?;
            }
        }
        results.push(BenchmarkResult::new(
            "INSERT Orders",
            db.name(),
            durations,
            self.config.order_count,
        ));

        // Aggregation query
        println!("Running AGGREGATION query ({} iterations)...", iterations);
        let mut durations = Vec::new();
        let mut rows = 0;
        for i in 0..iterations {
            print!("  Iteration {}/{}...", i + 1, iterations);
            let start = Instant::now();
            rows = db.aggregate_query().await?;
            durations.push(start.elapsed());
            println!(" {:.2}ms (rows: {})", ms(durations.last().unwrap()), rows);
        }
        results.push(BenchmarkResult::new(
            "AGGREGATE",
            db.name(),
            durations,
            rows,
        ));

        // Join query
        println!("Running JOIN query ({} iterations)...", iterations);
        let mut durations = Vec::new();
        let mut rows = 0;
        for i in 0..iterations {
            print!("  Iteration {}/{}...", i + 1, iterations);
            let start = Instant::now();
            rows = db.join_query().await?;
            durations.push(start.elapsed());
            println!(" {:.2}ms (rows: {})", ms(durations.last().unwrap()), rows);
        }
        results.push(BenchmarkResult::new("JOIN", db.name(), durations, rows));

        // Analytics query
        println!("Running ANALYTICS query ({} iterations)...", iterations);
        let mut durations = Vec::new();
        let mut rows = 0;
        for i in 0..iterations {
            print!("  Iteration {}/{}...", i + 1, iterations);
            let start = Instant::now();
            rows = db.analytics_query().await?;
            durations.push(start.elapsed());
            println!(" {:.2}ms (rows: {})", ms(durations.last().unwrap()), rows);
        }
        results.push(BenchmarkResult::new(
            "ANALYTICS",
            db.name(),
            durations,
            rows,
        ));

        Ok(results)
    }
}
