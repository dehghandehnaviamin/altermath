//! Risk detection engine with database-aware rules.

mod engine;
mod fallback;
mod foreign_keys;
mod online;
mod outline;
mod rules;
mod scope;
mod session;
mod types;
mod volatile;

pub use engine::RiskEngine;
