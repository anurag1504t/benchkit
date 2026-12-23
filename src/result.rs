use crate::measure::Timing;
use crate::statistics::Statistics;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One measured operation on one database.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkResult {
    /// The suite or experiment this belongs to, e.g. `basic` or `insert-strategies`
    pub suite: String,
    pub operation: String,
    pub database: String,
    /// Settings that distinguish this measurement within its suite, e.g.
    /// `batch_size=100`. Numeric values can be charted as an axis.
    #[serde(default)]
    pub params: BTreeMap<String, String>,
    pub iterations: usize,
    /// Rows written, changed or fetched by one iteration
    pub records_processed: usize,
    pub statistics: Statistics,
    /// Records per second, from the mean time
    pub throughput: f64,
}

impl BenchmarkResult {
    pub fn new(suite: &str, operation: &str, database: &str, timing: Timing) -> Self {
        let iterations = timing.durations.len();
        let statistics = Statistics::from_durations(timing.durations);
        let throughput = if statistics.mean > 0.0 {
            timing.records as f64 / (statistics.mean / 1000.0)
        } else {
            0.0
        };

        Self {
            suite: suite.to_string(),
            operation: operation.to_string(),
            database: database.to_string(),
            params: BTreeMap::new(),
            iterations,
            records_processed: timing.records,
            statistics,
            throughput,
        }
    }

    pub fn with_param(mut self, key: &str, value: impl ToString) -> Self {
        self.params.insert(key.to_string(), value.to_string());
        self
    }

    /// Marks this result as one point of a series measured along a numeric
    /// axis (table size, client count, batch size), so reports can draw the
    /// series as a line. Sets `params[axis]`, plus `_axis` and `_series`.
    /// Add `_metric = throughput` when records per second, not time, is the
    /// figure to chart.
    pub fn on_axis(self, axis: &str, value: impl ToString, series: &str) -> Self {
        self.with_param(axis, value)
            .with_param("_axis", axis)
            .with_param("_series", series)
    }
}
