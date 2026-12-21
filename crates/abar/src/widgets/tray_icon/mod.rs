//! The icon a tray item shows: in the user's themes, or the app's own directory.

use abar_core::modules::tray::AppIconTheme;
use abar_core::modules::tray::ipc::MinimalTrayItem;
use abar_gui_ui::IconCache;
use abar_gui_ui::atoms::icon::resolve_in_app_dir;

#[cfg(test)]
mod tests;

/// The icon to draw for a tray item, as a name [`IconCache::get`] loads (a
/// theme icon name, or an absolute path into the app's icon directory), or
/// `None` to show text.
///
/// In the user's themes: the item's icon name, then its tooltip title and
/// title lowercased (`"Discord"` → `discord`). The app's own icon directory
/// is searched before or after those, or not at all, as `app_theme` says.
pub fn choose_icon(
    item: &MinimalTrayItem,
    size: u32,
    app_theme: AppIconTheme,
    cache: &mut IconCache,
) -> Option<String> {
    let from_app = |cache: &mut IconCache| {
        let dir = item.icon_theme_path.as_deref().filter(|d| !d.is_empty())?;
        let name = item.icon_handle.as_deref()?;
        let path = resolve_in_app_dir(dir, name, size, cache.theme_name())?;
        let path = path.to_str()?.to_owned();
        cache.get(&path, size).map(|_| path)
    };
    if app_theme == AppIconTheme::Prefer
        && let Some(path) = from_app(cache)
    {
        return Some(path);
    }
    let guesses = [
        item.icon_handle.clone(),
        item.tooltip_title.as_deref().map(str::to_lowercase),
        item.title.as_deref().map(str::to_lowercase),
    ];
    if let Some(name) = guesses
        .into_iter()
        .flatten()
        .find(|name| cache.get(name, size).is_some())
    {
        return Some(name);
    }
    if app_theme == AppIconTheme::Fallback {
        return from_app(cache);
    }
    None
}
