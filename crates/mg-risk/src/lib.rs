//! Risk detection engine with database-aware rules.

mod engine;
mod fallback;
mod outline;
mod rules;
mod scope;

pub use engine::RiskEngine;
