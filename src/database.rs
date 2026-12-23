use crate::data_generator::{OrderRecord, ProductRecord, UserRecord};
use anyhow::Result;
use async_trait::async_trait;

/// Upper bound on rows per multi-row INSERT. Three bound columns per row keeps
/// this under SQLite's 32,766 and PostgreSQL's 65,535 bind parameter limits.
pub const MAX_ROWS_PER_INSERT: usize = 10_000;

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

    /// Insert `records` rows using one multi-row INSERT per `batch_size` rows
    async fn insert_batch_sized(&self, records: usize, batch_size: usize) -> Result<()>;

    /// Fetch every row; returns the number of rows fetched
    async fn select_all(&self) -> Result<usize>;

    /// Fetch rows with `start <= value < end`; returns the number of rows fetched
    async fn select_range(&self, start: i32, end: i32) -> Result<usize>;

    /// Update rows with `id <= count`; returns the number of rows updated
    async fn update_batch(&self, count: usize) -> Result<usize>;

    /// Delete rows with `id <= count`; returns the number of rows deleted
    async fn delete_batch(&self, count: usize) -> Result<usize>;

    // Complex operations
    /// Insert users
    async fn insert_users(&self, users: &[UserRecord]) -> Result<()>;

    /// Insert products
    async fn insert_products(&self, products: &[ProductRecord]) -> Result<()>;

    /// Insert orders
    async fn insert_orders(&self, orders: &[OrderRecord]) -> Result<()>;

    /// Per-category aggregation; returns the number of groups fetched
    async fn aggregate_query(&self) -> Result<usize>;

    /// Three-table join; returns the number of rows fetched
    async fn join_query(&self) -> Result<usize>;

    /// Per-user order analytics; returns the number of rows fetched
    async fn analytics_query(&self) -> Result<usize>;

    /// Get database name for reporting
    fn name(&self) -> &str;
}
