use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::Arc;

use abar_core::PointerAction;
use abar_core::modules::{Mailbox, ModuleUpdate};

use super::{ClockModule, MailboxFeed, drain};
use crate::screens::bar::ClockControl;
use crate::ui::Feed;

#[test]
fn draining_empties_the_wakeup_socket() {
    let (rx, mut tx) = UnixStream::pair().unwrap();
    rx.set_nonblocking(true).unwrap();
    tx.write_all(&[1u8; 600]).unwrap();
    drain(&rx);
    assert!(
        (&rx).read(&mut [0u8; 1]).is_err(),
        "nothing left: would block"
    );
    drain(&rx);
}

#[test]
fn the_feed_is_the_mailbox() {
    let (_rx, tx) = UnixStream::pair().unwrap();
    let mailbox = Arc::new(Mailbox::new(tx).unwrap());
    let mut feed = MailboxFeed::new(Arc::clone(&mailbox));
    mailbox.post(ModuleUpdate::text("clock", "12:00"));
    assert_eq!(feed.take().modules[0].text, "12:00");
    assert!(feed.take().modules.is_empty());
    assert!(!feed.quit_requested());
    mailbox.request_quit();
    assert!(feed.quit_requested());
}

#[test]
fn without_a_clock_nothing_cycles() {
    let mut clock = ClockModule::new(
        #[cfg(feature = "clock")]
        None,
    );
    for action in [
        PointerAction::ScrollUp,
        PointerAction::ScrollDown,
        PointerAction::RightClick,
    ] {
        assert_eq!(clock.cycle(action), None);
    }
}
