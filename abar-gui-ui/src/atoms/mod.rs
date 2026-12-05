//! The smallest pieces: the canvas, text, icons and shapes.

pub mod canvas;
/// Icons: found in the FreeDesktop themes (or by path), decoded and scaled, cached.
pub mod icon;
/// Rounded rectangles.
pub mod shape;
/// Text: fonts, Pango markup, measuring and drawing a line.
pub mod text;
