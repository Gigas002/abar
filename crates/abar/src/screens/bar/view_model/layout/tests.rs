use super::*;
use abar_core::model::{BarStyle, Island, Segment};

fn fixed_measure(label: &str, _is_markup: bool) -> (f64, f64) {
    let w = label.len() as f64 * 8.0;
    (w, 16.0)
}

#[test]
fn center_row_is_horizontally_centered() {
    let style = BarStyle {
        bar_padding_x: 0.0,
        island_gap: 0.0,
        island_padding_x: 0.0,
        island_padding_y: 0.0,
        ..BarStyle::default()
    };
    let left_island = Island {
        segments: vec![Segment::new("l", "L")],
    };
    let center_island = Island {
        segments: vec![Segment::new("c", "C")],
    };
    let right_island = Island {
        segments: vec![Segment::new("r", "R")],
    };
    let left = [IslandMetrics {
        width: 40.0,
        height: 20.0,
        segment_widths: vec![40.0],
        segment_heights: vec![12.0],
    }];
    let center = [IslandMetrics {
        width: 60.0,
        height: 20.0,
        segment_widths: vec![60.0],
        segment_heights: vec![12.0],
    }];
    let right = [IslandMetrics {
        width: 40.0,
        height: 20.0,
        segment_widths: vec![40.0],
        segment_heights: vec![12.0],
    }];

    let bar = layout_regions(
        200,
        &style,
        RegionLayout {
            islands: &[left_island],
            metrics: &left,
        },
        RegionLayout {
            islands: &[center_island],
            metrics: &center,
        },
        RegionLayout {
            islands: &[right_island],
            metrics: &right,
        },
    );
    let center_island = bar
        .islands
        .iter()
        .find(|i| i.segments.first().is_some_and(|s| s.label == "C"))
        .unwrap();
    assert!(
        (center_island.x - 70.0).abs() < 0.01,
        "x={}",
        center_island.x
    );
}

#[test]
fn grouped_island_has_multiple_segments() {
    let style = BarStyle::default();
    let island = Island {
        segments: vec![Segment::new("a", "a"), Segment::new("b", "bb")],
    };
    let m = measure_island(&island, &style, &fixed_measure);
    assert_eq!(m.segment_widths.len(), 2);
    assert!(m.width > m.segment_widths[0] + m.segment_widths[1]);
}

#[test]
fn icon_text_segment_makes_room_for_icon_and_label() {
    let style = BarStyle::default();
    let mut seg = Segment::new("window", "abc");
    let text_only = measure_island(
        &Island {
            segments: vec![seg.clone()],
        },
        &style,
        &fixed_measure,
    );
    seg.icon_name = Some("firefox".into());
    seg.display_mode = DisplayMode::IconText;
    let with_icon = measure_island(
        &Island {
            segments: vec![seg],
        },
        &style,
        &fixed_measure,
    );
    assert_eq!(
        with_icon.segment_widths[0],
        text_only.segment_widths[0] + style.font_size + icon_text_gap(&style)
    );
    assert_eq!(with_icon.height, text_only.height);
}

fn side_bar(width: Option<f64>) -> BarSpec {
    let island = |labels: &[&str]| Island {
        segments: labels.iter().map(|l| Segment::new(*l, *l)).collect(),
    };
    let layout = abar_core::BarLayout {
        left: vec![island(&["ab", "abcdef"])],
        center: vec![island(&["c"])],
        right: vec![island(&["r"]), island(&["rr"])],
    };
    abar_core::BarSpec::new(
        abar_core::BarColors::default(),
        BarStyle {
            bar_padding_x: 4.0,
            bar_padding_y: 6.0,
            island_padding_x: 5.0,
            island_padding_y: 2.0,
            island_gap: 10.0,
            segment_gap: 3.0,
            ..BarStyle::default()
        },
        layout,
    )
    .with_placement(abar_core::BarPlacement {
        edge: abar_core::BarEdge::Left,
        layer: abar_core::BarLayer::Top,
        width,
    })
}

#[test]
fn a_side_bar_stacks_its_regions_islands_and_segments() {
    let bar = compute_bar(&side_bar(None), 600, None, &fixed_measure);
    assert!(bar.vertical);
    assert_eq!(bar.height, 600, "the compositor's length");
    // The widest stacked segment ("abcdef", 48) and its island's and the bar's padding.
    assert_eq!(bar.width, 48 + 2 * 5 + 2 * 4);
    let [top, center, bottom_a, bottom_b] = &bar.islands[..] else {
        panic!("{:?}", bar.islands);
    };
    // Every island spans the bar less its padding.
    for island in [top, center, bottom_a, bottom_b] {
        assert_eq!((island.x, island.width), (4.0, 58.0));
    }
    // The top island: two segments of 16, a gap of 3, padding of 2 each side.
    assert_eq!((top.y, top.height), (6.0, 16.0 + 3.0 + 16.0 + 4.0));
    let [first, second] = &top.segments[..] else {
        panic!();
    };
    assert_eq!((first.y, second.y), (8.0, 8.0 + 16.0 + 3.0));
    // Segments are centred across the island.
    assert_eq!(first.x, 4.0 + (58.0 - 16.0) / 2.0);
    assert_eq!(second.x, 4.0 + (58.0 - 48.0) / 2.0);
    // The center island is centred down the bar; the bottom ones end at its padding.
    assert_eq!(center.y, (600.0 - 20.0) / 2.0);
    assert_eq!(bottom_b.y + bottom_b.height, 600.0 - 6.0);
    assert_eq!(bottom_a.y + bottom_a.height + 10.0, bottom_b.y);
}

#[test]
fn a_side_bar_s_width_can_be_set_and_cuts_what_is_wider() {
    let bar = compute_bar(&side_bar(Some(30.0)), 600, None, &fixed_measure);
    assert_eq!(bar.width, 30);
    let wide = &bar.islands[0].segments[1];
    // The island is 22 wide (30 less 4 each side) and pads 5 each side.
    assert_eq!(
        wide.width, 12.0,
        "no wider than its island less its padding"
    );
    assert_eq!(wide.x, 4.0 + 5.0);
}

#[test]
fn a_side_bar_keeps_the_width_it_is_given_when_its_config_sets_none() {
    let bar = compute_bar(&side_bar(None), 600, Some(40.0), &fixed_measure);
    assert_eq!(bar.width, 40, "not its widest island's 66");
    assert_eq!(
        bar.islands[0].segments[1].width,
        40.0 - 2.0 * 4.0 - 2.0 * 5.0
    );
}

#[test]
fn a_configured_side_bar_width_wins_over_the_kept_one() {
    let bar = compute_bar(&side_bar(Some(30.0)), 600, Some(40.0), &fixed_measure);
    assert_eq!(bar.width, 30);
}

#[test]
fn a_top_bar_ignores_a_side_width() {
    let spec = side_bar(None).with_placement(abar_core::BarPlacement::default());
    let bar = compute_bar(&spec, 600, Some(40.0), &fixed_measure);
    assert!(!bar.vertical);
    assert_eq!(bar.width, 600);
}

#[test]
fn a_side_bar_hits_the_segment_level_with_the_pointer() {
    let bar = compute_bar(&side_bar(None), 600, None, &fixed_measure);
    let second = &bar.islands[0].segments[1];
    // In the island's padding beside the segment, but in its rows.
    let hit = super::super::hit_test(&bar, 5.0, second.y + 1.0).expect("a segment");
    assert_eq!(hit.module_id, "abcdef");
}
