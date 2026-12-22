use abar_core::PointerAction;
use abar_core::model::{DisplayMode, SegmentEvents};

use super::{command_at, hit_test};
use crate::screens::bar::view_model::layout::{ComputedBar, PlacedIsland, PlacedSegment};

fn sample_bar() -> ComputedBar {
    ComputedBar {
        width: 400,
        height: 32,
        vertical: false,
        islands: vec![
            PlacedIsland {
                x: 8.0,
                y: 4.0,
                width: 80.0,
                height: 24.0,
                segments: vec![PlacedSegment {
                    module_id: "clock".into(),
                    label: "clock".into(),
                    icon_name: None,
                    display_mode: DisplayMode::TextOnly,
                    events: SegmentEvents::default(),
                    use_markup: false,
                    submenu: Vec::new(),
                    tooltip: None,
                    x: 20.0,
                    y: 8.0,
                    width: 56.0,
                    height: 16.0,
                }],
            },
            PlacedIsland {
                x: 300.0,
                y: 4.0,
                width: 90.0,
                height: 24.0,
                segments: vec![
                    PlacedSegment {
                        module_id: "kb".into(),
                        label: "kb".into(),
                        icon_name: None,
                        display_mode: DisplayMode::TextOnly,
                        events: SegmentEvents::default(),
                        use_markup: false,
                        submenu: Vec::new(),
                        tooltip: None,
                        x: 312.0,
                        y: 8.0,
                        width: 30.0,
                        height: 16.0,
                    },
                    PlacedSegment {
                        module_id: "tray".into(),
                        label: "tray".into(),
                        icon_name: None,
                        display_mode: DisplayMode::TextOnly,
                        events: SegmentEvents::default(),
                        use_markup: false,
                        submenu: Vec::new(),
                        tooltip: None,
                        x: 350.0,
                        y: 8.0,
                        width: 32.0,
                        height: 16.0,
                    },
                ],
            },
        ],
    }
}

#[test]
fn hit_test_finds_segment_center() {
    let bar = sample_bar();
    let hit = hit_test(&bar, 48.0, 16.0).expect("clock segment");
    assert_eq!(hit.module_id, "clock");
}

#[test]
fn hit_test_picks_segment_by_x_inside_grouped_island() {
    let bar = sample_bar();
    let hit = hit_test(&bar, 360.0, 16.0).expect("tray segment");
    assert_eq!(hit.module_id, "tray");
}

#[test]
fn hit_test_misses_outside_bar() {
    let bar = sample_bar();
    assert!(hit_test(&bar, 200.0, 200.0).is_none());
}

#[test]
fn hit_test_misses_gap_between_segments_in_group() {
    // x=346 falls in the horizontal gap between kb (312..342) and tray (350..382)
    let bar = sample_bar();
    assert!(hit_test(&bar, 346.0, 16.0).is_none());
}

fn one_segment(events: SegmentEvents) -> ComputedBar {
    ComputedBar {
        width: 100,
        height: 20,
        vertical: false,
        islands: vec![PlacedIsland {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 20.0,
            segments: vec![PlacedSegment {
                module_id: "test".into(),
                label: "t".into(),
                icon_name: None,
                display_mode: DisplayMode::TextOnly,
                events,
                use_markup: false,
                submenu: Vec::new(),
                tooltip: None,
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 20.0,
            }],
        }],
    }
}

#[test]
fn a_click_runs_the_segment_s_command() {
    let bar = one_segment(SegmentEvents {
        on_left_click: Some("touch clicked".into()),
        on_scroll_down: Some("down".into()),
        ..SegmentEvents::default()
    });
    assert_eq!(
        command_at(&bar, 10.0, 10.0, PointerAction::LeftClick),
        Some("touch clicked")
    );
    assert_eq!(
        command_at(&bar, 10.0, 10.0, PointerAction::ScrollDown),
        Some("down")
    );
    assert_eq!(
        command_at(&bar, 10.0, 10.0, PointerAction::RightClick),
        None
    );
    assert_eq!(
        command_at(&bar, 150.0, 10.0, PointerAction::LeftClick),
        None,
        "off the bar"
    );
}
