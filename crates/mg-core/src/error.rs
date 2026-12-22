use thiserror::Error;

use crate::text::escape_control;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    /// The message already holds the cause, so it is not exposed as the source.
    /// Printing the error chain would repeat it otherwise.
    #[error("cannot read {path}: {cause}", path = escape_control(&.0.to_string_lossy()), cause = .1)]
    Read(std::path::PathBuf, std::io::Error),

    #[error("configuration error: {0}")]
    Config(String),

    #[error("parse error: {0}")]
    Parse(String),

    #[error("analysis error: {0}")]
    Analysis(String),

    #[error("report error: {0}")]
    Report(String),

    #[error("{0}")]
    Other(String),
}
