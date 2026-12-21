use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use vello_cpu::kurbo::{Affine, Rect};
use vello_cpu::peniko::{ImageQuality, ImageSampler};
use vello_cpu::{Image, ImageSource, Pixmap, RenderContext, Resources};

use crate::error::RenderError;

/// Controls how icon name fallback works when the exact name isn't found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IconLookupMode {
    /// Strict FreeDesktop spec: try the exact name across all themes (primary → inherited
    /// → hicolor) before stripping trailing `-` segments. Safe default.
    #[default]
    Exact,
    /// Prefer the user's theme: try all name variants (stripped) in the primary theme
    /// before falling back to inherited/hicolor themes. This gives visual consistency
    /// at the cost of possibly losing semantic suffixes (e.g. `-mute-symbolic`).
    PreferTheme,
}

/// A miss is looked up again after this long (the icon may have been
/// installed, or a tray app's icon file written, in the meantime).
const MISS_TTL: Duration = Duration::from_secs(10);
/// Most icons kept; the least recently used go first. Tray apps that point
/// their icon at a new temp file on every change would otherwise grow the
/// cache forever.
const MAX_ENTRIES: usize = 256;

struct Entry {
    pixmap: Option<Arc<Pixmap>>,
    loaded: Instant,
    used: Instant,
}

/// Pixmap cache keyed by icon name and size; icons are scaled on load.
///
/// Not `Send` — keep on the main thread alongside the Wayland event loop.
pub struct IconCache {
    entries: HashMap<(String, u32), Entry>,
    search_dirs: Vec<PathBuf>,
    theme_name: String,
    mode: IconLookupMode,
}

impl IconCache {
    /// Looks up icons in the default directories (`default_search_dirs`) and the
    /// `XDG_ICON_THEME` theme (`hicolor` when unset), exactly.
    pub fn new() -> Self {
        let theme_name = std::env::var("XDG_ICON_THEME").unwrap_or_else(|_| "hicolor".to_string());
        Self {
            entries: HashMap::new(),
            search_dirs: default_search_dirs(),
            theme_name,
            mode: IconLookupMode::default(),
        }
    }

    /// Construct with a specific lookup mode.
    pub fn with_mode(mode: IconLookupMode) -> Self {
        let theme_name = std::env::var("XDG_ICON_THEME").unwrap_or_else(|_| "hicolor".to_string());
        Self {
            entries: HashMap::new(),
            search_dirs: default_search_dirs(),
            theme_name,
            mode,
        }
    }

    /// Construct with explicit search directories (useful for tests).
    pub fn with_dirs(search_dirs: Vec<PathBuf>, theme_name: impl Into<String>) -> Self {
        Self {
            entries: HashMap::new(),
            search_dirs,
            theme_name: theme_name.into(),
            mode: IconLookupMode::default(),
        }
    }

    /// Construct with explicit search directories and lookup mode (useful for tests).
    pub fn with_dirs_and_mode(
        search_dirs: Vec<PathBuf>,
        theme_name: impl Into<String>,
        mode: IconLookupMode,
    ) -> Self {
        Self {
            entries: HashMap::new(),
            search_dirs,
            theme_name: theme_name.into(),
            mode,
        }
    }

    /// Return a cached premultiplied-RGBA pixmap for `name`, loading and scaling to
    /// `size` × `size` pixels on first access. Returns `None` if the icon cannot be found or loaded.
    pub fn get(&mut self, name: &str, size: u32) -> Option<&Arc<Pixmap>> {
        let now = Instant::now();
        let key = (name.to_string(), size);
        let fresh = self
            .entries
            .get(&key)
            .is_some_and(|e| e.pixmap.is_some() || now.duration_since(e.loaded) < MISS_TTL);
        if !fresh {
            if self.entries.len() >= MAX_ENTRIES && !self.entries.contains_key(&key) {
                self.evict_least_recently_used();
            }
            let pixmap = resolve_icon(name, size, &self.search_dirs, &self.theme_name, self.mode)
                .and_then(|p| load_icon_file(&p, size).ok().flatten())
                .map(Arc::new);
            self.entries.insert(
                key.clone(),
                Entry {
                    pixmap,
                    loaded: now,
                    used: now,
                },
            );
        }
        let entry = self.entries.get_mut(&key)?;
        entry.used = now;
        entry.pixmap.as_ref()
    }

    /// The icon theme searched first (`XDG_ICON_THEME`, or `hicolor`).
    pub fn theme_name(&self) -> &str {
        &self.theme_name
    }

    /// Number of cached names (hits and misses).
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether nothing was looked up yet.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Make every cached miss old enough to be looked up again.
    #[cfg(test)]
    pub(crate) fn age_misses(&mut self) {
        for entry in self.entries.values_mut() {
            if let Some(earlier) = entry.loaded.checked_sub(MISS_TTL) {
                entry.loaded = earlier;
            }
        }
    }

    fn evict_least_recently_used(&mut self) {
        let mut by_use: Vec<(Instant, (String, u32))> = self
            .entries
            .iter()
            .map(|(key, e)| (e.used, key.clone()))
            .collect();
        by_use.sort();
        for (_, key) in by_use.into_iter().take(MAX_ENTRIES / 4) {
            self.entries.remove(&key);
        }
    }
}

impl Default for IconCache {
    fn default() -> Self {
        Self::new()
    }
}

/// Resolve a FreeDesktop icon name to a file path (PNG preferred, SVG with `svg` feature).
///
/// Searches `search_dirs` for `theme_name` first, then inherited themes from `index.theme`,
/// then `hicolor` as fallback, then `/usr/share/pixmaps`.
///
/// When `mode` is `PreferTheme`, trailing `-` segments are stripped per-theme so the user's
/// preferred theme with a shorter name takes priority over a fallback theme's exact match.
/// When `mode` is `Exact`, the full name is tried across all themes before stripping.
///
/// If `name` starts with `/` and the file exists (with `.png`/`.svg` extension or as-is),
/// it is returned directly without any theme lookup.
pub fn resolve_icon(
    name: &str,
    size: u32,
    search_dirs: &[PathBuf],
    theme_name: &str,
    mode: IconLookupMode,
) -> Option<PathBuf> {
    // A theme icon name is a single file name; `../x` or `a/b` would read
    // files outside the icon themes (names come from tray apps).
    if !name.starts_with('/') && (name.contains('/') || name.starts_with('.')) {
        return None;
    }

    // Absolute path: return directly if it exists.
    if name.starts_with('/') {
        let p = Path::new(name);
        if p.exists() {
            return Some(p.to_path_buf());
        }
        let png = PathBuf::from(format!("{name}.png"));
        if png.exists() {
            return Some(png);
        }
        #[cfg(feature = "svg")]
        {
            let svg = PathBuf::from(format!("{name}.svg"));
            if svg.exists() {
                return Some(svg);
            }
        }
        return None;
    }

    // Collect inherited themes once.
    let mut inherited = Vec::new();
    for base in search_dirs {
        let theme_dir = base.join(theme_name);
        if theme_dir.is_dir() {
            inherited = parse_inherits(&theme_dir);
            break;
        }
    }

    match mode {
        IconLookupMode::PreferTheme => {
            // For each theme layer, try all name variants (stripped) before moving
            // to the next theme. User's theme wins even with a shorter name.
            if let Some(p) = resolve_with_stripping(name, size, search_dirs, theme_name) {
                return Some(p);
            }
            for parent_theme in &inherited {
                if parent_theme == "hicolor" {
                    continue;
                }
                if let Some(p) = resolve_with_stripping(name, size, search_dirs, parent_theme) {
                    return Some(p);
                }
            }
            if theme_name != "hicolor"
                && let Some(p) = resolve_with_stripping(name, size, search_dirs, "hicolor")
            {
                return Some(p);
            }
        }
        IconLookupMode::Exact => {
            // Strict FreeDesktop: try exact name across all themes first,
            // then strip and repeat.
            let mut candidate = name.to_string();
            loop {
                if let Some(p) = resolve_exact_across_themes(
                    &candidate,
                    size,
                    search_dirs,
                    theme_name,
                    &inherited,
                ) {
                    return Some(p);
                }
                match candidate.rfind('-') {
                    Some(pos) => candidate.truncate(pos),
                    None => break,
                }
            }
        }
    }

    // Last-resort pixmaps directory (exact name only).
    find_in_dir(Path::new("/usr/share/pixmaps"), name)
}

/// Find `name` among the icons an app ships in `dir` (its SNI
/// `IconThemePath`): first as a theme inside it (`theme_name`, then
/// `hicolor`, e.g. `dir/hicolor/22x22/apps/name.png`), then directly in it.
///
/// Returns `None` when `dir` is not absolute or `name` is not a plain icon
/// name; both come from the app.
pub fn resolve_in_app_dir(dir: &str, name: &str, size: u32, theme_name: &str) -> Option<PathBuf> {
    let base = Path::new(dir);
    if !base.is_absolute() || name.is_empty() || name.contains('/') || name.starts_with('.') {
        return None;
    }
    [theme_name, "hicolor"]
        .iter()
        .find_map(|theme| find_in_theme(base, theme, name, size))
        .or_else(|| find_in_dir(base, name))
}

/// Try the full icon name, then progressively strip trailing `-` segments,
/// searching a single theme across all search directories.
fn resolve_with_stripping(
    name: &str,
    size: u32,
    search_dirs: &[PathBuf],
    theme: &str,
) -> Option<PathBuf> {
    let mut candidate = name.to_string();
    loop {
        for base in search_dirs {
            if let Some(p) = find_in_theme(base, theme, &candidate, size) {
                return Some(p);
            }
        }
        match candidate.rfind('-') {
            Some(pos) => candidate.truncate(pos),
            None => break,
        }
    }
    None
}

/// Try a single icon name across primary → inherited → hicolor (no stripping).
fn resolve_exact_across_themes(
    name: &str,
    size: u32,
    search_dirs: &[PathBuf],
    theme_name: &str,
    inherited: &[String],
) -> Option<PathBuf> {
    for base in search_dirs {
        if let Some(p) = find_in_theme(base, theme_name, name, size) {
            return Some(p);
        }
    }
    for parent_theme in inherited {
        if parent_theme == "hicolor" {
            continue;
        }
        for base in search_dirs {
            if let Some(p) = find_in_theme(base, parent_theme, name, size) {
                return Some(p);
            }
        }
    }
    if theme_name != "hicolor" {
        for base in search_dirs {
            if let Some(p) = find_in_theme(base, "hicolor", name, size) {
                return Some(p);
            }
        }
    }
    None
}

/// Parse the `Inherits=` line from `index.theme` in the given theme directory.
/// Returns the comma-separated theme names, or an empty vec if not found.
pub fn parse_inherits(theme_dir: &Path) -> Vec<String> {
    let index_path = theme_dir.join("index.theme");
    let content = match std::fs::read_to_string(&index_path) {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(value) = trimmed.strip_prefix("Inherits=") {
            return value
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
        }
    }
    Vec::new()
}

/// Returns XDG icon search directories in priority order.
pub fn default_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(home) = std::env::var("HOME") {
        dirs.push(PathBuf::from(home).join(".local/share/icons"));
    }
    let data_dirs = std::env::var("XDG_DATA_DIRS")
        .unwrap_or_else(|_| "/usr/local/share:/usr/share".to_string());
    for d in data_dirs.split(':').filter(|d| !d.is_empty()) {
        dirs.push(PathBuf::from(d).join("icons"));
    }
    dirs
}

/// Load a PNG at `path`, scaling it to `size × size` pixels.
/// Returns `None` if `path` does not exist (not an error).
pub fn load_png(path: &Path, size: u32) -> Result<Option<Pixmap>, RenderError> {
    if !path.exists() {
        return Ok(None);
    }
    let file = std::fs::File::open(path).map_err(|source| RenderError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let src = Pixmap::from_png(std::io::BufReader::new(file))
        .map_err(|e| RenderError::Render(format!("png load {}: {e}", path.display())))?;
    if src.width() == 0 || src.height() == 0 {
        return Ok(None);
    }
    scale_pixmap(src, size).map(Some)
}

/// Resample `src` to `size × size` pixels (no-op when it already has that size).
fn scale_pixmap(src: Pixmap, size: u32) -> Result<Pixmap, RenderError> {
    let side = u16::try_from(size)
        .map_err(|_| RenderError::Render(format!("icon size {size} too large")))?;
    if src.width() == side && src.height() == side {
        return Ok(src);
    }
    let sx = f64::from(side) / f64::from(src.width());
    let sy = f64::from(side) / f64::from(src.height());

    let mut ctx = RenderContext::new(side, side);
    ctx.set_paint(Image {
        image: ImageSource::Pixmap(Arc::new(src)),
        sampler: ImageSampler {
            quality: ImageQuality::High,
            ..ImageSampler::default()
        },
    });
    ctx.set_paint_transform(Affine::scale_non_uniform(sx, sy));
    ctx.fill_rect(&Rect::new(0.0, 0.0, f64::from(side), f64::from(side)));
    ctx.flush();

    let mut scaled = Pixmap::new(side, side);
    ctx.render(&mut scaled, &mut Resources::new());
    Ok(scaled)
}

/// Render an SVG at `path` to a `size × size` pixmap.
/// Returns `None` if `path` does not exist (not an error).
#[cfg(feature = "svg")]
pub fn load_svg(path: &Path, size: u32) -> Result<Option<Pixmap>, RenderError> {
    if !path.exists() {
        return Ok(None);
    }
    let data = std::fs::read(path).map_err(|source| RenderError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let tree = resvg::usvg::Tree::from_data(
        &data,
        &resvg::usvg::Options::default(),
        &resvg::usvg::Resolvers::default(),
    )
    .map_err(|e| RenderError::Render(format!("svg parse {}: {e}", path.display())))?;

    let svg_w = tree.size().width();
    let svg_h = tree.size().height();
    if svg_w <= 0.0 || svg_h <= 0.0 {
        return Ok(None);
    }
    let side = u16::try_from(size)
        .map_err(|_| RenderError::Render(format!("icon size {size} too large")))?;

    let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size)
        .ok_or_else(|| RenderError::Render("failed to allocate svg pixmap".into()))?;
    let transform =
        resvg::tiny_skia::Transform::from_scale(size as f32 / svg_w, size as f32 / svg_h);
    resvg::render(&tree, transform, &mut pixmap.as_mut());

    // tiny_skia and vello_cpu both store premultiplied RGBA, so the bytes carry over as-is.
    Ok(Some(Pixmap::from_parts(
        pixmap.take(),
        side,
        side,
        vello_cpu::PixelMetadata {
            may_have_transparency: true,
            alpha_type: vello_cpu::peniko::ImageAlphaType::AlphaPremultiplied,
        },
    )))
}

/// Load any supported icon format (PNG, or SVG when the `svg` feature is enabled).
fn load_icon_file(path: &Path, size: u32) -> Result<Option<Pixmap>, RenderError> {
    match path.extension().and_then(|e| e.to_str()) {
        Some("png") => load_png(path, size),
        #[cfg(feature = "svg")]
        Some("svg") => load_svg(path, size),
        _ => Ok(None),
    }
}

/// Metadata for a directory entry declared in `index.theme`.
struct ThemeDir {
    path: PathBuf,
    size: u32,
    is_scalable: bool,
}

fn find_in_theme(base: &Path, theme: &str, name: &str, size: u32) -> Option<PathBuf> {
    let theme_dir = base.join(theme);
    if !theme_dir.is_dir() {
        return None;
    }

    // Try index.theme–driven lookup first (handles themes like candy-icons that use
    // non-standard layouts such as `apps/scalable/` instead of `scalable/apps/`).
    if let Some(p) = find_in_theme_indexed(&theme_dir, name, size) {
        return Some(p);
    }

    // Fallback: heuristic walk for themes without a usable index.theme.
    find_in_theme_heuristic(&theme_dir, name, size)
}

/// Parse `index.theme` and search the declared `Directories=` paths, sorted by size fit.
fn find_in_theme_indexed(theme_dir: &Path, name: &str, size: u32) -> Option<PathBuf> {
    let index_path = theme_dir.join("index.theme");
    let content = std::fs::read_to_string(&index_path).ok()?;

    // Parse Directories= line.
    let directories_line = content.lines().find_map(|line| {
        let trimmed = line.trim();
        trimmed.strip_prefix("Directories=")
    })?;

    let dir_names: Vec<&str> = directories_line
        .split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();

    if dir_names.is_empty() {
        return None;
    }

    // Parse per-directory metadata from their [section] blocks.
    let mut theme_dirs: Vec<ThemeDir> = Vec::new();
    for dir_name in &dir_names {
        let section_header = format!("[{dir_name}]");
        let dir_meta = parse_dir_section(&content, &section_header);
        let path = theme_dir.join(dir_name);
        if !path.is_dir() {
            continue;
        }
        theme_dirs.push(ThemeDir {
            path,
            size: dir_meta.0,
            is_scalable: dir_meta.1,
        });
    }

    // Sort by fitness for the requested size.
    sort_theme_dirs(&mut theme_dirs, size);

    // Search each directory.
    for td in &theme_dirs {
        // Skip scalable dirs when svg feature is disabled.
        #[cfg(not(feature = "svg"))]
        if td.is_scalable && td.size == 0 {
            continue;
        }
        if let Some(p) = find_in_dir(&td.path, name) {
            return Some(p);
        }
    }
    None
}

/// Parse a directory's `[section]` block for `Size=` and `Type=` values.
/// Returns (size, is_scalable). Defaults to (0, false) if not found.
fn parse_dir_section(content: &str, section_header: &str) -> (u32, bool) {
    let mut in_section = false;
    let mut size = 0u32;
    let mut is_scalable = false;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed == section_header {
            in_section = true;
            continue;
        }
        if in_section {
            if trimmed.starts_with('[') {
                break; // next section
            }
            if let Some(val) = trimmed.strip_prefix("Size=") {
                size = val.trim().parse().unwrap_or(0);
            } else if let Some(val) = trimmed.strip_prefix("Type=") {
                is_scalable = val.trim().eq_ignore_ascii_case("Scalable");
            }
        }
    }
    (size, is_scalable)
}

/// Sort directories by fitness: exact size → scalable → larger (less overshoot) → smaller.
fn sort_theme_dirs(dirs: &mut [ThemeDir], requested: u32) {
    dirs.sort_by(|a, b| {
        fn key(td: &ThemeDir, req: u32) -> (u8, u32) {
            if td.size == req {
                (0, 0)
            } else if td.is_scalable {
                (1, 0)
            } else if td.size == 0 {
                (4, u32::MAX)
            } else if td.size > req {
                (2, td.size - req)
            } else {
                (3, req - td.size)
            }
        }
        key(a, requested).cmp(&key(b, requested))
    });
}

/// Heuristic fallback for themes without `index.theme` or without `Directories=`.
/// Walks `<theme_dir>/<top>/<sub>/` two levels deep, guessing sizes from directory names.
fn find_in_theme_heuristic(theme_dir: &Path, name: &str, size: u32) -> Option<PathBuf> {
    let entries = std::fs::read_dir(theme_dir).ok()?;
    let mut dirs: Vec<(PathBuf, u32)> = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let dir_name = entry.file_name();
        let dir_name_str = dir_name.to_string_lossy();
        let parsed = parse_dir_size(&dir_name_str).unwrap_or(0);
        dirs.push((path, parsed));
    }

    // Sort by closeness to requested size.
    dirs.sort_by(|a, b| {
        fn key(dir_size: u32, req: u32) -> (u8, u32) {
            if dir_size == req {
                (0, 0)
            } else if dir_size == u32::MAX {
                (1, 0)
            } else if dir_size == 0 {
                (4, u32::MAX)
            } else if dir_size > req {
                (2, dir_size - req)
            } else {
                (3, req - dir_size)
            }
        }
        key(a.1, size).cmp(&key(b.1, size))
    });

    for (dir, _) in &dirs {
        if let Some(p) = find_in_dir(dir, name) {
            return Some(p);
        }
        let Ok(sub_entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for sub_entry in sub_entries.flatten() {
            let sub_dir = sub_entry.path();
            if !sub_dir.is_dir() {
                continue;
            }
            if let Some(p) = find_in_dir(&sub_dir, name) {
                return Some(p);
            }
        }
    }
    None
}

/// Parse the numeric size from a directory name like "48x48", "32x32", or "scalable".
fn parse_dir_size(dir_name: &str) -> Option<u32> {
    if dir_name == "scalable" {
        #[cfg(feature = "svg")]
        {
            return Some(u32::MAX);
        }
        #[cfg(not(feature = "svg"))]
        {
            return None;
        }
    }
    let parts: Vec<&str> = dir_name.split('x').collect();
    if parts.len() == 2
        && let Ok(w) = parts[0].parse::<u32>()
    {
        return Some(w);
    }
    None
}

/// Return the first supported icon file for `name` directly inside `dir`.
/// PNG is preferred over SVG when both exist.
fn find_in_dir(dir: &Path, name: &str) -> Option<PathBuf> {
    let png = dir.join(format!("{name}.png"));
    if png.exists() {
        return Some(png);
    }
    #[cfg(feature = "svg")]
    {
        let svg = dir.join(format!("{name}.svg"));
        if svg.exists() {
            return Some(svg);
        }
    }
    None
}

#[cfg(test)]
mod tests;
