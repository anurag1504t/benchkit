use anyhow::{Result, bail};
use std::io::Write;
use std::time::{Duration, Instant};

/// How many times an operation runs: `warmup` untimed runs, then `iterations`
/// timed ones.
#[derive(Debug, Clone, Copy)]
pub struct Plan {
    pub iterations: usize,
    pub warmup: usize,
}

/// The timed runs of one operation.
#[derive(Debug, Clone)]
pub struct Timing {
    pub durations: Vec<Duration>,
    /// Rows written, changed or fetched by one run
    pub records: usize,
}

/// A `between` step for operations that leave the database unchanged.
pub async fn no_reset() -> Result<()> {
    Ok(())
}

/// Times `op` according to `plan`.
///
/// `op` returns the number of rows it wrote, changed or fetched. `between`
/// runs after every run except the last and must restore whatever state `op`
/// needs, so that each run does the same work; it is not timed. If two timed
/// runs report different row counts the measurement is rejected, because the
/// runs were not doing the same work.
pub async fn measure<Op, Between>(
    plan: Plan,
    label: &str,
    mut op: Op,
    mut between: Between,
) -> Result<Timing>
where
    Op: AsyncFnMut() -> Result<usize>,
    Between: AsyncFnMut() -> Result<()>,
{
    println!(
        "Running {} ({} iterations, {} warm-up)...",
        label, plan.iterations, plan.warmup
    );

    let total = plan.warmup + plan.iterations;
    let mut durations = Vec::with_capacity(plan.iterations);
    let mut records = None;

    for run in 0..total {
        let timed = run >= plan.warmup;
        if timed {
            print!(
                "  Iteration {}/{}...",
                run - plan.warmup + 1,
                plan.iterations
            );
        } else {
            print!("  Warm-up {}/{}...", run + 1, plan.warmup);
        }
        std::io::stdout().flush().ok();

        let start = Instant::now();
        let rows = op().await?;
        let elapsed = start.elapsed();
        println!(" {:.2}ms (rows: {})", elapsed.as_secs_f64() * 1000.0, rows);

        if timed {
            match records {
                Some(expected) if expected != rows => bail!(
                    "{}: iterations did different work ({} rows, then {} rows)",
                    label,
                    expected,
                    rows
                ),
                _ => records = Some(rows),
            }
            durations.push(elapsed);
        }

        if run + 1 < total {
            between().await?;
        }
    }

    Ok(Timing {
        durations,
        records: records.unwrap_or(0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[tokio::test]
    async fn runs_warmup_then_iterations_with_resets_between() {
        let ops = Cell::new(0);
        let resets = Cell::new(0);
        let plan = Plan {
            iterations: 3,
            warmup: 2,
        };

        let timing = measure(
            plan,
            "test",
            async || {
                ops.set(ops.get() + 1);
                Ok(7)
            },
            async || {
                resets.set(resets.get() + 1);
                Ok(())
            },
        )
        .await
        .unwrap();

        assert_eq!(ops.get(), 5);
        assert_eq!(resets.get(), 4);
        assert_eq!(timing.durations.len(), 3);
        assert_eq!(timing.records, 7);
    }

    #[tokio::test]
    async fn rejects_iterations_that_do_different_work() {
        let calls = Cell::new(0);
        let plan = Plan {
            iterations: 2,
            warmup: 0,
        };

        let result = measure(
            plan,
            "test",
            async || {
                calls.set(calls.get() + 1);
                Ok(calls.get())
            },
            no_reset,
        )
        .await;

        assert!(result.is_err());
    }
}
