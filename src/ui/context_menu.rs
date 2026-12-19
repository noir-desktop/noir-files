//! Right-click and Menu-key popover menus built from `gio::Menu`.

use std::rc::Rc;

use gtk::prelude::*;
use gtk4 as gtk;

use super::window::{Location, allows_ops};
use crate::fsmodel::Entry;

/// What the row menu needs: where we are, what is selected, and
/// whether that selection is already bookmarked.
pub struct MenuState {
    pub location: Location,
    pub selected: Vec<Entry>,
    pub bookmarked: bool,
}

/// Menu for the selection: full operations on writable locations,
/// Open only inside the Trash and on the Network page. Rename and
/// the bookmark entry need exactly one selected item.
pub fn file_menu(state: &MenuState) -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append(Some("Open"), Some("win.open-selection"));
    if allows_ops(&state.location) {
        if state.selected.len() == 1 {
            menu.append(Some("Rename…"), Some("win.rename-selection"));
        }
        menu.append(Some("Copy to…"), Some("win.copy-to-selection"));
        menu.append(Some("Move to…"), Some("win.move-to-selection"));
        if let Some(entry) = state.selected.first()
            && state.selected.len() == 1
            && entry.is_dir
        {
            if state.bookmarked {
                menu.append(Some("Remove from Bookmarks"), Some("win.remove-bookmark"));
            } else {
                menu.append(Some("Add to Bookmarks"), Some("win.add-bookmark"));
            }
        }
        let destructive = gio::Menu::new();
        destructive.append(Some("Move to Trash"), Some("win.trash-selection"));
        menu.append_section(None, &destructive);
    }
    menu
}

/// Single-item menu for a sidebar bookmark row.
pub fn bookmark_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append(
        Some("Remove from Bookmarks"),
        Some("win.remove-sidebar-bookmark"),
    );
    menu
}

/// Single-item menu for a mounted server row.
pub fn server_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append(Some("Disconnect"), Some("win.disconnect-server"));
    menu
}

/// Show the row menu anchored at `rect` inside `parent`.
pub fn popup(parent: &impl IsA<gtk::Widget>, rect: &gtk::gdk::Rectangle, state: &MenuState) {
    let popover = gtk::PopoverMenu::from_model(Some(&file_menu(state)));
    popover.set_parent(parent);
    popover.set_pointing_to(Some(rect));
    popover.popup();
}

/// Attach right-click and Menu-key handling to a row cell. The row is
/// selected first, then the menu opens anchored at the pointer or the
/// row center.
pub fn attach_row_menu(
    cell: &gtk::Box,
    item: &gtk::ListItem,
    selection: &gtk::MultiSelection,
    menu_state: &Rc<dyn Fn() -> Option<MenuState>>,
) {
    let press = gtk::GestureClick::new();
    press.set_button(3);
    press.connect_pressed({
        let cell = cell.clone();
        let item = item.clone();
        let selection = selection.clone();
        let menu_state = Rc::clone(menu_state);
        move |gesture, _pressed, x, y| {
            gesture.set_state(gtk::EventSequenceState::Claimed);
            if !selection.is_selected(item.position()) {
                selection.select_item(item.position(), true);
            }
            if let Some(state) = menu_state() {
                let rect = gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1);
                popup(&cell, &rect, &state);
            }
        }
    });
    cell.add_controller(press);

    let open_menu = gtk::CallbackAction::new({
        let cell = cell.clone();
        let item = item.clone();
        let selection = selection.clone();
        let menu_state = Rc::clone(menu_state);
        move |widget, _| {
            if !selection.is_selected(item.position()) {
                selection.select_item(item.position(), true);
            }
            if let Some(state) = menu_state() {
                let rect = gtk::gdk::Rectangle::new(widget.width() / 2, widget.height() / 2, 1, 1);
                popup(&cell, &rect, &state);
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
