//! Paper file icons: Lucide outlines from `assets/icons`, recolored for
//! the normal (`#A1A1AA`) and selected (`#F5A623`) states and rasterized
//! to `gdk::Texture` paintables. Mapping and recoloring are pure and
//! unit-tested; rasterizing needs the gdk-pixbuf SVG loader.

/// Normal icon color from the Paper blocks (`File row`, `Place row`).
pub const NORMAL_COLOR: &str = "#A1A1AA";
/// Selected icon color from the Paper blocks (`File row (selected)`).
pub const SELECTED_COLOR: &str = "#F5A623";

/// Lucide `folder.svg` copy (see `assets/icons/README.md`).
pub const FOLDER_SVG: &str = include_str!("../assets/icons/folder.svg");
/// Lucide `file-text.svg` copy (see `assets/icons/README.md`).
pub const FILE_TEXT_SVG: &str = include_str!("../assets/icons/file-text.svg");
/// Code-file glyph in the same Lucide construction.
pub const FILE_CODE_SVG: &str = include_str!("../assets/icons/file-code.svg");

/// File extensions that render with the code glyph, lowercase without dot.
const CODE_EXTENSIONS: &[&str] = &[
    "c", "cpp", "css", "go", "h", "hpp", "html", "java", "js", "json", "jsx", "lua", "py", "rb",
    "rs", "sh", "sql", "toml", "ts", "tsx", "xml", "yaml", "yml",
];

/// Icon name for an entry: `folder` for directories, `file-code` for
/// source and config text, `file-text` for everything else.
pub fn icon_for(is_dir: bool, name: &str) -> &'static str {
    if is_dir {
        return "folder";
    }
    let extension = name.rsplit('.').next().unwrap_or("").to_lowercase();
    if name.contains('.') && CODE_EXTENSIONS.contains(&extension.as_str()) {
        "file-code"
    } else {
        "file-text"
    }
}

/// SVG source with `currentColor` replaced by `color`, so file-loaded
/// Lucide outlines render in the Paper tone instead of black.
pub fn recolored(svg: &str, color: &str) -> String {
    svg.replace("currentColor", color)
}

/// SVG source for an icon name.
pub fn svg_for(name: &str) -> &'static str {
    match name {
        "folder" => FOLDER_SVG,
        "file-code" => FILE_CODE_SVG,
        _ => FILE_TEXT_SVG,
    }
}

/// Rasterized icon set shared by both views: three glyphs in the normal
/// and selected tones, at list (16px) and grid (48px) sizes.
#[derive(Clone)]
pub struct IconSet {
    normal_16: std::collections::HashMap<&'static str, gtk4::gdk::Texture>,
    selected_16: std::collections::HashMap<&'static str, gtk4::gdk::Texture>,
    normal_48: std::collections::HashMap<&'static str, gtk4::gdk::Texture>,
    selected_48: std::collections::HashMap<&'static str, gtk4::gdk::Texture>,
}

impl IconSet {
    /// Rasterize every glyph. Missing SVG loaders yield empty slots;
    /// cells fall back to no paintable instead of crashing.
    pub fn load() -> Self {
        fn one(name: &'static str, color: &str, size: i32) -> Option<gtk4::gdk::Texture> {
            let bytes = glib::Bytes::from(recolored(svg_for(name), color).as_bytes());
            let stream = gio::MemoryInputStream::from_bytes(&bytes);
            let pixbuf = gdk_pixbuf::Pixbuf::from_stream_at_scale(
                &stream,
                size,
                size,
                true,
                None::<&gio::Cancellable>,
            )
            .ok()?;
            Some(gtk4::gdk::Texture::for_pixbuf(&pixbuf))
        }
        fn row(
            color: &str,
            size: i32,
        ) -> std::collections::HashMap<&'static str, gtk4::gdk::Texture> {
            ["folder", "file-code", "file-text"]
                .into_iter()
                .filter_map(|name| one(name, color, size).map(|tex| (name, tex)))
                .collect()
        }
        Self {
            normal_16: row(NORMAL_COLOR, 16),
            selected_16: row(SELECTED_COLOR, 16),
            normal_48: row(NORMAL_COLOR, 48),
            selected_48: row(SELECTED_COLOR, 48),
        }
    }

    /// Paintable for an icon at a view size, in the selection state.
    pub fn paintable(&self, name: &str, size: i32, selected: bool) -> Option<gtk4::gdk::Texture> {
        let row = match (size, selected) {
            (48, false) => &self.normal_48,
            (48, true) => &self.selected_48,
            (_, false) => &self.normal_16,
            (_, true) => &self.selected_16,
        };
        row.get(name).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directories_use_the_folder_glyph() {
        assert_eq!(icon_for(true, "src"), "folder");
        assert_eq!(icon_for(true, "README.md"), "folder");
    }

    #[test]
    fn code_extensions_use_the_code_glyph() {
        assert_eq!(icon_for(false, "main.rs"), "file-code");
        assert_eq!(icon_for(false, "Cargo.toml"), "file-code");
        assert_eq!(icon_for(false, "app.JS"), "file-code");
        assert_eq!(icon_for(false, "Makefile"), "file-text");
    }

    #[test]
    fn anything_else_uses_the_text_glyph() {
        assert_eq!(icon_for(false, "README.md"), "file-text");
        assert_eq!(icon_for(false, ".gitignore"), "file-text");
        assert_eq!(icon_for(false, "LICENSE"), "file-text");
        assert_eq!(icon_for(false, "photo.png"), "file-text");
    }

    #[test]
    fn recolor_swaps_current_color_for_the_tone() {
        let out = recolored(FOLDER_SVG, NORMAL_COLOR);
        assert!(out.contains(NORMAL_COLOR));
        assert!(!out.contains("currentColor"));
    }
}
