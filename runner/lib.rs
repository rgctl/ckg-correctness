//! Tool-agnostic CPG, runtime reachability, and dynamic witness conformance library.
//!
//! Strictly impartial: this crate MUST NOT reference any specific analyzer
//! or adapter implementation.
pub mod adapter;
pub mod cpg;
#[cfg(test)]
mod finite_model;
#[cfg(test)]
mod mutation_tests;
pub mod matrix;
pub mod reachability;
pub mod report;
pub mod spi;
pub mod toml_lite;
pub mod witness;
