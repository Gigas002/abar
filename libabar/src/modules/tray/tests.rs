use crate::modules::tray::ipc::{MinimalTrayItem, TrayItemStatus};

mod choose_icon {
    use std::path::Path;

    use super::MinimalTrayItem;
    use crate::modules::tray::{AppIconTheme, choose_icon};
    use abar_gui_ui::IconCache;
    use abar_gui_ui::testing::write_test_png;

    /// A user theme with `user-icon`, and an app directory that ships
    /// `user-icon` and `app-only` as a hicolor theme.
    struct Fixture {
        _dir: tempfile::TempDir,
        cache: IconCache,
        app_dir: String,
    }

    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("icons/mytheme/22x22/apps");
        let app = dir.path().join("app/hicolor/22x22/apps");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(&app).unwrap();
        write_test_png(&user.join("user-icon.png"), 22);
        write_test_png(&app.join("user-icon.png"), 22);
        write_test_png(&app.join("app-only.png"), 22);
        Fixture {
            cache: IconCache::with_dirs(vec![dir.path().join("icons")], "mytheme"),
            app_dir: dir.path().join("app").to_str().unwrap().to_owned(),
            _dir: dir,
        }
    }

    fn item(icon: &str, app_dir: &str) -> MinimalTrayItem {
        MinimalTrayItem {
            app_id: "a".into(),
            title: None,
            status: super::TrayItemStatus::Active,
            icon_handle: Some(icon.into()),
            tooltip_title: None,
            tooltip_description: None,
            icon_theme_path: Some(app_dir.into()),
        }
    }

    fn in_app_dir(chosen: &Option<String>, f: &Fixture) -> bool {
        chosen
            .as_deref()
            .is_some_and(|c| Path::new(c).starts_with(&f.app_dir))
    }

    #[test]
    fn by_default_the_user_theme_wins_and_the_app_dir_fills_gaps() {
        let mut f = fixture();
        let (dir, mode) = (f.app_dir.clone(), AppIconTheme::Fallback);
        let both = choose_icon(&item("user-icon", &dir), 22, mode, &mut f.cache);
        assert_eq!(both.as_deref(), Some("user-icon"));
        let only_app = choose_icon(&item("app-only", &dir), 22, mode, &mut f.cache);
        assert!(in_app_dir(&only_app, &f), "{only_app:?}");
        assert!(f.cache.get(only_app.as_deref().unwrap(), 22).is_some());
    }

    #[test]
    fn prefer_searches_the_app_dir_first() {
        let mut f = fixture();
        let dir = f.app_dir.clone();
        let chosen = choose_icon(
            &item("user-icon", &dir),
            22,
            AppIconTheme::Prefer,
            &mut f.cache,
        );
        assert!(in_app_dir(&chosen, &f), "{chosen:?}");
    }

    #[test]
    fn never_ignores_the_app_dir() {
        let mut f = fixture();
        let dir = f.app_dir.clone();
        let chosen = choose_icon(
            &item("app-only", &dir),
            22,
            AppIconTheme::Never,
            &mut f.cache,
        );
        assert_eq!(chosen, None);
    }

    #[test]
    fn app_dirs_and_names_from_the_app_cannot_escape() {
        let mut f = fixture();
        let dir = f.app_dir.clone();
        for (icon, path) in [
            ("../hicolor/22x22/apps/app-only", dir.as_str()),
            ("app-only", "relative/dir"),
        ] {
            let chosen = choose_icon(&item(icon, path), 22, AppIconTheme::Prefer, &mut f.cache);
            assert_eq!(chosen, None, "{icon} in {path}");
        }
    }
}

mod tooltip {
    use crate::modules::tray::ipc::{MinimalTrayItem, TrayItemStatus};
    use crate::modules::tray::tooltip;

    fn item(title: Option<&str>, tip: Option<&str>, desc: Option<&str>) -> MinimalTrayItem {
        MinimalTrayItem {
            app_id: "a".into(),
            title: title.map(Into::into),
            status: TrayItemStatus::Active,
            icon_handle: None,
            tooltip_title: tip.map(Into::into),
            tooltip_description: desc.map(Into::into),
            icon_theme_path: None,
        }
    }

    #[test]
    fn title_over_description() {
        let t = tooltip(&item(
            Some("App"),
            Some("Network"),
            Some("Connected to home"),
        ));
        assert_eq!(t.as_deref(), Some("Network\nConnected to home"));
    }

    #[test]
    fn the_title_stands_in_for_an_empty_tooltip_title() {
        assert_eq!(
            tooltip(&item(Some("App"), Some(" "), None)).as_deref(),
            Some("App")
        );
        assert_eq!(tooltip(&item(None, None, None)), None);
    }

    #[test]
    fn description_markup_is_removed() {
        let t = tooltip(&item(
            None,
            Some("Mail"),
            Some("<b>3</b> unread<br/>from &lt;bob&gt; &amp; <i>alice</i>"),
        ));
        assert_eq!(t.as_deref(), Some("Mail\n3 unread\nfrom <bob> & alice"));
    }
}
