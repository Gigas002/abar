use super::Modules;

#[test]
fn custom_modules_are_found_by_name() {
    let modules: Modules = toml::from_str(
        r#"
custom = [
    { name = "a", icon = "x", on_left_click = "run-a" },
    { name = "b", icon = "y", submenu = [{ content = "one", action = "1" }] },
]
"#,
    )
    .unwrap();
    let a = modules.custom_by_name("a").unwrap();
    assert_eq!(
        a.events.as_ref().unwrap().on_left_click.as_deref(),
        Some("run-a")
    );
    assert_eq!(modules.custom_by_name("b").unwrap().submenu[0].action, "1");
    assert!(modules.custom_by_name("c").is_none());
    assert!(Modules::default().custom_by_name("a").is_none());
}
