use async_trait::async_trait;
use anyhow::Result;
use crate::data_generator::{UserRecord, ProductRecord, OrderRecord};

/// Common interface for database operations
#[async_trait]
pub trait Database {
    /// Initialize the database and create necessary tables
    async fn setup(&self) -> Result<()>;

    /// Setup complex tables for advanced benchmarks
    async fn setup_complex(&self) -> Result<()>;

    /// Clean up and drop tables
    async fn teardown(&self) -> Result<()>;

    /// Clean up complex tables
    async fn teardown_complex(&self) -> Result<()>;

    /// Insert a batch of records
    async fn insert_batch(&self, count: usize) -> Result<()>;

    /// Insert with configurable batch size
    async fn insert_batch_sized(&self, records: usize, batch_size: usize) -> Result<()>;

    /// Select all records
    async fn select_all(&self) -> Result<usize>;

    /// Select records by ID range
    async fn select_range(&self, start: i32, end: i32) -> Result<usize>;

    /// Update records
    async fn update_batch(&self, count: usize) -> Result<()>;

    /// Delete records
    async fn delete_batch(&self, count: usize) -> Result<()>;

    // Complex operations
    /// Insert users
    async fn insert_users(&self, users: &[UserRecord]) -> Result<()>;

    /// Insert products
    async fn insert_products(&self, products: &[ProductRecord]) -> Result<()>;

    /// Insert orders
    async fn insert_orders(&self, orders: &[OrderRecord]) -> Result<()>;

    /// Perform aggregation query
    async fn aggregate_query(&self) -> Result<usize>;

    /// Perform join query
    async fn join_query(&self) -> Result<usize>;

    /// Perform complex analytics query
    async fn analytics_query(&self) -> Result<usize>;

    /// Get database name for reporting
    fn name(&self) -> &str;
}
