use crate::app::layout::compute_bar;
use crate::app::paint::{FontContext, paint_bar, paint_computed};
use abar_gui_ui::IconCache;
use libabar::model::{BarColors, BarLayout, BarSpec, BarStyle, Island, Segment};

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

fn pixel_bgra(data: &[u8], stride: i32, x: u32, y: u32) -> [u8; 4] {
    let offset = (y as usize) * stride as usize + (x as usize) * 4;
    let mut px = [0u8; 4];
    px.copy_from_slice(&data[offset..offset + 4]);
    px
}

#[test]
fn painted_island_has_background_pixel() {
    let spec = test_spec(BarLayout {
        left: vec![Island {
            segments: vec![Segment::new("clock", "clock")],
        }],
        ..BarLayout::default()
    });
    let font = FontContext::new(&spec.style.font_name, spec.style.font_size).expect("sans-serif");
    let computed = compute_bar(&spec, 400, &|t, _| font.measure(t));
    let mut icons = IconCache::with_dirs(vec![], "hicolor");
    let frame =
        paint_computed(&spec, &computed, &font, &mut icons, None, None, 1.0).expect("paint");

    let island = &computed.islands[0];
    let sx = (island.x + 3.0) as u32;
    let sy = (island.y + 3.0) as u32;
    let px = pixel_bgra(&frame.data, frame.stride, sx, sy);
    assert_eq!(px, spec.colors.background);
}

#[test]
fn transparent_gap_between_regions() {
    let spec = test_spec(BarLayout {
        left: vec![Island {
            segments: vec![Segment::new("l", "L")],
        }],
        center: vec![Island {
            segments: vec![Segment::new("c", "C")],
        }],
        right: vec![Island {
            segments: vec![Segment::new("r", "R")],
        }],
    });
    let mut icons = IconCache::with_dirs(vec![], "hicolor");
    let painted = paint_bar(&spec, 600, &mut icons).expect("paint");
    let computed = &painted.computed;
    let frame = &painted.frame;

    let gap_x = (computed.islands[0].x + computed.islands[0].width + 20.0) as u32;
    let px = pixel_bgra(&frame.data, frame.stride, gap_x.min(frame.width - 1), 4);
    assert_eq!(px, [0, 0, 0, 0]);
}

#[test]
fn icon_segment_paints_non_transparent_pixels() {
    let dir = tempfile::tempdir().unwrap();
    let icon_base = dir.path().join("icons");
    let icon_dir = icon_base.join("hicolor").join("48x48").join("apps");
    std::fs::create_dir_all(&icon_dir).unwrap();
    let icon_path = icon_dir.join("test-module.png");

    // Solid red icon
    abar_gui_ui::testing::write_test_png(&icon_path, 48);

    let spec = test_spec(BarLayout {
        left: vec![Island {
            segments: vec![Segment::icon_only("test-module", "test-module")],
        }],
        ..BarLayout::default()
    });
    let mut icons = IconCache::with_dirs(vec![icon_base], "hicolor");
    let painted = paint_bar(&spec, 400, &mut icons).expect("paint");
    let frame = &painted.frame;
    let island = &painted.computed.islands[0];
    let seg = &island.segments[0];

    // Center of the icon segment should have non-zero alpha (the icon was painted).
    let cx = (seg.x + seg.width / 2.0) as u32;
    let cy = (seg.y + seg.height / 2.0) as u32;
    let px = pixel_bgra(
        &frame.data,
        frame.stride,
        cx.min(frame.width - 1),
        cy.min(frame.height - 1),
    );
    assert_ne!(px[3], 0, "icon pixel should be non-transparent");
}

#[test]
fn markup_foreground_reaches_pixels() {
    let spec = test_spec(BarLayout {
        left: vec![Island {
            segments: vec![
                Segment::new("ws", r##"<span foreground="#00ff00">████</span>"##).with_markup(),
            ],
        }],
        ..BarLayout::default()
    });
    let mut icons = IconCache::with_dirs(vec![], "hicolor");
    let painted = paint_bar(&spec, 400, &mut icons).expect("paint");
    let frame = &painted.frame;
    let seg = &painted.computed.islands[0].segments[0];

    // Some pixel inside the segment must be (mostly) pure green in BGRA.
    let mut found = false;
    for y in seg.y as u32..(seg.y + seg.height) as u32 {
        for x in seg.x as u32..(seg.x + seg.width) as u32 {
            let [b, g, r, a] = pixel_bgra(&frame.data, frame.stride, x, y);
            if a == 255 && g > 200 && r < 40 && b < 40 {
                found = true;
            }
        }
    }
    assert!(found, "expected green glyph pixels from markup span");
}

#[test]
fn the_model_becomes_the_design_system_s_values() {
    use abar_gui_ui::Shows;

    use crate::app::paint::{look, palette, pills};
    use libabar::model::DisplayMode;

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
    let computed = compute_bar(&spec, 600, &|t, _| font.measure(t));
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
