//! Full-height sidebar: header with title and menu plus the place list.

use std::cell::Cell;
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
            Self::Dir(path) => dir_label(path),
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

/// `~/hub` for folders under Home, the folder name outside of it.
fn dir_label(path: &std::path::Path) -> String {
    let home = glib::home_dir();
    match path.strip_prefix(&home) {
        Ok(rest) if rest.as_os_str().is_empty() => "Home".to_string(),
        Ok(rest) => format!("~/{}", rest.to_string_lossy()),
        Err(_) => path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string_lossy().into_owned()),
    }
}

/// Special folders that exist on disk: Desktop, Documents, Downloads, ...
pub fn existing_special_dirs() -> Vec<PathBuf> {
    use glib::UserDirectory::{Desktop, Documents, Downloads, Music, Pictures, Videos};
    [Desktop, Documents, Downloads, Music, Pictures, Videos]
        .into_iter()
        .filter_map(glib::user_special_dir)
        .filter(|p| p.is_dir())
        .collect()
}

/// Sidebar widget plus programmatic selection.
pub struct Sidebar {
    /// Root widget to pack into the window.
    pub widget: gtk::Box,
    list: gtk::ListBox,
    rows: Vec<(gtk::ListBoxRow, Place)>,
    updating: Rc<Cell<bool>>,
}

impl Sidebar {
    /// Build the sidebar. `on_select` runs on user row activation.
    pub fn new(on_select: Rc<dyn Fn(Place)>, about: Rc<dyn Fn()>) -> Self {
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

        let menu = gio_menu();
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

        let mut rows = Vec::new();
        let mut places = vec![Place::Home, Place::Network, Place::Trash];
        places.extend(existing_special_dirs().into_iter().map(Place::Dir));
        for place in places {
            let row = place_row(&place);
            list.append(&row);
            rows.push((row, place));
        }

        let updating = Rc::new(Cell::new(false));
        {
            let rows = rows.clone();
            let updating = Rc::clone(&updating);
            list.connect_row_selected(move |_, row| {
                if updating.get() {
                    return;
                }
                if let Some(selected) = row
                    && let Some((_, place)) = rows.iter().find(|(r, _)| r == selected)
                {
                    on_select(place.clone());
                }
            });
        }

        Self {
            widget,
            list,
            rows,
            updating,
        }
    }

    /// Highlight the row matching `place` without firing the callback.
    pub fn set_active(&self, place: &Place) {
        self.updating.set(true);
        if let Some((row, _)) = self.rows.iter().find(|(_, p)| p == place) {
            self.list.select_row(Some(row));
        }
        self.updating.set(false);
    }
}

fn place_row(place: &Place) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let icon = gtk::Image::from_icon_name(place.icon_name());
    icon.set_pixel_size(16);
    icon.add_css_class("place-icon");
    let label = gtk::Label::new(Some(&place.label()));
    label.set_xalign(0.0);
    label.set_hexpand(true);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    content.append(&icon);
    content.append(&label);
    row.set_child(Some(&content));
    row.set_tooltip_text(Some(&place.label()));
    row
}

fn gio_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append(Some("About noir-files"), Some("sidebar.about"));
    menu
}
