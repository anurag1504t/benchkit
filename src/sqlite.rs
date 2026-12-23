use crate::data_generator::{OrderRecord, ProductRecord, UserRecord};
use crate::database::{Database, MAX_ROWS_PER_INSERT};
use anyhow::Result;
use async_trait::async_trait;
use sqlx::QueryBuilder;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePool, SqlitePoolOptions};
use std::str::FromStr;

pub struct SqliteDb {
    pool: SqlitePool,
    /// `SQLite (memory)` or `SQLite (file)`, so results say which was measured
    name: &'static str,
}

impl SqliteDb {
    pub async fn new(url: &str) -> Result<Self> {
        // Create the file for on-disk URLs such as `sqlite:./benchmark.db`
        let options = SqliteConnectOptions::from_str(url)?.create_if_missing(true);

        let pool = SqlitePoolOptions::new()
            // One connection only: every connection to `sqlite::memory:` is a
            // separate empty database. For the same reason the connection must
            // never be recycled mid-run.
            .max_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect_with(options)
            .await?;

        let in_memory = url.contains(":memory:") || url.contains("mode=memory");
        let name = if in_memory {
            "SQLite (memory)"
        } else {
            "SQLite (file)"
        };

        Ok(Self { pool, name })
    }
}

#[async_trait]
impl Database for SqliteDb {
    async fn setup(&self) -> Result<()> {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS benchkit_data (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                value INTEGER NOT NULL,
                description TEXT,
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP
            )",
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    async fn teardown(&self) -> Result<()> {
        sqlx::query("DROP TABLE IF EXISTS benchkit_data")
            .execute(&self.pool)
            .await?;

        Ok(())
    }

    async fn select_all(&self) -> Result<usize> {
        let rows: Vec<(i64, String, i64, Option<String>)> =
            sqlx::query_as("SELECT id, name, value, description FROM benchkit_data")
                .fetch_all(&self.pool)
                .await?;

        Ok(rows.len())
    }

    async fn select_range(&self, start: i32, end: i32) -> Result<usize> {
        let rows: Vec<(i64, String, i64, Option<String>)> = sqlx::query_as(
            "SELECT id, name, value, description FROM benchkit_data
             WHERE value >= ? AND value < ?",
        )
        .bind(start)
        .bind(end)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows.len())
    }

    async fn update_batch(&self, count: usize) -> Result<usize> {
        // Derive the new value from `name` so every iteration does the same work
        let result = sqlx::query(
            "UPDATE benchkit_data
             SET description = 'Updated: ' || name
             WHERE id <= ?",
        )
        .bind(count as i64)
        .execute(&self.pool)
        .await?;

        Ok(result.rows_affected() as usize)
    }

    async fn delete_batch(&self, count: usize) -> Result<usize> {
        let result = sqlx::query("DELETE FROM benchkit_data WHERE id <= ?")
            .bind(count as i64)
            .execute(&self.pool)
            .await?;

        Ok(result.rows_affected() as usize)
    }

    async fn setup_complex(&self) -> Result<()> {
        // Create users table
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS benchkit_users (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                email TEXT NOT NULL,
                age INTEGER NOT NULL,
                score INTEGER NOT NULL,
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP
            )",
        )
        .execute(&self.pool)
        .await?;

        // Create products table
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS benchkit_products (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                description TEXT,
                price INTEGER NOT NULL,
                category TEXT NOT NULL,
                stock INTEGER NOT NULL,
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP
            )",
        )
        .execute(&self.pool)
        .await?;

        // Create orders table
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS benchkit_orders (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                user_id INTEGER NOT NULL,
                product_id INTEGER NOT NULL,
                quantity INTEGER NOT NULL,
                total_price INTEGER NOT NULL,
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
                FOREIGN KEY (user_id) REFERENCES benchkit_users(id),
                FOREIGN KEY (product_id) REFERENCES benchkit_products(id)
            )",
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    async fn teardown_complex(&self) -> Result<()> {
        sqlx::query("DROP TABLE IF EXISTS benchkit_orders")
            .execute(&self.pool)
            .await?;
        sqlx::query("DROP TABLE IF EXISTS benchkit_products")
            .execute(&self.pool)
            .await?;
        sqlx::query("DROP TABLE IF EXISTS benchkit_users")
            .execute(&self.pool)
            .await?;

        Ok(())
    }

    async fn insert_batch_sized(&self, records: usize, batch_size: usize) -> Result<()> {
        let batch_size = batch_size.clamp(1, MAX_ROWS_PER_INSERT);

        for chunk_start in (0..records).step_by(batch_size) {
            let chunk_end = (chunk_start + batch_size).min(records);

            // One multi-row INSERT per batch
            let mut builder = QueryBuilder::<sqlx::Sqlite>::new(
                "INSERT INTO benchkit_data (name, value, description) ",
            );
            builder.push_values(chunk_start..chunk_end, |mut row, i| {
                row.push_bind(format!("Record {}", i))
                    .push_bind(i as i32)
                    .push_bind(format!("Description for record {}", i));
            });
            builder.build().execute(&self.pool).await?;
        }

        Ok(())
    }

    async fn insert_users(&self, users: &[UserRecord]) -> Result<()> {
        for user in users {
            sqlx::query(
                "INSERT INTO benchkit_users (name, email, age, score)
                 VALUES (?, ?, ?, ?)",
            )
            .bind(&user.name)
            .bind(&user.email)
            .bind(user.age)
            .bind(user.score)
            .execute(&self.pool)
            .await?;
        }

        Ok(())
    }

    async fn insert_products(&self, products: &[ProductRecord]) -> Result<()> {
        for product in products {
            sqlx::query(
                "INSERT INTO benchkit_products (name, description, price, category, stock)
                 VALUES (?, ?, ?, ?, ?)",
            )
            .bind(&product.name)
            .bind(&product.description)
            .bind(product.price)
            .bind(&product.category)
            .bind(product.stock)
            .execute(&self.pool)
            .await?;
        }

        Ok(())
    }

    async fn insert_orders(&self, orders: &[OrderRecord]) -> Result<()> {
        for order in orders {
            sqlx::query(
                "INSERT INTO benchkit_orders (user_id, product_id, quantity, total_price)
                 VALUES (?, ?, ?, ?)",
            )
            .bind(order.user_id)
            .bind(order.product_id)
            .bind(order.quantity)
            .bind(order.total_price)
            .execute(&self.pool)
            .await?;
        }

        Ok(())
    }

    async fn aggregate_query(&self) -> Result<usize> {
        let rows: Vec<(String, i64, i64)> = sqlx::query_as(
            "SELECT category, COUNT(*), SUM(price)
             FROM benchkit_products
             WHERE price > 100
             GROUP BY category",
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows.len())
    }

    async fn join_query(&self) -> Result<usize> {
        let rows: Vec<(i64, String, String, i64)> = sqlx::query_as(
            "SELECT o.id, u.name, p.name, o.total_price
             FROM benchkit_orders o
             INNER JOIN benchkit_users u ON o.user_id = u.id
             INNER JOIN benchkit_products p ON o.product_id = p.id
             WHERE u.age > 25 AND p.price > 50",
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows.len())
    }

    async fn analytics_query(&self) -> Result<usize> {
        let rows: Vec<(i64, String, i64, Option<i64>, Option<f64>)> = sqlx::query_as(
            "SELECT
                u.id,
                u.name,
                COUNT(o.id) AS order_count,
                SUM(o.total_price) AS total_spent,
                CAST(AVG(p.price) AS REAL) AS avg_product_price
             FROM benchkit_users u
             LEFT JOIN benchkit_orders o ON u.id = o.user_id
             LEFT JOIN benchkit_products p ON o.product_id = p.id
             GROUP BY u.id, u.name
             HAVING COUNT(o.id) > 0",
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows.len())
    }

    fn name(&self) -> &str {
        self.name
    }
}
