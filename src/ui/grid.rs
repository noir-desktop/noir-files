//! Icon grid sharing the list's model and selection.

use std::rc::Rc;

use glib::BoxedAnyObject;
use gtk::prelude::*;
use gtk4 as gtk;

use super::cells::{display_name, item_entry, set_cell_icon, sync_cut, sync_selected};
use super::context_menu;
use crate::fsmodel::Entry;
use crate::icons::IconSet;

/// Grid view over the same `MultiSelection` as the list: same model,
/// same filter, same selection, no reload when switching views.
pub fn build_grid(
    selection: &gtk::MultiSelection,
    menu_state: &Rc<dyn Fn() -> Option<context_menu::MenuState>>,
    icons: &Rc<IconSet>,
    dnd: &std::rc::Rc<std::cell::RefCell<Option<std::rc::Rc<super::dnd_cell::DndHooks>>>>,
    is_cut: &Rc<dyn Fn(&str) -> bool>,
) -> gtk::GridView {
    let factory = gtk::SignalListItemFactory::new();
    let grid_selection = selection.clone();
    let grid_menu = Rc::clone(menu_state);
    let grid_dnd = Rc::clone(dnd);
    let setup_icons = Rc::clone(icons);
    factory.connect_setup(move |_, obj| {
        let item = obj.downcast_ref::<gtk::ListItem>().expect("grid item");
        let cell = gtk::Box::new(gtk::Orientation::Vertical, 6);
        cell.add_css_class("grid-cell");
        cell.set_size_request(96, -1);
        cell.set_halign(gtk::Align::Center);
        cell.set_valign(gtk::Align::Start);
        let icon = gtk::Image::new();
        let label = gtk::Label::new(None);
        label.add_css_class("grid-label");
        label.set_halign(gtk::Align::Center);
        label.set_justify(gtk::Justification::Center);
        label.set_wrap(true);
        label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        label.set_width_chars(11);
        label.set_max_width_chars(11);
        label.set_lines(2);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        cell.append(&icon);
        cell.append(&label);
        item.set_child(Some(&cell));
        context_menu::attach_row_menu(&cell, item, &grid_selection, &grid_menu);
        if let Some(hooks) = grid_dnd.borrow().clone() {
            super::dnd_cell::attach_cell_dnd(&cell, item, &hooks);
        }
        let weak_cell = glib::clone::Downgrade::downgrade(&cell);
        let weak_label = glib::clone::Downgrade::downgrade(&label);
        let weak_icon = glib::clone::Downgrade::downgrade(&icon);
        let notify_icons = Rc::clone(&setup_icons);
        item.connect_selected_notify(move |item| {
            if let (Some(cell), Some(label), Some(icon)) = (
                weak_cell.upgrade(),
                weak_label.upgrade(),
                weak_icon.upgrade(),
            ) && let Some(entry) = item_entry(item)
            {
                sync_selected(
                    &cell,
                    &label,
                    &icon,
                    &entry,
                    &notify_icons,
                    48,
                    item.is_selected(),
                );
            }
        });
    });
    let bind_icons = Rc::clone(icons);
    let bind_cut = Rc::clone(is_cut);
    factory.connect_bind(move |_, obj| {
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
        set_cell_icon(&icon, &entry, &bind_icons, 48);
        label.set_text(display_name(&entry));
        sync_selected(
            &cell,
            &label,
            &icon,
            &entry,
            &bind_icons,
            48,
            item.is_selected(),
        );
        sync_cut(&cell, bind_cut(&entry.uri));
    });
    let grid = gtk::GridView::new(Some(selection.clone()), Some(factory));
    grid.add_css_class("file-grid");
    grid.set_min_columns(4);
    grid.set_max_columns(8);
    grid.set_enable_rubberband(true);
    grid
}
