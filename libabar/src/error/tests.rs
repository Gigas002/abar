use std::path::PathBuf;

use super::AbarError;

#[test]
fn each_error_says_what_failed() {
    let io = AbarError::Io {
        path: PathBuf::from("/dev/shm"),
        source: std::io::Error::other("full"),
    };
    assert_eq!(io.to_string(), "failed to read /dev/shm: full");
    assert_eq!(
        AbarError::WaylandProtocol("poll: EBADF".into()).to_string(),
        "Wayland protocol error: poll: EBADF"
    );
    assert_eq!(
        AbarError::Render("too wide".into()).to_string(),
        "render error: too wide"
    );
    assert_eq!(
        AbarError::AsyncRuntime("no threads".into()).to_string(),
        "async runtime error: no threads"
    );
}
