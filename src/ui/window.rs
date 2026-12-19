//! Main window: sidebar plus header, file list and toasts (Task 1).

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::SystemTime;

use gio::prelude::*;
use glib::BoxedAnyObject;
use gtk4 as gtk;
use libadwaita as adw;
use libadwaita::prelude::*;

use super::STYLE;
use super::cells::{display_name, set_cell_icon, sync_selected};
use super::context_menu;
use super::dialogs;
use super::pathbar::PathBar;
use super::sidebar::{Place, Sidebar};
use crate::fsmodel::{self, Entry};
use crate::history::History;
use crate::ops;

/// Where the main pane points.
#[derive(Debug, Clone, PartialEq)]
pub enum Location {
    Path(PathBuf),
    Trash,
    Network,
}

impl Location {
    fn sidebar_place(&self) -> Option<Place> {
        match self {
            Self::Path(path) if *path == glib::home_dir() => Some(Place::Home),
            Self::Path(path) => Some(Place::Dir(path.clone())),
            Self::Trash => Some(Place::Trash),
            Self::Network => Some(Place::Network),
        }
    }

    pub(crate) fn title(&self) -> String {
        match self {
            Self::Path(path) => path.to_string_lossy().into_owned(),
            Self::Trash => "Trash".to_string(),
            Self::Network => "Network".to_string(),
        }
    }

    /// Parent folder for Backspace. Trash and Network stay put.
    fn parent_location(&self) -> Option<Location> {
        match self {
            Self::Path(path) => path
                .parent()
                .map(|parent| Location::Path(parent.to_path_buf())),
            Self::Trash | Self::Network => None,
        }
    }
}

struct State {
    history: History<Location>,
    entries: Vec<Entry>,
    /// Live filter text; `visible_entries` applies it.
    filter: String,
    view: crate::view::View,
}

impl State {
    fn files_page(&self) -> &str {
        match self.view {
            crate::view::View::List => "list",
            crate::view::View::Grid => "grid",
        }
    }
}

/// Entries matching the current filter, keeping sort order.
fn visible_entries(state: &State) -> Vec<Entry> {
    fsmodel::filter_entries(&state.entries, &state.filter)
        .into_iter()
        .cloned()
        .collect()
}

impl State {
    fn current(&self) -> Option<Location> {
        self.history.current().cloned()
    }
}

const ATTRS: &str = "standard::name,standard::type,standard::size,time::modified,standard::icon";

/// Build and present the main window.
pub fn build(app: &adw::Application) {
    let display = gtk::gdk::Display::default().expect("display");
    let css = gtk::CssProvider::new();
    css.load_from_string(STYLE);
    gtk::style_context_add_provider_for_display(
        &display,
        &css,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );

    let window = adw::ApplicationWindow::new(app);
    window.set_title(Some("Files"));
    window.set_default_size(1100, 700);

    let toasts = adw::ToastOverlay::new();
    window.set_content(Some(&toasts));

    // Fixed 232px sidebar on every window size (min = max).
    let split = adw::OverlaySplitView::new();
    split.set_min_sidebar_width(232.0);
    split.set_max_sidebar_width(232.0);
    split.set_show_sidebar(true);
    split.set_collapsed(false);
    toasts.set_child(Some(&split));

    let state = Rc::new(RefCell::new(State {
        history: History::new(),
        entries: Vec::new(),
        filter: String::new(),
        view: crate::view::load_view(),
    }));

    let store = gio::ListStore::new::<BoxedAnyObject>();
    let selection = gtk::SingleSelection::new(Some(store.clone()));
    selection.set_autoselect(false);
    selection.set_can_unselect(true);

    let current_location: Rc<dyn Fn() -> Option<Location>> = {
        let state = Rc::clone(&state);
        Rc::new(move || state.borrow().current())
    };

    let list = build_column_view(&selection, &current_location);
    let scrolled = gtk::ScrolledWindow::new();
    scrolled.set_child(Some(&list));
    scrolled.set_vexpand(true);
    scrolled.set_hexpand(true);

    let network_placeholder = gtk::Label::new(Some("Network arrives in Task 7"));
    network_placeholder.set_vexpand(true);

    let grid = super::grid::build_grid(&selection, &current_location);
    let grid_scrolled = gtk::ScrolledWindow::new();
    grid_scrolled.set_child(Some(&grid));
    grid_scrolled.set_vexpand(true);
    grid_scrolled.set_hexpand(true);

    let stack = gtk::Stack::new();
    stack.set_vexpand(true);
    stack.set_hexpand(true);
    stack.add_named(&scrolled, Some("list"));
    stack.add_named(&grid_scrolled, Some("grid"));
    stack.add_named(&network_placeholder, Some("network"));

    // Floating selection pill, bottom right of the list.
    let pill_text = gtk::Label::new(None);
    pill_text.add_css_class("pill-text");
    let pill_detail = gtk::Label::new(None);
    pill_detail.add_css_class("mono");
    pill_detail.add_css_class("pill-detail");
    let pill = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    pill.add_css_class("selection-pill");
    pill.set_halign(gtk::Align::End);
    pill.set_valign(gtk::Align::End);
    pill.set_margin_end(16);
    pill.set_margin_bottom(12);
    pill.append(&pill_text);
    pill.append(&pill_detail);
    pill.set_visible(false);

    // Empty-filter state, centered over the list.
    let empty = gtk::Label::new(Some("No matches"));
    empty.add_css_class("dim");
    empty.set_halign(gtk::Align::Center);
    empty.set_valign(gtk::Align::Center);
    empty.set_visible(false);

    let overlay = gtk::Overlay::new();
    overlay.set_vexpand(true);
    overlay.set_hexpand(true);
    overlay.set_child(Some(&stack));
    overlay.add_overlay(&pill);
    overlay.add_overlay(&empty);

    let back = gtk::Button::from_icon_name("go-previous-symbolic");
    back.set_tooltip_text(Some("Back"));
    back.set_sensitive(false);
    let forward = gtk::Button::from_icon_name("go-next-symbolic");
    forward.set_tooltip_text(Some("Forward"));
    forward.set_sensitive(false);

    let pathbar = PathBar::new({
        let toasts = toasts.clone();
        Rc::new(move |text: String| {
            copy_text(&toasts, &text);
        })
    });

    let new_folder = gtk::Button::from_icon_name("folder-new-symbolic");
    new_folder.set_tooltip_text(Some("New folder"));
    new_folder.set_sensitive(false);

    // Live filter: sits between the path bar and New folder.
    let filter = gtk::SearchEntry::new();
    filter.set_placeholder_text(Some("Filter"));
    filter.set_size_request(184, -1);
    filter.set_tooltip_text(Some("Filter (Ctrl+F)"));
    {
        let state = Rc::clone(&state);
        let store = store.clone();
        let empty = empty.clone();
        filter.connect_search_changed(move |entry| {
            state.borrow_mut().filter = entry.text().to_string();
            let visible = {
                let state = state.borrow();
                visible_entries(&state)
            };
            store.remove_all();
            for item in &visible {
                store.append(&BoxedAnyObject::new(item.clone()));
            }
            empty.set_visible(visible.is_empty());
        });
    }

    // View switch: list and grid toggles right of New folder.
    let view_switch = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    view_switch.add_css_class("view-switch");
    let list_button = gtk::ToggleButton::new();
    list_button.set_icon_name("view-list-symbolic");
    list_button.set_tooltip_text(Some("List view"));
    let grid_button = gtk::ToggleButton::new();
    grid_button.set_icon_name("view-grid-symbolic");
    grid_button.set_tooltip_text(Some("Grid view"));
    view_switch.append(&list_button);
    view_switch.append(&grid_button);
    match state.borrow().view {
        crate::view::View::List => list_button.set_active(true),
        crate::view::View::Grid => grid_button.set_active(true),
    }

    let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    header.add_css_class("main-header");
    header.set_size_request(-1, 48);
    header.append(&back);
    header.append(&forward);
    header.append(&pathbar.widget);
    header.append(&filter);
    header.append(&new_folder);
    header.append(&view_switch);

    // Toggling one view button unchecks the other; the active view
    // persists and swaps the files page without reloading.
    {
        let state = Rc::clone(&state);
        let stack = stack.clone();
        let grid_button = grid_button.clone();
        list_button.connect_toggled(move |button| {
            if !button.is_active() {
                if !grid_button.is_active() {
                    button.set_active(true);
                }
                return;
            }
            grid_button.set_active(false);
            state.borrow_mut().view = crate::view::View::List;
            crate::view::save_view(crate::view::View::List);
            if stack.visible_child_name().as_deref() != Some("network") {
                stack.set_visible_child_name("list");
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let stack = stack.clone();
        let list_button = list_button.clone();
        grid_button.connect_toggled(move |button| {
            if !button.is_active() {
                if !list_button.is_active() {
                    button.set_active(true);
                }
                return;
            }
            list_button.set_active(false);
            state.borrow_mut().view = crate::view::View::Grid;
            crate::view::save_view(crate::view::View::Grid);
            if stack.visible_child_name().as_deref() != Some("network") {
                stack.set_visible_child_name("grid");
            }
        });
    }

    let main_pane = gtk::Box::new(gtk::Orientation::Vertical, 0);
    main_pane.set_hexpand(true);
    main_pane.append(&header);
    main_pane.append(&overlay);

    // Sidebar handle shared with the navigate callback for highlighting.
    let sidebar_cell: Rc<RefCell<Option<Sidebar>>> = Rc::new(RefCell::new(None));

    // Shared navigation callbacks: `navigate` records history,
    // `go` moves inside it (Back/Forward buttons).
    let context = || NavContext {
        state: Rc::clone(&state),
        store: store.clone(),
        selection: selection.clone(),
        toasts: toasts.clone(),
        pathbar: pathbar.clone(),
        stack: stack.clone(),
        back: back.clone(),
        forward: forward.clone(),
        filter: filter.clone(),
        pill: pill.clone(),
        pill_text: pill_text.clone(),
        pill_detail: pill_detail.clone(),
        empty: empty.clone(),
        new_folder: new_folder.clone(),
        sidebar_cell: Rc::clone(&sidebar_cell),
    };
    let navigate: Rc<dyn Fn(Location)> = Rc::new({
        let ctx = context();
        move |location: Location| navigate_to(&ctx, location, true)
    });
    let go: Rc<dyn Fn(Location)> = Rc::new({
        let ctx = context();
        move |location: Location| navigate_to(&ctx, location, false)
    });

    {
        let state = Rc::clone(&state);
        let go = Rc::clone(&go);
        back.connect_clicked(move |_| {
            if state.borrow_mut().history.back().is_some() {
                let current = state.borrow().current().expect("history after back");
                go(current);
            }
        });
    }
    {
        let state = Rc::clone(&state);
        let go = Rc::clone(&go);
        forward.connect_clicked(move |_| {
            if state.borrow_mut().history.forward().is_some() {
                let current = state.borrow().current().expect("history after forward");
                go(current);
            }
        });
    }

    // Selection pill follows the selected row.
    {
        let ctx = context();
        selection.connect_selected_notify(move |_| {
            sync_pill(&ctx);
        });
    }

    // Ctrl+F focuses the filter; Escape clears it and refocuses the list.
    {
        let filter = filter.clone();
        let focus_filter = gio::SimpleAction::new("focus-filter", None);
        focus_filter.connect_activate(move |_, _| {
            filter.grab_focus();
        });
        window.add_action(&focus_filter);
        let controller = gtk::ShortcutController::new();
        controller.set_scope(gtk::ShortcutScope::Global);
        controller.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("<Control>f"),
            Some(gtk::NamedAction::new("win.focus-filter")),
        ));
        window.add_controller(controller);
    }
    {
        let entry = filter.clone();
        let list = list.clone();
        let clear_filter = gio::SimpleAction::new("clear-filter", None);
        clear_filter.connect_activate(move |_, _| {
            entry.set_text("");
            list.grab_focus();
        });
        window.add_action(&clear_filter);
        let controller = gtk::ShortcutController::new();
        controller.set_scope(gtk::ShortcutScope::Local);
        controller.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("Escape"),
            Some(gtk::NamedAction::new("win.clear-filter")),
        ));
        filter.add_controller(controller);
    }

    // Backspace climbs to the parent folder.
    {
        let state = Rc::clone(&state);
        let go = Rc::clone(&go);
        let up_action = gio::SimpleAction::new("up", None);
        up_action.connect_activate(move |_, _| {
            let next = {
                let mut state = state.borrow_mut();
                state.history.up(|current| current.parent_location());
                state.current()
            };
            if let Some(next) = next {
                go(next);
            }
        });
        window.add_action(&up_action);
        let controller = gtk::ShortcutController::new();
        controller.set_scope(gtk::ShortcutScope::Global);
        controller.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("BackSpace"),
            Some(gtk::NamedAction::new("win.up")),
        ));
        window.add_controller(controller);
    }

    // Sidebar needs the toast overlay: keep one clone for its About item.
    let sidebar = {
        let toasts = toasts.clone();
        let navigate = Rc::clone(&navigate);
        Sidebar::new(
            Rc::new(move |place| {
                navigate(place_location(&place));
            }),
            Rc::new(move || {
                toasts.add_toast(adw::Toast::new("noir-files POC, Task 2"));
            }),
        )
    };
    *sidebar_cell.borrow_mut() = Some(sidebar.clone());
    split.set_sidebar(Some(&sidebar.widget));
    split.set_content(Some(&main_pane));

    // File operations: menu items and their shortcuts share actions.
    {
        let ctx = context();
        let actx = ActivateContext {
            state: Rc::clone(&state),
            store: store.clone(),
            navigate: Rc::clone(&navigate),
            toasts: toasts.clone(),
        };
        let open = gio::SimpleAction::new("open-selection", None);
        open.connect_activate(move |_, _| {
            let position = ctx.selection.selected();
            if position != gtk::INVALID_LIST_POSITION {
                activate_position(&actx, position);
            }
        });
        window.add_action(&open);

        let ctx = context();
        let window_clone = window.clone();
        let rename = gio::SimpleAction::new("rename-selection", None);
        rename.connect_activate(move |_, _| {
            rename_flow(&ctx, &window_clone);
        });
        window.add_action(&rename);

        let ctx = context();
        let window_clone = window.clone();
        let copy_to = gio::SimpleAction::new("copy-to-selection", None);
        copy_to.connect_activate(move |_, _| {
            copy_move_flow(&ctx, &window_clone, false);
        });
        window.add_action(&copy_to);

        let ctx = context();
        let window_clone = window.clone();
        let move_to = gio::SimpleAction::new("move-to-selection", None);
        move_to.connect_activate(move |_, _| {
            copy_move_flow(&ctx, &window_clone, true);
        });
        window.add_action(&move_to);

        let ctx = context();
        let window_clone = window.clone();
        let trash = gio::SimpleAction::new("trash-selection", None);
        trash.connect_activate(move |_, _| {
            trash_flow(&ctx, &window_clone);
        });
        window.add_action(&trash);

        let ctx = context();
        let window_clone = window.clone();
        let new = gio::SimpleAction::new("new-folder", None);
        new.connect_activate(move |_, _| {
            new_folder_flow(&ctx, &window_clone);
        });
        window.add_action(&new);

        let ctx = context();
        let window_clone = window.clone();
        new_folder.connect_clicked(move |_| {
            new_folder_flow(&ctx, &window_clone);
        });

        let gtk_app = app.upcast_ref::<gtk::Application>();
        gtk_app.set_accels_for_action("win.rename-selection", &["F2"]);
        gtk_app.set_accels_for_action("win.trash-selection", &["Delete"]);
        gtk_app.set_accels_for_action("win.new-folder", &["<Control><Shift>n"]);
    }

    // Open folders on double-click or Enter; files open in the default app.
    // Both views share the model, the filter and the selection.
    {
        let ctx = ActivateContext {
            state: Rc::clone(&state),
            store: store.clone(),
            navigate: Rc::clone(&navigate),
            toasts: toasts.clone(),
        };
        list.connect_activate(move |_, position| {
            activate_position(&ctx, position);
        });
    }
    {
        let ctx = ActivateContext {
            state: Rc::clone(&state),
            store: store.clone(),
            navigate: Rc::clone(&navigate),
            toasts: toasts.clone(),
        };
        grid.connect_activate(move |_, position| {
            activate_position(&ctx, position);
        });
    }

    navigate(Location::Path(crate::places::home_dir()));
    window.present();
}

/// Shared row activation for the list and the grid.
#[derive(Clone)]
struct ActivateContext {
    state: Rc<RefCell<State>>,
    store: gio::ListStore,
    navigate: Rc<dyn Fn(Location)>,
    toasts: adw::ToastOverlay,
}

fn activate_position(ctx: &ActivateContext, position: u32) {
    let entry = selected_entry(&ctx.state, &ctx.store, position);
    match entry {
        Some(entry) if entry.is_dir => {
            if let Some(path) = gio::File::for_uri(&entry.uri).path() {
                (ctx.navigate)(Location::Path(path));
            } else {
                ctx.toasts
                    .add_toast(adw::Toast::new("Cannot open this file"));
            }
        }
        Some(entry) => open_file(&ctx.toasts, &entry),
        None => {}
    }
}

/// Everything `navigate_to` needs, cloned per callback.
#[derive(Clone)]
struct NavContext {
    state: Rc<RefCell<State>>,
    store: gio::ListStore,
    selection: gtk::SingleSelection,
    toasts: adw::ToastOverlay,
    pathbar: PathBar,
    stack: gtk::Stack,
    back: gtk::Button,
    forward: gtk::Button,
    filter: gtk::SearchEntry,
    pill: gtk::Box,
    pill_text: gtk::Label,
    pill_detail: gtk::Label,
    empty: gtk::Label,
    new_folder: gtk::Button,
    sidebar_cell: Rc<RefCell<Option<Sidebar>>>,
}

/// Repopulate the store from the filtered entries and toggle the
/// empty state. Selection is cleared by the caller on navigation.
fn refill_visible(ctx: &NavContext) {
    let visible = {
        let state = ctx.state.borrow();
        visible_entries(&state)
    };
    ctx.store.remove_all();
    for entry in &visible {
        ctx.store.append(&BoxedAnyObject::new(entry.clone()));
    }
    ctx.empty.set_visible(visible.is_empty());
}

/// Show or hide the floating selection pill for the selected row.
fn sync_pill(ctx: &NavContext) {
    let selected = ctx
        .selection
        .selected_item()
        .and_downcast::<BoxedAnyObject>()
        .map(|obj| obj.borrow::<Entry>().clone());
    match selected {
        Some(entry) => {
            ctx.pill_text
                .set_text(&format!("\"{}\" selected", entry.name));
            ctx.pill_detail
                .set_text(&format!("({})", entry.display_size()));
            ctx.pill.set_visible(true);
        }
        None => ctx.pill.set_visible(false),
    }
}

fn place_location(place: &Place) -> Location {
    match place {
        Place::Home => Location::Path(crate::places::home_dir()),
        Place::Dir(path) => Location::Path(path.clone()),
        Place::Trash => Location::Trash,
        Place::Network => Location::Network,
    }
}

fn selected_entry(
    state: &Rc<RefCell<State>>,
    store: &gio::ListStore,
    position: u32,
) -> Option<Entry> {
    let _ = state;
    store
        .item(position)
        .and_downcast::<BoxedAnyObject>()
        .map(|obj| obj.borrow::<Entry>().clone())
}

fn open_file(toasts: &adw::ToastOverlay, entry: &Entry) {
    match gio::AppInfo::launch_default_for_uri(&entry.uri, None::<&gio::AppLaunchContext>) {
        Ok(()) => {}
        Err(_) => toasts.add_toast(adw::Toast::new("Cannot open this file")),
    }
}

/// Single entry point for every folder change. `record` pushes history;
/// Back/Forward pass false to move inside it instead.
fn navigate_to(ctx: &NavContext, location: Location, record: bool) {
    // Every navigation clears the filter and the selection.
    ctx.filter.set_text("");
    ctx.state.borrow_mut().filter.clear();
    ctx.selection.set_selected(gtk::INVALID_LIST_POSITION);
    ctx.pill.set_visible(false);
    // New folder only exists outside the Trash (and Network).
    ctx.new_folder
        .set_sensitive(matches!(location, Location::Path(_)));
    if record {
        ctx.state.borrow_mut().history.push(location.clone());
    }
    let (can_back, can_forward) = {
        let state = ctx.state.borrow();
        (state.history.can_back(), state.history.can_forward())
    };
    ctx.back.set_sensitive(can_back);
    ctx.forward.set_sensitive(can_forward);
    ctx.pathbar.render(&location, &{
        // Segment clicks record history; rebuilt per navigation.
        let ctx = ctx.clone();
        Rc::new(move |destination: Location| navigate_to(&ctx, destination, true))
            as Rc<dyn Fn(Location)>
    });
    if let Some(sidebar) = ctx.sidebar_cell.borrow().as_ref()
        && let Some(place) = location.sidebar_place()
    {
        sidebar.set_active(&place);
    }

    let file = match &location {
        Location::Path(path) => gio::File::for_path(path),
        Location::Trash => gio::File::for_uri("trash:///"),
        Location::Network => {
            ctx.stack.set_visible_child_name("network");
            return;
        }
    };
    let page = ctx.state.borrow().files_page().to_string();
    ctx.stack.set_visible_child_name(&page);

    let ctx = ctx.clone();
    glib::spawn_future_local(async move {
        match read_dir(&file).await {
            Ok(entries) => {
                ctx.state.borrow_mut().entries = entries;
                refill_visible(&ctx);
            }
            Err(_) => {
                ctx.state.borrow_mut().entries.clear();
                ctx.store.remove_all();
                ctx.empty.set_visible(false);
                ctx.toasts
                    .add_toast(adw::Toast::new("Cannot read this folder"));
            }
        }
    });
}

fn copy_text(toasts: &adw::ToastOverlay, text: &str) {
    if let Some(display) = gtk::gdk::Display::default() {
        display.clipboard().set_text(text);
        toasts.add_toast(adw::Toast::new("Path copied"));
    }
}

/// Selected row, if any.
fn selected_entry_ctx(ctx: &NavContext) -> Option<Entry> {
    ctx.selection
        .selected_item()
        .and_downcast::<BoxedAnyObject>()
        .map(|obj| obj.borrow::<Entry>().clone())
}

/// Sibling names for validation, plus the current local folder.
fn writable_target(ctx: &NavContext) -> Option<(PathBuf, Entry)> {
    let state = ctx.state.borrow();
    let Location::Path(dir) = state.current()? else {
        return None;
    };
    let entry = selected_entry_ctx(ctx)?;
    Some((dir, entry))
}

fn sibling_names(ctx: &NavContext) -> Vec<String> {
    ctx.state
        .borrow()
        .entries
        .iter()
        .map(|entry| entry.name.clone())
        .collect()
}

/// Short `What: cause` toast text from a GIO failure.
fn op_error(what: &str, err: &glib::Error) -> String {
    let cause = err.message().lines().next().unwrap_or("").trim();
    if cause.is_empty() {
        what.to_string()
    } else {
        format!("{what}: {cause}")
    }
}

fn location_file(location: &Location) -> Option<gio::File> {
    match location {
        Location::Path(path) => Some(gio::File::for_path(path)),
        Location::Trash => Some(gio::File::for_uri("trash:///")),
        Location::Network => None,
    }
}

/// Reload the current folder, selecting `select_uri` afterwards.
fn reload_selecting(ctx: &NavContext, select_uri: Option<String>) {
    let current = ctx.state.borrow().current();
    let Some(location) = current else { return };
    let Some(file) = location_file(&location) else {
        return;
    };
    let ctx = ctx.clone();
    glib::spawn_future_local(async move {
        match read_dir(&file).await {
            Ok(entries) => {
                ctx.state.borrow_mut().entries = entries;
                refill_visible(&ctx);
                if let Some(uri) = select_uri {
                    for position in 0..ctx.store.n_items() {
                        let matches = ctx
                            .store
                            .item(position)
                            .and_downcast::<BoxedAnyObject>()
                            .map(|obj| obj.borrow::<Entry>().uri == uri)
                            .unwrap_or(false);
                        if matches {
                            ctx.selection.set_selected(position);
                            break;
                        }
                    }
                }
            }
            Err(_) => {
                ctx.state.borrow_mut().entries.clear();
                ctx.store.remove_all();
                ctx.toasts
                    .add_toast(adw::Toast::new("Cannot read this folder"));
            }
        }
    });
}

/// Create a folder in the current directory.
fn new_folder_flow(ctx: &NavContext, window: &adw::ApplicationWindow) {
    if !matches!(ctx.state.borrow().current(), Some(Location::Path(_))) {
        return;
    }
    let dir = match ctx.state.borrow().current() {
        Some(Location::Path(dir)) => dir,
        _ => return,
    };
    let siblings = sibling_names(ctx);
    let ctx = ctx.clone();
    let window = window.clone();
    glib::spawn_future_local(async move {
        let Some(name) = dialogs::prompt_name(&window, "New folder", "Create", "", &siblings).await
        else {
            return;
        };
        let target = gio::File::for_path(dir.join(&name));
        match target.make_directory_future(glib::Priority::DEFAULT).await {
            Ok(()) => reload_selecting(&ctx, Some(target.uri().to_string())),
            Err(err) => ctx
                .toasts
                .add_toast(adw::Toast::new(&op_error("Cannot create folder", &err))),
        }
    });
}

/// Rename the selected file or folder.
fn rename_flow(ctx: &NavContext, window: &adw::ApplicationWindow) {
    let Some((_, entry)) = writable_target(ctx) else {
        return;
    };
    let siblings: Vec<String> = sibling_names(ctx)
        .into_iter()
        .filter(|name| *name != entry.name)
        .collect();
    let ctx = ctx.clone();
    let window = window.clone();
    glib::spawn_future_local(async move {
        let Some(name) = dialogs::prompt_name(
            &window,
            &format!("Rename \"{}\"", entry.name),
            "Rename",
            &entry.name,
            &siblings,
        )
        .await
        else {
            return;
        };
        let source = gio::File::for_uri(&entry.uri);
        match source
            .set_display_name_future(&name, glib::Priority::DEFAULT)
            .await
        {
            Ok(renamed) => reload_selecting(&ctx, Some(renamed.uri().to_string())),
            Err(err) => ctx
                .toasts
                .add_toast(adw::Toast::new(&op_error("Cannot rename", &err))),
        }
    });
}

/// Copy or move the selected item into a chosen folder.
fn copy_move_flow(ctx: &NavContext, window: &adw::ApplicationWindow, is_move: bool) {
    let Some((_, entry)) = writable_target(ctx) else {
        return;
    };
    let ctx = ctx.clone();
    let window = window.clone();
    glib::spawn_future_local(async move {
        let dialog = gtk::FileDialog::new();
        dialog.set_title(if is_move { "Move to…" } else { "Copy to…" });
        let Ok(destination) = dialog.select_folder_future(Some(&window)).await else {
            return;
        };
        let name = entry.name.clone();
        if let Some(local) = destination.path()
            && ops::unique_target(&local, &name).is_err()
        {
            ctx.toasts
                .add_toast(adw::Toast::new("Already exists in the destination"));
            return;
        }
        let source = gio::File::for_uri(&entry.uri);
        let target = destination.child(&name);
        let flags = gio::FileCopyFlags::empty();
        let result = if is_move {
            let (op, _progress) = source.move_future(&target, flags, glib::Priority::DEFAULT);
            op.await
        } else {
            let (op, _progress) = source.copy_future(&target, flags, glib::Priority::DEFAULT);
            op.await
        };
        let what = if is_move {
            "Cannot move"
        } else {
            "Cannot copy"
        };
        match result {
            Ok(()) => reload_selecting(&ctx, Some(target.uri().to_string())),
            Err(err) if ops::already_exists(&err) => ctx
                .toasts
                .add_toast(adw::Toast::new("Already exists in the destination")),
            Err(err) => ctx.toasts.add_toast(adw::Toast::new(&op_error(what, &err))),
        }
    });
}

/// Move the selected item to the Trash after confirmation.
fn trash_flow(ctx: &NavContext, window: &adw::ApplicationWindow) {
    let Some((_, entry)) = writable_target(ctx) else {
        return;
    };
    let ctx = ctx.clone();
    let window = window.clone();
    glib::spawn_future_local(async move {
        if !dialogs::confirm_trash(&window, &entry.name).await {
            return;
        }
        let file = gio::File::for_uri(&entry.uri);
        match file.trash_future(glib::Priority::DEFAULT).await {
            Ok(()) => {
                ctx.toasts.add_toast(adw::Toast::new("Moved to Trash"));
                reload_selecting(&ctx, None);
            }
            Err(err) => ctx
                .toasts
                .add_toast(adw::Toast::new(&op_error("Cannot move to Trash", &err))),
        }
    });
}

async fn read_dir(dir: &gio::File) -> Result<Vec<Entry>, glib::Error> {
    let enumerator = dir
        .enumerate_children_future(
            ATTRS,
            gio::FileQueryInfoFlags::NONE,
            glib::Priority::DEFAULT,
        )
        .await?;
    let mut entries = Vec::new();
    loop {
        let infos = enumerator
            .next_files_future(100, glib::Priority::DEFAULT)
            .await?;
        if infos.is_empty() {
            break;
        }
        for info in &infos {
            entries.push(entry_from_info(&enumerator, info));
        }
    }
    for entry in entries.iter_mut().filter(|e| e.is_dir) {
        entry.child_count = count_children(&gio::File::for_uri(&entry.uri)).await;
    }
    fsmodel::sort_entries(&mut entries);
    Ok(entries)
}

fn entry_from_info(enumerator: &gio::FileEnumerator, info: &gio::FileInfo) -> Entry {
    let name = info.name().to_string_lossy().into_owned();
    let uri = enumerator.child(info).uri().to_string();
    let is_dir = info.file_type() == gio::FileType::Directory;
    let icon_name = info
        .icon()
        .and_then(|icon| icon.to_string())
        .map(|names| {
            names
                .split([' ', ','])
                .next()
                .unwrap_or("text-x-generic")
                .to_string()
        })
        .unwrap_or_else(|| {
            if is_dir {
                "folder".to_string()
            } else {
                "text-x-generic".to_string()
            }
        });
    Entry {
        name,
        uri,
        is_dir,
        size_bytes: info.size().max(0) as u64,
        child_count: 0,
        modified: info
            .modification_date_time()
            .map(|dt| dt.to_unix())
            .unwrap_or(0),
        icon_name,
    }
}

async fn count_children(dir: &gio::File) -> u64 {
    let enumerator = match dir
        .enumerate_children_future(
            "standard::name",
            gio::FileQueryInfoFlags::NONE,
            glib::Priority::DEFAULT,
        )
        .await
    {
        Ok(en) => en,
        Err(_) => return 0,
    };
    let mut count = 0;
    loop {
        match enumerator
            .next_files_future(500, glib::Priority::DEFAULT)
            .await
        {
            Ok(infos) if infos.is_empty() => break,
            Ok(infos) => count += infos.len() as u64,
            Err(_) => break,
        }
    }
    count
}

/// Local UTC offset in seconds, so dates render on the wall clock.
fn local_offset_secs() -> i64 {
    glib::DateTime::now_local()
        .ok()
        .map(|dt| dt.utc_offset().as_seconds())
        .unwrap_or(0)
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn build_column_view(
    selection: &gtk::SingleSelection,
    current: &Rc<dyn Fn() -> Option<Location>>,
) -> gtk::ColumnView {
    let view = gtk::ColumnView::new(Some(selection.clone()));

    let name_factory = gtk::SignalListItemFactory::new();
    let name_selection = selection.clone();
    let name_current = Rc::clone(current);
    name_factory.connect_setup(move |_, obj| {
        let item = obj.downcast_ref::<gtk::ListItem>().expect("list item");
        let cell = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        cell.add_css_class("file-cell");
        let icon = gtk::Image::new();
        icon.set_pixel_size(16);
        let label = gtk::Label::new(None);
        label.add_css_class("file-name");
        label.set_xalign(0.0);
        label.set_hexpand(true);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        cell.append(&icon);
        cell.append(&label);
        item.set_child(Some(&cell));
        context_menu::attach_row_menu(&cell, item, &name_selection, &name_current);
        let weak_cell = glib::clone::Downgrade::downgrade(&cell);
        let weak_label = glib::clone::Downgrade::downgrade(&label);
        item.connect_selected_notify(move |item| {
            if let (Some(cell), Some(label)) = (weak_cell.upgrade(), weak_label.upgrade()) {
                sync_selected(&cell, &label, item.is_selected());
            }
        });
    });
    name_factory.connect_bind(|_, obj| {
        let item = obj.downcast_ref::<gtk::ListItem>().expect("list item");
        let entry = item
            .item()
            .and_downcast::<BoxedAnyObject>()
            .expect("entry object");
        let entry = entry.borrow::<Entry>();
        let cell = item.child().and_downcast::<gtk::Box>().expect("cell");
        let icon = cell
            .first_child()
            .and_downcast::<gtk::Image>()
            .expect("icon");
        let label = cell
            .last_child()
            .and_downcast::<gtk::Label>()
            .expect("label");
        set_cell_icon(&icon, &entry);
        label.set_text(display_name(&entry));
        sync_selected(&cell, &label, item.is_selected());
    });
    let name_column = gtk::ColumnViewColumn::new(Some("Name ▾"), Some(name_factory));
    name_column.set_expand(true);
    view.append_column(&name_column);

    let size_factory = text_factory(CellKind::Size, selection, current);
    let size_column = gtk::ColumnViewColumn::new(Some("Size"), Some(size_factory));
    size_column.set_fixed_width(88);
    view.append_column(&size_column);

    let date_factory = text_factory(CellKind::Modified, selection, current);
    let date_column = gtk::ColumnViewColumn::new(Some("Modified"), Some(date_factory));
    date_column.set_fixed_width(168);
    view.append_column(&date_column);

    view
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum CellKind {
    Size,
    Modified,
}

/// Text cell factory for the Size and Modified columns.
fn text_factory(
    kind: CellKind,
    selection: &gtk::SingleSelection,
    current: &Rc<dyn Fn() -> Option<Location>>,
) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    let align = match kind {
        CellKind::Size => gtk::Align::End,
        CellKind::Modified => gtk::Align::Start,
    };
    let text_selection = selection.clone();
    let text_current = Rc::clone(current);
    factory.connect_setup(move |_, obj| {
        let item = obj.downcast_ref::<gtk::ListItem>().expect("list item");
        let cell = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        cell.add_css_class("file-cell");
        let label = gtk::Label::new(None);
        label.add_css_class("file-name");
        label.add_css_class("mono");
        label.set_halign(align);
        label.set_hexpand(true);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        cell.append(&label);
        item.set_child(Some(&cell));
        context_menu::attach_row_menu(&cell, item, &text_selection, &text_current);
        let weak_cell = glib::clone::Downgrade::downgrade(&cell);
        let weak_label = glib::clone::Downgrade::downgrade(&label);
        item.connect_selected_notify(move |item| {
            if let (Some(cell), Some(label)) = (weak_cell.upgrade(), weak_label.upgrade()) {
                sync_selected(&cell, &label, item.is_selected());
            }
        });
    });
    factory.connect_bind(move |_, obj| {
        let item = obj.downcast_ref::<gtk::ListItem>().expect("list item");
        let entry = item
            .item()
            .and_downcast::<BoxedAnyObject>()
            .expect("entry object");
        let entry = entry.borrow::<Entry>();
        let cell = item.child().and_downcast::<gtk::Box>().expect("cell");
        let label = cell
            .first_child()
            .and_downcast::<gtk::Label>()
            .expect("label");
        let offset = local_offset_secs();
        let text = match kind {
            CellKind::Size => entry.display_size(),
            CellKind::Modified => {
                fsmodel::format_modified(entry.modified + offset, now_unix() + offset)
            }
        };
        label.set_text(&text);
        sync_selected(&cell, &label, item.is_selected());
    });
    factory
}
