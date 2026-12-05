//! The bar and its popups painted by `abar-gui-ui`, from the bar's model: the model's
//! colors, spacing and placed islands become the design system's plain values. Moves to
//! abar with the loop (docs/PLAN.md).

use abar_gui_ui::{IconCache, Look, Palette, Pill, PillSegment, Shows};

use crate::error::AbarError;
use crate::layout::ComputedBar;
use crate::model::{BarColors, BarSpec, BarStyle, DisplayMode, SubmenuItemConfig};

pub use abar_gui_ui::{FontContext, Frame, scaled_size};

#[cfg(test)]
mod tests;

/// Frame buffer plus layout geometry for hit-testing pointer input.
#[derive(Debug, Clone)]
pub struct PaintOutput {
    /// The pixels.
    pub frame: Frame,
    /// Where each island and segment landed.
    pub computed: ComputedBar,
}

/// The design system's colors for `colors`.
pub fn palette(colors: &BarColors) -> Palette {
    Palette {
        background: colors.background,
        foreground: colors.foreground,
        hover_background: colors.hover_background,
        active_background: colors.active_background,
    }
}

/// The design system's sizes for `style`.
pub fn look(style: &BarStyle) -> Look {
    Look {
        font_size: style.font_size,
        island_padding_x: style.island_padding_x,
        island_padding_y: style.island_padding_y,
        island_radius: style.island_radius,
        segment_gap: style.segment_gap,
    }
}

/// The pills to paint for a laid-out bar.
pub fn pills(computed: &ComputedBar) -> Vec<Pill> {
    computed
        .islands
        .iter()
        .map(|island| Pill {
            x: island.x,
            y: island.y,
            width: island.width,
            height: island.height,
            segments: island
                .segments
                .iter()
                .map(|seg| PillSegment {
                    label: seg.label.clone(),
                    markup: seg.use_markup,
                    icon: seg.icon_name.clone(),
                    shows: match seg.display_mode {
                        DisplayMode::TextOnly => Shows::Label,
                        DisplayMode::IconOnly => Shows::Icon,
                        DisplayMode::IconText => Shows::IconLabel,
                    },
                    x: seg.x,
                    y: seg.y,
                    width: seg.width,
                    height: seg.height,
                })
                .collect(),
        })
        .collect()
}

/// Paint the full bar into a CPU buffer.
pub fn paint_bar(
    spec: &BarSpec,
    bar_width: u32,
    icons: &mut IconCache,
) -> Result<PaintOutput, AbarError> {
    let font = FontContext::new(&spec.style.font_name, spec.style.font_size)?;
    let computed = crate::layout::compute_bar(spec, bar_width, &|text, is_markup| {
        if is_markup {
            font.measure_markup(text)
        } else {
            font.measure(text)
        }
    });
    let frame = paint_computed(spec, &computed, &font, icons, None, None, 1.0)?;
    Ok(PaintOutput { frame, computed })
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
) -> Result<Frame, AbarError> {
    Ok(abar_gui_ui::paint_bar(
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
    )?)
}

/// Paint a submenu popup into a CPU buffer, each item `item_height` high, at `scale`.
pub fn paint_submenu(
    items: &[SubmenuItemConfig],
    style: &BarStyle,
    colors: &BarColors,
    hovered: Option<usize>,
    item_height: f64,
    font: &FontContext,
    scale: f64,
) -> Result<Frame, AbarError> {
    let rows: Vec<String> = items.iter().map(|i| i.content.clone()).collect();
    Ok(abar_gui_ui::paint_rows(
        &rows,
        &look(style),
        &palette(colors),
        hovered,
        item_height,
        font,
        scale,
    )?)
}
