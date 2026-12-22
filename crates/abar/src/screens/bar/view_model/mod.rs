//! What the bar's view shows, from its state: the islands laid out and placed, the segment
//! under the pointer and the command a click runs there, and the model's colors, spacing
//! and placed islands as `abar-gui-ui`'s plain values.

use abar_core::model::{BarColors, BarStyle, DisplayMode};
use abar_gui_ui::{Look, Palette, Pill, PillSegment, Shows};

pub mod hit_test;
pub mod layout;

pub use hit_test::{command_at, hit_test, segment_coords_at};
pub use layout::{ComputedBar, PlacedSegment, compute_bar};

#[cfg(test)]
mod tests;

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
