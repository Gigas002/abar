//! What can end the connection.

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

    /// The compositor lacks a global abar needs.
    #[error("the compositor lacks {global}: {reason}")]
    Missing {
        /// The global's interface.
        global: &'static str,
        /// Why binding it failed.
        reason: String,
    },

    /// A shared-memory buffer could not be made or shown.
    #[error("shared-memory buffer: {0}")]
    Shm(String),
}
