//! benchkit: run the same timed workloads against several databases.

pub mod benchmark;
pub mod config;
pub mod data_generator;
pub mod database;
pub mod experiments;
pub mod html_report;
pub mod measure;
pub mod postgres;
pub mod report;
pub mod result;
pub mod sqlite;
pub mod statistics;
