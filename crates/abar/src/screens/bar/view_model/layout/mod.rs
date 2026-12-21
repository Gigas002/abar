use abar_core::model::{BarSpec, BarStyle, DisplayMode, Island, Segment};

/// Measured island before placement on the bar.
#[derive(Debug, Clone, PartialEq)]
pub struct IslandMetrics {
    /// Width, padding included.
    pub width: f64,
    /// Height, padding included.
    pub height: f64,
    /// Each segment's width, in order.
    pub segment_widths: Vec<f64>,
}

/// Island ready to paint with absolute coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedIsland {
    /// Left edge, from the bar's left.
    pub x: f64,
    /// Top edge, from the bar's top.
    pub y: f64,
    /// Width.
    pub width: f64,
    /// Height.
    pub height: f64,
    /// Its segments, left to right.
    pub segments: Vec<PlacedSegment>,
}

/// A segment placed on the bar: what it shows and does, and where.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedSegment {
    /// The module it shows (`Segment::module_id`).
    pub module_id: String,
    /// The text.
    pub label: String,
    /// The icon, by name or path.
    pub icon_name: Option<String>,
    /// Icon, text or both.
    pub display_mode: DisplayMode,
    /// The commands its clicks and wheel run.
    pub events: abar_core::model::SegmentEvents,
    /// Whether `label` is Pango markup.
    pub use_markup: bool,
    /// Its menu; empty for none.
    pub submenu: Vec<abar_core::model::SubmenuItemConfig>,
    /// Its tooltip, lines split on `\n`.
    pub tooltip: Option<String>,
    /// Left edge, from the bar's left.
    pub x: f64,
    /// Top edge, from the bar's top.
    pub y: f64,
    /// Width.
    pub width: f64,
    /// Height.
    pub height: f64,
}

/// A bar laid out: its size and its islands, in logical pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct ComputedBar {
    /// Width.
    pub width: u32,
    /// Height: the tallest island and the bar's padding.
    pub height: u32,
    /// Every island, left region first.
    pub islands: Vec<PlacedIsland>,
}

/// One bar region's islands and their measured sizes.
pub struct RegionLayout<'a> {
    /// The region's islands.
    pub islands: &'a [Island],
    /// Their sizes, in the same order.
    pub metrics: &'a [IslandMetrics],
}

/// Lay out islands for a bar of `bar_width` pixels using pre-measured sizes.
pub fn layout_regions(
    bar_width: u32,
    style: &BarStyle,
    left: RegionLayout<'_>,
    center: RegionLayout<'_>,
    right: RegionLayout<'_>,
) -> ComputedBar {
    let bar_width = f64::from(bar_width);
    let inner_height = region_inner_height(left.metrics, center.metrics, right.metrics);
    let bar_height = inner_height + 2.0 * style.bar_padding_y;

    let mut islands = Vec::new();

    let center_total = row_width(center.metrics, style.island_gap);
    let right_total = row_width(right.metrics, style.island_gap);

    let x = style.bar_padding_x;
    place_row(
        &mut islands,
        x,
        style,
        bar_height,
        inner_height,
        left.islands,
        left.metrics,
    );

    let center_x = ((bar_width - center_total) / 2.0).max(style.bar_padding_x);
    place_row(
        &mut islands,
        center_x,
        style,
        bar_height,
        inner_height,
        center.islands,
        center.metrics,
    );

    let right_x = (bar_width - style.bar_padding_x - right_total).max(style.bar_padding_x);
    place_row(
        &mut islands,
        right_x,
        style,
        bar_height,
        inner_height,
        right.islands,
        right.metrics,
    );

    ComputedBar {
        width: bar_width.round() as u32,
        height: bar_height.round() as u32,
        islands,
    }
}

fn region_inner_height(
    left: &[IslandMetrics],
    center: &[IslandMetrics],
    right: &[IslandMetrics],
) -> f64 {
    left.iter()
        .chain(center)
        .chain(right)
        .map(|m| m.height)
        .fold(0.0_f64, f64::max)
}

fn row_width(islands: &[IslandMetrics], gap: f64) -> f64 {
    if islands.is_empty() {
        return 0.0;
    }
    let sum: f64 = islands.iter().map(|i| i.width).sum();
    sum + gap * (islands.len().saturating_sub(1) as f64)
}

fn place_row(
    out: &mut Vec<PlacedIsland>,
    mut x: f64,
    style: &BarStyle,
    _bar_height: f64,
    inner_height: f64,
    islands: &[Island],
    metrics: &[IslandMetrics],
) {
    for (island, metric) in islands.iter().zip(metrics) {
        let y = style.bar_padding_y + (inner_height - metric.height) / 2.0;
        let placed = place_island(x, y, metric, style, &island.segments);
        x += metric.width + style.island_gap;
        out.push(placed);
    }
}

fn place_island(
    x: f64,
    y: f64,
    metric: &IslandMetrics,
    style: &BarStyle,
    segments: &[Segment],
) -> PlacedIsland {
    // Derive pad_x from the actual measured width so placement always matches measurement,
    // regardless of whether the island uses text or icon padding.
    let gaps = style.segment_gap * metric.segment_widths.len().saturating_sub(1) as f64;
    let inner_w: f64 = metric.segment_widths.iter().sum::<f64>() + gaps;
    let pad_x = (metric.width - inner_w) / 2.0;
    let mut seg_x = x + pad_x;
    let inner_h = metric.height - 2.0 * style.island_padding_y;
    let seg_y = y + style.island_padding_y;

    let widths = if metric.segment_widths.is_empty() {
        vec![0.0]
    } else {
        metric.segment_widths.clone()
    };

    let placed_segments = segments
        .iter()
        .zip(widths.iter())
        .map(|(segment, &seg_w)| {
            let placed = PlacedSegment {
                module_id: segment.module_id.clone(),
                label: segment.label.clone(),
                icon_name: segment.icon_name.clone(),
                display_mode: segment.display_mode,
                events: segment.events.clone(),
                use_markup: segment.use_markup,
                submenu: segment.submenu.clone(),
                tooltip: segment.tooltip.clone(),
                x: seg_x,
                y: seg_y,
                width: seg_w,
                height: inner_h,
            };
            seg_x += seg_w + style.segment_gap;
            placed
        })
        .collect();

    PlacedIsland {
        x,
        y,
        width: metric.width,
        height: metric.height,
        segments: placed_segments,
    }
}

/// Measure all islands and run the layout pass for `spec` at `bar_width`.
///
/// `measure(text, is_markup)` returns `(width, height)` in pixels.  When `is_markup` is true the
/// text contains Pango markup and measurement must use `set_markup`; otherwise `set_text` is used.
pub fn compute_bar(
    spec: &BarSpec,
    bar_width: u32,
    measure: &impl Fn(&str, bool) -> (f64, f64),
) -> ComputedBar {
    let left_metrics = spec
        .layout
        .left
        .iter()
        .map(|i| measure_island(i, &spec.style, measure))
        .collect::<Vec<_>>();
    let center_metrics = spec
        .layout
        .center
        .iter()
        .map(|i| measure_island(i, &spec.style, measure))
        .collect::<Vec<_>>();
    let right_metrics = spec
        .layout
        .right
        .iter()
        .map(|i| measure_island(i, &spec.style, measure))
        .collect::<Vec<_>>();

    layout_regions(
        bar_width,
        &spec.style,
        RegionLayout {
            islands: &spec.layout.left,
            metrics: &left_metrics,
        },
        RegionLayout {
            islands: &spec.layout.center,
            metrics: &center_metrics,
        },
        RegionLayout {
            islands: &spec.layout.right,
            metrics: &right_metrics,
        },
    )
}

/// Space between the icon and the label of an [`DisplayMode::IconText`] segment.
pub(crate) fn icon_text_gap(style: &BarStyle) -> f64 {
    abar_gui_ui::icon_text_gap(style.font_size)
}

fn measure_island(
    island: &Island,
    style: &BarStyle,
    measure: &impl Fn(&str, bool) -> (f64, f64),
) -> IslandMetrics {
    // Icon-only islands use the measured text line-height so all islands share the same bar
    // height, and derive their x-padding to make the island square (width == height).
    let all_icon = !island.segments.is_empty()
        && island
            .segments
            .iter()
            .all(|s| s.display_mode == DisplayMode::IconOnly);
    let icon_h = if all_icon {
        measure(" ", false).1
    } else {
        style.font_size
    };
    // pad_x chosen so that a single-icon island is square: font_size + 2*pad_x == island_height.
    // island_height = icon_h + 2*island_padding_y, so pad_x = (icon_h - font_size)/2 + island_padding_y.
    let pad_x = if all_icon {
        (icon_h - style.font_size) / 2.0 + style.island_padding_y
    } else {
        style.island_padding_x
    };

    let mut max_h = 0.0_f64;
    let mut segment_widths = Vec::with_capacity(island.segments.len());

    for seg in &island.segments {
        let (w, h) = match seg.display_mode {
            DisplayMode::TextOnly => measure(&seg.label, seg.use_markup),
            DisplayMode::IconOnly => (style.font_size, icon_h),
            DisplayMode::IconText => {
                let (w, h) = measure(&seg.label, seg.use_markup);
                (style.font_size + icon_text_gap(style) + w, h)
            }
        };
        max_h = max_h.max(h);
        segment_widths.push(w);
    }

    if island.segments.is_empty() {
        let (_, h) = measure(" ", false);
        max_h = h;
    }

    let gaps = style.segment_gap * segment_widths.len().saturating_sub(1) as f64;
    let inner_w: f64 = segment_widths.iter().sum::<f64>() + gaps;

    IslandMetrics {
        width: inner_w + 2.0 * pad_x,
        height: max_h + 2.0 * style.island_padding_y,
        segment_widths,
    }
}

#[cfg(test)]
mod tests;
