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
        widget.append(&home_icon);

        let segments = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        segments.set_hexpand(true);
        widget.append(&segments);

        let group = gio::SimpleActionGroup::new();
        let current_text = Rc::new(std::cell::RefCell::new(String::new()));
        let copy = gio::SimpleAction::new("copy-path", None);
        copy.connect_activate({
            let current_text = Rc::clone(&current_text);
            move |_, _| copied(current_text.borrow().clone())
        });
        group.add_action(&copy);

        let menu = gio::Menu::new();
        menu.append(Some("Copy path"), Some("pathbar.copy-path"));
        let menu_button = gtk::MenuButton::new();
        menu_button.set_icon_name("view-more-symbolic");
        menu_button.set_menu_model(Some(&menu));
        menu_button.add_css_class("flat");
        menu_button.insert_action_group("pathbar", Some(&group));
        widget.append(&menu_button);

        Self {
            widget,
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
