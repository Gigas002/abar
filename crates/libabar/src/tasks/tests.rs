use super::on_bar;
use crate::model::{BarLayout, Island, Segment};

fn layout(modules: &[&str]) -> BarLayout {
    BarLayout {
        right: vec![Island {
            segments: modules.iter().map(|m| Segment::new(*m, *m)).collect(),
        }],
        ..BarLayout::default()
    }
}

#[test]
fn a_module_is_on_the_bar_when_a_segment_shows_it() {
    let bar = layout(&["clock", "tray"]);
    assert!(on_bar(&bar, "clock"));
    assert!(on_bar(&bar, "tray"));
    assert!(!on_bar(&bar, "window"));
    assert!(!on_bar(&BarLayout::default(), "clock"));
}

#[cfg(feature = "window")]
mod window {
    use std::io::Read;
    use std::os::unix::net::UnixStream;
    use std::sync::Arc;
    use std::time::Duration;

    use super::layout;
    use crate::modules::{Mailbox, ModuleConfigs};
    use crate::tasks::start;

    #[test]
    fn a_script_on_the_bar_posts_its_lines() {
        let runtime = crate::spawn::ensure_runtime().unwrap();
        let (mut rx, tx) = UnixStream::pair().unwrap();
        rx.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mailbox = Arc::new(Mailbox::new(tx).unwrap());
        let modules = ModuleConfigs {
            window: Some(crate::modules::window::WindowConfig {
                exec: Some(r#"echo '{"text":"a title much too long"}'; exec sleep 60"#.into()),
                max_length: 7,
            }),
            ..ModuleConfigs::default()
        };
        let tasks = start(runtime, modules, &layout(&["window"]), &mailbox);
        rx.read_exact(&mut [0u8; 1])
            .expect("woken by the script's line");
        let pending = mailbox.take();
        assert_eq!(pending.modules.len(), 1);
        assert_eq!(pending.modules[0].module_id, "window");
        assert_eq!(pending.modules[0].text, "a title…", "max_length applies");
        drop(tasks);
    }
}
