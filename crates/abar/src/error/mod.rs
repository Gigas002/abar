use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("failed to parse TOML: {0}")]
    TomlParse(#[from] toml::de::Error),

    #[error("{}: {source}", path.display())]
    Read {
        path: std::path::PathBuf,
        source: std::io::Error,
    },

    #[error("{}: {source}", path.display())]
    Invalid {
        path: std::path::PathBuf,
        source: toml::de::Error,
    },

    #[error("font_size must be a positive number of pixels, not {0}")]
    FontSize(f64),

    #[error("position must be top, bottom, left or right, not {0:?}")]
    Position(String),

    #[error("layer must be background, bottom, top or overlay, not {0:?}")]
    Layer(String),

    #[error("width must be a positive number of pixels, up to 4096, not {0}")]
    BarWidth(f64),

    #[error(transparent)]
    InvalidHexRgba(#[from] abar_gui_ui::tokens::color::ParseHexRgbaError),
}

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
    Domain(#[from] abar_core::AbarError),

    /// Reading or writing `path` failed.
    #[error("failed to read {path}: {source}")]
    Io {
        /// The file or socket.
        path: std::path::PathBuf,
        /// Why.
        #[source]
        source: std::io::Error,
    },
}

#[cfg(test)]
mod tests;
