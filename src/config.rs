use crate::measure::Plan;
use clap::builder::FalseyValueParser;
use clap::{Args, Parser, Subcommand};
use serde::Serialize;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "benchkit",
    version,
    about = "Run the same timed workloads against PostgreSQL and SQLite and compare them"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,

    #[command(flatten)]
    pub config: BenchmarkConfig,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Run the standard suites (the default when no command is given)
    Run,
    /// Run experiments by name
    Experiment {
        /// Names of the experiments to run (see `benchkit list`)
        names: Vec<String>,
        /// Run every experiment
        #[arg(long)]
        all: bool,
    },
    /// List the available experiments
    List,
    /// Turn result files into a self-contained HTML report with charts
    Report {
        /// JSON result files; defaults to the ones in the output directory
        files: Vec<PathBuf>,
        /// Where to write the report
        #[arg(long, default_value = "report.html")]
        out: PathBuf,
        /// Report title
        #[arg(long, default_value = "benchkit results")]
        title: String,
        /// File with an HTML fragment to place above the charts
        #[arg(long)]
        intro: Option<PathBuf>,
        /// Text file describing the machine the results came from
        #[arg(long)]
        machine: Option<PathBuf>,
    },
}

fn positive(value: &str) -> Result<usize, String> {
    match value.trim().parse::<usize>() {
        Ok(n) if n >= 1 => Ok(n),
        _ => Err("must be a whole number of 1 or more".to_string()),
    }
}

/// Every setting can be given as a flag or as the environment variable shown
/// in `--help`; the flag wins.
#[derive(Args, Debug, Clone, Serialize)]
pub struct BenchmarkConfig {
    /// PostgreSQL connection URL; PostgreSQL is skipped when unset
    #[arg(long, env = "POSTGRES_URL", global = true, hide_env_values = true)]
    pub postgres_url: Option<String>,

    /// SQLite connection URL for the standard suites
    #[arg(
        long,
        env = "SQLITE_URL",
        global = true,
        default_value = "sqlite::memory:"
    )]
    pub sqlite_url: String,

    /// Timed runs per operation
    #[arg(long, env = "ITERATIONS", global = true, default_value_t = 5, value_parser = positive)]
    pub iterations: usize,

    /// Untimed runs per operation before the timed ones
    #[arg(long, env = "WARMUP", global = true, default_value_t = 1)]
    pub warmup: usize,

    /// Rows inserted into the basic table
    #[arg(long, env = "INSERT_COUNT", global = true, default_value_t = 1000, value_parser = positive)]
    pub insert_count: usize,

    /// Rows per multi-row INSERT statement (capped at 10000)
    #[arg(long, env = "INSERT_BATCH_SIZE", global = true, default_value_t = 100, value_parser = positive)]
    pub insert_batch_size: usize,

    /// Rows updated per statement
    #[arg(long, env = "UPDATE_BATCH_SIZE", global = true, default_value_t = 50, value_parser = positive)]
    pub update_batch_size: usize,

    /// Rows deleted per statement
    #[arg(long, env = "DELETE_BATCH_SIZE", global = true, default_value_t = 50, value_parser = positive)]
    pub delete_batch_size: usize,

    /// Also run the multi-table suite (joins, aggregation, analytics)
    #[arg(
        long = "complex",
        env = "ENABLE_COMPLEX_QUERIES",
        global = true,
        value_parser = FalseyValueParser::new()
    )]
    pub enable_complex_queries: bool,

    /// Users in the multi-table suite
    #[arg(long, env = "USER_COUNT", global = true, default_value_t = 1000, value_parser = positive)]
    pub user_count: usize,

    /// Products in the multi-table suite
    #[arg(long, env = "PRODUCT_COUNT", global = true, default_value_t = 500, value_parser = positive)]
    pub product_count: usize,

    /// Orders in the multi-table suite
    #[arg(long, env = "ORDER_COUNT", global = true, default_value_t = 2000, value_parser = positive)]
    pub order_count: usize,

    /// Directory the JSON and CSV results are written to
    #[arg(long, env = "OUTPUT_DIR", global = true, default_value = ".")]
    pub output_dir: PathBuf,
}

impl Default for BenchmarkConfig {
    fn default() -> Self {
        Self {
            postgres_url: None,
            sqlite_url: "sqlite::memory:".to_string(),
            iterations: 5,
            warmup: 1,
            insert_count: 1000,
            insert_batch_size: 100,
            update_batch_size: 50,
            delete_batch_size: 50,
            enable_complex_queries: false,
            user_count: 1000,
            product_count: 500,
            order_count: 2000,
            output_dir: PathBuf::from("."),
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
    pub fn plan(&self) -> Plan {
        Plan {
            iterations: self.iterations,
            warmup: self.warmup,
        }
    }

    /// The range query covers a tenth of the basic table.
    pub fn select_range_size(&self) -> usize {
        self.insert_count / 10
    }

    pub fn print(&self) {
        println!("Benchmark Configuration:");
        println!(
            "  Iterations: {} (+{} warm-up)",
            self.iterations, self.warmup
        );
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
    use super::*;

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
        for url in [
            "postgres://user@localhost/benchmark",
            "postgres://localhost:5432/benchmark",
            "sqlite::memory:",
            "sqlite:./benchmark.db?mode=rwc",
        ] {
            assert_eq!(redact_url(url), url);
        }
    }

    #[test]
    fn cli_flags_parse_and_reject_zero() {
        let cli = Cli::try_parse_from(["benchkit", "--iterations", "3", "--complex"]).unwrap();
        assert_eq!(cli.config.iterations, 3);
        assert!(cli.config.enable_complex_queries);

        assert!(Cli::try_parse_from(["benchkit", "--iterations", "0"]).is_err());
        assert!(Cli::try_parse_from(["benchkit", "--insert-count", "abc"]).is_err());
    }

    #[test]
    fn global_flags_work_after_a_subcommand() {
        let cli =
            Cli::try_parse_from(["benchkit", "experiment", "--all", "--iterations", "2"]).unwrap();
        assert_eq!(cli.config.iterations, 2);
        assert!(matches!(
            cli.command,
            Some(Command::Experiment { all: true, .. })
        ));
    }
}
