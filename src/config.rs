use serde::{Deserialize, Serialize};
use std::env;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkConfig {
    // Database connections
    pub postgres_url: Option<String>,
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

/// Reads a positive whole number from the environment. Unset means the
/// default; anything that is not a whole number >= 1 is reported and ignored.
fn env_count(name: &str, default: usize) -> usize {
    let Ok(raw) = env::var(name) else {
        return default;
    };

    match raw.trim().parse::<usize>() {
        Ok(value) if value >= 1 => value,
        _ => {
            eprintln!(
                "Warning: {}={:?} is not a whole number >= 1; using the default ({})",
                name, raw, default
            );
            default
        }
    }
}

/// Hides the password in a connection URL: `scheme://user:secret@host/db`
/// becomes `scheme://user:****@host/db`. URLs without a password are returned
/// unchanged.
pub fn redact_url(url: &str) -> String {
    let Some(scheme_end) = url.find("://") else {
        return url.to_string();
    };
    let rest = &url[scheme_end + 3..];
    let before_query = &rest[..rest.find('?').unwrap_or(rest.len())];

    let Some(at) = before_query.rfind('@') else {
        return url.to_string();
    };
    let Some(colon) = rest[..at].find(':') else {
        return url.to_string();
    };

    format!(
        "{}{}:****{}",
        &url[..scheme_end + 3],
        &rest[..colon],
        &rest[at..]
    )
}

impl BenchmarkConfig {
    pub fn from_env() -> Self {
        let defaults = Self::default();

        let insert_count = env_count("INSERT_COUNT", defaults.insert_count);
        let enable_complex_queries = env::var("ENABLE_COMPLEX_QUERIES")
            .map(|val| val.to_lowercase() == "true" || val == "1")
            .unwrap_or(defaults.enable_complex_queries);

        Self {
            postgres_url: env::var("POSTGRES_URL").ok(),
            sqlite_url: env::var("SQLITE_URL").unwrap_or(defaults.sqlite_url),
            iterations: env_count("ITERATIONS", defaults.iterations),
            insert_count,
            insert_batch_size: env_count("INSERT_BATCH_SIZE", defaults.insert_batch_size),
            update_batch_size: env_count("UPDATE_BATCH_SIZE", defaults.update_batch_size),
            delete_batch_size: env_count("DELETE_BATCH_SIZE", defaults.delete_batch_size),
            select_range_size: insert_count / 10,
            enable_complex_queries,
            user_count: env_count("USER_COUNT", defaults.user_count),
            product_count: env_count("PRODUCT_COUNT", defaults.product_count),
            order_count: env_count("ORDER_COUNT", defaults.order_count),
        }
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
            println!("  PostgreSQL: {}", redact_url(url));
        }
        println!("  SQLite: {}", redact_url(&self.sqlite_url));
        println!();
    }
}

#[cfg(test)]
mod tests {
    use super::redact_url;

    #[test]
    fn redact_url_hides_password() {
        assert_eq!(
            redact_url("postgres://user:s3cret@localhost:5432/benchmark"),
            "postgres://user:****@localhost:5432/benchmark"
        );
        assert_eq!(
            redact_url("postgres://user:p@ss/word@localhost/benchmark?sslmode=require"),
            "postgres://user:****@localhost/benchmark?sslmode=require"
        );
    }

    #[test]
    fn redact_url_leaves_urls_without_password() {
        assert_eq!(
            redact_url("postgres://user@localhost/benchmark"),
            "postgres://user@localhost/benchmark"
        );
        assert_eq!(
            redact_url("postgres://localhost:5432/benchmark"),
            "postgres://localhost:5432/benchmark"
        );
        assert_eq!(redact_url("sqlite::memory:"), "sqlite::memory:");
        assert_eq!(
            redact_url("sqlite:./benchmark.db?mode=rwc"),
            "sqlite:./benchmark.db?mode=rwc"
        );
    }
}
