//! The look's values: colors, the font's size, and the spacing and rounding of pills.

pub mod color;

#[cfg(test)]
mod tests;

/// The colors, in **BGRA** byte order (the `wl_shm` ARGB8888 layout).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Palette {
    /// A pill's background.
    pub background: [u8; 4],
    /// Text.
    pub foreground: [u8; 4],
    /// A hovered pill or segment; the background lightened by 12% when unset.
    pub hover_background: Option<[u8; 4]>,
    /// A pressed pill or segment; the background lightened by 25% when unset.
    pub active_background: Option<[u8; 4]>,
}

/// Sizes, in logical pixels (the font's in points).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// The font's size, in points; also an icon's side.
    pub font_size: f64,
    /// Space between a pill's sides and its segments, and around a popup's rows.
    pub island_padding_x: f64,
    /// Space above and below a pill's text, and a popup row's.
    pub island_padding_y: f64,
    /// A pill's corner radius.
    pub island_radius: f64,
    /// Space between the segments of a pill.
    pub segment_gap: f64,
}

/// The space between an icon and its label: a third of the font's size, rounded.
pub fn icon_text_gap(font_size: f64) -> f64 {
    (font_size / 3.0).round()
}
