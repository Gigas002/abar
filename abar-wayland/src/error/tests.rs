use super::ShellError;

#[test]
fn errors_say_what_failed() {
    assert_eq!(
        ShellError::from(wayland_client::ConnectError::NoCompositor).to_string(),
        "failed to connect to Wayland compositor: Could not find wayland compositor"
    );
    assert_eq!(
        ShellError::Protocol("poll: EBADF".into()).to_string(),
        "Wayland protocol error: poll: EBADF"
    );
    let io = ShellError::Io {
        path: "/dev/shm".into(),
        source: std::io::Error::other("full"),
    };
    assert_eq!(io.to_string(), "failed to read /dev/shm: full");
}
