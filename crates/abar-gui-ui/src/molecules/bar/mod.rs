//! A bar of pills: each pill a rounded island of segments (a label, an icon, or both),
//! lit when hovered or pressed, painted at the output's scale.

use std::sync::Arc;

use vello_cpu::kurbo::{Affine, Rect, Shape};
use vello_cpu::peniko::ImageSampler;
use vello_cpu::{Image, ImageSource, RenderContext};

use crate::atoms::canvas::{Frame, color, finish, lighten, new_context, snap};
use crate::atoms::icon::IconCache;
use crate::atoms::shape::rounded_rect;
use crate::atoms::text::{FontContext, draw_layout};
use crate::error::RenderError;
use crate::tokens::{Look, Palette, icon_text_gap};

#[cfg(test)]
mod tests;

/// What a segment shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Shows {
    /// Its label.
    #[default]
    Label,
    /// Its icon.
    Icon,
    /// Its icon, then its label.
    IconLabel,
}

/// A segment of a pill, placed: what it shows, and where (logical pixels from the bar's
/// top left).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PillSegment {
    /// The text.
    pub label: String,
    /// Whether `label` is Pango markup.
    pub markup: bool,
    /// The icon, by name or path.
    pub icon: Option<String>,
    /// Label, icon or both.
    pub shows: Shows,
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Width.
    pub width: f64,
    /// Height.
    pub height: f64,
}

/// A pill (an island) placed on the bar, with its segments left to right.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pill {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Width.
    pub width: f64,
    /// Height.
    pub height: f64,
    /// Its segments.
    pub segments: Vec<PillSegment>,
}

/// Paints `pills` on a `width` × `height` logical bar at `scale` (the output's scale,
/// e.g. 2 or 1.5), so the frame is `round(width × scale)` × `round(height × scale)`
/// pixels. `hovered` and `pressed` are `(pill, segment)`: a single-segment pill lights
/// whole, a segment of a group lights its share of the pill.
#[allow(clippy::too_many_arguments)]
pub fn paint_bar(
    look: &Look,
    palette: &Palette,
    width: u32,
    height: u32,
    pills: &[Pill],
    hover_seg: Option<(usize, usize)>,
    active_seg: Option<(usize, usize)>,
    font: &FontContext,
    icons: &mut IconCache,
    scale: f64,
) -> Result<Frame, RenderError> {
    let mut ctx = new_context(width, height.max(1), scale)?;

    for (island_idx, island) in pills.iter().enumerate() {
        let is_single = island.segments.len() == 1;
        let island_path = rounded_rect(
            island.x,
            island.y,
            island.width,
            island.height,
            look.island_radius,
        );

        // Single-module island: highlight the whole island background.
        // Grouped island: always use normal background; per-segment rects follow.
        let island_bg = if is_single {
            seg_bg(palette, Some((island_idx, 0)), hover_seg, active_seg)
        } else {
            palette.background
        };
        ctx.set_paint(color(island_bg));
        ctx.fill_path(&island_path);

        // Per-segment highlight rects for grouped islands, clipped to the island shape.
        if !is_single {
            ctx.push_clip_layer(&island_path);

            let n = island.segments.len();
            for (seg_idx, seg) in island.segments.iter().enumerate() {
                let bg = seg_bg(palette, Some((island_idx, seg_idx)), hover_seg, active_seg);
                if bg == palette.background {
                    continue;
                }
                // Distribute the segment gap evenly: each segment owns half on each side,
                // except at the island edges where the full island boundary is used.
                let half_gap = look.segment_gap / 2.0;
                let left = if seg_idx == 0 {
                    island.x
                } else {
                    seg.x - half_gap
                };
                let right = if seg_idx == n - 1 {
                    island.x + island.width
                } else {
                    seg.x + seg.width + half_gap
                };
                ctx.set_paint(color(bg));
                ctx.fill_rect(&Rect::new(left, island.y, right, island.y + island.height));
            }

            ctx.pop_layer();
        }

        for seg in &island.segments {
            match seg.shows {
                Shows::Label => {
                    draw_segment_text(&mut ctx, font, palette, seg, scale);
                }
                Shows::Icon => {
                    if let Some(name) = &seg.icon {
                        draw_segment_icon(&mut ctx, icons, name, look.font_size, seg, scale);
                    }
                }
                Shows::IconLabel => {
                    let size = look.font_size;
                    let icon_w = size + icon_text_gap(look.font_size);
                    if let Some(name) = &seg.icon {
                        let icon_slot = PillSegment {
                            width: size,
                            ..seg.clone()
                        };
                        draw_segment_icon(&mut ctx, icons, name, size, &icon_slot, scale);
                    }
                    let text_slot = PillSegment {
                        x: seg.x + icon_w,
                        width: (seg.width - icon_w).max(0.0),
                        ..seg.clone()
                    };
                    draw_segment_text(&mut ctx, font, palette, &text_slot, scale);
                }
            }
        }
    }

    Ok(finish(&mut ctx, font))
}

fn draw_segment_text(
    ctx: &mut RenderContext,
    font: &FontContext,
    palette: &Palette,
    seg: &PillSegment,
    scale: f64,
) {
    let layout = font.layout(&seg.label, seg.markup);
    let tw = f64::from(layout.width());
    if tw <= seg.width + 0.5 {
        let th = f64::from(layout.height());
        let tx = seg.x + (seg.width - tw) / 2.0;
        let ty = seg.y + (seg.height - th) / 2.0;
        draw_layout(ctx, font, &layout, tx, ty, palette.foreground, scale);
        return;
    }
    // Wider than its slot (a side bar narrower than the label): plain text ends in "…";
    // markup, whose spans a cut could split, is clipped to the slot instead.
    let clip = Rect::new(seg.x, seg.y, seg.x + seg.width, seg.y + seg.height).to_path(0.1);
    ctx.push_clip_layer(&clip);
    let layout = if seg.markup {
        layout
    } else {
        font.layout(&ellipsized(font, &seg.label, seg.width), false)
    };
    let th = f64::from(layout.height());
    let ty = seg.y + (seg.height - th) / 2.0;
    draw_layout(ctx, font, &layout, seg.x, ty, palette.foreground, scale);
    ctx.pop_layer();
}

/// The longest start of `text` that fits `width` with "…" after it ("…" alone if none).
pub(crate) fn ellipsized(font: &FontContext, text: &str, width: f64) -> String {
    // The byte end of each character, in order.
    let ends: Vec<usize> = text
        .char_indices()
        .map(|(i, _)| i)
        .skip(1)
        .chain(std::iter::once(text.len()))
        .collect();
    let fits = |n: usize| {
        let cut = ends.get(n.wrapping_sub(1)).copied().unwrap_or(0);
        let candidate = format!("{}…", text[..cut].trim_end());
        (
            f64::from(font.layout(&candidate, false).width()) <= width,
            candidate,
        )
    };
    // Binary search the number of leading characters kept: 0..=ends.len().
    let (mut lo, mut hi) = (0, ends.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if fits(mid).0 {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    fits(lo).1
}

/// Paint an icon centered within the segment rect.
fn draw_segment_icon(
    ctx: &mut RenderContext,
    icons: &mut IconCache,
    name: &str,
    size: f64,
    seg: &PillSegment,
    scale: f64,
) {
    // Loaded at the buffer's resolution, so it is not upscaled.
    let size_px = (size.round() * scale).round() as u32;
    let Some(pixmap) = icons.get(name, size_px) else {
        return;
    };

    let side = f64::from(size_px) / scale;
    let tx = snap(seg.x + (seg.width - side) / 2.0, scale);
    let ty = snap(seg.y + (seg.height - side) / 2.0, scale);

    ctx.set_paint(Image {
        image: ImageSource::Pixmap(Arc::clone(pixmap)),
        sampler: ImageSampler::default(),
    });
    ctx.set_paint_transform(Affine::translate((tx, ty)) * Affine::scale(1.0 / scale));
    ctx.fill_rect(&Rect::new(tx, ty, tx + side, ty + side));
    ctx.reset_paint_transform();
}

/// Resolve the effective background color for a segment key given hover/active state.
fn seg_bg(
    palette: &Palette,
    key: Option<(usize, usize)>,
    hover: Option<(usize, usize)>,
    active: Option<(usize, usize)>,
) -> [u8; 4] {
    if key == active {
        palette
            .active_background
            .unwrap_or_else(|| lighten(palette.background, 0.25))
    } else if key == hover {
        palette
            .hover_background
            .unwrap_or_else(|| lighten(palette.background, 0.12))
    } else {
        palette.background
    }
}
