//! The bar and its popups drawn by `abar-gui-ui`: the laid-out bar as pills, hovered and
//! pressed, and a popup's rows, at the output's scale.

use abar_core::model::{BarColors, BarSpec, BarStyle};
use abar_gui_ui::{IconCache, RenderError};

use super::view_model::{ComputedBar, compute_bar, look, palette, pills};

pub use abar_gui_ui::{FontContext, Frame};

#[cfg(test)]
mod tests;

/// What the view draws with: the font (loaded once, at the first paint) and the icons.
pub struct Painter {
    font: Option<FontContext>,
    icons: IconCache,
}

impl Painter {
    /// A painter finding icons with `icons`; the font loads at the first [`layout`](Self::layout).
    pub fn new(icons: IconCache) -> Self {
        Self { font: None, icons }
    }

    /// Lays out `spec` on a bar `length` long (wide at the top or bottom, tall down a
    /// side), loading the font first if needed. `side_width` is a side bar's width when
    /// the spec sets none (see [`compute_bar`]).
    pub fn layout(
        &mut self,
        spec: &BarSpec,
        length: u32,
        side_width: Option<f64>,
    ) -> Result<ComputedBar, RenderError> {
        // Loaded once; avoids fontconfig rescanning on every repaint.
        if self.font.is_none() {
            self.font = Some(FontContext::new(
                &spec.style.font_name,
                spec.style.font_size,
            )?);
        }
        let Some(font) = self.font.as_ref() else {
            unreachable!("the font was just loaded");
        };
        Ok(compute_bar(spec, length, side_width, &|text, is_markup| {
            if is_markup {
                font.measure_markup(text)
            } else {
                font.measure(text)
            }
        }))
    }

    /// Paints `computed` (from [`layout`](Self::layout)) at `scale`.
    pub fn paint_bar(
        &mut self,
        spec: &BarSpec,
        computed: &ComputedBar,
        hovered: Option<(usize, usize)>,
        pressed: Option<(usize, usize)>,
        scale: f64,
    ) -> Result<Frame, RenderError> {
        let Some(font) = self.font.as_ref() else {
            return Err(RenderError::Render("no font loaded".into()));
        };
        paint_computed(
            spec,
            computed,
            font,
            &mut self.icons,
            hovered,
            pressed,
            scale,
        )
    }

    /// `rows` measured as a popup: (width, height, row height), logical; `None` until the
    /// font is loaded.
    pub fn measure_rows(&self, rows: &[String], style: &BarStyle) -> Option<(u32, u32, f64)> {
        let font = self.font.as_ref()?;
        Some(abar_gui_ui::measure_rows(rows, &look(style), font))
    }

    /// Paints a popup's `rows`, each `row_height` high, `hovered` highlighted; nothing
    /// before the font is loaded.
    pub fn paint_rows(
        &self,
        rows: &[String],
        style: &BarStyle,
        colors: &BarColors,
        hovered: Option<usize>,
        row_height: f64,
        scale: f64,
    ) -> Result<Option<Frame>, RenderError> {
        let Some(font) = self.font.as_ref() else {
            return Ok(None);
        };
        paint_rows(rows, style, colors, hovered, row_height, font, scale).map(Some)
    }

    /// The icons.
    pub fn icons(&mut self) -> &mut IconCache {
        &mut self.icons
    }
}

/// Paint a laid-out bar. Layout is in logical pixels; the frame is drawn at
/// `scale` (the output's scale, e.g. 2 or 1.5), so it is
/// `round(width × scale)` × `round(height × scale)` pixels.
pub fn paint_computed(
    spec: &BarSpec,
    computed: &ComputedBar,
    font: &FontContext,
    icons: &mut IconCache,
    hover_seg: Option<(usize, usize)>,
    active_seg: Option<(usize, usize)>,
    scale: f64,
) -> Result<Frame, RenderError> {
    abar_gui_ui::paint_bar(
        &look(&spec.style),
        &palette(&spec.colors),
        computed.width,
        computed.height,
        &pills(computed),
        hover_seg,
        active_seg,
        font,
        icons,
        scale,
    )
}

/// Paint a popup's rows into a CPU buffer, each `row_height` high, at `scale`.
pub fn paint_rows(
    rows: &[String],
    style: &BarStyle,
    colors: &BarColors,
    hovered: Option<usize>,
    row_height: f64,
    font: &FontContext,
    scale: f64,
) -> Result<Frame, RenderError> {
    abar_gui_ui::paint_rows(
        rows,
        &look(style),
        &palette(colors),
        hovered,
        row_height,
        font,
        scale,
    )
}
