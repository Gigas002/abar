use abar_core::model::{BarLayout, Island, Segment, SegmentEvents};
use abar_core::modules::{ModuleUpdate, Pending};
use abar_gui_ui::IconCache;
use abar_wayland::{BarId, Button, Event, PopupId, PopupKind, Target};

use super::{Ports, run};
use crate::error::RunError;
use crate::screens::bar::view::Painter;
use crate::screens::bar::{BarScreen, TOOLTIP_DELAY};
use crate::testing::{
    FakeClock, FakeCommands, FakeFeed, FakeShell, FakeTime, FakeTimer, pending, spec,
};

const BAR: BarId = BarId(1);

fn configure() -> Event {
    Event::Configure {
        bar: BAR,
        width: 400,
        height: 0,
    }
}

fn close(bar: BarId) -> Event {
    Event::BarGone { bar, closed: true }
}

/// One segment, `tip`, at the left: a tooltip and a click command.
fn bar_screen() -> BarScreen {
    BarScreen::new(
        spec(BarLayout {
            left: vec![Island {
                segments: vec![Segment {
                    tooltip: Some("a tip".into()),
                    events: SegmentEvents {
                        on_left_click: Some("clicked".into()),
                        ..SegmentEvents::default()
                    },
                    ..Segment::new("tip", "a label")
                }],
            }],
            ..BarLayout::default()
        }),
        #[cfg(feature = "tray")]
        None,
    )
}

/// What a run left behind.
struct Ran {
    result: Result<(), RunError>,
    shell: FakeShell,
    commands: FakeCommands,
}

fn run_with(shell: FakeShell, feed: &mut FakeFeed, time: &FakeTime) -> Ran {
    let mut shell = shell;
    let mut screen = bar_screen();
    let mut painter = Painter::new(IconCache::with_dirs(Vec::new(), "hicolor"));
    let mut commands = FakeCommands::default();
    let timer = FakeTimer(time.clone());
    let mut clock = FakeClock::default();
    let result = run(
        &mut screen,
        &mut painter,
        Ports {
            shell: &mut shell,
            feed,
            commands: &mut commands,
            timer: &timer,
            clock: &mut clock,
        },
    );
    Ran {
        result,
        shell,
        commands,
    }
}

fn ran(bars: &[u32], batches: Vec<Vec<Event>>) -> Ran {
    let time = FakeTime::new();
    run_with(
        FakeShell::new(bars, batches, &time),
        &mut FakeFeed::default(),
        &time,
    )
}

/// The pointer at the middle of the bar's first segment, from what was painted.
fn on_segment() -> Event {
    Event::Enter {
        target: Target::Bar(BAR),
        x: 30.0,
        y: 10.0,
    }
}

#[test]
fn a_configured_bar_is_painted_and_closing_it_ends_the_loop() {
    let ran = ran(&[1], vec![vec![configure()], vec![close(BAR)]]);
    ran.result.expect("ends cleanly");
    let [(bar, width, height, image_width, image_height)] = ran.shell.shown[..] else {
        panic!("{:?}", ran.shell.shown);
    };
    assert_eq!((bar, width, image_width), (BAR, 400, 400));
    assert!(
        height > 1 && image_height == height,
        "scale 1: {height} {image_height}"
    );
    assert_eq!(ran.shell.removed, [BAR]);
    assert_eq!(ran.shell.waits, [None], "no tooltip pending: no timeout");
}

#[test]
fn the_buffer_is_drawn_at_the_scale() {
    let time = FakeTime::new();
    let mut shell = FakeShell::new(&[1], vec![vec![configure()], vec![close(BAR)]], &time);
    shell.scale = 2.0;
    let ran = run_with(shell, &mut FakeFeed::default(), &time);
    let (_, width, height, image_width, image_height) = ran.shell.shown[0];
    assert_eq!((image_width, image_height), (width * 2, height * 2));
}

#[test]
fn a_bar_whose_output_left_goes_and_the_others_stay() {
    let gone = Event::BarGone {
        bar: BarId(2),
        closed: false,
    };
    let ran = ran(
        &[1, 2],
        vec![vec![configure()], vec![gone], vec![close(BAR)]],
    );
    ran.result.expect("ends cleanly");
    assert_eq!(ran.shell.removed, [BarId(2), BAR]);
}

#[test]
fn closing_one_of_two_bars_keeps_running() {
    let ran = ran(&[1, 2], vec![vec![close(BarId(2))], vec![close(BAR)]]);
    ran.result.expect("ends cleanly");
    assert_eq!(
        ran.shell.waits.len(),
        1,
        "waited after the first close only"
    );
}

#[test]
fn a_configure_for_a_bar_already_gone_paints_nothing() {
    let ran = ran(&[1], vec![vec![close(BAR), configure()]]);
    ran.result.expect("ends cleanly");
    assert!(ran.shell.shown.is_empty());
}

#[test]
fn a_signal_stops_the_loop() {
    let time = FakeTime::new();
    let mut feed = FakeFeed {
        quit: true,
        ..FakeFeed::default()
    };
    let ran = run_with(FakeShell::new(&[1], vec![vec![]], &time), &mut feed, &time);
    ran.result.expect("ends cleanly");
    assert!(ran.shell.waits.is_empty());
}

#[test]
fn the_shell_s_failure_ends_the_loop_with_it() {
    let ran = ran(&[1], vec![vec![configure()]]);
    let err = ran.result.expect_err("the script ran out");
    assert_eq!(
        err.to_string(),
        "failed to read fake shell: the script ran out"
    );
}

#[test]
fn the_tooltip_shows_after_the_delay_and_is_painted_when_configured() {
    let ran = ran(
        &[1],
        vec![
            vec![configure()],
            vec![on_segment()],
            vec![Event::PopupConfigure {
                popup: Some(PopupId(0)),
            }],
            vec![close(BAR)],
        ],
    );
    ran.result.expect("ends cleanly");
    assert_eq!(ran.shell.waits, [None, Some(TOOLTIP_DELAY), None]);
    let [(bar, spec, popup)] = ran.shell.opened[..] else {
        panic!("{:?}", ran.shell.opened);
    };
    assert_eq!(
        (bar, spec.kind, popup),
        (BAR, PopupKind::Tooltip, PopupId(0))
    );
    assert!(spec.anchor.x < 30.0 && 30.0 < spec.anchor.x + spec.anchor.width);
    let [(shown, width, height)] = ran.shell.popups_shown[..] else {
        panic!("{:?}", ran.shell.popups_shown);
    };
    assert_eq!(
        (shown, width, height),
        (PopupId(0), spec.width, spec.height)
    );
    assert_eq!(ran.shell.closed, [PopupId(0)], "closed with its bar");
    assert_eq!(ran.shell.shown.len(), 2, "configure, then hover");
}

#[test]
fn no_tooltip_when_the_compositor_refuses_popups() {
    let time = FakeTime::new();
    let mut shell = FakeShell::new(
        &[1],
        vec![vec![configure()], vec![on_segment()], vec![close(BAR)]],
        &time,
    );
    shell.refuse_popups = true;
    let ran = run_with(shell, &mut FakeFeed::default(), &time);
    ran.result.expect("ends cleanly");
    assert!(ran.shell.closed.is_empty());
}

#[test]
fn a_click_runs_the_command_and_shows_the_press() {
    let press = |pressed| Event::Button {
        button: Button::Left,
        pressed,
    };
    let ran = ran(
        &[1],
        vec![
            vec![configure()],
            vec![on_segment(), press(true), press(false)],
            vec![close(BAR)],
        ],
    );
    ran.result.expect("ends cleanly");
    assert_eq!(ran.commands.0, ["clicked"]);
    assert_eq!(ran.shell.shown.len(), 4, "configure, hover, press, release");
}

#[test]
fn module_updates_repaint_the_bar_once() {
    let time = FakeTime::new();
    let mut feed = FakeFeed::default();
    feed.pending.push_back(Pending::default());
    feed.pending.push_back(pending(vec![
        ModuleUpdate::text("tip", "one"),
        ModuleUpdate::text("tip", "a much longer label"),
    ]));
    let ran = run_with(
        FakeShell::new(
            &[1],
            vec![vec![configure()], vec![], vec![close(BAR)]],
            &time,
        ),
        &mut feed,
        &time,
    );
    ran.result.expect("ends cleanly");
    assert_eq!(ran.shell.shown.len(), 2, "configure, then the update");
}
