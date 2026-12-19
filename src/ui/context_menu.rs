//! Right-click and Menu-key popover menus built from `gio::Menu`.

use std::rc::Rc;

use gtk::prelude::*;
use gtk4 as gtk;

use super::window::Location;

/// Attach right-click and Menu-key handling to a row cell. The row is
/// selected first, then the menu opens anchored at the pointer or the
/// row center.
pub fn attach_row_menu(
    cell: &gtk::Box,
    item: &gtk::ListItem,
    selection: &gtk::SingleSelection,
    current: &Rc<dyn Fn() -> Option<Location>>,
) {
    let press = gtk::GestureClick::new();
    press.set_button(3);
    press.connect_pressed({
        let cell = cell.clone();
        let item = item.clone();
        let selection = selection.clone();
        let current = Rc::clone(current);
        move |gesture, _pressed, x, y| {
            gesture.set_state(gtk::EventSequenceState::Claimed);
            selection.set_selected(item.position());
            if let Some(location) = current() {
                let rect = gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1);
                popup(&cell, &rect, &location);
            }
        }
    });
    cell.add_controller(press);

    let open_menu = gtk::CallbackAction::new({
        let cell = cell.clone();
        let item = item.clone();
        let selection = selection.clone();
        let current = Rc::clone(current);
        move |widget, _| {
            selection.set_selected(item.position());
            if let Some(location) = current() {
                let rect = gtk::gdk::Rectangle::new(widget.width() / 2, widget.height() / 2, 1, 1);
                popup(&cell, &rect, &location);
            }
            glib::Propagation::Stop
        }
    });
    let keys = gtk::ShortcutController::new();
    keys.set_scope(gtk::ShortcutScope::Local);
    for trigger in ["Menu", "<Shift>F10"] {
        keys.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string(trigger),
            Some(open_menu.clone()),
        ));
    }
    cell.add_controller(keys);
}

/// Menu for a selected row: full operations on local folders,
/// Open only inside the Trash.
pub fn file_menu(location: &Location) -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append(Some("Open"), Some("win.open-selection"));
    if matches!(location, Location::Path(_)) {
        menu.append(Some("Rename…"), Some("win.rename-selection"));
        menu.append(Some("Copy to…"), Some("win.copy-to-selection"));
        menu.append(Some("Move to…"), Some("win.move-to-selection"));
        let destructive = gio::Menu::new();
        destructive.append(Some("Move to Trash"), Some("win.trash-selection"));
        menu.append_section(None, &destructive);
    }
    menu
}

/// Show the row menu anchored at `rect` inside `parent`.
pub fn popup(parent: &impl IsA<gtk::Widget>, rect: &gtk::gdk::Rectangle, location: &Location) {
    let popover = gtk::PopoverMenu::from_model(Some(&file_menu(location)));
    popover.set_parent(parent);
    popover.set_pointing_to(Some(rect));
    popover.popup();
}
