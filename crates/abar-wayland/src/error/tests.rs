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
    let missing = ShellError::Missing {
        global: "zwlr_layer_shell_v1",
        reason: "not present".into(),
    };
    assert_eq!(
        missing.to_string(),
        "the compositor lacks zwlr_layer_shell_v1: not present"
    );
    assert_eq!(
        ShellError::Shm("out of memory".into()).to_string(),
        "shared-memory buffer: out of memory"
    );
}
