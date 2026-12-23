//! Main window: sidebar plus header, file list and toasts (Task 1).

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::SystemTime;

use gio::prelude::*;
use glib::BoxedAnyObject;
use gtk4 as gtk;
use libadwaita as adw;
use libadwaita::prelude::*;

use super::STYLE;
use super::cells::{
    display_name, item_entry, set_cell_icon, sync_cut, sync_selected, sync_text_selected,
};
use super::context_menu;
use super::dialogs;
use super::dnd_cell::{self, CellDrop, DndHooks, ModifierTracker};
use super::pathbar::PathBar;
use super::sidebar::{Place, Sidebar, SidebarDrop};
use crate::fsmodel::{self, Entry};
use crate::history::History;
use crate::ops;

/// Where the main pane points. `Remote` covers server roots opened
/// from bookmarks (Task 7 fills in mounting) and Trash children.
#[derive(Debug, Clone, PartialEq)]
pub enum Location {
    Path(PathBuf),
    Remote(String),
    Trash,
    Network,
}

impl Location {
    pub(crate) fn title(&self) -> String {
        match self {
            Self::Path(path) => path.to_string_lossy().into_owned(),
            Self::Remote(uri) if uri.starts_with("trash:///") => "Trash".to_string(),
            Self::Remote(uri) => crate::server::display_uri(uri),
            Self::Trash => "Trash".to_string(),
            Self::Network => "Network".to_string(),
        }
    }

    /// File backing this location, if any.
    pub(crate) fn file(&self) -> Option<gio::File> {
        match self {
            Self::Path(path) => Some(gio::File::for_path(path)),
            Self::Remote(uri) => Some(gio::File::for_uri(uri)),
            Self::Trash => Some(gio::File::for_uri("trash:///")),
            Self::Network => None,
        }
    }

    /// Parent folder for Backspace. The Network page stays put.
    fn parent_location(&self) -> Option<Location> {
        match self {
            Self::Path(path) => path
                .parent()
                .map(|parent| Location::Path(parent.to_path_buf())),
            Self::Remote(uri) => gio::File::for_uri(uri)
                .parent()
                .map(|parent| Location::Remote(parent.uri().to_string())),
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
    /// Column and direction chosen by clicking a column header.
    sort: fsmodel::Sort,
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
    let mut visible: Vec<Entry> = fsmodel::filter_entries(&state.entries, &state.filter)
        .into_iter()
        .cloned()
        .collect();
    fsmodel::sort_entries_by(&mut visible, state.sort);
    visible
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
    css.load_from_string(&(noir_ui::css::primitives(noir_ui::css::Variant::Dark) + STYLE));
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
    let sidebar_width = crate::layout::load_sidebar_width();
    split.set_min_sidebar_width(sidebar_width);
    split.set_max_sidebar_width(sidebar_width);
    split.set_show_sidebar(true);
    split.set_collapsed(false);
    toasts.set_child(Some(&split));

    let state = Rc::new(RefCell::new(State {
        history: History::new(),
        entries: Vec::new(),
        filter: String::new(),
        view: crate::view::load_view(),
        sort: fsmodel::Sort::default(),
    }));

    let store = gio::ListStore::new::<BoxedAnyObject>();
    let selection = gtk::MultiSelection::new(Some(store.clone()));

    // Bookmarks shared by the sidebar, the row menu and the shortcuts.
    // `None` until the first successful disk read; writes stay blocked
    // while it is `None` so a failed read is never clobbered.
    let bookmarks: Rc<RefCell<Option<Vec<crate::bookmarks::Row>>>> =
        Rc::new(RefCell::new(crate::bookmarks::load().ok()));

    let menu_state: Rc<dyn Fn() -> Option<context_menu::MenuState>> = {
        let state = Rc::clone(&state);
        let menu_store = store.clone();
        let menu_selection = selection.clone();
        let bookmarks = Rc::clone(&bookmarks);
        Rc::new(move || {
            let borrowed = state.borrow();
            let location = borrowed.current()?;
            let selected = selected_entries(&menu_store, &menu_selection);
            let bookmarked = selected.first().is_some_and(|entry| {
                bookmarks.borrow().as_ref().is_some_and(|rows| {
                    rows.iter().any(|row| match row {
                        crate::bookmarks::Row::Entry { uri, .. } => *uri == entry.uri,
                        crate::bookmarks::Row::Other(_) => false,
                    })
                })
            });
            Some(context_menu::MenuState {
                location,
                selected,
                bookmarked,
            })
        })
    };

    let icons = Rc::new(crate::icons::IconSet::load());
    // Clipboard, undo stack and the Ask menu pending drop: per window,
    // in memory only. A new operation clears the redo stack.
    let clip: ClipState = Rc::new(RefCell::new(None));
    let is_cut: Rc<dyn Fn(&str) -> bool> = {
        let clip = Rc::clone(&clip);
        Rc::new(move |uri: &str| crate::clipboard::is_cut_uri(&clip.borrow(), uri))
    };
    // Filled once the window actions exist; cells bind afterwards.
    let dnd_hooks: Rc<RefCell<Option<Rc<DndHooks>>>> = Rc::new(RefCell::new(None));
    let list = build_column_view(&selection, &menu_state, &icons, &dnd_hooks, &is_cut);
    let scrolled = gtk::ScrolledWindow::new();
    scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scrolled.set_propagate_natural_width(false);
    scrolled.set_propagate_natural_height(false);
    scrolled.set_child(Some(&list));
    {
        let list = list.clone();
        dnd_cell::guard_rubberband(&scrolled, move |on| list.set_enable_rubberband(on));
    }
    scrolled.set_vexpand(true);
    scrolled.set_hexpand(true);

    let grid = super::grid::build_grid(&selection, &menu_state, &icons, &dnd_hooks, &is_cut);
    let grid_scrolled = gtk::ScrolledWindow::new();
    grid_scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    grid_scrolled.set_propagate_natural_width(false);
    grid_scrolled.set_propagate_natural_height(false);
    grid_scrolled.set_child(Some(&grid));
    {
        let grid = grid.clone();
        dnd_cell::guard_rubberband(&grid_scrolled, move |on| grid.set_enable_rubberband(on));
    }
    grid_scrolled.set_vexpand(true);
    grid_scrolled.set_hexpand(true);

    let stack = gtk::Stack::new();
    stack.set_vexpand(true);
    stack.set_hexpand(true);
    stack.add_named(&scrolled, Some("list"));
    stack.add_named(&grid_scrolled, Some("grid"));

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

    let sidebar_toggle = gtk::ToggleButton::new();
    sidebar_toggle.set_icon_name("sidebar-show-symbolic");
    sidebar_toggle.add_css_class("noir-button");
    sidebar_toggle.set_size_request(28, 28);
    sidebar_toggle.set_valign(gtk::Align::Center);
    sidebar_toggle.set_tooltip_text(Some("Show or hide the sidebar (F9, Ctrl+B)"));
    sidebar_toggle.set_active(true);
    sidebar_toggle.update_property(&[gtk::accessible::Property::Label("Toggle sidebar")]);
    split
        .bind_property("show-sidebar", &sidebar_toggle, "active")
        .bidirectional()
        .sync_create()
        .build();

    let back = gtk::Button::from_icon_name("go-previous-symbolic");
    back.add_css_class("noir-button");
    back.set_size_request(28, 28);
    back.set_valign(gtk::Align::Center);
    back.set_tooltip_text(Some("Back"));
    back.set_sensitive(false);
    let forward = gtk::Button::from_icon_name("go-next-symbolic");
    forward.add_css_class("noir-button");
    forward.set_size_request(28, 28);
    forward.set_valign(gtk::Align::Center);
    forward.set_tooltip_text(Some("Forward"));
    forward.set_sensitive(false);

    let pathbar = PathBar::new({
        let toasts = toasts.clone();
        Rc::new(move |text: String| {
            copy_text(&toasts, &text);
        })
    });
    pathbar.widget.set_valign(gtk::Align::Center);
    pathbar.widget.set_size_request(-1, 28);

    // New folder lives in the path bar menu and on Ctrl+Shift+N; the
    // action is disabled where folders cannot be created (Trash, Network).
    let new_folder = gio::SimpleAction::new("new-folder", None);
    new_folder.set_enabled(false);

    // Search button: opens the filter in place of the path bar.
    let search_button = gtk::Button::from_icon_name("system-search-symbolic");
    search_button.add_css_class("noir-button");
    search_button.set_size_request(28, 28);
    search_button.set_valign(gtk::Align::Center);
    search_button.set_tooltip_text(Some("Filter (Ctrl+F)"));
    // A click must not steal focus from the filter: the focus-leave would
    // close an empty filter first and the click would reopen it.
    search_button.set_focus_on_click(false);

    // Live filter: replaces the path bar in the header while searching
    // (Ctrl+F), like Nautilus. It is hidden otherwise.
    let filter = gtk::SearchEntry::new();
    filter.add_css_class("noir-entry");
    filter.set_placeholder_text(Some("Filter current folder"));
    filter.set_hexpand(true);
    filter.set_size_request(-1, 28);
    filter.set_valign(gtk::Align::Center);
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

    let title_stack = gtk::Stack::new();
    title_stack.set_hexpand(true);
    title_stack.set_valign(gtk::Align::Center);
    title_stack.add_named(&pathbar.widget, Some("path"));
    title_stack.add_named(&filter, Some("search"));
    title_stack.set_visible_child_name("path");
    // Back to the path bar once the filter is empty and has lost focus.
    let filter_focus = gtk::EventControllerFocus::new();
    {
        let title_stack = title_stack.clone();
        let filter = filter.clone();
        filter_focus.connect_leave(move |_| {
            if filter.text().is_empty() {
                title_stack.set_visible_child_name("path");
            }
        });
    }
    filter.add_controller(filter_focus.clone());
    {
        let title_stack = title_stack.clone();
        let filter_focus = filter_focus.clone();
        filter.connect_search_changed(move |entry| {
            // A navigation clears the text while the entry has no focus.
            if entry.text().is_empty() && !filter_focus.contains_focus() {
                title_stack.set_visible_child_name("path");
            }
        });
    }

    // The search button is a toggle: a lupa opens the filter, an X closes it.
    {
        let click_stack = title_stack.clone();
        search_button.connect_clicked(move |button| {
            let searching = click_stack.visible_child_name().as_deref() == Some("search");
            let action = if searching {
                "win.clear-filter"
            } else {
                "win.focus-filter"
            };
            let _ = button.activate_action(action, None);
        });
        let search_button = search_button.clone();
        title_stack.connect_visible_child_name_notify(move |stack| {
            if stack.visible_child_name().as_deref() == Some("search") {
                search_button.set_icon_name("window-close-symbolic");
                search_button.set_tooltip_text(Some("Close filter (Esc)"));
            } else {
                search_button.set_icon_name("system-search-symbolic");
                search_button.set_tooltip_text(Some("Filter (Ctrl+F)"));
            }
        });
    }

    // View switch: list and grid toggles right of New folder.
    let view_switch = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    view_switch.add_css_class("view-switch");
    view_switch.set_valign(gtk::Align::Center);
    view_switch.set_size_request(-1, 28);
    let list_button = gtk::ToggleButton::new();
    list_button.add_css_class("noir-chip");
    list_button.set_icon_name("view-list-symbolic");
    list_button.set_size_request(24, 22);
    list_button.set_tooltip_text(Some("List view"));
    let grid_button = gtk::ToggleButton::new();
    grid_button.add_css_class("noir-chip");
    grid_button.set_icon_name("view-grid-symbolic");
    grid_button.set_size_request(24, 22);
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
    header.append(&sidebar_toggle);
    header.append(&back);
    header.append(&forward);
    header.append(&title_stack);
    header.append(&search_button);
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

    // Pending sidebar bookmark removal, set by right-click.
    let pending_remove: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

    // Shared directory monitor and reload debounce, replaced per folder.
    let monitor: Rc<RefCell<Option<gio::FileMonitor>>> = Rc::new(RefCell::new(None));
    let debounce: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));

    // Pending server disconnect, set by right-click on a mounted server.
    let pending_unmount: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

    // One open sidebar menu at a time: showing a new one closes the
    // previous, so two grabbing popovers never share an anchor.
    let open_sidebar_menu: Rc<RefCell<Option<gtk::PopoverMenu>>> = Rc::new(RefCell::new(None));
    let show_sidebar_menu = {
        let open_sidebar_menu = Rc::clone(&open_sidebar_menu);
        Rc::new(
            move |row: &gtk::ListBoxRow, rect: &gtk::gdk::Rectangle, menu: &gio::Menu| {
                if let Some(old) = open_sidebar_menu.borrow_mut().take() {
                    old.popdown();
                    old.unparent();
                }
                let popover = gtk::PopoverMenu::from_model(Some(menu));
                popover.set_parent(row);
                popover.set_pointing_to(Some(rect));
                popover.popup();
                *open_sidebar_menu.borrow_mut() = Some(popover);
            },
        )
    };

    // Right-click on a mounted server stashes its uri and opens the menu.
    let server_menu_handler: Rc<dyn Fn(String, gtk::ListBoxRow, gtk::gdk::Rectangle)> = {
        let pending_unmount = Rc::clone(&pending_unmount);
        let show_sidebar_menu = Rc::clone(&show_sidebar_menu);
        Rc::new(
            move |uri: String, row: gtk::ListBoxRow, rect: gtk::gdk::Rectangle| {
                *pending_unmount.borrow_mut() = Some(uri);
                show_sidebar_menu(&row, &rect, &context_menu::server_menu());
            },
        )
    };

    // Right-click on a bookmark row stashes its uri and opens the menu.
    let bookmark_menu_handler: Rc<dyn Fn(String, gtk::ListBoxRow, gtk::gdk::Rectangle)> = {
        let pending_remove = Rc::clone(&pending_remove);
        let show_sidebar_menu = Rc::clone(&show_sidebar_menu);
        Rc::new(
            move |uri: String, row: gtk::ListBoxRow, rect: gtk::gdk::Rectangle| {
                *pending_remove.borrow_mut() = Some(uri);
                show_sidebar_menu(&row, &rect, &context_menu::bookmark_menu());
            },
        )
    };

    let clip_guard: Rc<Cell<bool>> = Rc::new(Cell::new(false));
    let undo_stack: Rc<RefCell<crate::undo::UndoStack>> =
        Rc::new(RefCell::new(crate::undo::UndoStack::new()));
    let pending_drop: Rc<RefCell<Option<PendingDrop>>> = Rc::new(RefCell::new(None));
    let paste = gio::SimpleAction::new("paste", None);
    paste.set_enabled(false);
    let undo_act = gio::SimpleAction::new("undo", None);
    undo_act.set_enabled(false);
    let redo_act = gio::SimpleAction::new("redo", None);
    redo_act.set_enabled(false);

    // Ctrl, Shift and Alt held during a drag; right-button drags set
    // `ask_next` on begin and the drop consumes it for the Ask menu.
    let modifiers = ModifierTracker::new();
    modifiers.watch(&window);
    let ask_next: Rc<Cell<bool>> = Rc::new(Cell::new(false));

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
        paste: paste.clone(),
        undo_act: undo_act.clone(),
        redo_act: redo_act.clone(),
        clip: Rc::clone(&clip),
        clip_guard: Rc::clone(&clip_guard),
        undo_stack: Rc::clone(&undo_stack),
        pending_drop: Rc::clone(&pending_drop),
        bookmarks: Rc::clone(&bookmarks),
        bookmark_menu: Rc::clone(&bookmark_menu_handler),
        server_menu: Rc::clone(&server_menu_handler),
        monitor: Rc::clone(&monitor),
        debounce: Rc::clone(&debounce),
        sidebar_cell: Rc::clone(&sidebar_cell),
    };
    // Header clicks: the column sorter only reports the choice; the
    // store is re-sorted from `State::sort` (the model has no sort layer).
    if let Some(sorter) = list.sorter().and_downcast::<gtk::ColumnViewSorter>() {
        let ctx = context();
        sorter.connect_changed(move |sorter, _| {
            let Some(column) = sorter.primary_sort_column() else {
                return;
            };
            let key = match column.id().as_deref() {
                Some("size") => fsmodel::SortKey::Size,
                Some("modified") => fsmodel::SortKey::Modified,
                _ => fsmodel::SortKey::Name,
            };
            let descending = sorter.primary_sort_order() == gtk::SortType::Descending;
            ctx.state.borrow_mut().sort = fsmodel::Sort { key, descending };
            refill_visible(&ctx);
        });
    }
    // Mount-aware opener: remotes mount first (idempotent when the
    // volume is already there), everything else navigates directly.
    let open: Rc<dyn Fn(Location, bool)> = {
        let ctx = context();
        let window = window.clone();
        Rc::new(move |location, record| {
            // A mounted drive is a plain local folder, not a remote to mount.
            let location = match &location {
                Location::Remote(uri) if uri.starts_with("file://") => {
                    match gio::File::for_uri(uri).path() {
                        Some(path) => Location::Path(path),
                        None => location,
                    }
                }
                _ => location,
            };
            if let Location::Remote(uri) = location {
                open_remote(&ctx, &window, uri, record);
            } else {
                navigate_to(&ctx, location, record);
            }
        })
    };
    let navigate: Rc<dyn Fn(Location)> = {
        let open = Rc::clone(&open);
        Rc::new(move |location| open(location, true))
    };
    let go: Rc<dyn Fn(Location)> = {
        let open = Rc::clone(&open);
        Rc::new(move |location| open(location, false))
    };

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

    // Selection pill follows the selected rows.
    {
        let ctx = context();
        selection.connect_selection_changed(move |_, _, _| {
            sync_pill(&ctx);
        });
    }

    // Ctrl+F focuses the filter; Escape clears it and refocuses the list.
    {
        let filter = filter.clone();
        let title_stack = title_stack.clone();
        let focus_filter = gio::SimpleAction::new("focus-filter", None);
        focus_filter.connect_activate(move |_, _| {
            title_stack.set_visible_child_name("search");
            filter.grab_focus();
        });
        window.add_action(&focus_filter);
        let split = split.clone();
        let toggle_sidebar = gio::SimpleAction::new("toggle-sidebar", None);
        toggle_sidebar.connect_activate(move |_, _| {
            split.set_show_sidebar(!split.shows_sidebar());
        });
        window.add_action(&toggle_sidebar);
        let controller = gtk::ShortcutController::new();
        controller.set_scope(gtk::ShortcutScope::Global);
        controller.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("F9|<Control>b"),
            Some(gtk::NamedAction::new("win.toggle-sidebar")),
        ));
        controller.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("<Control>f"),
            Some(gtk::NamedAction::new("win.focus-filter")),
        ));
        window.add_controller(controller);
    }
    {
        let entry = filter.clone();
        let list = list.clone();
        let title_stack = title_stack.clone();
        let clear_filter = gio::SimpleAction::new("clear-filter", None);
        clear_filter.connect_activate(move |_, _| {
            entry.set_text("");
            title_stack.set_visible_child_name("path");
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
        for view in [
            list.upcast_ref::<gtk::Widget>(),
            grid.upcast_ref::<gtk::Widget>(),
        ] {
            let controller = gtk::ShortcutController::new();
            controller.set_scope(gtk::ShortcutScope::Local);
            controller.add_shortcut(gtk::Shortcut::new(
                gtk::ShortcutTrigger::parse_string("BackSpace"),
                Some(gtk::NamedAction::new("win.up")),
            ));
            view.add_controller(controller);
        }
    }

    // Ctrl+A selects the visible entries and Ctrl+Shift+A clears them.
    // The shortcuts live on the file views so Ctrl+A inside the filter
    // entry keeps selecting the entry text instead of the file list.
    {
        let all_ctx = context();
        let select_all = gio::SimpleAction::new("select-all", None);
        select_all.connect_activate(move |_, _| {
            select_all_visible(&all_ctx);
        });
        window.add_action(&select_all);
        let none_ctx = context();
        let select_none = gio::SimpleAction::new("select-none", None);
        select_none.connect_activate(move |_, _| {
            none_ctx.selection.unselect_all();
        });
        window.add_action(&select_none);
        let inv_ctx = context();
        let invert_selection = gio::SimpleAction::new("invert-selection", None);
        invert_selection.connect_activate(move |_, _| {
            let current = inv_ctx.state.borrow().current();
            let Some(current) = current else {
                return;
            };
            if current.file().is_none() {
                return;
            }
            let selected: Vec<u32> = (0..inv_ctx.store.n_items())
                .filter(|position| inv_ctx.selection.is_selected(*position))
                .collect();
            let keep = crate::selection::invert(&selected, inv_ctx.store.n_items());
            inv_ctx.selection.unselect_all();
            for position in keep {
                inv_ctx.selection.select_item(position, false);
            }
        });
        window.add_action(&invert_selection);
        for view in [
            list.upcast_ref::<gtk::Widget>(),
            grid.upcast_ref::<gtk::Widget>(),
        ] {
            let controller = gtk::ShortcutController::new();
            controller.set_scope(gtk::ShortcutScope::Local);
            controller.add_shortcut(gtk::Shortcut::new(
                gtk::ShortcutTrigger::parse_string("<Control>a"),
                Some(gtk::NamedAction::new("win.select-all")),
            ));
            controller.add_shortcut(gtk::Shortcut::new(
                gtk::ShortcutTrigger::parse_string("<Control><Shift>a"),
                Some(gtk::NamedAction::new("win.select-none")),
            ));
            controller.add_shortcut(gtk::Shortcut::new(
                gtk::ShortcutTrigger::parse_string("<Control><Shift>i"),
                Some(gtk::NamedAction::new("win.invert-selection")),
            ));
            view.add_controller(controller);
        }
    }

    // Sidebar: places navigate, missing bookmarks warn, About toasts.
    let sidebar = {
        let navigate = Rc::clone(&navigate);
        let missing_toasts = toasts.clone();
        let about_toasts = toasts.clone();
        let disconnect_ctx = context();
        let disconnect_win = window.clone();
        Sidebar::new(
            Rc::new(move |location| {
                navigate(location);
            }),
            Rc::new(move || {
                missing_toasts.add_toast(adw::Toast::new("Folder not found"));
            }),
            Rc::new(move |uri| {
                disconnect_server(&disconnect_ctx, &disconnect_win, &uri);
            }),
            Rc::new(move || {
                about_toasts.add_toast(adw::Toast::new("Files, the way Noir wants them."));
            }),
        )
    };
    *sidebar_cell.borrow_mut() = Some(sidebar.clone());
    // Drops onto places, bookmarks and drives move or copy there; the
    // Trash row trashes with the usual confirmation and an Undo button.
    {
        let ctx = context();
        let tracker = Rc::clone(&modifiers);
        sidebar.set_drop_handler(
            Rc::new(
                move |anchor: &gtk::ListBoxRow,
                      rect: gtk::gdk::Rectangle,
                      dest: SidebarDrop,
                      files: Vec<gio::File>,
                      ask: bool| {
                    let mods = tracker.get();
                    match dest {
                        SidebarDrop::Trash => {
                            trash_dropped(&ctx, anchor.upcast_ref(), files);
                        }
                        SidebarDrop::Folder(folder) => {
                            drop_files(&ctx, anchor.upcast_ref(), rect, folder, files, ask, mods)
                        }
                    }
                },
            ),
            Rc::clone(&modifiers),
            Rc::clone(&ask_next),
        );
    }
    // Right-click on empty space clears the selection and opens the body
    // menu; the Menu key does the same when nothing is selected.
    {
        let body_state: Rc<dyn Fn() -> Option<context_menu::BodyState>> = {
            let ctx = context();
            Rc::new(move || {
                let location = ctx.state.borrow().current()?;
                if !allows_ops(&location) {
                    return None;
                }
                let stack = ctx.undo_stack.borrow();
                Some(context_menu::BodyState {
                    can_paste: ctx.clip.borrow().is_some(),
                    undo_label: stack.undo_label(),
                    redo_label: stack.redo_label(),
                })
            })
        };
        for scrolled in [&scrolled, &grid_scrolled] {
            let press = gtk::GestureClick::new();
            press.set_button(3);
            let body_state = Rc::clone(&body_state);
            let body_selection = selection.clone();
            let anchor = scrolled.clone();
            press.connect_pressed(move |gesture, _, x, y| {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                body_selection.unselect_all();
                if let Some(state) = body_state() {
                    let rect = gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1);
                    context_menu::popup(&anchor, &rect, &context_menu::body_menu(&state));
                }
            });
            scrolled.add_controller(press);
        }
        for view in [
            list.upcast_ref::<gtk::Widget>(),
            grid.upcast_ref::<gtk::Widget>(),
        ] {
            let open_body = gtk::CallbackAction::new({
                let body_state = Rc::clone(&body_state);
                let key_store = store.clone();
                let key_selection = selection.clone();
                move |widget: &gtk::Widget, _| {
                    let selected = (0..key_store.n_items())
                        .filter(|position| key_selection.is_selected(*position))
                        .count();
                    if selected > 0 {
                        return glib::Propagation::Proceed;
                    }
                    if let Some(state) = body_state() {
                        let rect = gtk::gdk::Rectangle::new(8, 8, 1, 1);
                        context_menu::popup(widget, &rect, &context_menu::body_menu(&state));
                    }
                    glib::Propagation::Stop
                }
            });
            let controller = gtk::ShortcutController::new();
            controller.set_scope(gtk::ShortcutScope::Local);
            for trigger in ["Menu", "<Shift>F10"] {
                controller.add_shortcut(gtk::Shortcut::new(
                    gtk::ShortcutTrigger::parse_string(trigger),
                    Some(open_body.clone()),
                ));
            }
            view.add_controller(controller);
        }
    }
    // The sidebar width is fixed to one value (min = max); dragging the
    // handle on its right edge moves that value and saves it.
    let sidebar_frame = gtk::Overlay::new();
    sidebar_frame.set_child(Some(&sidebar.widget));
    let handle = gtk::Box::new(gtk::Orientation::Vertical, 0);
    handle.add_css_class("sidebar-handle");
    handle.set_size_request(6, -1);
    handle.set_halign(gtk::Align::End);
    handle.set_vexpand(true);
    handle.set_cursor_from_name(Some("col-resize"));
    let drag = gtk::GestureDrag::new();
    let start_width = Rc::new(Cell::new(sidebar_width));
    {
        let split = split.clone();
        let start_width = Rc::clone(&start_width);
        drag.connect_drag_begin(move |_, _, _| start_width.set(split.min_sidebar_width()));
    }
    {
        let split = split.clone();
        let start_width = Rc::clone(&start_width);
        drag.connect_drag_update(move |_, offset_x, _| {
            let width = crate::layout::clamp_sidebar_width(start_width.get() + offset_x);
            // Widen the maximum first, narrow the minimum first, so
            // min never exceeds max between the two calls.
            if width > split.max_sidebar_width() {
                split.set_max_sidebar_width(width);
                split.set_min_sidebar_width(width);
            } else {
                split.set_min_sidebar_width(width);
                split.set_max_sidebar_width(width);
            }
        });
    }
    {
        let split = split.clone();
        drag.connect_drag_end(move |_, _, _| {
            crate::layout::save_sidebar_width(split.min_sidebar_width());
        });
    }
    handle.add_controller(drag);
    sidebar_frame.add_overlay(&handle);
    split.set_sidebar(Some(&sidebar_frame));

    sync_sidebar(
        &sidebar,
        &bookmarks,
        &bookmark_menu_handler,
        &Location::Path(crate::places::home_dir()),
    );

    // Reload the sidebar when the bookmarks file changes outside the app.
    // The parent directory is watched because atomic saves (temp file
    // plus rename) replace the file itself.
    let _bookmark_monitor = {
        let path = crate::bookmarks::file_path();
        let parent = path
            .parent()
            .map(gio::File::for_path)
            .unwrap_or_else(|| gio::File::for_path(crate::bookmarks::file_path()));
        let monitor = parent
            .monitor_directory(
                gio::FileMonitorFlags::WATCH_MOVES,
                None::<&gio::Cancellable>,
            )
            .ok();
        if let Some(monitor) = monitor.as_ref() {
            let bookmarks = Rc::clone(&bookmarks);
            let sidebar_cell = Rc::clone(&sidebar_cell);
            let state = Rc::clone(&state);
            let bookmark_menu_handler = Rc::clone(&bookmark_menu_handler);
            monitor.connect_changed(move |_, child, _, event| {
                let name = child
                    .basename()
                    .and_then(|base| base.to_str().map(str::to_string))
                    .unwrap_or_default();
                if !crate::monitor::is_bookmark_event(&name, event) {
                    return;
                }
                if let Ok(rows) = crate::bookmarks::load() {
                    *bookmarks.borrow_mut() = Some(rows);
                    let current = state.borrow().current();
                    if let (Some(sidebar), Some(current)) =
                        (sidebar_cell.borrow().as_ref(), current)
                    {
                        sync_sidebar(sidebar, &bookmarks, &bookmark_menu_handler, &current);
                    }
                }
            });
        }
        monitor
    };
    split.set_content(Some(&main_pane));

    // File operations: menu items and their shortcuts share actions.
    {
        let ctx = context();
        let actx = ActivateContext {
            store: store.clone(),
            navigate: Rc::clone(&navigate),
            toasts: toasts.clone(),
        };
        let open = gio::SimpleAction::new("open-selection", None);
        open.connect_activate(move |_, _| {
            let entries = selected_entries(&ctx.store, &ctx.selection);
            open_entries(&actx, &entries);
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
        new_folder.connect_activate(move |_, _| {
            new_folder_flow(&ctx, &window_clone);
        });
        window.add_action(&new_folder);

        let ctx = context();
        let add_bookmark = gio::SimpleAction::new("add-bookmark", None);
        add_bookmark.connect_activate(move |_, _| {
            if let Some((_, entry)) = writable_target(&ctx)
                && entry.is_dir
            {
                let uri = entry.uri.clone();
                modify_bookmarks(&ctx, |rows| crate::bookmarks::add(rows, &uri));
            }
        });
        window.add_action(&add_bookmark);

        let ctx = context();
        let remove_bookmark = gio::SimpleAction::new("remove-bookmark", None);
        remove_bookmark.connect_activate(move |_, _| {
            if let Some((_, entry)) = writable_target(&ctx)
                && entry.is_dir
            {
                let uri = entry.uri.clone();
                modify_bookmarks(&ctx, |rows| crate::bookmarks::remove(rows, &uri));
            }
        });
        window.add_action(&remove_bookmark);

        let ctx = context();
        let toggle_folder = gio::SimpleAction::new("toggle-folder-bookmark", None);
        toggle_folder.connect_activate(move |_, _| {
            if let Some(Location::Path(path)) = ctx.state.borrow().current() {
                let uri = gio::File::for_path(path).uri().to_string();
                modify_bookmarks(&ctx, |rows| crate::bookmarks::add(rows, &uri));
            }
        });
        window.add_action(&toggle_folder);

        let ctx = context();
        let remove_sidebar = gio::SimpleAction::new("remove-sidebar-bookmark", None);
        remove_sidebar.connect_activate(move |_, _| {
            if let Some(uri) = pending_remove.borrow().clone() {
                modify_bookmarks(&ctx, |rows| crate::bookmarks::remove(rows, &uri));
            }
        });
        window.add_action(&remove_sidebar);

        let ctx = context();
        let window_clone = window.clone();
        let disconnect = gio::SimpleAction::new("disconnect-server", None);
        disconnect.connect_activate(move |_, _| {
            if let Some(uri) = pending_unmount.borrow().clone() {
                disconnect_server(&ctx, &window_clone, &uri);
            }
        });
        window.add_action(&disconnect);

        let gtk_app = app.upcast_ref::<gtk::Application>();
        gtk_app.set_accels_for_action("win.rename-selection", &["F2"]);
        gtk_app.set_accels_for_action("win.trash-selection", &["Delete"]);
        gtk_app.set_accels_for_action("win.new-folder", &["<Control><Shift>n"]);
        gtk_app.set_accels_for_action("win.toggle-folder-bookmark", &["<Control>d"]);
    }

    // Clipboard, undo and the Ask menu: one action shared by the menus
    // and the view shortcuts below.
    {
        let ctx = context();
        let copy_ctx = ctx.clone();
        let copy = gio::SimpleAction::new("copy", None);
        copy.connect_activate(move |_, _| copy_cut_flow(&copy_ctx, false));
        window.add_action(&copy);

        let cut_ctx = ctx.clone();
        let cut = gio::SimpleAction::new("cut", None);
        cut.connect_activate(move |_, _| copy_cut_flow(&cut_ctx, true));
        window.add_action(&cut);

        let paste_ctx = ctx.clone();
        ctx.paste
            .connect_activate(move |_, _| paste_flow(&paste_ctx));
        window.add_action(&ctx.paste);

        let doc_ctx = ctx.clone();
        let window_clone = window.clone();
        let new_doc = gio::SimpleAction::new("new-document", None);
        new_doc.connect_activate(move |_, _| new_document_flow(&doc_ctx, &window_clone));
        window.add_action(&new_doc);

        let undo_ctx = ctx.clone();
        ctx.undo_act
            .connect_activate(move |_, _| run_undo(&undo_ctx));
        window.add_action(&ctx.undo_act);

        let redo_ctx = ctx.clone();
        ctx.redo_act
            .connect_activate(move |_, _| run_redo(&redo_ctx));
        window.add_action(&ctx.redo_act);

        let move_ctx = ctx.clone();
        let drop_move = gio::SimpleAction::new("drop-move-here", None);
        drop_move.connect_activate(move |_, _| run_pending_drop(&move_ctx, true));
        window.add_action(&drop_move);

        let copy_ctx = ctx.clone();
        let drop_copy = gio::SimpleAction::new("drop-copy-here", None);
        drop_copy.connect_activate(move |_, _| run_pending_drop(&copy_ctx, false));
        window.add_action(&drop_copy);

        let cancel_ctx = ctx.clone();
        let drop_cancel = gio::SimpleAction::new("drop-cancel", None);
        drop_cancel.connect_activate(move |_, _| {
            *cancel_ctx.pending_drop.borrow_mut() = None;
        });
        window.add_action(&drop_cancel);

        // Our own write keeps the stash; a change from another app
        // clears it, and navigation refreshes the button either way.
        if let Some(display) = gtk::gdk::Display::default() {
            let changed_ctx = ctx.clone();
            display.clipboard().connect_changed(move |_| {
                if !changed_ctx.clip_guard.take() {
                    let was_cut = matches!(*changed_ctx.clip.borrow(), Some((_, true)));
                    *changed_ctx.clip.borrow_mut() = None;
                    if was_cut {
                        refresh_cut_visuals(&changed_ctx);
                    }
                }
                sync_paste(&changed_ctx);
            });
        }

        // App-wide shortcuts: copying stays available after navigating
        // away from the views. The actions themselves back off while the
        // filter entry has focus, so text editing keeps working there.
        let controller = gtk::ShortcutController::new();
        controller.set_scope(gtk::ShortcutScope::Global);
        for (trigger, action) in [
            ("<Control>c", "win.copy"),
            ("<Control>x", "win.cut"),
            ("<Control>v", "win.paste"),
            ("<Control>z", "win.undo"),
            ("<Shift><Control>z", "win.redo"),
        ] {
            controller.add_shortcut(gtk::Shortcut::new(
                gtk::ShortcutTrigger::parse_string(trigger),
                Some(gtk::NamedAction::new(action)),
            ));
        }
        window.add_controller(controller);
    }

    // Drag the selection onto folders; drop it there or on the sidebar.
    {
        let ctx = context();
        let hooks_tracker = Rc::clone(&modifiers);
        let hooks_ask = Rc::clone(&ask_next);
        let press_button: Rc<Cell<u32>> = Rc::new(Cell::new(0));
        let drag_store = store.clone();
        let drag_selection = selection.clone();
        let hooks = Rc::new(DndHooks {
            drag_files: Rc::new(move |item: &gtk::ListItem| {
                if !drag_selection.is_selected(item.position()) {
                    drag_selection.select_item(item.position(), true);
                }
                selected_entries(&drag_store, &drag_selection)
                    .into_iter()
                    .map(|entry| gio::File::for_uri(&entry.uri))
                    .collect()
            }),
            on_drop: Rc::new({
                let ctx = ctx.clone();
                let hooks_tracker = Rc::clone(&hooks_tracker);
                move |anchor: &gtk::Box, drop: CellDrop, rect: gtk::gdk::Rectangle| {
                    // The Trash and the Network page accept no drop.
                    let current = ctx.state.borrow().current();
                    let Some(current) = current else {
                        return;
                    };
                    if !allows_ops(&current) {
                        return;
                    }
                    let mods = hooks_tracker.get();
                    drop_files(
                        &ctx,
                        anchor.upcast_ref(),
                        rect,
                        drop.dest,
                        drop.files,
                        drop.ask,
                        mods,
                    );
                }
            }),
            modifiers: hooks_tracker,
            ask_next: hooks_ask,
            press_button,
        });
        *dnd_hooks.borrow_mut() = Some(hooks);
    }

    // Network page: connected servers list plus Connect to server bar.
    let network_page = {
        let connect_ctx = context();
        let connect_win = window.clone();
        let open_ctx = context();
        let open_win = window.clone();
        let disc_ctx = context();
        let disc_win = window.clone();
        let page = super::network::NetworkPage::new(
            Rc::new(move |text| {
                connect_server(&connect_ctx, &connect_win, &text);
            }),
            Rc::new(move |uri| {
                open_remote(&open_ctx, &open_win, uri, true);
            }),
            Rc::new(move |uri| {
                disconnect_server(&disc_ctx, &disc_win, &uri);
            }),
        );
        page.refresh(&server_mounts());
        stack.add_named(&page.widget, Some("network"));
        page
    };

    // Mounted servers pinned to the sidebar bottom and network page, kept live.
    {
        sync_servers_now(
            &sidebar,
            &server_menu_handler,
            &Location::Path(crate::places::home_dir()),
        );
        let volume_monitor = gio::VolumeMonitor::get();
        {
            let sidebar = sidebar.clone();
            let network_page = network_page.clone();
            let server_menu = Rc::clone(&server_menu_handler);
            let state = Rc::clone(&state);
            volume_monitor.connect_mount_added(move |_, _| {
                if let Some(current) = state.borrow().current() {
                    sync_servers_now(&sidebar, &server_menu, &current);
                }
                network_page.refresh(&server_mounts());
            });
        }
        {
            let sidebar = sidebar.clone();
            let network_page = network_page.clone();
            let server_menu = Rc::clone(&server_menu_handler);
            let state = Rc::clone(&state);
            volume_monitor.connect_mount_removed(move |_, _| {
                if let Some(current) = state.borrow().current() {
                    sync_servers_now(&sidebar, &server_menu, &current);
                }
                network_page.refresh(&server_mounts());
            });
        }
    }

    // Open folders on double-click or Enter; files open in the default app.
    // Both views share the model, the filter and the selection.
    {
        let ctx = ActivateContext {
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
    store: gio::ListStore,
    navigate: Rc<dyn Fn(Location)>,
    toasts: adw::ToastOverlay,
}

fn activate_position(ctx: &ActivateContext, position: u32) {
    let entry = selected_entry(&ctx.store, position);
    if let Some(entry) = entry {
        activate_entry(ctx, &entry);
    }
}

fn activate_entry(ctx: &ActivateContext, entry: &Entry) {
    if entry.is_dir {
        match gio::File::for_uri(&entry.uri).path() {
            Some(path) => (ctx.navigate)(Location::Path(path)),
            // Server and Trash children have no local path.
            None => (ctx.navigate)(Location::Remote(entry.uri.clone())),
        }
    } else {
        open_file(&ctx.toasts, entry);
    }
}

/// Open the selection: one entry behaves like double-click, several
/// open every file and skip folders with a toast.
fn open_entries(ctx: &ActivateContext, entries: &[Entry]) {
    match entries {
        [] => {}
        [only] => activate_entry(ctx, only),
        many => {
            for entry in many.iter().filter(|entry| !entry.is_dir) {
                open_file(&ctx.toasts, entry);
            }
            if many.iter().any(|entry| entry.is_dir) {
                ctx.toasts
                    .add_toast(adw::Toast::new("Select one folder to open it"));
            }
        }
    }
}

/// Copied or cut URIs plus the cut flag; `None` means nothing copied.
type ClipState = Rc<RefCell<Option<(Vec<String>, bool)>>>;

/// A drop waiting for the Ask menu choice.
#[derive(Clone)]
struct PendingDrop {
    dest: gio::File,
    files: Vec<gio::File>,
}

/// Everything `navigate_to` needs, cloned per callback.
#[derive(Clone)]
struct NavContext {
    state: Rc<RefCell<State>>,
    store: gio::ListStore,
    selection: gtk::MultiSelection,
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
    new_folder: gio::SimpleAction,
    paste: gio::SimpleAction,
    undo_act: gio::SimpleAction,
    redo_act: gio::SimpleAction,
    /// Selected URIs plus the cut flag; `None` means nothing copied.
    clip: ClipState,
    /// True while our own clipboard write is in flight, so the changed
    /// signal does not clear the stash we just wrote.
    clip_guard: Rc<Cell<bool>>,
    undo_stack: Rc<RefCell<crate::undo::UndoStack>>,
    pending_drop: Rc<RefCell<Option<PendingDrop>>>,
    bookmarks: Rc<RefCell<Option<Vec<crate::bookmarks::Row>>>>,
    bookmark_menu: Rc<dyn Fn(String, gtk::ListBoxRow, gtk::gdk::Rectangle)>,
    server_menu: Rc<dyn Fn(String, gtk::ListBoxRow, gtk::gdk::Rectangle)>,
    monitor: Rc<RefCell<Option<gio::FileMonitor>>>,
    debounce: Rc<RefCell<Option<glib::SourceId>>>,
    sidebar_cell: Rc<RefCell<Option<Sidebar>>>,
}

/// Bookmark rows for the sidebar: uri plus display label.
fn bookmark_items(rows: &Option<Vec<crate::bookmarks::Row>>) -> Vec<(String, String)> {
    let home = crate::places::home_dir();
    rows.as_ref()
        .map(|rows| {
            rows.iter()
                .filter_map(|row| match row {
                    crate::bookmarks::Row::Entry { uri, label } => Some((
                        uri.clone(),
                        crate::bookmarks::display_label(uri, label.as_deref(), &home),
                    )),
                    crate::bookmarks::Row::Other(_) => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Rebuild bookmark rows and reattach their menu, highlighting `current`.
fn sync_sidebar(
    sidebar: &Sidebar,
    bookmarks: &Rc<RefCell<Option<Vec<crate::bookmarks::Row>>>>,
    menu: &Rc<dyn Fn(String, gtk::ListBoxRow, gtk::gdk::Rectangle)>,
    current: &Location,
) {
    sidebar.refresh(&bookmark_items(&bookmarks.borrow()), current);
    sidebar.attach_bookmark_menu(Rc::clone(menu));
}

/// Rebuild bookmark rows from the context after an edit or a reload.
fn sync_sidebar_ctx(ctx: &NavContext) {
    if let (Some(sidebar), Some(current)) = (
        ctx.sidebar_cell.borrow().as_ref(),
        ctx.state.borrow().current(),
    ) {
        sync_sidebar(sidebar, &ctx.bookmarks, &ctx.bookmark_menu, &current);
    }
}

/// Apply a bookmark edit, persist it and refresh the sidebar.
/// With no successful read on record, nothing is written.
fn modify_bookmarks(ctx: &NavContext, op: impl FnOnce(&mut Vec<crate::bookmarks::Row>) -> bool) {
    let snapshot = match ctx.bookmarks.borrow_mut().as_mut() {
        Some(rows) => {
            if !op(rows) {
                return;
            }
            rows.clone()
        }
        None => {
            ctx.toasts
                .add_toast(adw::Toast::new("Could not save bookmarks"));
            return;
        }
    };
    match crate::bookmarks::save(&snapshot) {
        Ok(()) => sync_sidebar_ctx(ctx),
        Err(_) => ctx
            .toasts
            .add_toast(adw::Toast::new("Could not save bookmarks")),
    }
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

/// Show or hide the floating selection pill for the selected rows.
fn sync_pill(ctx: &NavContext) {
    let entries = selected_entries(&ctx.store, &ctx.selection);
    if entries.is_empty() {
        ctx.pill.set_visible(false);
        return;
    }
    let (text, detail) = crate::selection::summary(&entries);
    ctx.pill_text.set_text(&text);
    ctx.pill_detail.set_text(&detail);
    ctx.pill.set_visible(true);
}

/// Canonical file URI for highlight comparisons.
pub(crate) fn location_uri(location: &Location) -> Option<String> {
    match location {
        Location::Path(path) => Some(gio::File::for_path(path).uri().to_string()),
        Location::Remote(uri) => Some(uri.clone()),
        Location::Trash => Some("trash:///".to_string()),
        Location::Network => None,
    }
}

pub(crate) fn place_location(place: &Place) -> Location {
    match place {
        Place::Home => Location::Path(crate::places::home_dir()),
        Place::Special(dir) => Location::Path(dir.path.clone()),
        Place::Trash => Location::Trash,
        Place::Network => Location::Network,
    }
}

fn selected_entry(store: &gio::ListStore, position: u32) -> Option<Entry> {
    store
        .item(position)
        .and_downcast::<BoxedAnyObject>()
        .map(|obj| obj.borrow::<Entry>().clone())
}

/// Select every entry in the store. The store holds only the entries
/// that pass the current filter, so hidden entries stay unselected.
/// Nowhere to select (Network page, no location) does nothing.
fn select_all_visible(ctx: &NavContext) {
    let current = ctx.state.borrow().current();
    let Some(current) = current else {
        return;
    };
    if current.file().is_none() {
        return;
    }
    ctx.selection.select_all();
}

/// Every selected entry in store order.
fn selected_entries(store: &gio::ListStore, selection: &gtk::MultiSelection) -> Vec<Entry> {
    let mut entries = Vec::new();
    for position in 0..store.n_items() {
        if selection.is_selected(position)
            && let Some(entry) = selected_entry(store, position)
        {
            entries.push(entry);
        }
    }
    entries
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
    ctx.selection.unselect_all();
    ctx.pill.set_visible(false);
    // New folder only exists outside the Trash (and Network).
    ctx.new_folder.set_enabled(allows_ops(&location));
    sync_paste(ctx);
    sync_undo_redo(ctx);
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
    if let Some(sidebar) = ctx.sidebar_cell.borrow().as_ref() {
        sidebar.set_active_location(&location);
        sidebar.highlight_server(&location);
    }

    let Some(file) = location.file() else {
        ctx.stack.set_visible_child_name("network");
        return;
    };
    let page = ctx.state.borrow().files_page().to_string();
    ctx.stack.set_visible_child_name(&page);
    setup_monitor(ctx, &file);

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

/// Short display name of a file URI for toasts.
fn uri_name(uri: &str) -> String {
    gio::File::for_uri(uri)
        .basename()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Whether `file` sits directly inside `dest_uri`.
fn parent_is(file: &gio::File, dest_uri: &str) -> bool {
    file.parent()
        .is_some_and(|parent| parent.uri().as_str() == dest_uri)
}

/// Whether `file` exists right now.
fn exists_now(file: &gio::File) -> bool {
    file.query_exists(None::<&gio::Cancellable>)
}

/// Move one file without overwriting; the caller checked the target.
async fn move_one(source: &gio::File, target: &gio::File) -> Result<(), glib::Error> {
    let (op, _progress) =
        source.move_future(target, gio::FileCopyFlags::empty(), glib::Priority::DEFAULT);
    op.await
}

/// Directory check that never blocks the UI thread.
async fn query_is_dir(file: &gio::File) -> Option<bool> {
    let info = file
        .query_info_future(
            "standard::type",
            gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
            glib::Priority::DEFAULT,
        )
        .await
        .ok()?;
    Some(info.file_type() == gio::FileType::Directory)
}

/// Filesystem id for the mount comparison behind move-by-default.
async fn fs_id(file: &gio::File) -> Option<String> {
    let info = file
        .query_filesystem_info_future("id::filesystem", glib::Priority::DEFAULT)
        .await
        .ok()?;
    info.attribute_as_string("id::filesystem")
        .map(|id| id.to_string())
}

/// Same mount means move, another mount means copy.
async fn same_filesystem(a: &gio::File, b: &gio::File) -> Option<bool> {
    Some(fs_id(a).await? == fs_id(b).await?)
}

/// Copy or move `source` into `dest` under `name`, never overwriting.
async fn transfer_one(
    dest: &gio::File,
    source: &gio::File,
    name: &str,
    is_dir: bool,
    is_move: bool,
) -> Result<(), glib::Error> {
    let target = dest.child(name);
    if exists_now(&target) {
        return Err(glib::Error::new(gio::IOErrorEnum::Exists, "exists"));
    }
    if is_move {
        move_one(source, &target).await
    } else {
        copy_recursive(source.clone(), target, is_dir).await
    }
}

/// One planned transfer with its direction already decided.
struct Planned {
    source: gio::File,
    name: String,
    is_dir: bool,
    is_move: bool,
}

/// Run planned transfers with counted toasts and one undo record.
async fn transfer_items(ctx: &NavContext, dest: &gio::File, planned: Vec<Planned>) {
    if planned.is_empty() {
        return;
    }
    let dest_uri = dest.uri().to_string();
    let mut done = 0;
    let mut sources = Vec::new();
    let mut copies = Vec::new();
    for item in &planned {
        let what = if item.is_move {
            "Cannot move"
        } else {
            "Cannot copy"
        };
        match transfer_one(dest, &item.source, &item.name, item.is_dir, item.is_move).await {
            Ok(()) => {
                done += 1;
                sources.push(item.source.uri().to_string());
                copies.push(dest.child(&item.name).uri().to_string());
            }
            Err(err) if crate::ops::already_exists(&err) => {}
            Err(err) => ctx.toasts.add_toast(adw::Toast::new(&op_error(what, &err))),
        }
    }
    let total = planned.len();
    let verb = if planned[0].is_move {
        "moved"
    } else {
        "copied"
    };
    let text = match (done, total) {
        (1, 1) => format!("1 item {verb}"),
        _ if done == total => format!("{done} items {verb}"),
        _ => format!("{done} of {total} items {verb}"),
    };
    ctx.toasts.add_toast(adw::Toast::new(&text));
    if done > 0 {
        if planned[0].is_move {
            record(
                ctx,
                crate::undo::Op::Moved {
                    sources,
                    dest_dir: dest_uri,
                },
            );
        } else {
            record(ctx, crate::undo::Op::Copied { sources, copies });
        }
        reload_selecting(ctx, None);
    }
}

/// Record one user action and refresh the undo and redo buttons.
fn record(ctx: &NavContext, op: crate::undo::Op) {
    ctx.undo_stack.borrow_mut().push(op);
    sync_undo_redo(ctx);
}

/// Grey out Undo and Redo when their stack is empty.
fn sync_undo_redo(ctx: &NavContext) {
    let stack = ctx.undo_stack.borrow();
    ctx.undo_act.set_enabled(stack.can_undo());
    ctx.redo_act.set_enabled(stack.can_redo());
}

/// Toast with an Undo button running the same code as Ctrl+Z.
fn toast_with_undo(ctx: &NavContext, text: &str) {
    let toast = adw::Toast::new(text);
    toast.set_button_label(Some("Undo"));
    let undo_ctx = ctx.clone();
    toast.connect_button_clicked(move |_| run_undo(&undo_ctx));
    ctx.toasts.add_toast(toast);
}

/// Rebind visible cells so cut opacity reflects the clipboard while
/// preserving the current selection.
fn refresh_cut_visuals(ctx: &NavContext) {
    let selected_uris: Vec<String> = selected_entries(&ctx.store, &ctx.selection)
        .into_iter()
        .map(|entry| entry.uri)
        .collect();
    refill_visible(ctx);
    for pos in 0..ctx.store.n_items() {
        if let Some(entry) = selected_entry(&ctx.store, pos)
            && selected_uris.iter().any(|uri| uri == &entry.uri)
        {
            ctx.selection.select_item(pos, false);
        }
    }
}

/// Whether the system clipboard currently offers files.
fn clipboard_has_files() -> bool {
    let Some(display) = gtk::gdk::Display::default() else {
        return false;
    };
    let formats = display.clipboard().formats();
    formats.contain_mime_type("x-special/gnome-copied-files")
        || formats.contains_type(gtk::gdk::FileList::static_type())
}

/// Enable Paste only in writable folders when files are available.
fn sync_paste(ctx: &NavContext) {
    let allowed = ctx
        .state
        .borrow()
        .current()
        .is_some_and(|location| allows_ops(&location));
    ctx.paste
        .set_enabled(allowed && (ctx.clip.borrow().is_some() || clipboard_has_files()));
}

/// Copy or cut the selection: stash the URIs and offer both clipboard
/// formats so other file managers accept the same files.
fn copy_cut_flow(ctx: &NavContext, cut: bool) {
    if ctx.filter.has_focus() {
        return;
    }
    let entries = selected_entries(&ctx.store, &ctx.selection);
    if entries.is_empty() {
        return;
    }
    let uris: Vec<String> = entries.iter().map(|entry| entry.uri.clone()).collect();
    *ctx.clip.borrow_mut() = Some((uris.clone(), cut));
    let refs: Vec<&str> = uris.iter().map(String::as_str).collect();
    if let Some(display) = gtk::gdk::Display::default() {
        ctx.clip_guard.set(true);
        let files: Vec<gio::File> = uris.iter().map(|uri| gio::File::for_uri(uri)).collect();
        let file_list = gtk::gdk::FileList::from_array(&files);
        let file_provider = gtk::gdk::ContentProvider::for_value(&file_list.to_value());
        let bytes = glib::Bytes::from(crate::clipboard::encode(&refs, cut).as_bytes());
        let gnome_provider =
            gtk::gdk::ContentProvider::for_bytes("x-special/gnome-copied-files", &bytes);
        let union = gtk::gdk::ContentProvider::new_union(&[gnome_provider, file_provider]);
        let _ = display.clipboard().set_content(Some(&union));
    }
    sync_paste(ctx);
    refresh_cut_visuals(ctx);
}

/// Paste where the clipboard points: same folder copies with `(copy)`
/// names, other folders skip taken names, cut moves and then clears.
fn paste_flow(ctx: &NavContext) {
    if ctx.filter.has_focus() {
        return;
    }
    let current = ctx.state.borrow().current();
    let Some(current) = current else {
        return;
    };
    if !allows_ops(&current) {
        return;
    }
    if let Some((uris, cut)) = ctx.clip.borrow().clone() {
        let ctx = ctx.clone();
        glib::spawn_future_local(async move {
            run_paste(&ctx, uris, cut, true).await;
        });
        return;
    }
    // Nothing copied here: try files copied in another app.
    let ctx = ctx.clone();
    glib::spawn_future_local(async move {
        let Some(display) = gtk::gdk::Display::default() else {
            return;
        };
        let read = display
            .clipboard()
            .read_future(&["x-special/gnome-copied-files"], glib::Priority::DEFAULT)
            .await;
        if let Ok((stream, _)) = read {
            let mut raw = Vec::new();
            let mut ok = true;
            loop {
                match stream
                    .read_bytes_future(8192, glib::Priority::DEFAULT)
                    .await
                {
                    Ok(bytes) if bytes.is_empty() => break,
                    Ok(bytes) => raw.extend_from_slice(&bytes),
                    Err(_) => {
                        ok = false;
                        break;
                    }
                }
            }
            if ok {
                let text = String::from_utf8_lossy(&raw).into_owned();
                if let Some((uris, cut)) = crate::clipboard::decode(&text) {
                    run_paste(&ctx, uris, cut, false).await;
                    return;
                }
            }
        }
        if let Ok(value) = display
            .clipboard()
            .read_value_future(gtk::gdk::FileList::static_type(), glib::Priority::DEFAULT)
            .await
            && let Ok(list) = value.get::<gtk::gdk::FileList>()
        {
            let uris: Vec<String> = list
                .files()
                .into_iter()
                .map(|file| file.uri().to_string())
                .collect();
            if !uris.is_empty() {
                run_paste(&ctx, uris, false, false).await;
            }
        }
    });
}

/// Paste `uris` into the current folder.
async fn run_paste(ctx: &NavContext, uris: Vec<String>, cut: bool, clear_after_cut: bool) {
    let current = ctx.state.borrow().current();
    let Some(current) = current else {
        return;
    };
    if !allows_ops(&current) {
        return;
    }
    let Some(dest) = current.file() else {
        return;
    };
    let dest_uri = dest.uri().to_string();
    let mut taken: Vec<String> = sibling_names(ctx);
    let mut planned = Vec::new();
    for uri in &uris {
        let source = gio::File::for_uri(uri);
        let name = source
            .basename()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let same_folder = parent_is(&source, &dest_uri);
        if cut && same_folder {
            continue;
        }
        if same_folder {
            let existing: Vec<&str> = taken.iter().map(String::as_str).collect();
            let target = crate::ops::copy_name(&name, &existing);
            taken.push(target.clone());
            let Some(is_dir) = query_is_dir(&source).await else {
                continue;
            };
            planned.push(Planned {
                source,
                name: target,
                is_dir,
                is_move: false,
            });
        } else if taken.iter().any(|taken| taken == &name) {
            continue;
        } else {
            let Some(is_dir) = query_is_dir(&source).await else {
                continue;
            };
            if is_dir && (dest_uri == *uri || dest_uri.starts_with(&format!("{uri}/"))) {
                ctx.toasts
                    .add_toast(adw::Toast::new("Cannot paste a folder into itself"));
                return;
            }
            taken.push(name.clone());
            planned.push(Planned {
                source,
                name,
                is_dir,
                is_move: cut,
            });
        }
    }
    if planned.is_empty() {
        return;
    }
    transfer_items(ctx, &dest, planned).await;
    if cut && clear_after_cut {
        *ctx.clip.borrow_mut() = None;
        ctx.paste.set_enabled(false);
        if let Some(display) = gtk::gdk::Display::default() {
            let _ = display
                .clipboard()
                .set_content(None::<&gtk::gdk::ContentProvider>);
        }
        refresh_cut_visuals(ctx);
    }
}

/// Create an empty document with a unique name, selected afterwards.
fn new_document_flow(ctx: &NavContext, window: &adw::ApplicationWindow) {
    let Some(current) = ctx.state.borrow().current() else {
        return;
    };
    if !allows_ops(&current) {
        return;
    }
    let Some(dest) = current.file() else {
        return;
    };
    let siblings = sibling_names(ctx);
    let refs: Vec<&str> = siblings.iter().map(String::as_str).collect();
    let name = crate::ops::unique_name("New Document", &refs);
    let ctx = ctx.clone();
    glib::spawn_future_local(async move {
        let target = dest.child(&name);
        let created = match dest.path() {
            Some(local) => std::fs::write(local.join(&name), b"").is_ok(),
            None => match target
                .create_future(gio::FileCreateFlags::NONE, glib::Priority::DEFAULT)
                .await
            {
                Ok(stream) => stream.close_future(glib::Priority::DEFAULT).await.is_ok(),
                Err(_) => false,
            },
        };
        if !created {
            ctx.toasts
                .add_toast(adw::Toast::new("Cannot create document"));
            return;
        }
        record(
            &ctx,
            crate::undo::Op::Created {
                uri: target.uri().to_string(),
                is_dir: false,
            },
        );
        ctx.toasts
            .add_toast(adw::Toast::new(&format!("Created {name}")));
        reload_selecting(&ctx, Some(target.uri().to_string()));
    });
    let _ = window;
}

/// Drop files onto a folder: Ask opens the menu, otherwise move by
/// default on the same mount and copy across mounts, Ctrl and Shift win.
fn drop_files(
    ctx: &NavContext,
    anchor: &gtk::Widget,
    rect: gtk::gdk::Rectangle,
    dest: gio::File,
    files: Vec<gio::File>,
    ask: bool,
    mods: dnd_cell::Modifiers,
) {
    if ask {
        *ctx.pending_drop.borrow_mut() = Some(PendingDrop { dest, files });
        context_menu::popup(anchor, &rect, &context_menu::ask_menu());
        return;
    }
    let ctx = ctx.clone();
    glib::spawn_future_local(async move {
        let dest_uri = dest.uri().to_string();
        let mut items = Vec::new();
        for file in files {
            let same_parent = parent_is(&file, &dest_uri);
            if same_parent {
                continue;
            }
            let name = file
                .basename()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            let Some(is_dir) = query_is_dir(&file).await else {
                continue;
            };
            items.push((file, name, is_dir));
        }
        if items.is_empty() {
            return;
        }
        for (file, _, is_dir) in &items {
            if *is_dir {
                let base = file.uri().to_string();
                if dest_uri == base || dest_uri.starts_with(&format!("{base}/")) {
                    ctx.toasts
                        .add_toast(adw::Toast::new("Cannot move a folder into itself"));
                    return;
                }
            }
        }
        let same_mount = same_filesystem(&items[0].0, &dest).await.unwrap_or(true);
        let source_dir = items[0]
            .0
            .parent()
            .map(|parent| parent.uri().to_string())
            .unwrap_or_default();
        let mut planned = Vec::new();
        for (file, name, is_dir) in items {
            let uri = file.uri().to_string();
            let decision = crate::dnd::decide(&crate::dnd::DropOpts {
                ctrl: mods.ctrl,
                shift: mods.shift,
                ask: false,
                same_mount,
                source_dir: &source_dir,
                target_dir: &dest_uri,
                dragged_is_dir: is_dir,
                dragged_path: &uri,
            });
            planned.push(Planned {
                source: file,
                name,
                is_dir,
                is_move: decision == crate::dnd::Decision::Move,
            });
        }
        transfer_items(&ctx, &dest, planned).await;
    });
}

/// Run the Ask menu choice for the pending drop.
fn run_pending_drop(ctx: &NavContext, is_move: bool) {
    let Some(pending) = ctx.pending_drop.borrow_mut().take() else {
        return;
    };
    let ctx = ctx.clone();
    glib::spawn_future_local(async move {
        let dest_uri = pending.dest.uri().to_string();
        let mut items = Vec::new();
        for file in pending.files {
            let same_parent = parent_is(&file, &dest_uri);
            if same_parent {
                continue;
            }
            let name = file
                .basename()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            let Some(is_dir) = query_is_dir(&file).await else {
                continue;
            };
            if is_dir {
                let base = file.uri().to_string();
                if dest_uri == base || dest_uri.starts_with(&format!("{base}/")) {
                    ctx.toasts
                        .add_toast(adw::Toast::new("Cannot move a folder into itself"));
                    return;
                }
            }
            items.push(Planned {
                source: file,
                name,
                is_dir,
                is_move,
            });
        }
        transfer_items(&ctx, &pending.dest, items).await;
    });
}

/// Drop files onto the Trash row: confirm once, trash each, offer Undo.
fn trash_dropped(ctx: &NavContext, anchor: &gtk::Widget, files: Vec<gio::File>) {
    if files.is_empty() {
        return;
    }
    let Some(root) = anchor.root().and_downcast::<adw::ApplicationWindow>() else {
        return;
    };
    let names: Vec<String> = files
        .iter()
        .map(|file| {
            file.basename()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
        .collect();
    let label = if names.len() == 1 {
        format!("\"{}\"", names[0])
    } else {
        format!("{} items", names.len())
    };
    let ctx = ctx.clone();
    glib::spawn_future_local(async move {
        if !dialogs::confirm_trash(&root, &label).await {
            return;
        }
        let mut done = 0;
        let mut originals = Vec::new();
        let mut kept = Vec::new();
        for (file, name) in files.iter().zip(names.iter()) {
            match file.trash_future(glib::Priority::DEFAULT).await {
                Ok(()) => {
                    done += 1;
                    originals.push(file.uri().to_string());
                    kept.push(name.clone());
                }
                Err(err) => ctx
                    .toasts
                    .add_toast(adw::Toast::new(&op_error("Cannot move to Trash", &err))),
            }
        }
        if done > 0 {
            record(
                &ctx,
                crate::undo::Op::Trashed {
                    originals,
                    names: kept,
                },
            );
            let text = if done == files.len() {
                if done == 1 {
                    "Moved to Trash".to_string()
                } else {
                    format!("{done} items moved to Trash")
                }
            } else {
                format!("{done} of {} items moved to Trash", files.len())
            };
            toast_with_undo(&ctx, &text);
            reload_selecting(&ctx, None);
        }
    });
}

/// Undo the last action, or toast when the stack is empty. A failed
/// single-item undo keeps its entry and changes nothing.
fn run_undo(ctx: &NavContext) {
    if ctx.filter.has_focus() {
        return;
    }
    let Some(op) = ctx.undo_stack.borrow().last() else {
        ctx.toasts.add_toast(adw::Toast::new("Nothing to undo"));
        return;
    };
    if let Some(blocker) = undo_blocker(&op) {
        ctx.toasts.add_toast(adw::Toast::new(&blocker));
        return;
    }
    let op = ctx.undo_stack.borrow_mut().undo().expect("undo after peek");
    sync_undo_redo(ctx);
    let ctx = ctx.clone();
    glib::spawn_future_local(async move {
        apply_op(&ctx, &op, false).await;
        sync_undo_redo(&ctx);
        reload_selecting(&ctx, None);
    });
}

/// Redo the last undone action, or toast when there is nothing to redo.
fn run_redo(ctx: &NavContext) {
    if ctx.filter.has_focus() {
        return;
    }
    if ctx.undo_stack.borrow().redo_label().is_none() {
        ctx.toasts.add_toast(adw::Toast::new("Nothing to redo"));
        return;
    }
    let op = ctx.undo_stack.borrow_mut().redo().expect("redo after peek");
    sync_undo_redo(ctx);
    let ctx = ctx.clone();
    glib::spawn_future_local(async move {
        apply_op(&ctx, &op, true).await;
        sync_undo_redo(&ctx);
        reload_selecting(&ctx, None);
    });
}

/// Why a single-item undo cannot run without changing anything.
fn undo_blocker(op: &crate::undo::Op) -> Option<String> {
    match op {
        crate::undo::Op::Created { uri, .. } => {
            if exists_now(&gio::File::for_uri(uri)) {
                None
            } else {
                Some(format!("Cannot undo: {} is gone", uri_name(uri)))
            }
        }
        crate::undo::Op::Renamed { from, to } => {
            if !exists_now(&gio::File::for_uri(to)) {
                Some(format!("Cannot undo: {} is gone", uri_name(to)))
            } else if exists_now(&gio::File::for_uri(from)) {
                Some(format!("Cannot undo: {} already exists", uri_name(from)))
            } else {
                None
            }
        }
        crate::undo::Op::Moved { sources, dest_dir } if sources.len() == 1 => {
            let current = gio::File::for_uri(dest_dir).child(uri_name(&sources[0]));
            if !exists_now(&current) {
                Some(format!("Cannot undo: {} is gone", uri_name(&sources[0])))
            } else if exists_now(&gio::File::for_uri(&sources[0])) {
                Some(format!(
                    "Cannot undo: {} already exists",
                    uri_name(&sources[0])
                ))
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Apply an operation or its inverse for undo and redo.
async fn apply_op(ctx: &NavContext, op: &crate::undo::Op, redo: bool) {
    match op {
        crate::undo::Op::Created { uri, is_dir } => {
            let file = gio::File::for_uri(uri);
            if redo {
                if exists_now(&file) {
                    ctx.toasts.add_toast(adw::Toast::new(&format!(
                        "Cannot redo: {} already exists",
                        uri_name(uri)
                    )));
                    return;
                }
                let done = if *is_dir {
                    file.make_directory_future(glib::Priority::DEFAULT)
                        .await
                        .is_ok()
                } else {
                    match file
                        .create_future(gio::FileCreateFlags::NONE, glib::Priority::DEFAULT)
                        .await
                    {
                        Ok(stream) => stream.close_future(glib::Priority::DEFAULT).await.is_ok(),
                        Err(_) => false,
                    }
                };
                if !done {
                    ctx.toasts
                        .add_toast(adw::Toast::new(&format!("Cannot redo: {}", uri_name(uri))));
                }
            } else if file.trash_future(glib::Priority::DEFAULT).await.is_err() {
                ctx.toasts.add_toast(adw::Toast::new(&format!(
                    "Cannot undo: {} is gone",
                    uri_name(uri)
                )));
            }
        }
        crate::undo::Op::Renamed { from, to } => {
            let (source_uri, target_name) = if redo {
                (from.as_str(), uri_name(to))
            } else {
                (to.as_str(), uri_name(from))
            };
            let source = gio::File::for_uri(source_uri);
            if source
                .set_display_name_future(&target_name, glib::Priority::DEFAULT)
                .await
                .is_err()
            {
                ctx.toasts.add_toast(adw::Toast::new(&format!(
                    "Cannot undo: {}",
                    uri_name(source_uri)
                )));
            }
        }
        crate::undo::Op::Moved { sources, dest_dir } => {
            let dest = gio::File::for_uri(dest_dir);
            for source_uri in sources {
                let source = gio::File::for_uri(source_uri);
                let (from, to) = if redo {
                    (source, dest.child(uri_name(source_uri)))
                } else {
                    (dest.child(uri_name(source_uri)), source)
                };
                if !exists_now(&from) {
                    ctx.toasts.add_toast(adw::Toast::new(&format!(
                        "Cannot undo: {} is gone",
                        uri_name(source_uri)
                    )));
                    continue;
                }
                if exists_now(&to) {
                    ctx.toasts.add_toast(adw::Toast::new(&format!(
                        "Cannot undo: {} already exists",
                        uri_name(to.uri().as_str())
                    )));
                    continue;
                }
                if move_one(&from, &to).await.is_err() {
                    ctx.toasts.add_toast(adw::Toast::new(&format!(
                        "Cannot undo: {}",
                        uri_name(source_uri)
                    )));
                }
            }
        }
        crate::undo::Op::Copied { sources, copies } => {
            if redo {
                for (source_uri, copy_uri) in sources.iter().zip(copies.iter()) {
                    let source = gio::File::for_uri(source_uri);
                    let target = gio::File::for_uri(copy_uri);
                    if exists_now(&target) {
                        continue;
                    }
                    let is_dir = query_is_dir(&source).await.unwrap_or(false);
                    if copy_recursive(source, target, is_dir).await.is_err() {
                        ctx.toasts.add_toast(adw::Toast::new(&format!(
                            "Cannot redo: {}",
                            uri_name(source_uri)
                        )));
                    }
                }
            } else {
                for copy_uri in copies {
                    let copy = gio::File::for_uri(copy_uri);
                    if exists_now(&copy)
                        && copy.trash_future(glib::Priority::DEFAULT).await.is_err()
                    {
                        ctx.toasts.add_toast(adw::Toast::new(&format!(
                            "Cannot undo: {}",
                            uri_name(copy_uri)
                        )));
                    }
                }
            }
        }
        crate::undo::Op::Trashed { originals, names } => {
            if redo {
                for original in originals {
                    let file = gio::File::for_uri(original);
                    if exists_now(&file)
                        && file.trash_future(glib::Priority::DEFAULT).await.is_err()
                    {
                        ctx.toasts.add_toast(adw::Toast::new(&format!(
                            "Cannot redo: {}",
                            uri_name(original)
                        )));
                    }
                }
            } else {
                for (original, name) in originals.iter().zip(names.iter()) {
                    let target = gio::File::for_uri(original);
                    if exists_now(&target) {
                        ctx.toasts.add_toast(adw::Toast::new(&format!(
                            "Cannot undo: {name} already exists"
                        )));
                        continue;
                    }
                    match find_trash_uri(original).await {
                        Some(uri) => {
                            let trashed = gio::File::for_uri(&uri);
                            if move_one(&trashed, &target).await.is_err() {
                                ctx.toasts
                                    .add_toast(adw::Toast::new(&format!("Cannot undo: {name}")));
                            }
                        }
                        None => ctx
                            .toasts
                            .add_toast(adw::Toast::new(&format!("Cannot undo: {name} is gone"))),
                    }
                }
            }
        }
    }
}

/// Newest Trash item whose original path matches `orig_uri`, if any.
async fn find_trash_uri(orig_uri: &str) -> Option<String> {
    let wanted = gio::File::for_uri(orig_uri)
        .path()?
        .to_string_lossy()
        .into_owned();
    let trash = gio::File::for_uri("trash:///");
    let enumerator = trash
        .enumerate_children_future(
            "standard::name,trash::orig-path,trash::deletion-date",
            gio::FileQueryInfoFlags::NONE,
            glib::Priority::DEFAULT,
        )
        .await
        .ok()?;
    let mut candidates = Vec::new();
    loop {
        let infos = enumerator
            .next_files_future(100, glib::Priority::DEFAULT)
            .await
            .ok()?;
        if infos.is_empty() {
            break;
        }
        for info in infos {
            let Some(path) = info.attribute_as_string("trash::orig-path") else {
                continue;
            };
            let time = info.deletion_date().map(|date| date.to_unix()).unwrap_or(0);
            candidates.push(crate::undo::TrashCandidate {
                uri: enumerator.child(&info).uri().to_string(),
                orig_path: path.to_string(),
                deletion_time: time,
            });
        }
    }
    crate::undo::pick_trash_item(&candidates, &wanted)
}

/// Watch `file` for external changes. Any previous monitor and
/// pending reload are dropped, so only the current folder reloads.
fn setup_monitor(ctx: &NavContext, file: &gio::File) {
    ctx.monitor.borrow_mut().take();
    if let Some(id) = ctx.debounce.borrow_mut().take() {
        id.remove();
    }
    let watched = file.uri().to_string();
    let Ok(monitor) = file.monitor_directory(
        gio::FileMonitorFlags::WATCH_MOVES,
        None::<&gio::Cancellable>,
    ) else {
        return;
    };
    let event_ctx = ctx.clone();
    monitor.connect_changed(move |_, _, _, event| {
        if crate::monitor::is_interesting(event) {
            schedule_reload(&event_ctx, &watched);
        }
    });
    *ctx.monitor.borrow_mut() = Some(monitor);
}

/// Reload the current folder 150 ms after the last event. The timer
/// restarts on every event, and the selection is restored when the
/// file is still there. Stale events from a previous folder are skipped.
fn schedule_reload(ctx: &NavContext, watched: &str) {
    if let Some(id) = ctx.debounce.borrow_mut().take() {
        id.remove();
    }
    let timer_ctx = ctx.clone();
    let watched = watched.to_string();
    let id = glib::timeout_add_local_once(std::time::Duration::from_millis(150), move || {
        let _ = timer_ctx.debounce.borrow_mut().take();
        let ctx = timer_ctx.clone();
        glib::spawn_future_local(async move {
            let current = ctx.state.borrow().current();
            let Some(location) = current else { return };
            if location_uri(&location).as_deref() != Some(watched.as_str()) {
                return;
            }
            let Some(file) = location.file() else { return };
            let keep: Vec<String> = selected_entries(&ctx.store, &ctx.selection)
                .into_iter()
                .map(|entry| entry.uri)
                .collect();
            match read_dir(&file).await {
                Ok(entries) => {
                    ctx.state.borrow_mut().entries = entries;
                    refill_visible(&ctx);
                    if !keep.is_empty() {
                        let positions: Vec<u32> = {
                            let state = ctx.state.borrow();
                            visible_entries(&state)
                                .iter()
                                .enumerate()
                                .filter(|(_, entry)| keep.contains(&entry.uri))
                                .map(|(position, _)| position as u32)
                                .collect()
                        };
                        for position in positions {
                            ctx.selection.select_item(position, false);
                        }
                    }
                }
                // The folder is gone: climb to the parent with a toast.
                Err(_) => {
                    let parent = file.parent().and_then(|dir| dir.path()).map(Location::Path);
                    match parent {
                        Some(destination) => {
                            ctx.toasts
                                .add_toast(adw::Toast::new("Folder no longer exists"));
                            navigate_to(&ctx, destination, true);
                        }
                        None => {
                            ctx.state.borrow_mut().entries.clear();
                            ctx.store.remove_all();
                            ctx.empty.set_visible(false);
                            ctx.toasts
                                .add_toast(adw::Toast::new("Cannot read this folder"));
                        }
                    }
                }
            }
        });
    });
    *ctx.debounce.borrow_mut() = Some(id);
}

fn copy_text(toasts: &adw::ToastOverlay, text: &str) {
    if let Some(display) = gtk::gdk::Display::default() {
        display.clipboard().set_text(text);
        toasts.add_toast(adw::Toast::new("Path copied"));
    }
}

/// Single selected row, if exactly one item is selected.
fn selected_entry_ctx(ctx: &NavContext) -> Option<Entry> {
    let mut entries = selected_entries(&ctx.store, &ctx.selection);
    if entries.len() == 1 {
        entries.pop()
    } else {
        None
    }
}

/// Operations (rename, copy, move, trash) are valid on local folders
/// and mounted remotes, never in the Trash or on the Network page.
pub(crate) fn allows_ops(location: &Location) -> bool {
    match location {
        Location::Path(_) => true,
        Location::Remote(uri) => !uri.starts_with("trash:///"),
        Location::Trash | Location::Network => false,
    }
}

/// Sibling names for validation, plus the current local folder.
fn writable_target(ctx: &NavContext) -> Option<(gio::File, Entry)> {
    let state = ctx.state.borrow();
    let current = state.current()?;
    if !allows_ops(&current) {
        return None;
    }
    let dir = current.file()?;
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

/// Mount `uri` when needed and enter it. Mounting an already
/// mounted volume succeeds through the idempotent AlreadyMounted path.
fn open_remote(ctx: &NavContext, window: &adw::ApplicationWindow, uri: String, record: bool) {
    let file = gio::File::for_uri(&uri);
    let operation = gtk::MountOperation::new(Some(window));
    let ctx = ctx.clone();
    glib::spawn_future_local(async move {
        let mounted = file
            .mount_enclosing_volume_future(gio::MountMountFlags::empty(), Some(&operation))
            .await;
        match mounted {
            Ok(()) => navigate_to(&ctx, Location::Remote(uri), record),
            Err(err) if crate::server::is_already_mounted(&err) => {
                navigate_to(&ctx, Location::Remote(uri), record)
            }
            Err(err) if crate::server::is_cancelled(&err) => {}
            Err(err) if crate::server::is_permission_denied(&err) => {
                ctx.toasts.add_toast(adw::Toast::new("Permission denied"))
            }
            Err(err) => ctx
                .toasts
                .add_toast(adw::Toast::new(&op_error("Cannot connect", &err))),
        }
    });
}

/// Connect flow for the network page: validate, mount, enter.
fn connect_server(ctx: &NavContext, window: &adw::ApplicationWindow, text: &str) {
    match crate::server::normalize_server_uri(text) {
        Err(err) => ctx.toasts.add_toast(adw::Toast::new(&err.to_string())),
        Ok(uri) => open_remote(ctx, window, uri, true),
    }
}

/// Mounted drives (USB sticks, external disks) as `(name, uri)` pairs.
fn device_mounts() -> Vec<(String, String)> {
    gio::VolumeMonitor::get()
        .mounts()
        .into_iter()
        .filter(|mount| !mount.is_shadowed())
        .filter_map(|mount| {
            let root = mount.default_location();
            let path = root.path()?;
            let removable = mount.can_eject()
                || mount.drive().is_some_and(|drive| drive.is_removable())
                || crate::places::is_media_mount_path(&path.to_string_lossy());
            removable.then(|| (mount.name().to_string(), root.uri().to_string()))
        })
        .collect()
}

/// Everything the sidebar pins at the bottom: drives, then servers.
fn sidebar_mounts() -> Vec<(String, String)> {
    let mut mounts = device_mounts();
    mounts.extend(server_mounts());
    mounts
}

/// Mounted non-local volumes as `(name, uri)` pairs.
fn server_mounts() -> Vec<(String, String)> {
    gio::VolumeMonitor::get()
        .mounts()
        .into_iter()
        .filter_map(|mount| {
            let root = mount.default_location();
            (root.uri_scheme().as_deref() != Some("file"))
                .then(|| (mount.name().to_string(), root.uri().to_string()))
        })
        .collect()
}

/// Mount whose default location is `uri`, if still mounted.
fn find_mount(uri: &str) -> Option<gio::Mount> {
    gio::VolumeMonitor::get()
        .mounts()
        .into_iter()
        .find(|mount| mount.default_location().uri() == uri)
}

/// Refresh the servers section, highlighting `current`.
fn sync_servers_now(
    sidebar: &Sidebar,
    menu: &Rc<dyn Fn(String, gtk::ListBoxRow, gtk::gdk::Rectangle)>,
    current: &Location,
) {
    sidebar.refresh_servers(&sidebar_mounts(), current, menu);
}

/// Refresh the servers section from the context.
fn sync_servers_ctx(ctx: &NavContext) {
    if let (Some(sidebar), Some(current)) = (
        ctx.sidebar_cell.borrow().as_ref(),
        ctx.state.borrow().current(),
    ) {
        sync_servers_now(sidebar, &ctx.server_menu, &current);
    }
}

/// Unmount `uri` with an operation dialog; the mount-removed signal
/// refreshes the sidebar.
fn disconnect_server(ctx: &NavContext, window: &adw::ApplicationWindow, uri: &str) {
    let Some(mount) = find_mount(uri) else {
        sync_servers_ctx(ctx);
        return;
    };
    let operation = gtk::MountOperation::new(Some(window));
    let ctx = ctx.clone();
    glib::spawn_future_local(async move {
        // A drive is ejected so it is safe to unplug; a server is unmounted.
        let eject = mount.can_eject();
        let name = mount.name().to_string();
        let result = if eject {
            mount
                .eject_with_operation_future(gio::MountUnmountFlags::empty(), Some(&operation))
                .await
        } else {
            mount
                .unmount_with_operation_future(gio::MountUnmountFlags::empty(), Some(&operation))
                .await
        };
        match result {
            Ok(()) => {
                sync_servers_ctx(&ctx);
                if eject {
                    ctx.toasts
                        .add_toast(adw::Toast::new(&format!("{name} ejected, safe to remove")));
                }
            }
            Err(err) if crate::server::is_cancelled(&err) => {}
            Err(err) => {
                let what = if eject {
                    "Cannot eject"
                } else {
                    "Cannot disconnect"
                };
                ctx.toasts.add_toast(adw::Toast::new(&op_error(what, &err)));
            }
        }
    });
}

/// Reload the current folder, selecting `select_uri` afterwards.
fn reload_selecting(ctx: &NavContext, select_uri: Option<String>) {
    let current = ctx.state.borrow().current();
    let Some(location) = current else { return };
    let Some(file) = location.file() else {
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
                            ctx.selection.unselect_all();
                            ctx.selection.select_item(position, true);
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
    let Some(current) = ctx.state.borrow().current() else {
        return;
    };
    if !allows_ops(&current) {
        return;
    }
    let Some(dir) = current.file() else {
        return;
    };
    let siblings = sibling_names(ctx);
    let ctx = ctx.clone();
    let window = window.clone();
    glib::spawn_future_local(async move {
        let Some(name) = dialogs::prompt_name(&window, "New folder", "Create", "", &siblings).await
        else {
            return;
        };
        let target = dir.child(&name);
        match target.make_directory_future(glib::Priority::DEFAULT).await {
            Ok(()) => {
                record(
                    &ctx,
                    crate::undo::Op::Created {
                        uri: target.uri().to_string(),
                        is_dir: true,
                    },
                );
                reload_selecting(&ctx, Some(target.uri().to_string()));
            }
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
            Ok(renamed) => {
                record(
                    &ctx,
                    crate::undo::Op::Renamed {
                        from: entry.uri.clone(),
                        to: renamed.uri().to_string(),
                    },
                );
                reload_selecting(&ctx, Some(renamed.uri().to_string()));
            }
            Err(err) => ctx
                .toasts
                .add_toast(adw::Toast::new(&op_error("Cannot rename", &err))),
        }
    });
}

/// Run `op` for one entry after another, counting successes.
/// One failing item never stops the rest.
async fn run_per_item<Fut>(entries: &[Entry], op: impl Fn(&Entry) -> Fut) -> (usize, usize)
where
    Fut: std::future::Future<Output = Result<(), glib::Error>>,
{
    let mut done = 0;
    for entry in entries {
        if op(entry).await.is_ok() {
            done += 1;
        }
    }
    (done, entries.len())
}

/// Copy or move one entry into `destination`, never overwriting.
async fn copy_move_one(
    destination: &gio::File,
    entry: &Entry,
    is_move: bool,
) -> Result<(), glib::Error> {
    let source = gio::File::for_uri(&entry.uri);
    let target = destination.child(&entry.name);
    if is_move {
        let (op, _progress) = source.move_future(
            &target,
            gio::FileCopyFlags::empty(),
            glib::Priority::DEFAULT,
        );
        op.await
    } else {
        copy_recursive(source, target, entry.is_dir).await
    }
}

/// Copy or move every selected item into one chosen folder.
/// A name that already exists in the destination is skipped for that
/// item and never overwritten; the toast counts.
fn copy_move_flow(ctx: &NavContext, window: &adw::ApplicationWindow, is_move: bool) {
    let entries = selected_entries(&ctx.store, &ctx.selection);
    if entries.is_empty() {
        return;
    }
    let current = ctx.state.borrow().current();
    let Some(current) = current else {
        return;
    };
    if !allows_ops(&current) {
        return;
    }
    let ctx = ctx.clone();
    let window = window.clone();
    glib::spawn_future_local(async move {
        let dialog = gtk::FileDialog::new();
        dialog.set_title(if is_move { "Move to…" } else { "Copy to…" });
        let Ok(destination) = dialog.select_folder_future(Some(&window)).await else {
            return;
        };
        // One item keeps the old behavior: reselect the copy and report
        // an existing name before touching anything local.
        if entries.len() == 1 {
            let entry = &entries[0];
            if let Some(local) = destination.path()
                && ops::unique_target(&local, &entry.name).is_err()
            {
                ctx.toasts
                    .add_toast(adw::Toast::new("Already exists in the destination"));
                return;
            }
            let target = destination.child(&entry.name);
            let what = if is_move {
                "Cannot move"
            } else {
                "Cannot copy"
            };
            match copy_move_one(&destination, entry, is_move).await {
                Ok(()) => {
                    if is_move {
                        record(
                            &ctx,
                            crate::undo::Op::Moved {
                                sources: vec![entry.uri.clone()],
                                dest_dir: destination.uri().to_string(),
                            },
                        );
                    } else {
                        record(
                            &ctx,
                            crate::undo::Op::Copied {
                                sources: vec![entry.uri.clone()],
                                copies: vec![target.uri().to_string()],
                            },
                        );
                    }
                    reload_selecting(&ctx, Some(target.uri().to_string()));
                }
                Err(err) if ops::already_exists(&err) => ctx
                    .toasts
                    .add_toast(adw::Toast::new("Already exists in the destination")),
                Err(err) => ctx.toasts.add_toast(adw::Toast::new(&op_error(what, &err))),
            }
            return;
        }
        let (done, total) = run_per_item(&entries, |entry| {
            let destination = destination.clone();
            let entry = entry.clone();
            async move { copy_move_one(&destination, &entry, is_move).await }
        })
        .await;
        let verb = if is_move { "moved" } else { "copied" };
        if done == total {
            let text = format!("{done} items {verb}");
            ctx.toasts.add_toast(adw::Toast::new(&text));
        } else {
            let text = format!("{done} of {total} items {verb}");
            ctx.toasts.add_toast(adw::Toast::new(&text));
        }
        if done > 0 {
            if is_move {
                record(
                    &ctx,
                    crate::undo::Op::Moved {
                        sources: entries.iter().map(|entry| entry.uri.clone()).collect(),
                        dest_dir: destination.uri().to_string(),
                    },
                );
            } else {
                record(
                    &ctx,
                    crate::undo::Op::Copied {
                        sources: entries.iter().map(|entry| entry.uri.clone()).collect(),
                        copies: entries
                            .iter()
                            .map(|entry| destination.child(&entry.name).uri().to_string())
                            .collect(),
                    },
                );
            }
        }
        reload_selecting(&ctx, None);
    });
}

/// Copy a file or directory recursively using GIO async calls.
fn copy_recursive(
    source: gio::File,
    target: gio::File,
    is_dir: bool,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), glib::Error>>>> {
    Box::pin(async move {
        if !is_dir {
            let (op, _progress) = source.copy_future(
                &target,
                gio::FileCopyFlags::empty(),
                glib::Priority::DEFAULT,
            );
            return op.await;
        }
        target
            .make_directory_future(glib::Priority::DEFAULT)
            .await?;
        let enumerator = source
            .enumerate_children_future(
                "standard::name,standard::type",
                gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
                glib::Priority::DEFAULT,
            )
            .await?;
        loop {
            let infos = enumerator
                .next_files_future(100, glib::Priority::DEFAULT)
                .await?;
            if infos.is_empty() {
                break;
            }
            for info in infos {
                let child_src = enumerator.child(&info);
                let child_dst = target.child(info.name());
                let child_is_dir = info.file_type() == gio::FileType::Directory;
                copy_recursive(child_src, child_dst, child_is_dir).await?;
            }
        }
        Ok(())
    })
}

/// Move every selected item to the Trash after one confirmation.
/// A failure on one item never stops the rest; the toast counts.
fn trash_flow(ctx: &NavContext, window: &adw::ApplicationWindow) {
    let entries = selected_entries(&ctx.store, &ctx.selection);
    if entries.is_empty() {
        return;
    }
    let current = ctx.state.borrow().current();
    let Some(current) = current else {
        return;
    };
    if !allows_ops(&current) {
        return;
    }
    let ctx = ctx.clone();
    let window = window.clone();
    glib::spawn_future_local(async move {
        let label = crate::selection::trash_label(&entries);
        if !dialogs::confirm_trash(&window, &label).await {
            return;
        }
        // One item keeps the old texts, including the detailed error.
        if entries.len() == 1 {
            let file = gio::File::for_uri(&entries[0].uri);
            match file.trash_future(glib::Priority::DEFAULT).await {
                Ok(()) => {
                    record(
                        &ctx,
                        crate::undo::Op::Trashed {
                            originals: vec![entries[0].uri.clone()],
                            names: vec![entries[0].name.clone()],
                        },
                    );
                    toast_with_undo(&ctx, "Moved to Trash");
                }
                Err(err) => ctx
                    .toasts
                    .add_toast(adw::Toast::new(&op_error("Cannot move to Trash", &err))),
            }
            reload_selecting(&ctx, None);
            return;
        }
        let (done, total) = run_per_item(&entries, |entry| {
            let file = gio::File::for_uri(&entry.uri);
            async move { file.trash_future(glib::Priority::DEFAULT).await }
        })
        .await;
        if done > 0 {
            record(
                &ctx,
                crate::undo::Op::Trashed {
                    originals: entries.iter().map(|entry| entry.uri.clone()).collect(),
                    names: entries.iter().map(|entry| entry.name.clone()).collect(),
                },
            );
        }
        if done == total {
            let text = format!("{done} items moved to Trash");
            toast_with_undo(&ctx, &text);
        } else {
            let text = format!("{done} of {total} items moved to Trash");
            ctx.toasts.add_toast(adw::Toast::new(&text));
        }
        reload_selecting(&ctx, None);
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
    Entry {
        name,
        uri,
        is_dir: info.file_type() == gio::FileType::Directory,
        size_bytes: info.size().max(0) as u64,
        child_count: 0,
        modified: info
            .modification_date_time()
            .map(|dt| dt.to_unix())
            .unwrap_or(0),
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
    selection: &gtk::MultiSelection,
    menu_state: &Rc<dyn Fn() -> Option<context_menu::MenuState>>,
    icons: &Rc<crate::icons::IconSet>,
    dnd: &Rc<RefCell<Option<Rc<DndHooks>>>>,
    is_cut: &Rc<dyn Fn(&str) -> bool>,
) -> gtk::ColumnView {
    let view = gtk::ColumnView::new(Some(selection.clone()));
    view.set_enable_rubberband(true);

    let name_factory = gtk::SignalListItemFactory::new();
    let name_selection = selection.clone();
    let name_menu = Rc::clone(menu_state);
    let name_dnd = Rc::clone(dnd);
    let setup_icons = Rc::clone(icons);
    name_factory.connect_setup(move |_, obj| {
        let item = obj.downcast_ref::<gtk::ListItem>().expect("list item");
        let cell = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        cell.set_size_request(NAME_COLUMN_MIN_WIDTH, -1);
        cell.add_css_class("file-cell");
        cell.add_css_class("name-cell");
        let icon = gtk::Image::new();
        let label = gtk::Label::new(None);
        label.add_css_class("file-name");
        label.set_xalign(0.0);
        label.set_hexpand(true);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        cell.append(&icon);
        cell.append(&label);
        item.set_child(Some(&cell));
        context_menu::attach_row_menu(&cell, item, &name_selection, &name_menu);
        maybe_attach_dnd(&cell, item, &name_dnd);
        let weak_cell = glib::clone::Downgrade::downgrade(&cell);
        let weak_label = glib::clone::Downgrade::downgrade(&label);
        let weak_icon = glib::clone::Downgrade::downgrade(&icon);
        let notify_icons = Rc::clone(&setup_icons);
        item.connect_selected_notify(move |item| {
            if let (Some(cell), Some(label), Some(icon)) = (
                weak_cell.upgrade(),
                weak_label.upgrade(),
                weak_icon.upgrade(),
            ) && let Some(entry) = item_entry(item)
            {
                sync_selected(
                    &cell,
                    &label,
                    &icon,
                    &entry,
                    &notify_icons,
                    16,
                    item.is_selected(),
                );
            }
        });
    });
    let bind_icons = Rc::clone(icons);
    let bind_cut = Rc::clone(is_cut);
    name_factory.connect_bind(move |_, obj| {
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
        set_cell_icon(&icon, &entry, &bind_icons, 16);
        label.set_text(display_name(&entry));
        sync_selected(
            &cell,
            &label,
            &icon,
            &entry,
            &bind_icons,
            16,
            item.is_selected(),
        );
        sync_cut(&cell, bind_cut(&entry.uri));
    });
    let name_column = gtk::ColumnViewColumn::new(Some("Name"), Some(name_factory));
    name_column.set_id(Some("name"));
    name_column.set_expand(true);
    name_column.set_resizable(true);
    name_column.set_sorter(Some(&header_sorter()));
    view.append_column(&name_column);

    let size_factory = text_factory(CellKind::Size, selection, menu_state, dnd, is_cut);
    let size_column = gtk::ColumnViewColumn::new(Some("Size"), Some(size_factory));
    size_column.set_id(Some("size"));
    size_column.set_fixed_width(88);
    size_column.set_resizable(true);
    size_column.set_sorter(Some(&header_sorter()));
    view.append_column(&size_column);

    let date_factory = text_factory(CellKind::Modified, selection, menu_state, dnd, is_cut);
    let date_column = gtk::ColumnViewColumn::new(Some("Modified"), Some(date_factory));
    date_column.set_id(Some("modified"));
    date_column.set_fixed_width(168);
    date_column.set_resizable(true);
    date_column.set_sorter(Some(&header_sorter()));
    view.append_column(&date_column);

    // Name ascending is the starting order shown by the header arrow.
    view.sort_by_column(Some(&name_column), gtk::SortType::Ascending);
    view
}

/// Smallest width of the Name column, so a drag never hides file names.
const NAME_COLUMN_MIN_WIDTH: i32 = 240;

/// Attach the shared drag source and drop target when the hooks exist.
/// Cells are bound after the window finishes building, so the hooks are
/// in place by the time any factory sets a cell up.
fn maybe_attach_dnd(
    cell: &gtk::Box,
    item: &gtk::ListItem,
    dnd: &Rc<RefCell<Option<Rc<DndHooks>>>>,
) {
    if let Some(hooks) = dnd.borrow().clone() {
        dnd_cell::attach_cell_dnd(cell, item, &hooks);
    }
}

/// Placeholder sorter: it makes the header clickable and draws the arrow.
/// The rows are ordered in `visible_entries`, not by GTK.
fn header_sorter() -> gtk::CustomSorter {
    gtk::CustomSorter::new(|_, _| gtk::Ordering::Equal)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum CellKind {
    Size,
    Modified,
}

/// Text cell factory for the Size and Modified columns.
fn text_factory(
    kind: CellKind,
    selection: &gtk::MultiSelection,
    menu_state: &Rc<dyn Fn() -> Option<context_menu::MenuState>>,
    dnd: &Rc<RefCell<Option<Rc<DndHooks>>>>,
    is_cut: &Rc<dyn Fn(&str) -> bool>,
) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    let align = match kind {
        CellKind::Size => gtk::Align::End,
        CellKind::Modified => gtk::Align::Start,
    };
    let position = match kind {
        CellKind::Size => "size-cell",
        CellKind::Modified => "date-cell",
    };
    let text_selection = selection.clone();
    let text_menu = Rc::clone(menu_state);
    let text_dnd = Rc::clone(dnd);
    factory.connect_setup(move |_, obj| {
        let item = obj.downcast_ref::<gtk::ListItem>().expect("list item");
        let cell = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        cell.add_css_class("file-cell");
        cell.add_css_class(position);
        let label = gtk::Label::new(None);
        label.add_css_class("file-name");
        label.add_css_class("mono");
        label.set_halign(align);
        label.set_hexpand(true);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        cell.append(&label);
        item.set_child(Some(&cell));
        context_menu::attach_row_menu(&cell, item, &text_selection, &text_menu);
        maybe_attach_dnd(&cell, item, &text_dnd);
        let weak_cell = glib::clone::Downgrade::downgrade(&cell);
        let weak_label = glib::clone::Downgrade::downgrade(&label);
        item.connect_selected_notify(move |item| {
            if let (Some(cell), Some(label)) = (weak_cell.upgrade(), weak_label.upgrade()) {
                sync_text_selected(&cell, &label, item.is_selected());
            }
        });
    });
    let bind_cut = Rc::clone(is_cut);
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
        sync_text_selected(&cell, &label, item.is_selected());
        sync_cut(&cell, bind_cut(&entry.uri));
    });
    factory
}
