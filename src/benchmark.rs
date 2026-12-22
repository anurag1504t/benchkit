use std::time::{Duration, Instant};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use crate::database::Database;
use crate::config::BenchmarkConfig;
use crate::statistics::Statistics;
use crate::data_generator::DataGenerator;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkResult {
    pub operation: String,
    pub database: String,
    pub iterations: usize,
    pub records_processed: usize,
    pub statistics: Statistics,
    pub throughput: f64, // average records per second
}

impl BenchmarkResult {
    pub fn new(
        operation: String,
        database: String,
        durations: Vec<Duration>,
        records: usize,
    ) -> Self {
        let iterations = durations.len();
        let stats = Statistics::from_durations(durations);
        let throughput = if stats.mean > 0.0 {
            records as f64 / (stats.mean / 1000.0)
        } else {
            0.0
        };

        Self {
            operation,
            database,
            iterations,
            records_processed: records,
            statistics: stats,
            throughput,
        }
    }
}

pub struct BenchmarkRunner {
    config: BenchmarkConfig,
}

impl BenchmarkRunner {
    pub fn new(config: BenchmarkConfig) -> Self {
        Self { config }
    }

    pub async fn run_all(&self, db: &dyn Database) -> Result<Vec<BenchmarkResult>> {
        let mut results = Vec::new();

        println!("Setting up database...");
        db.setup().await?;

        // Basic benchmarks
        results.extend(self.run_basic_benchmarks(db).await?);

        // Complex benchmarks if enabled
        if self.config.enable_complex_queries {
            println!("\n{}", "Running complex query benchmarks...".to_uppercase());
            results.extend(self.run_complex_benchmarks(db).await?);
        }

        // Cleanup
        println!("Cleaning up...");
        db.teardown().await?;

        Ok(results)
    }

    async fn run_basic_benchmarks(&self, db: &dyn Database) -> Result<Vec<BenchmarkResult>> {
        let mut results = Vec::new();

        // Insert benchmark (with batch sizing)
        println!("Running INSERT benchmark ({} iterations)...", self.config.iterations);
        let mut durations = Vec::new();
        for i in 0..self.config.iterations {
            print!("  Iteration {}/{}...", i + 1, self.config.iterations);
            let start = Instant::now();
            db.insert_batch_sized(self.config.insert_count, self.config.insert_batch_size).await?;
            durations.push(start.elapsed());
            println!(" {:.2}ms", durations.last().unwrap().as_secs_f64() * 1000.0);

            // Clean up for next iteration (except last one)
            if i < self.config.iterations - 1 {
                db.teardown().await?;
                db.setup().await?;
            }
        }
        results.push(BenchmarkResult::new(
            "INSERT (batched)".to_string(),
            db.name().to_string(),
            durations,
            self.config.insert_count,
        ));

        // Select all benchmark
        println!("Running SELECT ALL benchmark ({} iterations)...", self.config.iterations);
        let mut durations = Vec::new();
        for i in 0..self.config.iterations {
            print!("  Iteration {}/{}...", i + 1, self.config.iterations);
            let start = Instant::now();
            let count = db.select_all().await?;
            durations.push(start.elapsed());
            println!(" {:.2}ms (count: {})", durations.last().unwrap().as_secs_f64() * 1000.0, count);
        }
        results.push(BenchmarkResult::new(
            "SELECT ALL".to_string(),
            db.name().to_string(),
            durations.clone(),
            durations.len(),
        ));

        // Select range benchmark
        println!("Running SELECT RANGE benchmark ({} iterations)...", self.config.iterations);
        let mut durations = Vec::new();
        for i in 0..self.config.iterations {
            print!("  Iteration {}/{}...", i + 1, self.config.iterations);
            let start = Instant::now();
            let count = db.select_range(0, self.config.select_range_size as i32).await?;
            durations.push(start.elapsed());
            println!(" {:.2}ms (count: {})", durations.last().unwrap().as_secs_f64() * 1000.0, count);
        }
        results.push(BenchmarkResult::new(
            "SELECT RANGE".to_string(),
            db.name().to_string(),
            durations.clone(),
            durations.len(),
        ));

        // Update benchmark
        println!("Running UPDATE benchmark ({} iterations)...", self.config.iterations);
        let mut durations = Vec::new();
        for i in 0..self.config.iterations {
            print!("  Iteration {}/{}...", i + 1, self.config.iterations);
            let start = Instant::now();
            db.update_batch(self.config.update_batch_size).await?;
            durations.push(start.elapsed());
            println!(" {:.2}ms", durations.last().unwrap().as_secs_f64() * 1000.0);
        }
        results.push(BenchmarkResult::new(
            "UPDATE".to_string(),
            db.name().to_string(),
            durations,
            self.config.update_batch_size,
        ));

        // Delete benchmark
        println!("Running DELETE benchmark ({} iterations)...", self.config.iterations);
        let mut durations = Vec::new();
        for i in 0..self.config.iterations {
            print!("  Iteration {}/{}...", i + 1, self.config.iterations);
            let start = Instant::now();
            db.delete_batch(self.config.delete_batch_size).await?;
            durations.push(start.elapsed());
            println!(" {:.2}ms", durations.last().unwrap().as_secs_f64() * 1000.0);

            // Re-insert data for next iteration (except last one)
            if i < self.config.iterations - 1 {
                db.insert_batch_sized(self.config.insert_count, self.config.insert_batch_size).await?;
            }
        }
        results.push(BenchmarkResult::new(
            "DELETE".to_string(),
            db.name().to_string(),
            durations,
            self.config.delete_batch_size,
        ));

        Ok(results)
    }

    async fn run_complex_benchmarks(&self, db: &dyn Database) -> Result<Vec<BenchmarkResult>> {
        let mut results = Vec::new();
        let mut data_gen = DataGenerator::new();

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

        // Insert complex data
        println!("Inserting users ({} iterations)...", self.config.iterations);
        let mut durations = Vec::new();
        for i in 0..self.config.iterations {
            print!("  Iteration {}/{}...", i + 1, self.config.iterations);
            let start = Instant::now();
            db.insert_users(&users).await?;
            durations.push(start.elapsed());
            println!(" {:.2}ms", durations.last().unwrap().as_secs_f64() * 1000.0);

            if i < self.config.iterations - 1 {
                db.teardown_complex().await?;
                db.setup_complex().await?;
            }
        }
        results.push(BenchmarkResult::new(
            "INSERT Users".to_string(),
            db.name().to_string(),
            durations,
            self.config.user_count,
        ));

        println!("Inserting products ({} iterations)...", self.config.iterations);
        let mut durations = Vec::new();
        for i in 0..self.config.iterations {
            print!("  Iteration {}/{}...", i + 1, self.config.iterations);
            let start = Instant::now();
            db.insert_products(&products).await?;
            durations.push(start.elapsed());
            println!(" {:.2}ms", durations.last().unwrap().as_secs_f64() * 1000.0);
        }
        results.push(BenchmarkResult::new(
            "INSERT Products".to_string(),
            db.name().to_string(),
            durations,
            self.config.product_count,
        ));

        println!("Inserting orders ({} iterations)...", self.config.iterations);
        let mut durations = Vec::new();
        for i in 0..self.config.iterations {
            print!("  Iteration {}/{}...", i + 1, self.config.iterations);
            let start = Instant::now();
            db.insert_orders(&orders).await?;
            durations.push(start.elapsed());
            println!(" {:.2}ms", durations.last().unwrap().as_secs_f64() * 1000.0);

            if i < self.config.iterations - 1 {
                db.teardown_complex().await?;
                db.setup_complex().await?;
                db.insert_users(&users).await?;
                db.insert_products(&products).await?;
            }
        }
        results.push(BenchmarkResult::new(
            "INSERT Orders".to_string(),
            db.name().to_string(),
            durations,
            self.config.order_count,
        ));

        // Aggregation query
        println!("Running AGGREGATION query ({} iterations)...", self.config.iterations);
        let mut durations = Vec::new();
        for i in 0..self.config.iterations {
            print!("  Iteration {}/{}...", i + 1, self.config.iterations);
            let start = Instant::now();
            let count = db.aggregate_query().await?;
            durations.push(start.elapsed());
            println!(" {:.2}ms (result: {})", durations.last().unwrap().as_secs_f64() * 1000.0, count);
        }
        results.push(BenchmarkResult::new(
            "AGGREGATE".to_string(),
            db.name().to_string(),
            durations.clone(),
            durations.len(),
        ));

        // Join query
        println!("Running JOIN query ({} iterations)...", self.config.iterations);
        let mut durations = Vec::new();
        for i in 0..self.config.iterations {
            print!("  Iteration {}/{}...", i + 1, self.config.iterations);
            let start = Instant::now();
            let count = db.join_query().await?;
            durations.push(start.elapsed());
            println!(" {:.2}ms (result: {})", durations.last().unwrap().as_secs_f64() * 1000.0, count);
        }
        results.push(BenchmarkResult::new(
            "JOIN".to_string(),
            db.name().to_string(),
            durations.clone(),
            durations.len(),
        ));

        // Analytics query
        println!("Running ANALYTICS query ({} iterations)...", self.config.iterations);
        let mut durations = Vec::new();
        for i in 0..self.config.iterations {
            print!("  Iteration {}/{}...", i + 1, self.config.iterations);
            let start = Instant::now();
            let count = db.analytics_query().await?;
            durations.push(start.elapsed());
            println!(" {:.2}ms (result: {})", durations.last().unwrap().as_secs_f64() * 1000.0, count);
        }
        results.push(BenchmarkResult::new(
            "ANALYTICS".to_string(),
            db.name().to_string(),
            durations.clone(),
            durations.len(),
        ));

        println!("Cleaning up complex schema...");
        db.teardown_complex().await?;

        Ok(results)
    }
}
