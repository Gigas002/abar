use std::path::PathBuf;

use super::Error;

#[test]
fn errors_name_their_input() {
    let read = Error::Read {
        path: PathBuf::from("/etc/abar/config.toml"),
        source: std::io::Error::other("denied"),
    };
    assert_eq!(read.to_string(), "/etc/abar/config.toml: denied");
    let source = toml::from_str::<toml::Table>("a = ").unwrap_err();
    let invalid = Error::Invalid {
        path: PathBuf::from("theme.toml"),
        source,
    };
    assert!(invalid.to_string().starts_with("theme.toml: "), "{invalid}");
    assert_eq!(
        Error::FontSize(-1.0).to_string(),
        "font_size must be a positive number of pixels, not -1"
    );
    let hex = || abar_gui_ui::tokens::color::parse_hex_rgba("red").unwrap_err();
    assert_eq!(Error::from(hex()).to_string(), hex().to_string());
}

mod run_error {
    use crate::error::RunError;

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
        let domain = RunError::from(abar_core::AbarError::AsyncRuntime("no threads".into()));
        assert_eq!(domain.to_string(), "async runtime error: no threads");
    }
}
