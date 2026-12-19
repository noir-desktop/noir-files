//! noir-files: native file manager for Noir Desktop. Rust, GTK4, Terminal Noir.

mod bookmarks;
mod fsmodel;
mod history;
mod icons;
mod layout;
mod monitor;
mod ops;
mod places;
mod selection;
mod server;
mod ui;
mod view;

use gio::prelude::*;

fn main() -> glib::ExitCode {
    let app =
        libadwaita::Application::new(Some("dev.noir.Files"), gio::ApplicationFlags::FLAGS_NONE);
    app.connect_activate(ui::window::build);
    app.run()
}
