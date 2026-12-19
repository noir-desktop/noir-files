//! Name prompts and destructive confirmations on `adw::AlertDialog`.

use gtk4 as gtk;
use libadwaita as adw;
use libadwaita::prelude::*;

/// Ask for a file or folder name. Invalid input reopens the prompt with
/// the validation error as its body. Resolves to `Some(name)` on confirm
/// and `None` on cancel.
pub async fn prompt_name(
    parent: &adw::ApplicationWindow,
    title: &str,
    ok_label: &str,
    initial: &str,
    existing: &[String],
) -> Option<String> {
    let mut initial = initial.to_string();
    let mut error: Option<String> = None;
    loop {
        let dialog = adw::AlertDialog::new(Some(title), error.as_deref());
        dialog.add_response("cancel", "Cancel");
        dialog.add_response("ok", ok_label);
        dialog.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("ok"));
        let entry = gtk::Entry::new();
        entry.set_text(&initial);
        entry.set_activates_default(true);
        dialog.set_extra_child(Some(&entry));
        let response = dialog.choose_future(parent).await;
        if response != "ok" {
            return None;
        }
        let name = entry.text().to_string();
        match crate::ops::validate_name(&name, &existing_names(existing)) {
            Ok(()) => return Some(name),
            Err(err) => {
                error = Some(err.to_string());
                initial = name;
            }
        }
    }
}

fn existing_names(existing: &[String]) -> Vec<&str> {
    existing.iter().map(String::as_str).collect()
}

/// Destructive Trash confirmation. `label` is `"name"` for one item
/// or `N items` for several. Resolves true on confirm.
pub async fn confirm_trash(parent: &adw::ApplicationWindow, label: &str) -> bool {
    let dialog = adw::AlertDialog::new(
        Some(&format!("Move {label} to Trash?")),
        Some("You can restore it from the Trash."),
    );
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("trash", "Move to Trash");
    dialog.set_response_appearance("trash", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.choose_future(parent).await == "trash"
}
