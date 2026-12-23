//! Risk detection engine with database-aware rules.

mod engine;
mod fallback;
mod online;
mod outline;
mod rules;
mod scope;
mod session;

pub use engine::RiskEngine;
