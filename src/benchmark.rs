use crate::config::BenchmarkConfig;
use crate::data_generator::{DataGenerator, ProductRecord, UserRecord};
use crate::database::Database;
use crate::measure::{measure, no_reset};
use crate::result::BenchmarkResult;
use anyhow::Result;

/// Runs the standard suites (`basic`, and `complex` when enabled) against one
/// database.
pub struct BenchmarkRunner {
    config: BenchmarkConfig,
}

impl BenchmarkRunner {
    pub fn new(config: BenchmarkConfig) -> Self {
        Self { config }
    }

    /// Runs every suite, then drops the benchmark tables whether or not the
    /// run succeeded.
    pub async fn run_all(&self, db: &dyn Database) -> Result<Vec<BenchmarkResult>> {
        let outcome = self.run_suites(db).await;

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

    async fn run_suites(&self, db: &dyn Database) -> Result<Vec<BenchmarkResult>> {
        let mut results = Vec::new();

        // Drop anything an earlier, interrupted run left behind
        println!("Setting up database...");
        self.drop_tables(db).await?;
        db.setup().await?;

        results.extend(self.run_basic(db).await?);

        if self.config.enable_complex_queries {
            println!("\nRUNNING COMPLEX QUERY BENCHMARKS...");
            results.extend(self.run_complex(db).await?);
        }

        Ok(results)
    }

    /// Recreates the basic table empty, optionally refilled with
    /// `insert_count` rows whose ids start at 1.
    async fn reset_basic(&self, db: &dyn Database, refill: bool) -> Result<()> {
        db.teardown().await?;
        db.setup().await?;
        if refill {
            db.insert_batch_sized(self.config.insert_count, self.config.insert_batch_size)
                .await?;
        }
        Ok(())
    }

    async fn run_basic(&self, db: &dyn Database) -> Result<Vec<BenchmarkResult>> {
        const SUITE: &str = "basic";
        let config = &self.config;
        let plan = config.plan();
        let name = db.name();
        let mut results = Vec::new();

        // Each run inserts into an empty table
        let timing = measure(
            plan,
            "INSERT (batched)",
            async || {
                db.insert_batch_sized(config.insert_count, config.insert_batch_size)
                    .await?;
                Ok(config.insert_count)
            },
            async || self.reset_basic(db, false).await,
        )
        .await?;
        results.push(BenchmarkResult::new(
            SUITE,
            "INSERT (batched)",
            name,
            timing,
        ));

        let timing = measure(plan, "SELECT ALL", async || db.select_all().await, no_reset).await?;
        results.push(BenchmarkResult::new(SUITE, "SELECT ALL", name, timing));

        let range_end = config.select_range_size() as i32;
        let timing = measure(
            plan,
            "SELECT RANGE",
            async || db.select_range(0, range_end).await,
            no_reset,
        )
        .await?;
        results.push(BenchmarkResult::new(SUITE, "SELECT RANGE", name, timing));

        // The statement is idempotent, so every run touches the same rows and
        // does the same work without a reset
        let timing = measure(
            plan,
            "UPDATE",
            async || db.update_batch(config.update_batch_size).await,
            no_reset,
        )
        .await?;
        results.push(BenchmarkResult::new(SUITE, "UPDATE", name, timing));

        // Rebuild the table between runs so the ids start from 1 again and
        // every run deletes the same rows
        let timing = measure(
            plan,
            "DELETE",
            async || db.delete_batch(config.delete_batch_size).await,
            async || self.reset_basic(db, true).await,
        )
        .await?;
        results.push(BenchmarkResult::new(SUITE, "DELETE", name, timing));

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

    async fn run_complex(&self, db: &dyn Database) -> Result<Vec<BenchmarkResult>> {
        const SUITE: &str = "complex";
        let config = &self.config;
        let plan = config.plan();
        let name = db.name();
        let mut results = Vec::new();

        println!("Setting up complex schema...");
        db.setup_complex().await?;

        println!("Generating test data...");
        let mut data_gen = DataGenerator::new();
        let users = data_gen.generate_users(config.user_count);
        let products = data_gen.generate_products(config.product_count);
        let orders = data_gen.generate_orders(
            config.order_count,
            config.user_count as i32,
            config.product_count as i32,
        );

        // Each insert step resets between runs so that every run inserts into
        // an empty table, and the tables end up holding exactly one copy of
        // the data with ids starting at 1 (the orders rely on that).
        let timing = measure(
            plan,
            "INSERT Users",
            async || {
                db.insert_users(&users).await?;
                Ok(users.len())
            },
            async || self.reset_complex(db, None, None).await,
        )
        .await?;
        results.push(BenchmarkResult::new(SUITE, "INSERT Users", name, timing));

        let timing = measure(
            plan,
            "INSERT Products",
            async || {
                db.insert_products(&products).await?;
                Ok(products.len())
            },
            async || self.reset_complex(db, Some(&users), None).await,
        )
        .await?;
        results.push(BenchmarkResult::new(SUITE, "INSERT Products", name, timing));

        let timing = measure(
            plan,
            "INSERT Orders",
            async || {
                db.insert_orders(&orders).await?;
                Ok(orders.len())
            },
            async || self.reset_complex(db, Some(&users), Some(&products)).await,
        )
        .await?;
        results.push(BenchmarkResult::new(SUITE, "INSERT Orders", name, timing));

        let timing = measure(
            plan,
            "AGGREGATE",
            async || db.aggregate_query().await,
            no_reset,
        )
        .await?;
        results.push(BenchmarkResult::new(SUITE, "AGGREGATE", name, timing));

        let timing = measure(plan, "JOIN", async || db.join_query().await, no_reset).await?;
        results.push(BenchmarkResult::new(SUITE, "JOIN", name, timing));

        let timing = measure(
            plan,
            "ANALYTICS",
            async || db.analytics_query().await,
            no_reset,
        )
        .await?;
        results.push(BenchmarkResult::new(SUITE, "ANALYTICS", name, timing));

        Ok(results)
    }
}
