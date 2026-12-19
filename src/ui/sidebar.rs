//! Full-height sidebar: header with title and menu plus places and bookmarks.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use gtk::prelude::*;
use gtk4 as gtk;

/// A sidebar destination. Navigation wiring lives in `window`.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    Home,
    Network,
    Trash,
    Dir(PathBuf),
}

impl Place {
    /// Row label. Home directories collapse to `~` like the Paper.
    pub fn label(&self) -> String {
        match self {
            Self::Home => "Home".to_string(),
            Self::Network => "Network".to_string(),
            Self::Trash => "Trash".to_string(),
            Self::Dir(path) => crate::places::dir_label(path),
        }
    }

    /// Themed icon name for the row.
    pub fn icon_name(&self) -> &'static str {
        match self {
            Self::Home => "go-home-symbolic",
            Self::Network => "network-server-symbolic",
            Self::Trash => "user-trash-symbolic",
            Self::Dir(_) => "folder-symbolic",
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

/// Sidebar widget plus programmatic selection.
#[derive(Clone)]
pub struct Sidebar {
    /// Root widget to pack into the window.
    pub widget: gtk::Box,
    list: gtk::ListBox,
    rows: Rc<RefCell<Vec<(gtk::ListBoxRow, Target)>>>,
    updating: Rc<Cell<bool>>,
    servers_title: gtk::Label,
    servers: gtk::ListBox,
    server_rows: Rc<RefCell<Vec<(gtk::ListBoxRow, String)>>>,
}

impl Sidebar {
    /// Build the sidebar. `on_select` runs on user row activation,
    /// `on_missing` when a bookmark target no longer exists.
    pub fn new(
        on_select: Rc<dyn Fn(super::window::Location)>,
        on_missing: Rc<dyn Fn()>,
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

        let menu = gio::Menu::new();
        menu.append(Some("About noir-files"), Some("sidebar.about"));
        let menu_button = gtk::MenuButton::new();
        menu_button.set_icon_name("open-menu-symbolic");
        menu_button.set_menu_model(Some(&menu));
        menu_button.set_margin_end(10);
        menu_button.add_css_class("flat");
        header.append(&menu_button);

        let group = gio::SimpleActionGroup::new();
        let about_action = gio::SimpleAction::new("about", None);
        about_action.connect_activate(move |_, _| about());
        group.add_action(&about_action);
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

        // Mounted servers pinned below the scroll area.
        let servers_title = gtk::Label::new(Some("Mounted servers"));
        servers_title.add_css_class("servers-title");
        servers_title.set_xalign(0.0);
        servers_title.set_visible(false);
        let servers = gtk::ListBox::new();
        servers.add_css_class("navigation-sidebar");
        servers.set_selection_mode(gtk::SelectionMode::Single);
        let servers_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
        servers_box.add_css_class("servers");
        servers_box.append(&servers_title);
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
            servers_title,
            servers,
            server_rows,
        }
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

            let mut targets = vec![
                Target::Place(Place::Home),
                Target::Place(Place::Network),
                Target::Place(Place::Trash),
            ];
            targets.extend(
                crate::places::special_dirs()
                    .into_iter()
                    .map(|dir| Target::Place(Place::Dir(dir.path))),
            );
            for (uri, label) in bookmarks {
                targets.push(Target::Bookmark {
                    uri: uri.clone(),
                    label: label.clone(),
                });
            }

            let home = crate::places::home_dir();
            for target in targets {
                let (label, icon, dim) = match &target {
                    Target::Place(place) => (place.label(), place.icon_name().to_string(), false),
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
        self.servers_title.set_visible(!mounts.is_empty());
        self.updating.set(false);
    }

    fn server_row(&self, name: &str, uri: &str) -> gtk::ListBoxRow {
        let row = gtk::ListBoxRow::new();
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let icon = gtk::Image::from_icon_name("network-server-symbolic");
        icon.set_pixel_size(16);
        icon.add_css_class("place-icon");
        let texts = gtk::Box::new(gtk::Orientation::Vertical, 0);
        texts.set_hexpand(true);
        let name_label = gtk::Label::new(Some(name));
        name_label.set_xalign(0.0);
        let uri_label = gtk::Label::new(Some(&crate::server::display_uri(uri)));
        uri_label.set_xalign(0.0);
        uri_label.add_css_class("server-uri");
        uri_label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        texts.append(&name_label);
        texts.append(&uri_label);
        content.append(&icon);
        content.append(&texts);
        row.set_child(Some(&content));
        row.set_tooltip_text(Some(&crate::server::display_uri(uri)));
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

fn place_location(place: &Place) -> super::window::Location {
    match place {
        Place::Home => super::window::Location::Path(crate::places::home_dir()),
        Place::Dir(path) => super::window::Location::Path(path.clone()),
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
