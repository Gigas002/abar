//! What can fail while drawing: reading an icon, or a frame the renderer cannot make.

use std::path::PathBuf;

use thiserror::Error;

#[cfg(test)]
mod tests;

/// Why something could not be drawn.
#[derive(Debug, Error)]
pub enum RenderError {
    /// Reading `path` failed.
    #[error("failed to read {path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// Why.
        #[source]
        source: std::io::Error,
    },

    /// A frame, a font or an icon could not be made.
    #[error("render error: {0}")]
    Render(String),
}
