use abar_core::{
    BarColors, BarEdge, BarLayer, BarLayout, BarPlacement, BarSpec, BarStyle, DisplayMode,
    ModuleConfigs,
};
use abar_gui_ui::atoms::icon::{default_search_dirs, resolve_icon};
use abar_gui_ui::tokens::color::parse_hex_rgba_to_bgra;

use crate::cli::Cli;
use crate::config::{self, Base as ConfigBase, Config};
use crate::error::Error;
use crate::theme::{Base as ThemeBase, Theme};

#[derive(Debug)]
pub struct Settings {
    pub bar: BarSpec,
    pub modules: ModuleConfigs,
}

impl Settings {
    pub fn resolve(_cli: &Cli, config: Config, theme: Theme) -> Result<Self, Error> {
        let modules_cfg = config.modules.as_ref();

        let mut layout = config
            .layout
            .as_ref()
            .map(|l| l.to_bar_layout(modules_cfg))
            .unwrap_or_default();
        config::apply_module_events(&mut layout, &config);

        let theme_base = theme.base.clone().unwrap_or_default();
        let config_base = config.base.clone().unwrap_or_default();
        let placement = placement(&config_base)?;

        let icon_prefer_theme = config
            .icons
            .as_ref()
            .and_then(|i| i.prefer.as_deref())
            .is_some_and(|v| v.eq_ignore_ascii_case("theme"));

        let background = theme_base
            .background_color
            .unwrap_or_else(|| ThemeBase::default().background_color.unwrap());
        let foreground = theme_base
            .foreground_color
            .unwrap_or_else(|| ThemeBase::default().foreground_color.unwrap());
        let font_name = config_base
            .font_name
            .unwrap_or_else(|| ConfigBase::default().font_name.unwrap());
        let font_size = config_base
            .font_size
            .unwrap_or_else(|| ConfigBase::default().font_size.unwrap());
        if !(font_size.is_finite() && font_size > 0.0 && font_size <= 512.0) {
            return Err(Error::FontSize(font_size));
        }

        apply_icon_fallbacks(&mut layout, font_size);

        // Build module configs and set live initial labels on the matching segments.
        let module_configs = build_module_configs(&config, &theme, &mut layout);

        let hover_background = theme_base
            .hover_background_color
            .as_deref()
            .map(parse_hex_rgba_to_bgra)
            .transpose()?;
        let active_background = theme_base
            .active_background_color
            .as_deref()
            .map(parse_hex_rgba_to_bgra)
            .transpose()?;

        let defaults = BarStyle::default();
        let island_padding_x = theme_base
            .island_padding_x
            .unwrap_or(defaults.island_padding_x);
        let island_padding_y = theme_base
            .island_padding_y
            .unwrap_or(defaults.island_padding_y);
        let island_radius = theme_base.island_radius.unwrap_or(defaults.island_radius);

        Ok(Self {
            bar: BarSpec::new(
                BarColors {
                    background: parse_hex_rgba_to_bgra(&background)?,
                    foreground: parse_hex_rgba_to_bgra(&foreground)?,
                    hover_background,
                    active_background,
                },
                BarStyle {
                    font_name,
                    font_size,
                    island_padding_x,
                    island_padding_y,
                    island_radius,
                    icon_prefer_theme,
                    ..defaults
                },
                layout,
            )
            .with_placement(placement),
            modules: module_configs,
        })
    }
}

impl Settings {
    pub fn font_name(&self) -> &str {
        &self.bar.style.font_name
    }

    pub fn font_size(&self) -> f64 {
        self.bar.style.font_size
    }
}

/// Build `ModuleConfigs` from the parsed config and set initial segment labels
/// so the bar shows real data immediately on the first paint.
fn build_module_configs(
    _config: &Config,
    _theme: &Theme,
    _layout: &mut BarLayout,
) -> ModuleConfigs {
    #[cfg(feature = "clock")]
    let clock = {
        use abar_core::modules::clock::{ClockConfig, parse_tz};
        _config.clock.as_ref().map(|c| {
            let formats = c
                .formats
                .clone()
                .unwrap_or_else(|| vec!["%H:%M".to_string()]);
            let timezones = c
                .timezones
                .as_deref()
                .unwrap_or(&[])
                .iter()
                .filter_map(|name| parse_tz(name))
                .collect::<Vec<_>>();
            let cfg = ClockConfig { formats, timezones };

            // Prime the clock segment with the current time so it's never blank.
            let fmt = cfg.formats.first().map_or("%H:%M", |s| s.as_str());
            let tz = cfg.timezones.first();
            let initial = abar_core::modules::clock::current_label(fmt, tz);
            set_segment_label(_layout, "clock", &initial);

            cfg
        })
    };

    #[cfg(feature = "keyboard")]
    let keyboard = {
        use abar_core::modules::keyboard::KeyboardConfig;
        _config.keyboard.as_ref().map(|k| KeyboardConfig {
            exec: k.exec.clone(),
        })
    };

    #[cfg(feature = "workspaces")]
    let workspaces = {
        use abar_core::modules::workspaces::{VisibilityMode, WorkspacesConfig, trim_alpha};
        let theme_ws = _theme.workspaces.as_ref().cloned().unwrap_or_default();
        let visibility_mode = theme_ws
            .visibility_mode
            .as_deref()
            .map(VisibilityMode::parse)
            .unwrap_or_default();
        let active_color = theme_ws.active_color.as_deref().map(trim_alpha);
        let inactive_color = theme_ws.inactive_color.as_deref().map(trim_alpha);
        let exec = _config.workspaces.as_ref().and_then(|w| w.exec.clone());
        let cfg = WorkspacesConfig {
            visibility_mode,
            active_color,
            inactive_color,
            exec,
        };
        // Workspaces shows a placeholder until the background task sends the first update.
        set_segment_label(_layout, "workspaces", "...");
        Some(cfg)
    };

    #[cfg(feature = "window")]
    let window = {
        use abar_core::modules::window::WindowConfig;
        let max_length = _config
            .window
            .as_ref()
            .and_then(|w| w.max_length)
            .unwrap_or(50);
        let exec = _config.window.as_ref().and_then(|w| w.exec.clone());
        set_segment_label(_layout, "window", "");
        Some(WindowConfig { max_length, exec })
    };

    #[cfg(feature = "mpris")]
    let mpris = {
        use abar_core::modules::mpris::MprisConfig;
        let max_length = _config
            .mpris
            .as_ref()
            .and_then(|m| m.max_length)
            .unwrap_or(0);
        let exec = _config.mpris.as_ref().and_then(|m| m.exec.clone());
        set_segment_label(_layout, "mpris", "");
        Some(MprisConfig { max_length, exec })
    };

    #[cfg(feature = "tray")]
    let tray = {
        use abar_core::SegmentEvents;
        use abar_core::modules::tray::TrayConfig;
        _config.tray.as_ref().map(|t| {
            set_segment_label(_layout, "tray", "");
            let events = t
                .events
                .as_ref()
                .map(|e| SegmentEvents {
                    on_left_click: e.on_left_click.clone(),
                    on_right_click: e.on_right_click.clone(),
                    on_middle_click: e.on_middle_click.clone(),
                    on_scroll_up: e.on_scroll_up.clone(),
                    on_scroll_down: e.on_scroll_down.clone(),
                })
                .unwrap_or_default();
            use crate::config::AppIconTheme as Cfg;
            use abar_core::modules::tray::AppIconTheme;
            TrayConfig {
                exec: t.exec.clone(),
                feed_id: t.feed_id,
                events,
                app_icon_theme: match t.app_icon_theme {
                    Cfg::Fallback => AppIconTheme::Fallback,
                    Cfg::Prefer => AppIconTheme::Prefer,
                    Cfg::Never => AppIconTheme::Never,
                },
            }
        })
    };

    ModuleConfigs {
        #[cfg(feature = "clock")]
        clock,
        #[cfg(feature = "keyboard")]
        keyboard,
        #[cfg(feature = "workspaces")]
        workspaces,
        #[cfg(feature = "window")]
        window,
        #[cfg(feature = "mpris")]
        mpris,
        #[cfg(feature = "tray")]
        tray,
    }
}

#[cfg(any(
    feature = "clock",
    feature = "keyboard",
    feature = "workspaces",
    feature = "window",
    feature = "mpris",
    feature = "tray",
))]
fn set_segment_label(layout: &mut BarLayout, module_id: &str, label: &str) {
    for island in layout
        .left
        .iter_mut()
        .chain(layout.center.iter_mut())
        .chain(layout.right.iter_mut())
    {
        for seg in &mut island.segments {
            if seg.module_id == module_id {
                seg.label = label.to_string();
            }
        }
    }
}

/// Where `[base]` puts the bar: `position`, `layer` and a side bar's `width`.
fn placement(base: &ConfigBase) -> Result<BarPlacement, Error> {
    let edge = match base.position.as_deref() {
        None => BarEdge::Top,
        Some(v) => match v.to_ascii_lowercase().as_str() {
            "top" => BarEdge::Top,
            "bottom" => BarEdge::Bottom,
            "left" => BarEdge::Left,
            "right" => BarEdge::Right,
            _ => return Err(Error::Position(v.to_owned())),
        },
    };
    let layer = match base.layer.as_deref() {
        None => BarLayer::Top,
        Some(v) => match v.to_ascii_lowercase().as_str() {
            "background" => BarLayer::Background,
            "bottom" => BarLayer::Bottom,
            "top" => BarLayer::Top,
            "overlay" => BarLayer::Overlay,
            _ => return Err(Error::Layer(v.to_owned())),
        },
    };
    if let Some(width) = base.width {
        if !(width.is_finite() && width > 0.0 && width <= 4096.0) {
            return Err(Error::BarWidth(width));
        }
        if !edge.is_vertical() {
            tracing::warn!(width, "width sizes only a left or right bar; ignored");
        }
    }
    Ok(BarPlacement {
        edge,
        layer,
        width: base.width.filter(|_| edge.is_vertical()),
    })
}

/// Enable Pango markup on workspaces segments when the theme provides `active_color` or
/// `inactive_color`.  Must run before `build_module_configs` sets the initial label.
/// For every icon-only segment whose icon cannot be resolved, switch it to text mode so the
/// module name is displayed instead. Runs once at startup before the bar spec is finalized.
fn apply_icon_fallbacks(layout: &mut BarLayout, font_size: f64) {
    let search_dirs = default_search_dirs();
    let theme_name = std::env::var("XDG_ICON_THEME").unwrap_or_else(|_| "hicolor".to_string());
    apply_icon_fallbacks_with_dirs(layout, font_size, &search_dirs, &theme_name);
}

pub(crate) fn apply_icon_fallbacks_with_dirs(
    layout: &mut BarLayout,
    font_size: f64,
    search_dirs: &[std::path::PathBuf],
    theme_name: &str,
) {
    use abar_gui_ui::IconLookupMode;
    let size = font_size.round() as u32;

    for island in layout
        .left
        .iter_mut()
        .chain(layout.center.iter_mut())
        .chain(layout.right.iter_mut())
    {
        for seg in &mut island.segments {
            if seg.display_mode != DisplayMode::IconOnly {
                continue;
            }
            let Some(icon_name) = &seg.icon_name else {
                continue;
            };
            if resolve_icon(
                icon_name,
                size,
                search_dirs,
                theme_name,
                IconLookupMode::Exact,
            )
            .is_none()
            {
                tracing::warn!(
                    module = %seg.module_id,
                    icon = %icon_name,
                    "icon not found in theme, falling back to text"
                );
                seg.display_mode = DisplayMode::TextOnly;
            }
        }
    }
}

#[cfg(test)]
mod tests;
