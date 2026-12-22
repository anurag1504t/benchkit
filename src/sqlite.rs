use async_trait::async_trait;
use anyhow::Result;
use sqlx::sqlite::{SqlitePool, SqlitePoolOptions};
use crate::database::Database;
use crate::data_generator::{UserRecord, ProductRecord, OrderRecord};

pub struct SqliteDb {
    pool: SqlitePool,
}

impl SqliteDb {
    pub async fn new(url: &str) -> Result<Self> {
        let pool = SqlitePoolOptions::new()
            .max_connections(1) // SQLite works best with single connection
            .connect(url)
            .await?;

        Ok(Self { pool })
    }
}

#[async_trait]
impl Database for SqliteDb {
    async fn setup(&self) -> Result<()> {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS benchmark_data (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                value INTEGER NOT NULL,
                description TEXT,
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP
            )"
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    async fn teardown(&self) -> Result<()> {
        sqlx::query("DROP TABLE IF EXISTS benchmark_data")
            .execute(&self.pool)
            .await?;

        Ok(())
    }

    async fn insert_batch(&self, count: usize) -> Result<()> {
        for i in 0..count {
            sqlx::query(
                "INSERT INTO benchmark_data (name, value, description)
                 VALUES (?, ?, ?)"
            )
            .bind(format!("Record {}", i))
            .bind(i as i32)
            .bind(format!("Description for record {}", i))
            .execute(&self.pool)
            .await?;
        }

        Ok(())
    }

    async fn select_all(&self) -> Result<usize> {
        let result: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM benchmark_data")
            .fetch_one(&self.pool)
            .await?;

        Ok(result.0 as usize)
    }

    async fn select_range(&self, start: i32, end: i32) -> Result<usize> {
        let result: (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM benchmark_data WHERE value >= ? AND value < ?"
        )
        .bind(start)
        .bind(end)
        .fetch_one(&self.pool)
        .await?;

        Ok(result.0 as usize)
    }

    async fn update_batch(&self, count: usize) -> Result<()> {
        sqlx::query(
            "UPDATE benchmark_data
             SET description = 'Updated: ' || description
             WHERE id <= ?"
        )
        .bind(count as i32)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    async fn delete_batch(&self, count: usize) -> Result<()> {
        sqlx::query(
            "DELETE FROM benchmark_data WHERE id <= ?"
        )
        .bind(count as i32)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    async fn setup_complex(&self) -> Result<()> {
        // Create users table
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS users (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                email TEXT NOT NULL,
                age INTEGER NOT NULL,
                score INTEGER NOT NULL,
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP
            )"
        )
        .execute(&self.pool)
        .await?;

        // Create products table
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS products (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                description TEXT,
                price INTEGER NOT NULL,
                category TEXT NOT NULL,
                stock INTEGER NOT NULL,
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP
            )"
        )
        .execute(&self.pool)
        .await?;

        // Create orders table
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS orders (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                user_id INTEGER NOT NULL,
                product_id INTEGER NOT NULL,
                quantity INTEGER NOT NULL,
                total_price INTEGER NOT NULL,
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
                FOREIGN KEY (user_id) REFERENCES users(id),
                FOREIGN KEY (product_id) REFERENCES products(id)
            )"
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    async fn teardown_complex(&self) -> Result<()> {
        sqlx::query("DROP TABLE IF EXISTS orders")
            .execute(&self.pool)
            .await?;
        sqlx::query("DROP TABLE IF EXISTS products")
            .execute(&self.pool)
            .await?;
        sqlx::query("DROP TABLE IF EXISTS users")
            .execute(&self.pool)
            .await?;

        Ok(())
    }

    async fn insert_batch_sized(&self, records: usize, batch_size: usize) -> Result<()> {
        for chunk_start in (0..records).step_by(batch_size) {
            let chunk_end = (chunk_start + batch_size).min(records);

            for i in chunk_start..chunk_end {
                sqlx::query(
                    "INSERT INTO benchmark_data (name, value, description)
                     VALUES (?, ?, ?)"
                )
                .bind(format!("Record {}", i))
                .bind(i as i32)
                .bind(format!("Description for record {}", i))
                .execute(&self.pool)
                .await?;
            }
        }

        Ok(())
    }

    async fn insert_users(&self, users: &[UserRecord]) -> Result<()> {
        for user in users {
            sqlx::query(
                "INSERT INTO users (name, email, age, score)
                 VALUES (?, ?, ?, ?)"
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
                "INSERT INTO products (name, description, price, category, stock)
                 VALUES (?, ?, ?, ?, ?)"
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
                "INSERT INTO orders (user_id, product_id, quantity, total_price)
                 VALUES (?, ?, ?, ?)"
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
        let result: (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM products WHERE price > 100 GROUP BY category"
        )
        .fetch_one(&self.pool)
        .await
        .unwrap_or((0,));

        Ok(result.0 as usize)
    }

    async fn join_query(&self) -> Result<usize> {
        let result: (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM orders o
             INNER JOIN users u ON o.user_id = u.id
             INNER JOIN products p ON o.product_id = p.id
             WHERE u.age > 25 AND p.price > 50"
        )
        .fetch_one(&self.pool)
        .await?;

        Ok(result.0 as usize)
    }

    async fn analytics_query(&self) -> Result<usize> {
        let result: (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM (
                SELECT
                    u.id,
                    u.name,
                    COUNT(o.id) as order_count,
                    SUM(o.total_price) as total_spent,
                    AVG(p.price) as avg_product_price
                FROM users u
                LEFT JOIN orders o ON u.id = o.user_id
                LEFT JOIN products p ON o.product_id = p.id
                GROUP BY u.id, u.name
                HAVING COUNT(o.id) > 0
            )"
        )
        .fetch_one(&self.pool)
        .await?;

        Ok(result.0 as usize)
    }

    fn name(&self) -> &str {
        "SQLite"
    }
}
