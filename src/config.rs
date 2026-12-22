use std::env;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkConfig {
    // Database connections
    pub postgres_url: Option<String>,
    pub mysql_url: Option<String>,
    pub sqlite_url: String,

    // Benchmark parameters
    pub iterations: usize,
    pub insert_count: usize,
    pub insert_batch_size: usize,
    pub update_batch_size: usize,
    pub delete_batch_size: usize,
    pub select_range_size: usize,

    // Complex scenarios
    pub enable_complex_queries: bool,
    pub user_count: usize,
    pub product_count: usize,
    pub order_count: usize,
}

impl Default for BenchmarkConfig {
    fn default() -> Self {
        Self {
            postgres_url: None,
            mysql_url: None,
            sqlite_url: "sqlite::memory:".to_string(),
            iterations: 5,
            insert_count: 1000,
            insert_batch_size: 100,
            update_batch_size: 50,
            delete_batch_size: 50,
            select_range_size: 100,
            enable_complex_queries: false,
            user_count: 1000,
            product_count: 500,
            order_count: 2000,
        }
    }
}

impl BenchmarkConfig {
    pub fn from_env() -> Self {
        let mut config = Self::default();

        if let Ok(url) = env::var("POSTGRES_URL") {
            config.postgres_url = Some(url);
        }

        if let Ok(url) = env::var("MYSQL_URL") {
            config.mysql_url = Some(url);
        }

        if let Ok(url) = env::var("SQLITE_URL") {
            config.sqlite_url = url;
        }

        if let Ok(val) = env::var("ITERATIONS") {
            config.iterations = val.parse().unwrap_or(config.iterations);
        }

        if let Ok(val) = env::var("INSERT_COUNT") {
            config.insert_count = val.parse().unwrap_or(config.insert_count);
        }

        if let Ok(val) = env::var("INSERT_BATCH_SIZE") {
            config.insert_batch_size = val.parse().unwrap_or(config.insert_batch_size);
        }

        if let Ok(val) = env::var("UPDATE_BATCH_SIZE") {
            config.update_batch_size = val.parse().unwrap_or(config.update_batch_size);
        }

        if let Ok(val) = env::var("DELETE_BATCH_SIZE") {
            config.delete_batch_size = val.parse().unwrap_or(config.delete_batch_size);
        }

        if let Ok(val) = env::var("ENABLE_COMPLEX_QUERIES") {
            config.enable_complex_queries = val.to_lowercase() == "true" || val == "1";
        }

        if let Ok(val) = env::var("USER_COUNT") {
            config.user_count = val.parse().unwrap_or(config.user_count);
        }

        if let Ok(val) = env::var("PRODUCT_COUNT") {
            config.product_count = val.parse().unwrap_or(config.product_count);
        }

        if let Ok(val) = env::var("ORDER_COUNT") {
            config.order_count = val.parse().unwrap_or(config.order_count);
        }

        config.select_range_size = config.insert_count / 10;

        config
    }

    pub fn print(&self) {
        println!("Benchmark Configuration:");
        println!("  Iterations: {}", self.iterations);
        println!("  Insert count: {}", self.insert_count);
        println!("  Insert batch size: {}", self.insert_batch_size);
        println!("  Update batch size: {}", self.update_batch_size);
        println!("  Delete batch size: {}", self.delete_batch_size);
        println!("  Complex queries: {}", self.enable_complex_queries);

        if self.enable_complex_queries {
            println!("  Users: {}", self.user_count);
            println!("  Products: {}", self.product_count);
            println!("  Orders: {}", self.order_count);
        }

        println!("\nDatabase Connections:");
        if let Some(url) = &self.postgres_url {
            println!("  PostgreSQL: {}", url);
        }
        if let Some(url) = &self.mysql_url {
            println!("  MySQL: {}", url);
        }
        println!("  SQLite: {}", self.sqlite_url);
        println!();
    }
}
