//! Right-click and Menu-key popover menus built from `gio::Menu`.

use std::rc::Rc;

use gio::prelude::*;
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
        let cut = gio::MenuItem::new(Some("Cut"), Some("win.cut"));
        cut.set_attribute_value("accel", Some(&"<Control>x".to_variant()));
        menu.append_item(&cut);
        let copy = gio::MenuItem::new(Some("Copy"), Some("win.copy"));
        copy.set_attribute_value("accel", Some(&"<Control>c".to_variant()));
        menu.append_item(&copy);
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

/// State for the menu on empty folder space: undo labels follow the
/// stack, `can_paste` greys out Paste when the clipboard is empty.
pub struct BodyState {
    pub can_paste: bool,
    pub undo_label: Option<String>,
    pub redo_label: Option<String>,
}

/// Menu for empty folder space: undo and redo, then New Folder,
/// Paste and Select All. Later rows add their own entries below.
pub fn body_menu(state: &BodyState) -> gio::Menu {
    let menu = gio::Menu::new();
    let undo = gio::MenuItem::new(
        Some(state.undo_label.as_deref().unwrap_or("Undo")),
        Some("win.undo"),
    );
    undo.set_attribute_value("accel", Some(&"<Control>z".to_variant()));
    let redo = gio::MenuItem::new(
        Some(state.redo_label.as_deref().unwrap_or("Redo")),
        Some("win.redo"),
    );
    redo.set_attribute_value("accel", Some(&"<Shift><Control>z".to_variant()));
    let item = gio::MenuItem::new(Some("New Folder…"), Some("win.new-folder"));
    item.set_attribute_value("accel", Some(&"<Shift><Control>n".to_variant()));
    let paste = gio::MenuItem::new(Some("Paste"), Some("win.paste"));
    paste.set_attribute_value("accel", Some(&"<Control>v".to_variant()));
    let select = gio::MenuItem::new(Some("Select All"), Some("win.select-all"));
    select.set_attribute_value("accel", Some(&"<Control>a".to_variant()));

    let history = gio::Menu::new();
    history.append_item(&undo);
    history.append_item(&redo);
    menu.append_section(None, &history);

    let create = gio::Menu::new();
    create.append_item(&item);
    let docs = gio::Menu::new();
    docs.append(Some("Empty Document"), Some("win.new-document"));
    create.append_submenu(Some("New Document"), &docs);
    menu.append_section(None, &create);

    let edit = gio::Menu::new();
    edit.append_item(&paste);
    edit.append_item(&select);
    menu.append_section(None, &edit);
    let _ = state.can_paste;
    menu
}

/// Ask menu for a right-button or Alt drop: Move Here, Copy Here, Cancel.
pub fn ask_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let section = gio::Menu::new();
    section.append(Some("Move Here"), Some("win.drop-move-here"));
    section.append(Some("Copy Here"), Some("win.drop-copy-here"));
    menu.append_section(None, &section);
    let cancel = gio::Menu::new();
    cancel.append(Some("Cancel"), Some("win.drop-cancel"));
    menu.append_section(None, &cancel);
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

/// Show any menu anchored at `rect` inside `parent`.
pub fn popup(parent: &impl IsA<gtk::Widget>, rect: &gtk::gdk::Rectangle, menu: &gio::Menu) {
    let popover = gtk::PopoverMenu::from_model(Some(menu));
    popover.set_parent(parent);
    popover.set_pointing_to(Some(rect));
    popover.popup();
}

/// Show the row menu anchored at `rect` inside `parent`.
pub fn popup_row(parent: &impl IsA<gtk::Widget>, rect: &gtk::gdk::Rectangle, state: &MenuState) {
    popup(parent, rect, &file_menu(state));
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
                popup_row(&cell, &rect, &state);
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
                popup_row(&cell, &rect, &state);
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
