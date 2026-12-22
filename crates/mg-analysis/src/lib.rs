//! Rollback and zero-downtime analysis.

mod rollback;
mod zero_downtime;

pub use rollback::analyze_rollback;
pub use zero_downtime::analyze_zero_downtime;
