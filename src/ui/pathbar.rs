//! Clickable path bar: one button per segment plus a Copy path menu.

use std::rc::Rc;

use gio::prelude::*;
use gtk::prelude::*;
use gtk4 as gtk;

use super::window::Location;

/// Breadcrumb bar. Rebuilt on every navigation.
#[derive(Clone)]
pub struct PathBar {
    /// Styled root, packed into the header.
    pub widget: gtk::Box,
    home_icon: gtk::Image,
    segments: gtk::Box,
    menu_button: gtk::MenuButton,
    current_text: Rc<std::cell::RefCell<String>>,
}

impl PathBar {
    /// Build the bar. `copied` receives the copied text for its toast.
    pub fn new(copied: Rc<dyn Fn(String)>) -> Self {
        let widget = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        widget.add_css_class("pathbar");
        widget.set_hexpand(true);

        let home_icon = gtk::Image::from_icon_name("go-home-symbolic");
        home_icon.set_pixel_size(14);
        home_icon.add_css_class("path-icon");
        widget.append(&home_icon);

        let segments = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        segments.set_valign(gtk::Align::Center);
        let segments_scroll = gtk::ScrolledWindow::new();
        segments_scroll.set_policy(gtk::PolicyType::External, gtk::PolicyType::Never);
        segments_scroll.set_propagate_natural_width(false);
        segments_scroll.set_propagate_natural_height(false);
        segments_scroll.set_hexpand(true);
        segments_scroll.set_child(Some(&segments));
        widget.append(&segments_scroll);

        let group = gio::SimpleActionGroup::new();
        let current_text = Rc::new(std::cell::RefCell::new(String::new()));
        let copy = gio::SimpleAction::new("copy-path", None);
        copy.connect_activate({
            let current_text = Rc::clone(&current_text);
            move |_, _| copied(current_text.borrow().clone())
        });
        group.add_action(&copy);
        for name in [
            "new-document-empty",
            "open-with",
            "reload",
            "paste",
            "paste-link",
            "properties",
        ] {
            group.add_action(&gio::SimpleAction::new(name, None));
        }

        let menu = build_pathbar_menu();
        let menu_button = gtk::MenuButton::new();
        menu_button.set_icon_name("view-more-symbolic");
        menu_button.set_menu_model(Some(&menu));
        menu_button.add_css_class("flat");
        menu_button.add_css_class("path-kebab");
        menu_button.set_size_request(22, 22);
        menu_button.set_valign(gtk::Align::Center);
        menu_button.insert_action_group("pathbar", Some(&group));
        widget.append(&menu_button);

        Self {
            widget,
            home_icon,
            segments,
            menu_button,
            current_text,
        }
    }

    /// Rebuild the segments for `location`. The last segment is plain
    /// text in weight 500; earlier ones are buttons that call `navigate`.
    pub fn render(&self, location: &Location, navigate: &Rc<dyn Fn(Location)>) {
        while let Some(child) = self.segments.first_child() {
            self.segments.remove(&child);
        }
        *self.current_text.borrow_mut() = location.title();
        self.menu_button.set_tooltip_text(Some("Path options"));
        let icon_name = match location {
            Location::Network | Location::Remote(_) => "network-server-symbolic",
            Location::Trash => "user-trash-symbolic",
            Location::Path(path) => {
                if path.starts_with(crate::places::home_dir()) {
                    "go-home-symbolic"
                } else {
                    "folder-symbolic"
                }
            }
        };
        self.home_icon.set_icon_name(Some(icon_name));

        match location {
            Location::Path(path) => {
                let crumbs = crate::places::breadcrumb(path);
                let last = crumbs.len().saturating_sub(1);
                for (index, (label, target)) in crumbs.into_iter().enumerate() {
                    if index == last {
                        let current = gtk::Label::new(Some(&label));
                        current.add_css_class("path-current");
                        self.segments.append(&current);
                    } else {
                        let button = gtk::Button::with_label(&label);
                        button.add_css_class("flat");
                        button.add_css_class("path-segment");
                        let destination = Location::Path(target);
                        let navigate = Rc::clone(navigate);
                        button.connect_clicked(move |_| navigate(destination.clone()));
                        self.segments.append(&button);
                    }
                    if index != last {
                        let separator = gtk::Label::new(Some("/"));
                        separator.add_css_class("path-separator");
                        self.segments.append(&separator);
                    }
                }
            }
            other => {
                let label = gtk::Label::new(Some(&other.title()));
                label.add_css_class("path-current");
                label.set_xalign(0.0);
                label.set_hexpand(true);
                self.segments.append(&label);
            }
        }
    }
}

fn path_menu_item(label: &str, action: &str, accel: Option<&str>) -> gio::MenuItem {
    let item = gio::MenuItem::new(Some(label), Some(action));
    if let Some(accel) = accel {
        item.set_attribute_value("accel", Some(&accel.to_variant()));
    }
    item
}

/// Selection entries with their shortcuts, sharing the window actions.
fn selection_section() -> gio::Menu {
    let section = gio::Menu::new();
    section.append_item(&path_menu_item(
        "Select All",
        "win.select-all",
        Some("<Control>a"),
    ));
    section.append_item(&path_menu_item(
        "Select None",
        "win.select-none",
        Some("<Control><Shift>a"),
    ));
    section.append_item(&path_menu_item(
        "Invert Selection",
        "win.invert-selection",
        Some("<Control><Shift>i"),
    ));
    section
}

fn build_pathbar_menu() -> gio::Menu {
    let menu = gio::Menu::new();

    let create_section = gio::Menu::new();
    create_section.append_item(&path_menu_item(
        "New Folder…",
        "win.new-folder",
        Some("<Shift><Control>n"),
    ));
    let new_doc_submenu = gio::Menu::new();
    new_doc_submenu.append(Some("Empty Document"), Some("pathbar.new-document-empty"));
    create_section.append_submenu(Some("New Document"), &new_doc_submenu);
    create_section.append_item(&path_menu_item("Open With…", "pathbar.open-with", None));
    menu.append_section(None, &create_section);

    let location_section = gio::Menu::new();
    location_section.append_item(&path_menu_item("Reload", "pathbar.reload", Some("F5")));
    location_section.append_item(&path_menu_item("Copy Location", "pathbar.copy-path", None));
    menu.append_section(None, &location_section);

    menu.append_section(None, &selection_section());

    let edit_section = gio::Menu::new();
    edit_section.append_item(&path_menu_item("Paste", "pathbar.paste", None));
    edit_section.append_item(&path_menu_item("Paste as Link", "pathbar.paste-link", None));
    menu.append_section(None, &edit_section);

    let props_section = gio::Menu::new();
    props_section.append_item(&path_menu_item(
        "Properties",
        "pathbar.properties",
        Some("<Alt>Return"),
    ));
    menu.append_section(None, &props_section);

    menu
}
