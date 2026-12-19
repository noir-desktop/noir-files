//! Shared file-cell builders for the list and grid item factories.

use gtk::prelude::*;
use gtk4 as gtk;

use crate::fsmodel::Entry;

/// File name as shown in both views.
pub fn display_name(entry: &Entry) -> &str {
    &entry.name
}

/// Apply an entry's themed icon to a cell image (pixel size is set once
/// in the factory setup).
pub fn set_cell_icon(icon: &gtk::Image, entry: &Entry) {
    icon.set_icon_name(Some(&entry.icon_name));
}

/// Toggle the selected styling on a cell and its label.
pub fn sync_selected(cell: &gtk::Box, label: &gtk::Label, selected: bool) {
    if selected {
        cell.add_css_class("selected");
        label.add_css_class("selected");
    } else {
        cell.remove_css_class("selected");
        label.remove_css_class("selected");
    }
}
