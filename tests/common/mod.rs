//! Shared measurement code for the camel-guard evidence suite.
//!
//! The three modules hold the actual measurements; the integration tests in
//! `tests/` assert on them and `tests/evidence.rs` serialises them into
//! `camel/results/p5-guard.json`.

#[allow(dead_code)]
pub mod model;
#[allow(dead_code)]
pub mod stress;
#[allow(dead_code)]
pub mod trigger;
