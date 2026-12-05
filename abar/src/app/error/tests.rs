use super::RunError;

#[test]
fn each_error_keeps_its_own_message() {
    let io = RunError::Io {
        path: "wakeup socket".into(),
        source: std::io::Error::other("closed"),
    };
    assert_eq!(io.to_string(), "failed to read wakeup socket: closed");
    let render = RunError::from(abar_gui_ui::RenderError::Render("too wide".into()));
    assert_eq!(render.to_string(), "render error: too wide");
    let shell = RunError::from(abar_wayland::ShellError::Protocol("poll: EBADF".into()));
    assert_eq!(shell.to_string(), "Wayland protocol error: poll: EBADF");
    let domain = RunError::from(libabar::AbarError::AsyncRuntime("no threads".into()));
    assert_eq!(domain.to_string(), "async runtime error: no threads");
}
