//! Full-height sidebar: header with title and menu plus places and bookmarks.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk4 as gtk;

/// A sidebar destination. Navigation wiring lives in `window`.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    Home,
    Network,
    Trash,
    Special(crate::places::SpecialDir),
}

impl Place {
    /// Row label. Special folders use their native folder name without `~/`.
    pub fn label(&self) -> String {
        match self {
            Self::Home => "Home".to_string(),
            Self::Network => "Network".to_string(),
            Self::Trash => "Trash".to_string(),
            Self::Special(dir) => dir.label.clone(),
        }
    }

    /// Themed icon name for the row.
    pub fn icon_name(&self) -> &'static str {
        match self {
            Self::Home => "go-home-symbolic",
            Self::Network => "network-server-symbolic",
            Self::Trash => "user-trash-symbolic",
            Self::Special(dir) => dir.icon_name,
        }
    }
}

/// One rendered sidebar row.
#[derive(Debug, Clone)]
enum Target {
    Place(Place),
    /// Bookmark with its file URI, display label and missing flag.
    Bookmark {
        uri: String,
        label: String,
    },
}

/// Drop target on the sidebar: a folder or the Trash.
#[derive(Debug, Clone)]
pub enum SidebarDrop {
    Folder(gio::File),
    Trash,
}

/// Handle a file drop onto a sidebar row; the bool asks for the Ask menu.
pub type SidebarDropFn =
    Rc<dyn Fn(&gtk::ListBoxRow, gtk::gdk::Rectangle, SidebarDrop, Vec<gio::File>, bool)>;

/// Modifier tracker plus the pending right-button flag for sidebar drops.
pub type SidebarDropMods =
    Rc<RefCell<Option<(Rc<super::dnd_cell::ModifierTracker>, Rc<Cell<bool>>)>>>;

/// Sidebar widget plus programmatic selection.
#[derive(Clone)]
pub struct Sidebar {
    /// Root widget to pack into the window.
    pub widget: gtk::Box,
    list: gtk::ListBox,
    rows: Rc<RefCell<Vec<(gtk::ListBoxRow, Target)>>>,
    updating: Rc<Cell<bool>>,
    servers_divider: gtk::Separator,
    servers: gtk::ListBox,
    server_rows: Rc<RefCell<Vec<(gtk::ListBoxRow, String)>>>,
    on_disconnect: Rc<dyn Fn(String)>,
    on_drop: Rc<RefCell<Option<SidebarDropFn>>>,
    drop_mods: SidebarDropMods,
}

impl Sidebar {
    /// Build the sidebar. `on_select` runs on user row activation,
    /// `on_missing` when a bookmark target no longer exists.
    pub fn new(
        on_select: Rc<dyn Fn(super::window::Location)>,
        on_missing: Rc<dyn Fn()>,
        on_disconnect: Rc<dyn Fn(String)>,
        about: Rc<dyn Fn()>,
    ) -> Self {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.add_css_class("sidebar");
        widget.set_size_request(232, -1);

        let header = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        header.set_size_request(-1, 48);
        let title = gtk::Label::new(Some("Files"));
        title.add_css_class("sidebar-title");
        title.set_xalign(0.0);
        title.set_hexpand(true);
        title.set_margin_start(20);
        header.append(&title);

        let menu = build_sidebar_menu();
        let menu_button = gtk::MenuButton::new();
        menu_button.set_icon_name("open-menu-symbolic");
        menu_button.set_menu_model(Some(&menu));
        menu_button.set_margin_end(10);
        menu_button.set_size_request(28, 28);
        menu_button.set_valign(gtk::Align::Center);
        menu_button.add_css_class("flat");
        menu_button.add_css_class("sidebar-menu-btn");
        header.append(&menu_button);

        let group = gio::SimpleActionGroup::new();
        let about_action = gio::SimpleAction::new("about", None);
        about_action.connect_activate(move |_, _| about());
        group.add_action(&about_action);
        for (name, enabled) in [
            ("new-window", true),
            ("new-tab", true),
            ("show-all-tabs", true),
            ("undo", false),
            ("redo", false),
            ("preferences", true),
            ("shortcuts", true),
            ("help", true),
        ] {
            let action = gio::SimpleAction::new(name, None);
            action.set_enabled(enabled);
            group.add_action(&action);
        }
        menu_button.insert_action_group("sidebar", Some(&group));

        widget.append(&header);

        let scrolled = gtk::ScrolledWindow::new();
        scrolled.set_vexpand(true);
        scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        widget.append(&scrolled);

        let list = gtk::ListBox::new();
        list.add_css_class("navigation-sidebar");
        list.set_selection_mode(gtk::SelectionMode::Single);
        scrolled.set_child(Some(&list));

        let rows: Rc<RefCell<Vec<(gtk::ListBoxRow, Target)>>> = Rc::new(RefCell::new(Vec::new()));
        let updating = Rc::new(Cell::new(false));
        {
            let rows = Rc::clone(&rows);
            let updating = Rc::clone(&updating);
            let on_select = Rc::clone(&on_select);
            list.connect_row_selected(move |_, row| {
                if updating.get() {
                    return;
                }
                let Some(selected) = row else { return };
                let rows = rows.borrow();
                let Some((_, target)) = rows.iter().find(|(r, _)| r == selected) else {
                    return;
                };
                match target {
                    Target::Place(place) => on_select(place_location(place)),
                    Target::Bookmark { uri, .. } => {
                        if let Some(location) = bookmark_location(uri) {
                            on_select(location);
                        } else {
                            on_missing();
                        }
                    }
                }
            });
        }

        // Mounted servers pinned below the scroll area, separated by a hairline.
        let servers_divider = gtk::Separator::new(gtk::Orientation::Horizontal);
        servers_divider.add_css_class("sidebar-divider");
        servers_divider.set_visible(false);
        let servers = gtk::ListBox::new();
        servers.add_css_class("navigation-sidebar");
        servers.set_selection_mode(gtk::SelectionMode::Single);
        let servers_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
        servers_box.add_css_class("servers");
        servers_box.append(&servers_divider);
        servers_box.append(&servers);
        widget.append(&servers_box);
        let server_rows: Rc<RefCell<Vec<(gtk::ListBoxRow, String)>>> =
            Rc::new(RefCell::new(Vec::new()));
        {
            let server_rows = Rc::clone(&server_rows);
            let updating = Rc::clone(&updating);
            let on_select = Rc::clone(&on_select);
            servers.connect_row_selected(move |_, row| {
                if updating.get() {
                    return;
                }
                let Some(selected) = row else { return };
                let server_rows = server_rows.borrow();
                if let Some((_, uri)) = server_rows.iter().find(|(r, _)| r == selected) {
                    on_select(super::window::Location::Remote(uri.clone()));
                }
            });
        }

        Self {
            widget,
            list,
            rows,
            updating,
            servers_divider,
            servers,
            server_rows,
            on_disconnect,
            on_drop: Rc::new(RefCell::new(None)),
            drop_mods: Rc::new(RefCell::new(None)),
        }
    }

    /// Handle drops of files onto places, bookmarks and drives.
    /// The `bool` is true when the Ask menu should open (Alt held or
    /// a right-button drag).
    pub fn set_drop_handler(
        &self,
        on_drop: SidebarDropFn,
        tracker: Rc<super::dnd_cell::ModifierTracker>,
        ask_next: Rc<Cell<bool>>,
    ) {
        *self.on_drop.borrow_mut() = Some(on_drop);
        *self.drop_mods.borrow_mut() = Some((tracker, ask_next));
    }

    /// Rebuild places and bookmark rows, highlighting `current`.
    pub fn refresh(&self, bookmarks: &[(String, String)], current: &super::window::Location) {
        self.updating.set(true);
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
        {
            let mut rows = self.rows.borrow_mut();
            rows.clear();

            let top = vec![
                Target::Place(Place::Home),
                Target::Place(Place::Network),
                Target::Place(Place::Trash),
            ];
            let specials: Vec<Target> = crate::places::special_dirs()
                .into_iter()
                .map(|dir| Target::Place(Place::Special(dir)))
                .collect();
            let bookmark_targets: Vec<Target> = bookmarks
                .iter()
                .map(|(uri, label)| Target::Bookmark {
                    uri: uri.clone(),
                    label: label.clone(),
                })
                .collect();

            let home = crate::places::home_dir();
            let mut append_group = |group: Vec<Target>| {
                for target in group {
                    let (label, icon, dim) = match &target {
                        Target::Place(place) => {
                            (place.label(), place.icon_name().to_string(), false)
                        }
                        Target::Bookmark { uri, label } => {
                            let icon = if uri.starts_with("file://") {
                                "folder-symbolic"
                            } else {
                                "network-server-symbolic"
                            };
                            let missing = is_missing_bookmark(uri, &home);
                            (label.clone(), icon.to_string(), missing)
                        }
                    };
                    let row = self.place_row(&label, &icon, dim);
                    self.list.append(&row);
                    rows.push((row, target));
                }
            };

            append_group(top);
            if !specials.is_empty() {
                self.list.append(&divider_row());
                append_group(specials);
            }
            if !bookmark_targets.is_empty() {
                self.list.append(&divider_row());
                append_group(bookmark_targets);
            }
        }
        if let (Some(on_drop), Some((tracker, ask_next))) = (
            self.on_drop.borrow().clone(),
            self.drop_mods.borrow().clone(),
        ) {
            for (row, target) in self.rows.borrow().iter() {
                let dest = match target {
                    Target::Place(Place::Trash) => Some(SidebarDrop::Trash),
                    Target::Place(Place::Network) => None,
                    Target::Place(place) => place_location(place).file().map(SidebarDrop::Folder),
                    Target::Bookmark { uri, .. } => {
                        Some(SidebarDrop::Folder(gio::File::for_uri(uri)))
                    }
                };
                if let Some(dest) = dest {
                    attach_row_drop(row, dest, &on_drop, &tracker, &ask_next);
                }
            }
        }

        self.updating.set(false);
        self.set_active_location(current);
    }

    /// Highlight the mounted server matching `current`.
    pub fn highlight_server(&self, current: &super::window::Location) {
        self.updating.set(true);
        let current_uri = super::window::location_uri(current);
        let server_rows = self.server_rows.borrow();
        for (row, uri) in server_rows.iter() {
            if Some(uri) == current_uri.as_ref() {
                self.servers.select_row(Some(row));
                break;
            }
        }
        self.updating.set(false);
    }

    /// Highlight the row matching `current` without firing the callback.
    pub fn set_active_location(&self, current: &super::window::Location) {
        self.updating.set(true);
        let current_uri = super::window::location_uri(current);
        for (row, target) in self.rows.borrow().iter() {
            let active = match target {
                Target::Place(place) => super::window::place_location(place) == *current,
                Target::Bookmark { uri, .. } => Some(uri) == current_uri.as_ref(),
            };
            if active {
                self.list.select_row(Some(row));
                break;
            }
        }
        self.updating.set(false);
    }

    /// Right-click on a bookmark row selects it and opens the remove
    /// menu. Window wires the uri through its pending-remove cell.
    pub fn attach_bookmark_menu(
        &self,
        on_menu: Rc<dyn Fn(String, gtk::ListBoxRow, gtk::gdk::Rectangle)>,
    ) {
        for (row, target) in self.rows.borrow().iter() {
            if let Target::Bookmark { uri, .. } = target {
                let press = gtk::GestureClick::new();
                press.set_button(3);
                press.connect_pressed({
                    let row = row.clone();
                    let uri = uri.clone();
                    let on_menu = Rc::clone(&on_menu);
                    move |gesture, _pressed, x, y| {
                        gesture.set_state(gtk::EventSequenceState::Claimed);
                        on_menu(
                            uri.clone(),
                            row.clone(),
                            gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1),
                        );
                    }
                });
                row.add_controller(press);
            }
        }
    }

    /// Rebuild the mounted-servers section, highlighting `current`.
    /// Rows navigate on click and disconnect on right-click.
    pub fn refresh_servers(
        &self,
        mounts: &[(String, String)],
        current: &super::window::Location,
        on_menu: &Rc<dyn Fn(String, gtk::ListBoxRow, gtk::gdk::Rectangle)>,
    ) {
        self.updating.set(true);
        while let Some(child) = self.servers.first_child() {
            self.servers.remove(&child);
        }
        {
            let mut server_rows = self.server_rows.borrow_mut();
            server_rows.clear();
            for (name, uri) in mounts {
                let row = self.server_row(name, uri);
                self.servers.append(&row);
                server_rows.push((row, uri.clone()));
            }
        }
        let current_uri = super::window::location_uri(current);
        if let (Some(on_drop), Some((tracker, ask_next))) = (
            self.on_drop.borrow().clone(),
            self.drop_mods.borrow().clone(),
        ) {
            for (row, uri) in self.server_rows.borrow().iter() {
                attach_row_drop(
                    row,
                    SidebarDrop::Folder(gio::File::for_uri(uri)),
                    &on_drop,
                    &tracker,
                    &ask_next,
                );
            }
        }
        {
            let server_rows = self.server_rows.borrow();
            for (row, uri) in server_rows.iter() {
                if Some(uri) == current_uri.as_ref() {
                    self.servers.select_row(Some(row));
                    break;
                }
            }
            for (row, uri) in server_rows.iter() {
                let press = gtk::GestureClick::new();
                press.set_button(3);
                press.connect_pressed({
                    let row = row.clone();
                    let uri = uri.clone();
                    let on_menu = Rc::clone(on_menu);
                    move |gesture, _pressed, x, y| {
                        gesture.set_state(gtk::EventSequenceState::Claimed);
                        on_menu(
                            uri.clone(),
                            row.clone(),
                            gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1),
                        );
                    }
                });
                row.add_controller(press);
            }
        }
        self.servers_divider.set_visible(!mounts.is_empty());
        self.updating.set(false);
    }

    fn server_row(&self, name: &str, uri: &str) -> gtk::ListBoxRow {
        let row = gtk::ListBoxRow::new();
        row.add_css_class("server-sidebar-row");
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let is_drive = uri.starts_with("file://");
        let icon = gtk::Image::from_icon_name(if is_drive {
            "drive-removable-media-symbolic"
        } else {
            "network-server-symbolic"
        });
        icon.set_pixel_size(16);
        icon.add_css_class("place-icon");
        let name_label = gtk::Label::new(Some(name));
        name_label.set_xalign(0.0);
        name_label.set_hexpand(true);
        name_label.set_ellipsize(gtk::pango::EllipsizeMode::End);

        let disconnect = gtk::Button::from_icon_name(if is_drive {
            "media-eject-symbolic"
        } else {
            "network-offline-symbolic"
        });
        disconnect.add_css_class("flat");
        disconnect.add_css_class("server-unplug");
        disconnect.set_size_request(24, 24);
        disconnect.set_valign(gtk::Align::Center);
        let action_label = if is_drive { "Eject" } else { "Disconnect" };
        disconnect.set_tooltip_text(Some(action_label));
        disconnect.update_property(&[gtk::accessible::Property::Label(action_label)]);
        let uri_owned = uri.to_string();
        let on_disconnect = Rc::clone(&self.on_disconnect);
        disconnect.connect_clicked(move |_| on_disconnect(uri_owned.clone()));

        content.append(&icon);
        content.append(&name_label);
        content.append(&disconnect);
        row.set_child(Some(&content));
        let tooltip = match gio::File::for_uri(uri).path() {
            Some(path) if is_drive => path.to_string_lossy().into_owned(),
            _ => crate::server::display_uri(uri),
        };
        row.set_tooltip_text(Some(&tooltip));
        row
    }

    fn place_row(&self, label: &str, icon_name: &str, dim: bool) -> gtk::ListBoxRow {
        let row = gtk::ListBoxRow::new();
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let icon = gtk::Image::from_icon_name(icon_name);
        icon.set_pixel_size(16);
        icon.add_css_class("place-icon");
        let label_widget = gtk::Label::new(Some(label));
        label_widget.set_xalign(0.0);
        label_widget.set_hexpand(true);
        label_widget.set_ellipsize(gtk::pango::EllipsizeMode::End);
        if dim {
            label_widget.add_css_class("dim");
        }
        content.append(&icon);
        content.append(&label_widget);
        row.set_child(Some(&content));
        row.set_tooltip_text(Some(label));
        row
    }
}

fn menu_item(label: &str, action: &str, accel: Option<&str>) -> gio::MenuItem {
    let item = gio::MenuItem::new(Some(label), Some(action));
    if let Some(accel) = accel {
        item.set_attribute_value("accel", Some(&accel.to_variant()));
    }
    item
}

fn build_sidebar_menu() -> gio::Menu {
    let menu = gio::Menu::new();

    let windows = gio::Menu::new();
    windows.append_item(&menu_item(
        "New Window",
        "sidebar.new-window",
        Some("<Control>n"),
    ));
    windows.append_item(&menu_item("New Tab", "sidebar.new-tab", Some("<Control>t")));
    windows.append_item(&menu_item(
        "Show All Tabs",
        "sidebar.show-all-tabs",
        Some("<Shift><Control>o"),
    ));
    menu.append_section(None, &windows);

    let history = gio::Menu::new();
    history.append_item(&menu_item("Undo", "sidebar.undo", Some("<Control>z")));
    history.append_item(&menu_item(
        "Redo",
        "sidebar.redo",
        Some("<Shift><Control>z"),
    ));
    menu.append_section(None, &history);

    let app_section = gio::Menu::new();
    app_section.append_item(&menu_item(
        "Preferences",
        "sidebar.preferences",
        Some("<Control>comma"),
    ));
    app_section.append_item(&menu_item(
        "Keyboard Shortcuts",
        "sidebar.shortcuts",
        Some("<Control>question"),
    ));
    app_section.append_item(&menu_item("Help", "sidebar.help", Some("F1")));
    app_section.append_item(&menu_item("About Files", "sidebar.about", None));
    menu.append_section(None, &app_section);

    menu
}

/// Accept file drops on a sidebar row, highlighting it while hovered.
/// The Network row never gets a target; the current folder is refused
/// later by the drop handler.
fn attach_row_drop(
    row: &gtk::ListBoxRow,
    dest: SidebarDrop,
    on_drop: &SidebarDropFn,
    tracker: &Rc<super::dnd_cell::ModifierTracker>,
    ask_next: &Rc<Cell<bool>>,
) {
    let target = gtk::DropTarget::new(
        gtk::gdk::FileList::static_type(),
        gtk::gdk::DragAction::COPY | gtk::gdk::DragAction::MOVE | gtk::gdk::DragAction::ASK,
    );
    {
        let row_enter = row.clone();
        target.connect_enter(move |_, _, _| {
            row_enter.add_css_class("drop-active");
            gtk::gdk::DragAction::MOVE
        });
    }
    {
        let row_leave = row.clone();
        target.connect_leave(move |_| {
            row_leave.remove_css_class("drop-active");
        });
    }
    {
        let on_drop = Rc::clone(on_drop);
        let tracker = Rc::clone(tracker);
        let ask_next = Rc::clone(ask_next);
        let row_drop = row.clone();
        target.connect_drop(move |_, value, x, y| {
            row_drop.remove_css_class("drop-active");
            let Ok(list) = value.get::<gtk::gdk::FileList>() else {
                return false;
            };
            let ask = ask_next.take() || tracker.get().alt;
            let rect = gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1);
            on_drop(&row_drop, rect, dest.clone(), list.files(), ask);
            true
        });
    }
    row.add_controller(target);
}

fn divider_row() -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    row.add_css_class("sidebar-divider-row");
    row.set_selectable(false);
    row.set_activatable(false);
    let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
    sep.add_css_class("sidebar-divider");
    row.set_child(Some(&sep));
    row
}

fn place_location(place: &Place) -> super::window::Location {
    match place {
        Place::Home => super::window::Location::Path(crate::places::home_dir()),
        Place::Special(dir) => super::window::Location::Path(dir.path.clone()),
        Place::Trash => super::window::Location::Trash,
        Place::Network => super::window::Location::Network,
    }
}

/// Bookmark click target: existing local folders navigate, network
/// URIs open as remotes, missing locals report through `on_missing`.
fn bookmark_location(uri: &str) -> Option<super::window::Location> {
    let file = gio::File::for_uri(uri);
    if file.uri_scheme().as_deref() == Some("file") {
        let path = file.path()?;
        if path.is_dir() {
            return Some(super::window::Location::Path(path));
        }
        return None;
    }
    Some(super::window::Location::Remote(uri.to_string()))
}

/// Whether a local bookmark target no longer exists on disk.
fn is_missing_bookmark(uri: &str, _home: &std::path::Path) -> bool {
    let file = gio::File::for_uri(uri);
    if file.uri_scheme().as_deref() != Some("file") {
        return false;
    }
    match file.path() {
        Some(path) => !path.is_dir(),
        None => true,
    }
}
