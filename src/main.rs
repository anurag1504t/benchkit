use anyhow::{Result, bail};
use benchkit::benchmark::BenchmarkRunner;
use benchkit::config::{BenchmarkConfig, Cli, Command};
use benchkit::database::Database;
use benchkit::experiments::{self, Ctx};
use benchkit::postgres::PostgresDb;
use benchkit::report::Reporter;
use benchkit::sqlite::SqliteDb;
use clap::Parser;
use colored::*;

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command.unwrap_or(Command::Run) {
        Command::Run => run_suites(cli.config).await,
        Command::List => {
            for experiment in experiments::all() {
                println!("{:<22} {}", experiment.name(), experiment.description());
            }
            Ok(())
        }
        Command::Experiment { names, all } => run_experiments(cli.config, names, all).await,
    }
}

fn banner(title: &str) {
    println!("{}", "=".repeat(80));
    println!("              {}", title);
    println!("{}\n", "=".repeat(80));
}

async fn run_suites(config: BenchmarkConfig) -> Result<()> {
    banner("DATABASE BENCHMARK TOOL");
    config.print();

    let runner = BenchmarkRunner::new(config.clone());
    let mut databases: Vec<Box<dyn Database>> = Vec::new();

    if let Some(url) = &config.postgres_url {
        match PostgresDb::new(url).await {
            Ok(db) => databases.push(Box::new(db)),
            Err(e) => {
                eprintln!("Failed to connect to PostgreSQL: {}", e);
                eprintln!("Skipping PostgreSQL benchmark.\n");
            }
        }
    } else {
        println!("PostgreSQL URL not configured (set POSTGRES_URL or --postgres-url)");
        println!("Skipping PostgreSQL benchmark.\n");
    }
    databases.push(Box::new(SqliteDb::new(&config.sqlite_url).await?));

    // Results stay in run order, so console and export output is the same
    // every run
    let mut results = Vec::new();
    for db in &databases {
        println!(
            "\n{}\n",
            format!("{} BENCHMARK", db.name().to_uppercase())
                .bright_green()
                .bold()
        );
        println!("{}", "=".repeat(80));
        results.extend(runner.run_all(db.as_ref()).await?);
    }

    Reporter::print_results(&results);
    Reporter::print_comparison(&results);
    println!();
    Reporter::write_exports(&config.output_dir, "benchmark_results", &results)?;

    println!(
        "\n{}",
        "Benchmark completed successfully!".bright_green().bold()
    );
    Ok(())
}

async fn run_experiments(config: BenchmarkConfig, names: Vec<String>, all: bool) -> Result<()> {
    let available = experiments::all();

    let selected: Vec<_> = if all {
        available.iter().collect()
    } else {
        if names.is_empty() {
            bail!("name at least one experiment or pass --all (see `benchkit list`)");
        }
        let mut selected = Vec::new();
        for name in &names {
            match available.iter().find(|e| e.name() == name) {
                Some(experiment) => selected.push(experiment),
                None => bail!("unknown experiment {:?} (see `benchkit list`)", name),
            }
        }
        selected
    };

    banner("DATABASE BENCHMARK TOOL: EXPERIMENTS");
    config.print();

    let work_dir = tempfile::tempdir()?;
    let ctx = Ctx {
        config: config.clone(),
        work_dir: work_dir.path().to_path_buf(),
    };

    let mut results = Vec::new();
    for experiment in selected {
        println!(
            "\n{}",
            format!("EXPERIMENT: {}", experiment.name())
                .bright_green()
                .bold()
        );
        println!("{}", experiment.description());
        println!("{}", "=".repeat(80));

        let experiment_results = experiment.run(&ctx).await?;
        Reporter::print_results(&experiment_results);
        Reporter::print_comparison(&experiment_results);
        results.extend(experiment_results);
    }

    println!();
    Reporter::write_exports(&config.output_dir, "experiment_results", &results)?;
    Ok(())
}
