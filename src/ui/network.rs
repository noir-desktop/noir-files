//! Network page: connected servers list plus Connect to server bar.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk4 as gtk;

/// Network view replacing the file list when the Network place is active.
#[derive(Clone)]
pub struct NetworkPage {
    /// Root packed into the stack.
    pub widget: gtk::Box,
    list: gtk::ListBox,
    hint: gtk::Label,
    row_uris: Rc<RefCell<Vec<(gtk::ListBoxRow, String)>>>,
    on_disconnect: Rc<dyn Fn(String)>,
}

impl NetworkPage {
    /// Build the page with `connect`, `open` and `disconnect` callbacks.
    pub fn new(
        connect: Rc<dyn Fn(String)>,
        open: Rc<dyn Fn(String)>,
        on_disconnect: Rc<dyn Fn(String)>,
    ) -> Self {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.set_hexpand(true);
        widget.set_vexpand(true);

        let scrolled = gtk::ScrolledWindow::new();
        scrolled.set_vexpand(true);
        scrolled.set_hexpand(true);
        scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scrolled.set_propagate_natural_width(false);
        scrolled.set_propagate_natural_height(false);

        let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
        content.add_css_class("network-content");

        let title = gtk::Label::new(Some("Connected"));
        title.add_css_class("network-title");
        title.set_xalign(0.0);
        content.append(&title);

        let list = gtk::ListBox::new();
        list.add_css_class("network-list");
        list.set_selection_mode(gtk::SelectionMode::Single);
        list.set_activate_on_single_click(true);
        content.append(&list);

        let hint = gtk::Label::new(Some("No servers connected"));
        hint.add_css_class("network-hint");
        hint.set_xalign(0.0);
        content.append(&hint);

        scrolled.set_child(Some(&content));
        widget.append(&scrolled);

        let row_uris: Rc<RefCell<Vec<(gtk::ListBoxRow, String)>>> =
            Rc::new(RefCell::new(Vec::new()));
        {
            let row_uris = Rc::clone(&row_uris);
            let open = Rc::clone(&open);
            list.connect_row_activated(move |_, row| {
                if let Some((_, uri)) = row_uris.borrow().iter().find(|(r, _)| r == row) {
                    open(uri.clone());
                }
            });
        }

        // Bottom Connect to server bar.
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        bar.add_css_class("network-bar");
        let entry = gtk::Entry::new();
        entry.add_css_class("network-address");
        entry.set_placeholder_text(Some("sftp://server/share or hostname"));
        entry.set_hexpand(true);
        entry.set_size_request(-1, 32);

        let button = gtk::Button::with_label("Connect");
        button.add_css_class("network-connect-btn");
        button.set_size_request(-1, 32);
        button.set_sensitive(false);

        {
            let button = button.clone();
            entry.connect_changed(move |entry| {
                let valid = crate::server::normalize_server_uri(&entry.text()).is_ok();
                button.set_sensitive(valid);
            });
        }

        let submit = {
            let entry = entry.clone();
            let connect = Rc::clone(&connect);
            Rc::new(move || {
                let text = entry.text().to_string();
                if crate::server::normalize_server_uri(&text).is_ok() {
                    connect(text);
                }
            })
        };
        entry.connect_activate({
            let submit = Rc::clone(&submit);
            move |_| submit()
        });
        button.connect_clicked(move |_| submit());

        bar.append(&entry);
        bar.append(&button);
        widget.append(&bar);

        Self {
            widget,
            list,
            hint,
            row_uris,
            on_disconnect,
        }
    }

    /// Rebuild the connected servers list from `(name, uri)` pairs.
    pub fn refresh(&self, mounts: &[(String, String)]) {
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
        let mut row_uris = self.row_uris.borrow_mut();
        row_uris.clear();

        if mounts.is_empty() {
            self.list.set_visible(false);
            self.hint.set_text("No servers connected");
            return;
        }

        self.list.set_visible(true);
        self.hint
            .set_text("Servers stay in this list until you disconnect them.");

        for (name, uri) in mounts {
            let row = self.build_row(name, uri);
            self.list.append(&row);
            row_uris.push((row, uri.clone()));
        }
    }

    fn build_row(&self, name: &str, uri: &str) -> gtk::ListBoxRow {
        let row = gtk::ListBoxRow::new();
        row.add_css_class("network-row");

        let box_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        box_row.set_valign(gtk::Align::Center);

        let chip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        chip.add_css_class("network-chip");
        chip.set_size_request(32, 32);
        chip.set_valign(gtk::Align::Center);
        let icon = gtk::Image::from_icon_name("network-server-symbolic");
        icon.set_pixel_size(16);
        icon.set_halign(gtk::Align::Center);
        icon.set_valign(gtk::Align::Center);
        icon.set_hexpand(true);
        chip.append(&icon);

        let texts = gtk::Box::new(gtk::Orientation::Vertical, 2);
        texts.set_hexpand(true);
        texts.set_valign(gtk::Align::Center);
        let name_label = gtk::Label::new(Some(name));
        name_label.add_css_class("network-row-name");
        name_label.set_xalign(0.0);
        let uri_label = gtk::Label::new(Some(&crate::server::display_uri(uri)));
        uri_label.add_css_class("network-row-uri");
        uri_label.set_xalign(0.0);
        uri_label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        texts.append(&name_label);
        texts.append(&uri_label);

        let disconnect = gtk::Button::from_icon_name("network-offline-symbolic");
        disconnect.add_css_class("network-disconnect-btn");
        disconnect.set_size_request(28, 28);
        disconnect.set_valign(gtk::Align::Center);
        disconnect.set_tooltip_text(Some("Disconnect"));
        let uri_owned = uri.to_string();
        let on_disconnect = Rc::clone(&self.on_disconnect);
        disconnect.connect_clicked(move |_| on_disconnect(uri_owned.clone()));

        box_row.append(&chip);
        box_row.append(&texts);
        box_row.append(&disconnect);
        row.set_child(Some(&box_row));
        row
    }
}
