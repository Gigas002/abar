use super::RenderError;

#[test]
fn errors_say_what_failed() {
    let io = RenderError::Io {
        path: "/icons/a.png".into(),
        source: std::io::Error::other("gone"),
    };
    assert_eq!(io.to_string(), "failed to read /icons/a.png: gone");
    assert_eq!(
        RenderError::Render("surface width 70000 too large".into()).to_string(),
        "render error: surface width 70000 too large"
    );
}
