use std::io::{Read, Write};
use std::process::Command;

use super::{ensure_runtime, spawn_shell_command};

/// A named pipe at `path`.
fn fifo(path: &std::path::Path) {
    let made = Command::new("mkfifo").arg(path).status().expect("mkfifo");
    assert!(made.success(), "mkfifo {}", path.display());
}

#[test]
fn spawn_runs_command_without_blocking_caller() {
    ensure_runtime().expect("tokio runtime");
    let dir = tempfile::tempdir().expect("tempdir");
    let go = dir.path().join("go");
    let done = dir.path().join("done");
    fifo(&go);
    fifo(&done);

    // The command cannot finish before this test writes to `go`, so getting past the
    // call shows it does not wait for the command.
    spawn_shell_command(&format!(
        "read line < '{}'; echo \"ran $line\" > '{}'",
        go.display(),
        done.display()
    ));

    // Opening a pipe blocks until the other end is open: no timing involved.
    std::fs::OpenOptions::new()
        .write(true)
        .open(&go)
        .and_then(|mut go| go.write_all(b"it\n"))
        .expect("the command reads `go`");
    let mut out = String::new();
    std::fs::File::open(&done)
        .and_then(|mut done| done.read_to_string(&mut out))
        .expect("the command writes `done`");
    assert_eq!(out, "ran it\n");
}
