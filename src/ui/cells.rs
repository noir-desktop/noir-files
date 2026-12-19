//! Shared file-cell builders for the list and grid item factories.
//! Icons are Paper Lucide outlines from a shared `IconSet`, swapped
//! between the normal and selected tones with the selection.

use gtk::prelude::*;
use gtk4 as gtk;

use crate::fsmodel::Entry;
use crate::icons::{IconSet, icon_for};

/// File name as shown in both views.
pub fn display_name(entry: &Entry) -> &str {
    &entry.name
}

/// Paint an entry's Paper glyph at the view size, normal tone.
pub fn set_cell_icon(icon: &gtk::Image, entry: &Entry, icons: &IconSet, size: i32) {
    icon.set_paintable(
        icons
            .paintable(icon_for(entry.is_dir, &entry.name), size, false)
            .as_ref(),
    );
    icon.set_pixel_size(size);
}

/// Toggle the selected styling on an icon-less text cell and its label.
pub fn sync_text_selected(cell: &gtk::Box, label: &gtk::Label, selected: bool) {
    if selected {
        cell.add_css_class("selected");
        label.add_css_class("selected");
    } else {
        cell.remove_css_class("selected");
        label.remove_css_class("selected");
    }
}

/// Toggle the selected styling on a cell, its label and its icon.
pub fn sync_selected(
    cell: &gtk::Box,
    label: &gtk::Label,
    icon: &gtk::Image,
    entry: &Entry,
    icons: &IconSet,
    size: i32,
    selected: bool,
) {
    sync_text_selected(cell, label, selected);
    icon.set_paintable(
        icons
            .paintable(icon_for(entry.is_dir, &entry.name), size, selected)
            .as_ref(),
    );
}

/// Dim a cell while its item is on the clipboard for a cut.
pub fn sync_cut(cell: &gtk::Box, cut: bool) {
    if cut {
        cell.add_css_class("cut");
    } else {
        cell.remove_css_class("cut");
    }
}

/// Entry for a factory item, if it carries one.
pub fn item_entry(item: &gtk::ListItem) -> Option<Entry> {
    item.item()
        .and_downcast::<glib::BoxedAnyObject>()
        .map(|obj| obj.borrow::<Entry>().clone())
}
