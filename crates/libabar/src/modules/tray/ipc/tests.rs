use crate::exec::tests::first_line;

use super::{MinimalTrayItem, TrayItemStatus, shell_quote};

/// A tray script line is read as a `Vec<MinimalTrayItem>`.
#[test]
fn tray_exec_handler_receives_item() {
    let items: Vec<MinimalTrayItem> =
        first_line(r#"echo '[{"app_id":"x","status":"Active","icon_handle":"network-wireless"}]'"#);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].app_id, "x");
    assert_eq!(items[0].status, TrayItemStatus::Active);
    assert_eq!(items[0].icon_handle.as_deref(), Some("network-wireless"));
}

#[test]
fn unknown_status_does_not_drop_the_update() {
    let items: Vec<MinimalTrayItem> = serde_json::from_str(
        r#"[{"app_id":"a","status":"Active","icon_handle":null},
            {"app_id":"b","status":"Blinking","icon_handle":null}]"#,
    )
    .unwrap();
    assert_eq!(items[1].status, TrayItemStatus::Unknown);
}

#[test]
fn app_ids_are_passed_to_sh_verbatim() {
    for id in [
        "plain",
        "with space",
        "it's",
        "$(touch /tmp/x)",
        "`id`;rm",
        "",
    ] {
        let out = std::process::Command::new("sh")
            .arg("-c")
            .arg(format!("printf %s {}", shell_quote(id)))
            .output()
            .unwrap();
        assert_eq!(String::from_utf8(out.stdout).unwrap(), id);
    }
}

#[test]
fn new_trayd_fields_are_read() {
    let items: Vec<MinimalTrayItem> = serde_json::from_str(
        r#"[{"app_id":"a","status":"Active","icon_handle":"x","tooltip_title":"T",
             "tooltip_description":"D","icon_theme_path":"/opt/a/icons",
             "has_pixmap":true,"overlay_has_pixmap":false}]"#,
    )
    .unwrap();
    assert_eq!(items[0].tooltip_description.as_deref(), Some("D"));
    assert_eq!(items[0].icon_theme_path.as_deref(), Some("/opt/a/icons"));
}
