use std::path::PathBuf;
use thiserror::Error;

/// What can stop the bar: a file or socket, the compositor, drawing, the async runtime.
#[derive(Debug, Error)]
pub enum AbarError {
    /// Reading or writing `path` failed.
    #[error("failed to read {path}: {source}")]
    Io {
        /// The file or socket.
        path: PathBuf,
        /// Why.
        #[source]
        source: std::io::Error,
    },

    /// No Wayland compositor to connect to.
    #[error("failed to connect to Wayland compositor: {0}")]
    WaylandConnect(#[from] wayland_client::ConnectError),

    /// The compositor connection failed or misbehaved.
    #[error("Wayland protocol error: {0}")]
    WaylandProtocol(String),

    /// A frame could not be drawn.
    #[error("render error: {0}")]
    Render(String),

    /// The runtime for the modules' tasks could not start.
    #[error("async runtime error: {0}")]
    AsyncRuntime(String),
}

impl From<abar_gui_ui::RenderError> for AbarError {
    fn from(err: abar_gui_ui::RenderError) -> Self {
        match err {
            abar_gui_ui::RenderError::Io { path, source } => Self::Io { path, source },
            abar_gui_ui::RenderError::Render(msg) => Self::Render(msg),
        }
    }
}

#[cfg(test)]
mod tests;
