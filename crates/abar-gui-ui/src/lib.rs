//! abar's design system: the look, drawn from plain values. Tokens (colors, the font's
//! size, spacing), atoms (the canvas, text with Pango markup, icons from the themes,
//! rounded shapes) and molecules (a bar of pills, a popup's rows), painted with vello_cpu
//! into BGRA frames at any scale. No domain types, no Wayland.

pub mod atoms;
pub mod error;
pub mod molecules;
pub mod tokens;

#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use atoms::canvas::{Frame, scaled_size};
pub use atoms::icon::{IconCache, IconLookupMode};
pub use atoms::text::FontContext;
pub use error::RenderError;
pub use molecules::bar::{Pill, PillSegment, Shows, paint_bar};
pub use molecules::rows::{measure_rows, paint_rows};
pub use tokens::{Look, Palette, icon_text_gap};
