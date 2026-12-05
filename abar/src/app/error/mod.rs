//! What can stop the running bar.

use std::path::PathBuf;

use thiserror::Error;

#[cfg(test)]
mod tests;

/// Why the bar stopped with an error.
#[derive(Debug, Error)]
pub enum RunError {
    /// The compositor connection.
    #[error(transparent)]
    Shell(#[from] abar_wayland::ShellError),

    /// Drawing a frame.
    #[error(transparent)]
    Render(#[from] abar_gui_ui::RenderError),

    /// The modules' runtime.
    #[error(transparent)]
    Domain(#[from] libabar::AbarError),

    /// Reading or writing `path` failed.
    #[error("failed to read {path}: {source}")]
    Io {
        /// The file or socket.
        path: PathBuf,
        /// Why.
        #[source]
        source: std::io::Error,
    },
}
