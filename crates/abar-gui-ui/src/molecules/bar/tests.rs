use super::*;
use crate::testing::write_test_png;

const BG: [u8; 4] = [0x25, 0x19, 0x16, 255];
const HOVER: [u8; 4] = [0x40, 0x40, 0x40, 255];
const PRESSED: [u8; 4] = [0x10, 0x80, 0x10, 255];

fn look() -> Look {
    Look {
        font_size: 14.0,
        island_padding_x: 10.0,
        island_padding_y: 4.0,
        island_radius: 0.0,
        segment_gap: 6.0,
    }
}

fn palette() -> Palette {
    Palette {
        background: BG,
        foreground: [0xff, 0xff, 0xff, 255],
        hover_background: Some(HOVER),
        active_background: Some(PRESSED),
    }
}

fn segment(x: f64, width: f64) -> PillSegment {
    PillSegment {
        label: String::new(),
        x,
        y: 8.0,
        width,
        height: 20.0,
        ..PillSegment::default()
    }
}

/// One single-segment pill at 10..60 and a group of two at 100..200 (segments at
/// 110..140 and 146..190, 6 apart).
fn pills() -> Vec<Pill> {
    vec![
        Pill {
            x: 10.0,
            y: 4.0,
            width: 50.0,
            height: 28.0,
            segments: vec![segment(20.0, 30.0)],
        },
        Pill {
            x: 100.0,
            y: 4.0,
            width: 100.0,
            height: 28.0,
            segments: vec![segment(110.0, 30.0), segment(146.0, 44.0)],
        },
    ]
}

fn paint(hovered: Option<(usize, usize)>, pressed: Option<(usize, usize)>) -> Frame {
    let font = FontContext::new("sans-serif", 14.0).unwrap();
    let mut icons = IconCache::with_dirs(vec![], "hicolor");
    paint_bar(
        &look(),
        &palette(),
        300,
        36,
        &pills(),
        hovered,
        pressed,
        &font,
        &mut icons,
        1.0,
    )
    .unwrap()
}

fn px(frame: &Frame, x: u32, y: u32) -> [u8; 4] {
    let i = (y * frame.width + x) as usize * 4;
    frame.data[i..i + 4].try_into().unwrap()
}

#[test]
fn pills_are_drawn_on_a_clear_bar() {
    let frame = paint(None, None);
    assert_eq!((frame.width, frame.height), (300, 36));
    assert_eq!(px(&frame, 12, 6), BG);
    assert_eq!(px(&frame, 150, 30), BG);
    assert_eq!(px(&frame, 80, 18), [0, 0, 0, 0], "between pills");
    assert_eq!(px(&frame, 250, 18), [0, 0, 0, 0], "after them");
}

#[test]
fn a_single_segment_pill_lights_whole() {
    let frame = paint(Some((0, 0)), None);
    assert_eq!(px(&frame, 12, 6), HOVER);
    assert_eq!(px(&frame, 105, 6), BG, "only the hovered one");
    let frame = paint(Some((0, 0)), Some((0, 0)));
    assert_eq!(px(&frame, 12, 6), PRESSED, "pressed wins over hovered");
}

#[test]
fn a_segment_of_a_group_lights_its_share_to_half_the_gap() {
    let frame = paint(Some((1, 1)), None);
    // The second segment's share starts 3 before it and runs to the pill's edge.
    assert_eq!(px(&frame, 142, 6), BG);
    assert_eq!(px(&frame, 143, 6), HOVER);
    assert_eq!(px(&frame, 199, 6), HOVER);
    assert_eq!(px(&frame, 102, 6), BG, "the first segment stays");
    let frame = paint(None, Some((1, 0)));
    assert_eq!(px(&frame, 100, 6), PRESSED, "from the pill's own edge");
    assert_eq!(px(&frame, 142, 6), PRESSED);
    assert_eq!(px(&frame, 143, 6), BG);
}

#[test]
fn unset_hover_and_pressed_colors_lighten_the_background() {
    let font = FontContext::new("sans-serif", 14.0).unwrap();
    let mut icons = IconCache::with_dirs(vec![], "hicolor");
    let palette = Palette {
        hover_background: None,
        active_background: None,
        ..palette()
    };
    let draw = |hovered, pressed, icons: &mut IconCache| {
        paint_bar(
            &look(),
            &palette,
            300,
            36,
            &pills(),
            hovered,
            pressed,
            &font,
            icons,
            1.0,
        )
        .unwrap()
    };
    let hovered = draw(Some((0, 0)), None, &mut icons);
    assert_eq!(px(&hovered, 12, 6), crate::atoms::canvas::lighten(BG, 0.12));
    let pressed = draw(None, Some((0, 0)), &mut icons);
    assert_eq!(px(&pressed, 12, 6), crate::atoms::canvas::lighten(BG, 0.25));
}

#[test]
fn labels_icons_and_both_are_drawn_where_their_segment_is() {
    let dir = tempfile::tempdir().unwrap();
    let apps = dir.path().join("hicolor/14x14/apps");
    std::fs::create_dir_all(&apps).unwrap();
    write_test_png(&apps.join("red.png"), 14);
    let font = FontContext::new("sans-serif", 14.0).unwrap();
    let mut icons = IconCache::with_dirs(vec![dir.path().to_owned()], "hicolor");
    let mut pills = pills();
    pills[0].segments[0] = PillSegment {
        label: "Hi".into(),
        ..pills[0].segments[0].clone()
    };
    pills[1].segments[0] = PillSegment {
        icon: Some("red".into()),
        shows: Shows::Icon,
        ..pills[1].segments[0].clone()
    };
    pills[1].segments[1] = PillSegment {
        label: "x".into(),
        icon: Some("red".into()),
        shows: Shows::IconLabel,
        ..pills[1].segments[1].clone()
    };
    let frame = paint_bar(
        &look(),
        &palette(),
        300,
        36,
        &pills,
        None,
        None,
        &font,
        &mut icons,
        1.0,
    )
    .unwrap();
    let in_box = |x0: u32, x1: u32, f: &dyn Fn([u8; 4]) -> bool| {
        (8..28).any(|y| (x0..x1).any(|x| f(px(&frame, x, y))))
    };
    let red = |p: [u8; 4]| p == [0, 0, 255, 255];
    let white = |p: [u8; 4]| p[0] > 200 && p[1] > 200 && p[2] > 200;
    assert!(in_box(20, 50, &white), "the label");
    assert!(in_box(110, 140, &red), "the icon, centred");
    assert!(in_box(146, 160, &red), "the icon first…");
    assert!(in_box(165, 190, &white), "…then the label after the gap");
    assert!(!in_box(165, 190, &red));
}

#[test]
fn a_bar_too_wide_to_paint_is_an_error() {
    let font = FontContext::new("sans-serif", 14.0).unwrap();
    let mut icons = IconCache::with_dirs(vec![], "hicolor");
    let err = paint_bar(
        &look(),
        &palette(),
        70_000,
        30,
        &[],
        None,
        None,
        &font,
        &mut icons,
        1.0,
    )
    .unwrap_err();
    assert!(err.to_string().contains("too large"), "{err}");
}

#[test]
fn a_label_wider_than_its_slot_ends_in_an_ellipsis_that_fits() {
    let font = FontContext::new("sans-serif", 14.0).unwrap();
    let label = "a window title far too long for a side bar";
    let cut = ellipsized(&font, label, 80.0);
    assert!(cut.ends_with('…'), "{cut:?}");
    assert!(label.starts_with(cut.trim_end_matches('…')), "{cut:?}");
    assert!(f64::from(font.layout(&cut, false).width()) <= 80.0);
    assert!(cut.chars().count() > 2, "keeps what fits: {cut:?}");
    assert_eq!(ellipsized(&font, label, 1.0), "…", "nothing fits");
}

#[test]
fn a_cut_label_draws_nothing_outside_its_segment() {
    let font = FontContext::new("sans-serif", 14.0).unwrap();
    let mut icons = IconCache::with_dirs(vec![], "hicolor");
    let pill = Pill {
        x: 100.0,
        y: 4.0,
        width: 60.0,
        height: 28.0,
        segments: vec![PillSegment {
            label: "a window title far too long for a side bar".into(),
            ..segment(110.0, 40.0)
        }],
    };
    let frame = paint_bar(
        &look(),
        &palette(),
        300,
        36,
        &[pill],
        None,
        None,
        &font,
        &mut icons,
        1.0,
    )
    .unwrap();
    for y in 0..36 {
        for x in (0..100).chain(160..300) {
            assert_eq!(
                px(&frame, x, y),
                [0, 0, 0, 0],
                "outside the pill at {x},{y}"
            );
        }
    }
    let inked = (110..150).any(|x| (8..28).any(|y| px(&frame, x, y) != BG));
    assert!(inked, "the cut label is drawn");
}
