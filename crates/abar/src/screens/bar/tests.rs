use std::time::{Duration, Instant};

use abar_core::PointerAction;
use abar_core::model::{BarLayout, Island, Segment, SegmentEvents, SubmenuItemConfig};
use abar_core::modules::{ModuleUpdate, Pending};
use abar_gui_ui::IconCache;
use abar_wayland::{BarId, Button, Event, PopupId, Target};

use super::view_model::{ComputedBar, compute_bar};
use super::{BarScreen, Highlight, Menu, Request, TOOLTIP_DELAY, Tooltip};
use crate::testing::{FakeClock, pending, spec};

const BAR: BarId = BarId(7);

/// Every segment is 10 px per character, 20 px high.
fn measure(text: &str, _markup: bool) -> (f64, f64) {
    (text.chars().count() as f64 * 10.0, 20.0)
}

/// A bar with a clock, a segment with a tooltip and a command, and one with a submenu,
/// configured and laid out 800 px wide.
fn screen() -> BarScreen {
    let layout = BarLayout {
        left: vec![Island {
            segments: vec![
                Segment::new("clock", "12:00"),
                Segment {
                    tooltip: Some("first\nsecond".into()),
                    events: SegmentEvents {
                        on_left_click: Some("left".into()),
                        on_scroll_up: Some("up".into()),
                        ..SegmentEvents::default()
                    },
                    ..Segment::new("tip", "tip")
                },
                Segment {
                    submenu: vec![
                        SubmenuItemConfig {
                            content: "One".into(),
                            action: "one".into(),
                        },
                        SubmenuItemConfig {
                            content: "Two".into(),
                            action: "two".into(),
                        },
                    ],
                    ..Segment::new("menu", "menu")
                },
            ],
        }],
        ..BarLayout::default()
    };
    let mut screen = BarScreen::new(
        spec(layout),
        #[cfg(feature = "tray")]
        None,
    );
    let configured = screen.handle(
        Event::Configure {
            bar: BAR,
            width: 800,
            height: 0,
        },
        Instant::now(),
    );
    assert_eq!(
        configured,
        [Request::Paint {
            bar: BAR,
            failure: "configure handling failed",
            fatal: true
        }]
    );
    lay_out(&mut screen);
    screen
}

fn lay_out(screen: &mut BarScreen) {
    let computed = compute_bar(screen.spec(), 800, None, &measure);
    screen.laid_out(BAR, computed);
}

/// The middle of segment `idx`.
fn at(screen: &BarScreen, idx: usize) -> (f64, f64) {
    let computed = compute_bar(screen.spec(), 800, None, &measure);
    let seg = &computed.islands[0].segments[idx];
    (seg.x + seg.width / 2.0, seg.y + seg.height / 2.0)
}

fn enter(screen: &mut BarScreen, idx: usize, now: Instant) -> Vec<Request> {
    let (x, y) = at(screen, idx);
    screen.handle(
        Event::Enter {
            target: Target::Bar(BAR),
            x,
            y,
        },
        now,
    )
}

fn hover_paint() -> Request {
    Request::Paint {
        bar: BAR,
        failure: "hover repaint failed",
        fatal: false,
    }
}

#[test]
fn only_a_painted_bar_repaints_for_a_new_scale() {
    let mut fresh = BarScreen::new(
        spec(BarLayout::default()),
        #[cfg(feature = "tray")]
        None,
    );
    assert!(
        fresh
            .handle(Event::Rescaled { bar: BAR }, Instant::now())
            .is_empty()
    );
    let mut screen = screen();
    assert_eq!(
        screen.handle(Event::Rescaled { bar: BAR }, Instant::now()),
        [Request::Paint {
            bar: BAR,
            failure: "repaint for a new scale failed",
            fatal: false
        }]
    );
}

#[test]
fn hovering_a_segment_repaints_it_and_its_tooltip_follows_after_the_delay() {
    let mut screen = screen();
    let now = Instant::now();
    assert_eq!(enter(&mut screen, 1, now), [hover_paint()]);
    assert_eq!(screen.highlight(BAR).hovered, Some((0, 1)));
    assert_eq!(screen.highlight(BAR).pressed, None);
    assert_eq!(
        screen.highlight(BarId(1)),
        Highlight::default(),
        "other bars"
    );
    assert_eq!(screen.tooltip_timeout(now), Some(TOOLTIP_DELAY));

    let early = now + TOOLTIP_DELAY - Duration::from_millis(1);
    assert!(screen.due_tooltip(early).is_empty());
    let shown = screen.due_tooltip(now + TOOLTIP_DELAY);
    let Request::OpenTooltip { bar, lines, anchor } = &shown[0] else {
        panic!("{shown:?}");
    };
    let (x, _) = at(&screen, 1);
    assert_eq!(*bar, BAR);
    assert_eq!(lines, &["first", "second"]);
    assert!(anchor.x < x && x < anchor.x + anchor.width);
    assert_eq!(screen.tooltip_timeout(now), None, "shown once");

    screen.tooltip_opened(Tooltip {
        popup: PopupId(3),
        lines: lines.clone(),
        line_height: 20.0,
        width: 50,
    });
    let left = screen.handle(
        Event::Leave {
            target: Target::Bar(BAR),
        },
        now,
    );
    assert_eq!(
        left,
        [
            Request::ClosePopup(PopupId(3)),
            Request::Paint {
                bar: BAR,
                failure: "leave repaint failed",
                fatal: false
            }
        ]
    );
    assert_eq!(screen.highlight(BAR), Highlight::default());
}

#[test]
fn a_segment_without_a_tooltip_shows_none() {
    let mut screen = screen();
    let now = Instant::now();
    enter(&mut screen, 0, now);
    assert!(screen.due_tooltip(now + TOOLTIP_DELAY).is_empty());
}

#[test]
fn moving_within_a_segment_changes_nothing() {
    let mut screen = screen();
    let now = Instant::now();
    enter(&mut screen, 1, now);
    let (x, y) = at(&screen, 1);
    assert!(
        screen
            .handle(Event::Motion { x: x + 1.0, y }, now)
            .is_empty()
    );
    let (x, y) = at(&screen, 0);
    assert_eq!(screen.handle(Event::Motion { x, y }, now), [hover_paint()]);
}

#[test]
fn a_press_shows_pressed_then_acts_and_the_release_repaints() {
    let mut screen = screen();
    let now = Instant::now();
    enter(&mut screen, 1, now);
    let pressed = screen.handle(
        Event::Button {
            button: Button::Left,
            pressed: true,
        },
        now,
    );
    assert_eq!(
        pressed,
        [
            Request::Paint {
                bar: BAR,
                failure: "press repaint failed",
                fatal: false
            },
            Request::Pointer(PointerAction::LeftClick)
        ]
    );
    assert_eq!(
        screen.highlight(BAR),
        Highlight {
            hovered: Some((0, 1)),
            pressed: Some((0, 1))
        }
    );
    assert_eq!(
        screen.tooltip_timeout(now),
        None,
        "a press cancels the tooltip"
    );
    let released = screen.handle(
        Event::Button {
            button: Button::Left,
            pressed: false,
        },
        now,
    );
    assert_eq!(
        released,
        [Request::Paint {
            bar: BAR,
            failure: "release repaint failed",
            fatal: false
        }]
    );
    let other = screen.handle(
        Event::Button {
            button: Button::Other(0x113),
            pressed: true,
        },
        now,
    );
    assert_eq!(
        other.len(),
        1,
        "a side button only shows the press: {other:?}"
    );
}

#[test]
fn a_click_runs_its_segment_s_command() {
    let mut screen = screen();
    enter(&mut screen, 1, Instant::now());
    let mut clock = FakeClock::default();
    assert_eq!(
        screen.pointer_action(PointerAction::LeftClick, &mut clock),
        [Request::Run("left".into())]
    );
    assert_eq!(
        screen.pointer_action(PointerAction::ScrollUp, &mut clock),
        [Request::Run("up".into())]
    );
    assert!(
        screen
            .pointer_action(PointerAction::RightClick, &mut clock)
            .is_empty()
    );
    assert!(clock.cycled.is_empty(), "not on the clock");
}

#[test]
fn the_wheel_steps_one_action_per_notch() {
    let mut screen = screen();
    let now = Instant::now();
    assert_eq!(
        screen.handle(Event::Scroll { steps: -2 }, now),
        vec![Request::Pointer(PointerAction::ScrollUp); 2]
    );
    assert_eq!(
        screen.handle(Event::Scroll { steps: 1 }, now),
        [Request::Pointer(PointerAction::ScrollDown)]
    );
}

#[test]
fn the_clock_cycles_and_every_bar_repaints() {
    let mut screen = screen();
    enter(&mut screen, 0, Instant::now());
    let mut clock = FakeClock {
        label: Some("13:00 UTC".into()),
        ..FakeClock::default()
    };
    assert_eq!(
        screen.pointer_action(PointerAction::RightClick, &mut clock),
        [Request::PaintAll {
            failure: "clock update repaint failed"
        }]
    );
    assert_eq!(screen.spec().layout.left[0].segments[0].label, "13:00 UTC");
    assert!(
        screen
            .pointer_action(PointerAction::LeftClick, &mut clock)
            .is_empty()
    );
    assert_eq!(
        clock.cycled,
        [PointerAction::RightClick],
        "a left click is not a cycle"
    );

    let mut nothing = FakeClock::default();
    assert!(
        screen
            .pointer_action(PointerAction::ScrollDown, &mut nothing)
            .is_empty()
    );
}

#[test]
fn a_submenu_opens_and_its_item_runs() {
    let mut screen = screen();
    let now = Instant::now();
    enter(&mut screen, 2, now);
    let mut clock = FakeClock::default();
    let opened = screen.pointer_action(PointerAction::LeftClick, &mut clock);
    let [Request::OpenMenu { bar, items, .. }] = opened.as_slice() else {
        panic!("{opened:?}");
    };
    assert_eq!((*bar, items.len()), (BAR, 2));
    screen.menu_opened(Menu {
        popup: PopupId(9),
        items: items.clone(),
        hovered: None,
        item_height: 20.0,
        width: 60,
    });

    let on_menu = screen.handle(
        Event::Enter {
            target: Target::Popup(PopupId(9)),
            x: 5.0,
            y: 25.0,
        },
        now,
    );
    assert_eq!(
        on_menu,
        [Request::PaintMenu {
            failure: "submenu hover repaint failed"
        }]
    );
    assert_eq!(screen.menu().and_then(|m| m.hovered), Some(1));
    let clicked = screen.handle(
        Event::Button {
            button: Button::Left,
            pressed: true,
        },
        now,
    );
    assert_eq!(
        clicked,
        [Request::ClosePopup(PopupId(9)), Request::Run("two".into())]
    );
    assert!(screen.menu().is_none());
}

#[test]
fn a_second_click_on_the_segment_closes_its_menu() {
    let mut screen = screen();
    enter(&mut screen, 2, Instant::now());
    let mut clock = FakeClock::default();
    screen.pointer_action(PointerAction::LeftClick, &mut clock);
    screen.menu_opened(Menu {
        popup: PopupId(1),
        items: Vec::new(),
        hovered: None,
        item_height: 20.0,
        width: 60,
    });
    assert_eq!(
        screen.pointer_action(PointerAction::LeftClick, &mut clock),
        [Request::ClosePopup(PopupId(1))]
    );
}

#[test]
fn esc_a_click_elsewhere_or_the_compositor_close_the_menu() {
    let now = Instant::now();
    let menu = || Menu {
        popup: PopupId(4),
        items: Vec::new(),
        hovered: None,
        item_height: 20.0,
        width: 60,
    };
    let mut screen = screen();
    screen.menu_opened(menu());
    assert_eq!(
        screen.handle(Event::Escape, now),
        [Request::ClosePopup(PopupId(4))]
    );
    assert!(screen.handle(Event::Escape, now).is_empty());

    screen.menu_opened(menu());
    let elsewhere = screen.handle(
        Event::Button {
            button: Button::Right,
            pressed: true,
        },
        now,
    );
    assert_eq!(elsewhere, [Request::ClosePopup(PopupId(4))]);

    screen.menu_opened(menu());
    let done = screen.handle(
        Event::PopupDone {
            popup: Some(PopupId(4)),
        },
        now,
    );
    assert_eq!(done, [Request::ClosePopup(PopupId(4))]);
}

#[test]
fn a_configured_popup_is_painted() {
    let mut screen = screen();
    let now = Instant::now();
    screen.tooltip_opened(Tooltip {
        popup: PopupId(2),
        lines: vec!["t".into()],
        line_height: 20.0,
        width: 10,
    });
    let failure = "popup configure repaint failed";
    assert_eq!(
        screen.handle(
            Event::PopupConfigure {
                popup: Some(PopupId(2))
            },
            now
        ),
        [Request::PaintTooltip { failure }]
    );
    assert_eq!(
        screen.handle(Event::PopupConfigure { popup: None }, now),
        [Request::PaintMenu { failure }]
    );
    assert_eq!(
        screen.handle(
            Event::PopupDone {
                popup: Some(PopupId(2))
            },
            now
        ),
        [Request::ClosePopup(PopupId(2))]
    );
    assert!(screen.tooltip().is_none());
}

#[test]
fn a_bar_that_goes_away_takes_the_pointer_and_the_tooltip_with_it() {
    let mut screen = screen();
    let now = Instant::now();
    enter(&mut screen, 1, now);
    screen.tooltip_opened(Tooltip {
        popup: PopupId(5),
        lines: Vec::new(),
        line_height: 20.0,
        width: 10,
    });
    assert_eq!(screen.bar_gone(BAR), [Request::ClosePopup(PopupId(5))]);
    assert_eq!(screen.length(BAR), None);
    assert_eq!(screen.highlight(BAR), Highlight::default());
    let mut clock = FakeClock::default();
    assert!(
        screen
            .pointer_action(PointerAction::LeftClick, &mut clock)
            .is_empty()
    );
}

#[test]
fn module_updates_change_the_bar_only_when_they_differ() {
    let mut screen = screen();
    let mut icons = IconCache::with_dirs(Vec::new(), "hicolor");
    let update = || pending(vec![ModuleUpdate::text("tip", "new")]);
    assert!(screen.apply(update(), &mut icons));
    assert_eq!(screen.spec().layout.left[0].segments[1].label, "new");
    assert!(!screen.apply(update(), &mut icons));
    assert!(!screen.apply(Pending::default(), &mut icons));
    let missing_icon = pending(vec![ModuleUpdate {
        icon: Some("no-such-icon".into()),
        ..ModuleUpdate::text("tip", "new")
    }]);
    assert!(
        !screen.apply(missing_icon, &mut icons),
        "an icon not found is not shown"
    );
    lay_out(&mut screen);
}

#[test]
fn a_side_bar_is_as_long_as_the_compositor_makes_it_tall() {
    let placed = spec(BarLayout::default()).with_placement(abar_core::BarPlacement {
        edge: abar_core::BarEdge::Right,
        ..Default::default()
    });
    let mut screen = BarScreen::new(
        placed,
        #[cfg(feature = "tray")]
        None,
    );
    screen.handle(
        Event::Configure {
            bar: BAR,
            width: 0,
            height: 700,
        },
        Instant::now(),
    );
    assert_eq!(screen.length(BAR), Some(700));
}

#[test]
fn a_side_bar_keeps_its_first_width_as_its_labels_change() {
    let placed = spec(BarLayout::default()).with_placement(abar_core::BarPlacement {
        edge: abar_core::BarEdge::Left,
        ..Default::default()
    });
    let mut screen = BarScreen::new(
        placed,
        #[cfg(feature = "tray")]
        None,
    );
    screen.handle(
        Event::Configure {
            bar: BAR,
            width: 0,
            height: 700,
        },
        Instant::now(),
    );
    assert_eq!(screen.side_width(BAR), None, "not laid out yet");
    let laid = |width| ComputedBar {
        width,
        height: 700,
        islands: Vec::new(),
        vertical: true,
    };
    screen.laid_out(BAR, laid(120));
    assert_eq!(screen.side_width(BAR), Some(120.0));
    screen.laid_out(BAR, laid(400));
    assert_eq!(screen.side_width(BAR), Some(120.0), "the first width stays");
}

#[test]
fn a_top_bar_keeps_no_side_width() {
    let mut screen = screen();
    lay_out(&mut screen);
    assert_eq!(screen.side_width(BAR), None);
}
