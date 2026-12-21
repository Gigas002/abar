use abar_core::model::{BarColors, BarLayout, BarSpec, BarStyle, DisplayMode, Island, Segment};
use abar_gui_ui::{FontContext, Shows};

use super::{compute_bar, look, palette, pills};

fn test_spec(layout: BarLayout) -> BarSpec {
    BarSpec::new(
        BarColors {
            background: [0x25, 0x19, 0x16, 255],
            foreground: [0xed, 0x4d, 0xc7, 255],
            ..BarColors::default()
        },
        BarStyle {
            font_name: "sans-serif".to_string(),
            font_size: 14.0,
            bar_padding_x: 8.0,
            bar_padding_y: 4.0,
            island_padding_x: 10.0,
            island_padding_y: 4.0,
            island_radius: 8.0,
            island_gap: 8.0,
            segment_gap: 6.0,
            icon_prefer_theme: false,
        },
        layout,
    )
}

#[test]
fn the_model_becomes_the_design_system_s_values() {
    let mut spec = test_spec(BarLayout {
        left: vec![Island {
            segments: vec![
                Segment::new("a", "<b>a</b>").with_markup(),
                Segment::icon_only("b", "b-icon"),
                Segment {
                    icon_name: Some("c-icon".into()),
                    display_mode: DisplayMode::IconText,
                    ..Segment::new("c", "c")
                },
            ],
        }],
        ..BarLayout::default()
    });
    spec.colors.hover_background = Some([1, 2, 3, 4]);
    let p = palette(&spec.colors);
    assert_eq!(
        (p.background, p.foreground),
        (spec.colors.background, spec.colors.foreground)
    );
    assert_eq!(
        (p.hover_background, p.active_background),
        (Some([1, 2, 3, 4]), None)
    );
    let l = look(&spec.style);
    assert_eq!(
        (
            l.font_size,
            l.island_padding_x,
            l.island_padding_y,
            l.island_radius,
            l.segment_gap
        ),
        (14.0, 10.0, 4.0, 8.0, 6.0)
    );
    let font = FontContext::new("sans-serif", 14.0).unwrap();
    let computed = compute_bar(&spec, 600, None, &|t, _| font.measure(t));
    let pills = pills(&computed);
    let island = &computed.islands[0];
    assert_eq!(
        (pills[0].x, pills[0].y, pills[0].width, pills[0].height),
        (island.x, island.y, island.width, island.height)
    );
    let shows: Vec<_> = pills[0].segments.iter().map(|s| s.shows).collect();
    assert_eq!(shows, [Shows::Label, Shows::Icon, Shows::IconLabel]);
    let a = &pills[0].segments[0];
    assert_eq!(
        (a.label.as_str(), a.markup, a.icon.as_deref()),
        ("<b>a</b>", true, None)
    );
    assert_eq!(pills[0].segments[1].icon.as_deref(), Some("b-icon"));
    let placed = &island.segments[2];
    let c = &pills[0].segments[2];
    assert_eq!(
        (c.x, c.y, c.width, c.height),
        (placed.x, placed.y, placed.width, placed.height)
    );
}
