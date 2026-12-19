//! Network page: illustration, description, address entry and Connect.

use std::rc::Rc;

use gtk::prelude::*;
use gtk4 as gtk;

/// Centered connect form replacing the placeholder page.
pub struct NetworkPage {
    /// Root packed into the stack.
    pub widget: gtk::Box,
}

impl NetworkPage {
    /// Build the page. `connect` receives the raw entry text.
    pub fn new(connect: Rc<dyn Fn(String)>) -> Self {
        let widget = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        widget.set_hexpand(true);
        widget.set_vexpand(true);

        let form = gtk::Box::new(gtk::Orientation::Vertical, 12);
        form.set_halign(gtk::Align::Center);
        form.set_valign(gtk::Align::Center);

        let art = gtk::Image::from_icon_name("network-server-symbolic");
        art.set_pixel_size(96);
        art.add_css_class("network-art");
        art.set_halign(gtk::Align::Center);
        form.append(&art);

        let description = gtk::Label::new(Some(
            "Connect to a server to browse its files. Bare hostnames connect over SFTP.",
        ));
        description.set_wrap(true);
        description.set_max_width_chars(40);
        description.set_halign(gtk::Align::Center);
        description.add_css_class("dim");
        form.append(&description);

        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        row.set_halign(gtk::Align::Center);
        let entry = gtk::Entry::new();
        entry.set_placeholder_text(Some("sftp://server/share or hostname"));
        entry.set_size_request(320, -1);
        let button = gtk::Button::with_label("Connect");
        button.add_css_class("suggested-action");
        let submit = {
            let entry = entry.clone();
            let connect = Rc::clone(&connect);
            Rc::new(move || connect(entry.text().to_string()))
        };
        entry.connect_activate({
            let submit = Rc::clone(&submit);
            move |_| submit()
        });
        button.connect_clicked(move |_| submit());
        row.append(&entry);
        row.append(&button);
        form.append(&row);

        widget.append(&form);
        Self { widget }
    }
}
