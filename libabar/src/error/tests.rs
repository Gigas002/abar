use super::AbarError;

#[test]
fn the_error_says_what_failed() {
    assert_eq!(
        AbarError::AsyncRuntime("no threads".into()).to_string(),
        "async runtime error: no threads"
    );
}
