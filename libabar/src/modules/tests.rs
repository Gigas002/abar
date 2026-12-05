use std::io::Read;
use std::os::unix::net::UnixStream;

use super::{Mailbox, ModuleUpdate};

fn mailbox() -> (Mailbox, UnixStream) {
    let (rx, tx) = UnixStream::pair().unwrap();
    rx.set_nonblocking(true).unwrap();
    (Mailbox::new(tx).unwrap(), rx)
}

#[test]
fn a_burst_keeps_only_the_latest_update_per_module() {
    let (mb, _rx) = mailbox();
    for n in 0..3000 {
        mb.post(ModuleUpdate::text("window", format!("n{n}")));
    }
    mb.post(ModuleUpdate::text("window", "FINAL"));
    mb.post(ModuleUpdate::text("clock", "12:00"));

    let pending = mb.take();
    let texts: Vec<_> = pending
        .modules
        .iter()
        .map(|u| (u.module_id.as_str(), u.text.as_str()))
        .collect();
    assert_eq!(texts, [("window", "FINAL"), ("clock", "12:00")]);
    assert!(mb.take().is_empty());
}

#[test]
fn posting_never_blocks_on_a_full_wakeup_socket() {
    let (mb, mut rx) = mailbox();
    // Far more wakeups than a socket buffer holds, with nobody reading.
    for n in 0..1_000_000 {
        mb.post(ModuleUpdate::text("m", n.to_string()));
    }
    let mut buf = [0u8; 16];
    assert!(rx.read(&mut buf).unwrap() > 0, "the loop was woken");
    assert_eq!(mb.take().modules[0].text, "999999");
}

#[test]
fn script_lines_may_carry_a_tooltip() {
    let line: crate::modules::ScriptLine =
        serde_json::from_str(r#"{"text":"x","tooltip":"one\ntwo"}"#).unwrap();
    let update = crate::modules::ModuleUpdate::from_script("m", line);
    assert_eq!(update.tooltip.as_deref(), Some("one\ntwo"));
    let blank: crate::modules::ScriptLine =
        serde_json::from_str(r#"{"text":"x","tooltip":"  "}"#).unwrap();
    assert_eq!(
        crate::modules::ModuleUpdate::from_script("m", blank).tooltip,
        None
    );
}

mod apply_update {
    use crate::model::{BarLayout, DisplayMode, Island, Segment};
    use crate::modules::{ModuleUpdate, apply_update};

    fn layout() -> BarLayout {
        BarLayout {
            left: vec![Island {
                segments: vec![Segment::new("window", "window")],
            }],
            ..BarLayout::default()
        }
    }

    fn update(text: &str, icon: Option<&str>) -> ModuleUpdate {
        ModuleUpdate {
            icon: icon.map(Into::into),
            tooltip: Some("tip".into()),
            ..ModuleUpdate::markup("window", text)
        }
    }

    #[test]
    fn an_update_reaches_its_module_s_segment() {
        let mut bar = layout();
        assert!(apply_update(&mut bar, update("<b>t</b>", None), |_| true));
        let seg = &bar.left[0].segments[0];
        assert_eq!((seg.label.as_str(), seg.use_markup), ("<b>t</b>", true));
        assert_eq!(seg.tooltip.as_deref(), Some("tip"));
        assert_eq!(seg.display_mode, DisplayMode::TextOnly);
        assert!(!apply_update(
            &mut bar,
            ModuleUpdate::text("clock", "12:00"),
            |_| true
        ));
    }

    #[test]
    fn the_same_update_twice_changes_nothing() {
        let mut bar = layout();
        assert!(apply_update(&mut bar, update("t", Some("i")), |_| true));
        assert!(!apply_update(&mut bar, update("t", Some("i")), |_| true));
    }

    #[test]
    fn an_icon_shows_only_when_it_can_be_drawn() {
        let mut bar = layout();
        apply_update(&mut bar, update("t", Some("found")), |name| name == "found");
        let seg = &bar.left[0].segments[0];
        assert_eq!(seg.display_mode, DisplayMode::IconText);
        assert_eq!(seg.icon_name.as_deref(), Some("found"));
        apply_update(&mut bar, update("", Some("found")), |_| true);
        assert_eq!(bar.left[0].segments[0].display_mode, DisplayMode::IconOnly);
        apply_update(&mut bar, update("", Some("missing")), |name| {
            name == "found"
        });
        let seg = &bar.left[0].segments[0];
        assert_eq!(
            (seg.display_mode, seg.icon_name.clone()),
            (DisplayMode::TextOnly, None)
        );
    }
}
