//! What can end the connection.

use std::path::PathBuf;

use thiserror::Error;

#[cfg(test)]
mod tests;

/// Why the connection failed.
#[derive(Debug, Error)]
pub enum ShellError {
    /// No compositor to connect to.
    #[error("failed to connect to Wayland compositor: {0}")]
    Connect(#[from] wayland_client::ConnectError),

    /// The connection failed or the compositor misbehaved.
    #[error("Wayland protocol error: {0}")]
    Protocol(String),

    /// Shared memory for a buffer could not be made.
    #[error("failed to read {path}: {source}")]
    Io {
        /// Where.
        path: PathBuf,
        /// Why.
        #[source]
        source: std::io::Error,
    },
}
