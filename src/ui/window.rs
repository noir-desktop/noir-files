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
use super::pathbar::PathBar;
use super::sidebar::{Place, Sidebar};
use crate::fsmodel::{self, Entry};
use crate::history::History;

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
    }));

    let store = gio::ListStore::new::<BoxedAnyObject>();
    let selection = gtk::SingleSelection::new(Some(store.clone()));
    selection.set_autoselect(false);
    selection.set_can_unselect(true);

    let list = build_column_view(&selection);
    let scrolled = gtk::ScrolledWindow::new();
    scrolled.set_child(Some(&list));
    scrolled.set_vexpand(true);
    scrolled.set_hexpand(true);

    let network_placeholder = gtk::Label::new(Some("Network arrives in Task 7"));
    network_placeholder.set_vexpand(true);

    let stack = gtk::Stack::new();
    stack.set_vexpand(true);
    stack.set_hexpand(true);
    stack.add_named(&scrolled, Some("browse"));
    stack.add_named(&network_placeholder, Some("network"));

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
    new_folder.set_tooltip_text(Some("New folder (Task 5)"));
    new_folder.set_sensitive(false);

    let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    header.add_css_class("main-header");
    header.set_size_request(-1, 48);
    header.append(&back);
    header.append(&forward);
    header.append(&pathbar.widget);
    header.append(&new_folder);

    let main_pane = gtk::Box::new(gtk::Orientation::Vertical, 0);
    main_pane.set_hexpand(true);
    main_pane.append(&header);
    main_pane.append(&stack);

    // Sidebar handle shared with the navigate callback for highlighting.
    let sidebar_cell: Rc<RefCell<Option<Sidebar>>> = Rc::new(RefCell::new(None));

    // Shared navigation callbacks: `navigate` records history,
    // `go` moves inside it (Back/Forward buttons).
    let context = || NavContext {
        state: Rc::clone(&state),
        store: store.clone(),
        toasts: toasts.clone(),
        pathbar: pathbar.clone(),
        stack: stack.clone(),
        back: back.clone(),
        forward: forward.clone(),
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

    // Open folders on double-click or Enter; files open in the default app.
    {
        let state = Rc::clone(&state);
        let navigate = Rc::clone(&navigate);
        let toasts = toasts.clone();
        list.connect_activate(move |_, position| {
            let entry = selected_entry(&state, &store, position);
            match entry {
                Some(entry) if entry.is_dir => {
                    if let Some(path) = gio::File::for_uri(&entry.uri).path() {
                        navigate(Location::Path(path));
                    } else {
                        toasts.add_toast(adw::Toast::new("Cannot open this file"));
                    }
                }
                Some(entry) => open_file(&toasts, &entry),
                None => {}
            }
        });
    }

    navigate(Location::Path(crate::places::home_dir()));
    window.present();
}

/// Everything `navigate_to` needs, cloned per callback.
#[derive(Clone)]
struct NavContext {
    state: Rc<RefCell<State>>,
    store: gio::ListStore,
    toasts: adw::ToastOverlay,
    pathbar: PathBar,
    stack: gtk::Stack,
    back: gtk::Button,
    forward: gtk::Button,
    sidebar_cell: Rc<RefCell<Option<Sidebar>>>,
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
    ctx.stack.set_visible_child_name("browse");

    let NavContext {
        state,
        store,
        toasts,
        ..
    } = ctx.clone();
    glib::spawn_future_local(async move {
        match read_dir(&file).await {
            Ok(entries) => {
                state.borrow_mut().entries = entries.clone();
                refill(&store, &entries);
            }
            Err(_) => {
                state.borrow_mut().entries.clear();
                store.remove_all();
                toasts.add_toast(adw::Toast::new("Cannot read this folder"));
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

fn refill(store: &gio::ListStore, entries: &[Entry]) {
    store.remove_all();
    for entry in entries {
        store.append(&BoxedAnyObject::new(entry.clone()));
    }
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

fn build_column_view(selection: &gtk::SingleSelection) -> gtk::ColumnView {
    let view = gtk::ColumnView::new(Some(selection.clone()));

    let name_factory = gtk::SignalListItemFactory::new();
    name_factory.connect_setup(|_, obj| {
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
        let (icon, label) = cell_children(&cell);
        icon.set_icon_name(Some(&entry.icon_name));
        label.set_text(&entry.name);
        sync_selected(&cell, &label, item.is_selected());
    });
    let name_column = gtk::ColumnViewColumn::new(Some("Name ▾"), Some(name_factory));
    name_column.set_expand(true);
    view.append_column(&name_column);

    let size_factory = text_factory(CellKind::Size);
    let size_column = gtk::ColumnViewColumn::new(Some("Size"), Some(size_factory));
    size_column.set_fixed_width(88);
    view.append_column(&size_column);

    let date_factory = text_factory(CellKind::Modified);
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
fn text_factory(kind: CellKind) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    let align = match kind {
        CellKind::Size => gtk::Align::End,
        CellKind::Modified => gtk::Align::Start,
    };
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

fn cell_children(cell: &gtk::Box) -> (gtk::Image, gtk::Label) {
    let icon = cell
        .first_child()
        .and_downcast::<gtk::Image>()
        .expect("icon");
    let label = cell
        .last_child()
        .and_downcast::<gtk::Label>()
        .expect("label");
    (icon, label)
}

fn sync_selected(cell: &gtk::Box, label: &gtk::Label, selected: bool) {
    if selected {
        cell.add_css_class("selected");
        label.add_css_class("selected");
    } else {
        cell.remove_css_class("selected");
        label.remove_css_class("selected");
    }
}
