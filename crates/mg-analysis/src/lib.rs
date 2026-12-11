//! Lock, rollback, compatibility, and zero-downtime analysis.

pub mod compatibility;
pub mod locking;
pub mod rollback;
pub mod zero_downtime;

pub use compatibility::{analyze_compatibility, CompatibilityAnalysis};
pub use locking::{analyze_locks, enrich_findings_with_locks, LockAnalysis};
pub use rollback::{analyze_rollback, findings_from_rollback, RollbackAnalysis};
pub use zero_downtime::analyze_zero_downtime;
