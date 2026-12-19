//! Icon grid sharing the list's model and selection.

use std::rc::Rc;

use glib::BoxedAnyObject;
use gtk::prelude::*;
use gtk4 as gtk;

use super::cells::{display_name, set_cell_icon, sync_selected};
use super::context_menu;
use super::window::Location;
use crate::fsmodel::Entry;

/// Grid view over the same `SingleSelection` as the list: same model,
/// same filter, same selection, no reload when switching views.
pub fn build_grid(
    selection: &gtk::SingleSelection,
    current: &Rc<dyn Fn() -> Option<Location>>,
) -> gtk::GridView {
    let factory = gtk::SignalListItemFactory::new();
    let grid_selection = selection.clone();
    let grid_current = Rc::clone(current);
    factory.connect_setup(move |_, obj| {
        let item = obj.downcast_ref::<gtk::ListItem>().expect("grid item");
        let cell = gtk::Box::new(gtk::Orientation::Vertical, 6);
        cell.add_css_class("grid-cell");
        cell.set_size_request(96, -1);
        let icon = gtk::Image::new();
        icon.set_pixel_size(48);
        icon.set_halign(gtk::Align::Center);
        let label = gtk::Label::new(None);
        label.add_css_class("grid-label");
        label.set_halign(gtk::Align::Center);
        label.set_justify(gtk::Justification::Center);
        label.set_wrap(true);
        label.set_lines(2);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        cell.append(&icon);
        cell.append(&label);
        item.set_child(Some(&cell));
        context_menu::attach_row_menu(&cell, item, &grid_selection, &grid_current);
        let weak_cell = glib::clone::Downgrade::downgrade(&cell);
        let weak_label = glib::clone::Downgrade::downgrade(&label);
        item.connect_selected_notify(move |item| {
            if let (Some(cell), Some(label)) = (weak_cell.upgrade(), weak_label.upgrade()) {
                sync_selected(&cell, &label, item.is_selected());
            }
        });
    });
    factory.connect_bind(|_, obj| {
        let item = obj.downcast_ref::<gtk::ListItem>().expect("grid item");
        let entry = item
            .item()
            .and_downcast::<BoxedAnyObject>()
            .expect("entry object");
        let entry = entry.borrow::<Entry>();
        let cell = item.child().and_downcast::<gtk::Box>().expect("cell");
        let icon = cell
            .first_child()
            .and_downcast::<gtk::Image>()
            .expect("icon");
        let label = cell
            .last_child()
            .and_downcast::<gtk::Label>()
            .expect("label");
        set_cell_icon(&icon, &entry);
        label.set_text(display_name(&entry));
        sync_selected(&cell, &label, item.is_selected());
    });
    gtk::GridView::new(Some(selection.clone()), Some(factory))
}
