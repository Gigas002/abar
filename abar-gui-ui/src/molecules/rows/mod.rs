//! A popup's rows: a menu's items or a tooltip's lines, measured and painted.

use vello_cpu::kurbo::Rect;

use crate::atoms::canvas::{Frame, color, finish, lighten, new_context};
use crate::atoms::shape::rounded_rect;
use crate::atoms::text::{FontContext, draw_layout};
use crate::error::RenderError;
use crate::tokens::{Look, Palette};

#[cfg(test)]
mod tests;

/// The logical size of a popup of `rows`, and the height of one row: the widest row and
/// the tallest, with the pills' padding around them.
pub fn measure_rows(rows: &[String], look: &Look, font: &FontContext) -> (u32, u32, f64) {
    let mut max_w = 0.0_f64;
    let mut text_h = 0.0_f64;
    for row in rows {
        let (w, h) = font.measure(row);
        max_w = max_w.max(w);
        text_h = text_h.max(h);
    }
    let row_h = text_h + 2.0 * look.island_padding_y;
    let w = ((max_w + 2.0 * look.island_padding_x).ceil() as u32).max(1);
    let h = ((row_h * rows.len() as f64).ceil() as u32).max(1);
    (w, h, row_h)
}

/// Paints `rows` (a menu's items or a tooltip's lines) as a popup, `hovered` lit, each
/// `item_height` high: the same font, colors and geometry as the bar, so popups need no
/// theme of their own. The caller passes the row height it measured
/// ([`measure_rows`]), so the frame matches the size the surface was given. Like
/// [`paint_bar`](crate::molecules::bar::paint_bar), it is drawn at `scale`.
pub fn paint_rows(
    items: &[String],
    look: &Look,
    palette: &Palette,
    hovered: Option<usize>,
    item_height: f64,
    font: &FontContext,
    scale: f64,
) -> Result<Frame, RenderError> {
    // Measure the widest label to size the surface.
    let mut max_w = 0.0_f64;
    for item in items {
        let (w, _) = font.measure(item);
        max_w = max_w.max(w);
    }

    let width = ((max_w + 2.0 * look.island_padding_x).ceil() as u32).max(1);
    let height = ((item_height * items.len() as f64).ceil() as u32).max(1);
    let mut ctx = new_context(width, height, scale)?;

    // Rounded background
    let bg_path = rounded_rect(0.0, 0.0, width as f64, height as f64, look.island_radius);
    ctx.set_paint(color(palette.background));
    ctx.fill_path(&bg_path);

    // Per-item hover highlights, clipped to the rounded background shape.
    if let Some(i) = hovered.filter(|&i| i < items.len()) {
        let bg = palette
            .hover_background
            .unwrap_or_else(|| lighten(palette.background, 0.12));
        ctx.push_clip_layer(&bg_path);
        ctx.set_paint(color(bg));
        let item_y = i as f64 * item_height;
        ctx.fill_rect(&Rect::new(0.0, item_y, width as f64, item_y + item_height));
        ctx.pop_layer();
    }

    // Item labels, left-aligned with island_padding_x.
    for (i, item) in items.iter().enumerate() {
        let layout = font.layout(item, false);
        let th = f64::from(layout.height());
        let item_y = i as f64 * item_height;
        let tx = look.island_padding_x;
        let ty = item_y + (item_height - th) / 2.0;
        draw_layout(&mut ctx, font, &layout, tx, ty, palette.foreground, scale);
    }

    Ok(finish(&mut ctx, font))
}
