//! Drag source and drop target shared by the list and grid cells.
//! Both factories call `attach_cell_dnd` so the gestures stay in one place.

use std::cell::Cell;
use std::rc::Rc;

use glib::value::ToValue;
use gtk::gdk::Key as GdkKey;
use gtk::prelude::*;
use gtk4 as gtk;

use super::cells::item_entry;

/// Modifier keys held during a drop: Ctrl forces copy, Shift forces move.
#[derive(Debug, Clone, Copy, Default)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// Tracks Ctrl, Shift and Alt on the window for drop decisions.
#[derive(Debug, Default)]
pub struct ModifierTracker {
    state: Cell<Modifiers>,
}

impl ModifierTracker {
    pub fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }

    /// Current modifier snapshot.
    pub fn get(self: &Rc<Self>) -> Modifiers {
        self.state.get()
    }

    /// Watch key presses and releases on `window`.
    pub fn watch(self: &Rc<Self>, window: &impl IsA<gtk::Widget>) {
        let keys = gtk::EventControllerKey::new();
        let tracker = Rc::clone(self);
        keys.connect_key_pressed(move |_, keyval, _, _| {
            let mut current = tracker.state.get();
            if keyval == GdkKey::Control_L || keyval == GdkKey::Control_R {
                current.ctrl = true;
            } else if keyval == GdkKey::Shift_L || keyval == GdkKey::Shift_R {
                current.shift = true;
            } else if keyval == GdkKey::Alt_L || keyval == GdkKey::Alt_R {
                current.alt = true;
            } else {
                return glib::Propagation::Proceed;
            }
            tracker.state.set(current);
            glib::Propagation::Proceed
        });
        let tracker = Rc::clone(self);
        keys.connect_key_released(move |_, keyval, _, _| {
            let mut current = tracker.state.get();
            if keyval == GdkKey::Control_L || keyval == GdkKey::Control_R {
                current.ctrl = false;
            } else if keyval == GdkKey::Shift_L || keyval == GdkKey::Shift_R {
                current.shift = false;
            } else if keyval == GdkKey::Alt_L || keyval == GdkKey::Alt_R {
                current.alt = false;
            } else {
                return;
            }
            tracker.state.set(current);
        });
        window.add_controller(keys);
    }
}

/// One accepted drop: destination folder plus the dropped files.
pub struct CellDrop {
    pub dest: gio::File,
    pub files: Vec<gio::File>,
    /// Right-button drag or Alt held: the caller opens the Ask menu.
    pub ask: bool,
}

/// Select the dragged row when needed and return the drag as files.
pub type DragFiles = Rc<dyn Fn(&gtk::ListItem) -> Vec<gio::File>>;

/// Run a drop onto a folder cell, anchored at the cell for menus.
pub type CellDropFn = Rc<dyn Fn(&gtk::Box, CellDrop, gtk::gdk::Rectangle)>;

/// Callbacks the window provides: selection first, then the drop.
pub struct DndHooks {
    /// Select the dragged row when needed and return the drag as files.
    pub drag_files: DragFiles,
    /// Run the drop onto a folder cell, anchored at the cell for menus.
    pub on_drop: CellDropFn,
    /// Modifier snapshot for the drop decision.
    pub modifiers: Rc<ModifierTracker>,
    /// Set when a right-button drag starts, consumed by the drop.
    pub ask_next: Rc<Cell<bool>>,
    /// Last pressed mouse button on a cell; the drag begin turns
    /// button 3 into an Ask drop.
    pub press_button: Rc<Cell<u32>>,
}

/// Drag the selection out of a cell and accept drops onto folder cells.
pub fn attach_cell_dnd(cell: &gtk::Box, item: &gtk::ListItem, hooks: &Rc<DndHooks>) {
    let source = gtk::DragSource::new();
    source.set_actions(
        gtk::gdk::DragAction::COPY | gtk::gdk::DragAction::MOVE | gtk::gdk::DragAction::ASK,
    );
    // Any button starts a drag so the right button can open Ask on drop.
    // Capture phase lets the item drag win over the view's rubberband.
    source.set_button(0);
    source.set_propagation_phase(gtk::PropagationPhase::Capture);
    // The pressed button is recorded on capture, before the row menu
    // claims the sequence; the drag begin turns button 3 into Ask.
    let press = gtk::GestureClick::new();
    press.set_button(0);
    press.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let hooks = Rc::clone(hooks);
        press.connect_pressed(move |gesture, _, _, _| {
            hooks.press_button.set(gesture.current_button());
        });
    }
    cell.add_controller(press);
    {
        let hooks = Rc::clone(hooks);
        let item = item.clone();
        source.connect_prepare(move |_, _, _| {
            let files = (hooks.drag_files)(&item);
            if files.is_empty() {
                return None;
            }
            let list = gtk::gdk::FileList::from_array(&files);
            Some(gtk::gdk::ContentProvider::for_value(&list.to_value()))
        });
    }
    {
        let hooks = Rc::clone(hooks);
        source.connect_drag_begin(move |source, _| {
            source.set_state(gtk::EventSequenceState::Claimed);
            hooks.ask_next.set(hooks.press_button.get() == 3);
        });
    }
    cell.add_controller(source);

    let target = gtk::DropTarget::new(
        gtk::gdk::FileList::static_type(),
        gtk::gdk::DragAction::COPY | gtk::gdk::DragAction::MOVE | gtk::gdk::DragAction::ASK,
    );
    // Only folders highlight: file rows refuse the drag at enter time.
    // The return is a hint only; the drop handler decides move or copy.
    {
        let item = item.clone();
        let cell_enter = cell.clone();
        target.connect_enter(move |target, _, _| {
            let valid = item_entry(&item).is_some_and(|entry| entry.is_dir);
            if valid {
                cell_enter.add_css_class("drop-active");
            } else {
                cell_enter.remove_css_class("drop-active");
                target.reject();
            }
            gtk::gdk::DragAction::MOVE
        });
    }
    {
        let cell_leave = cell.clone();
        target.connect_leave(move |_| {
            cell_leave.remove_css_class("drop-active");
        });
    }
    {
        let hooks = Rc::clone(hooks);
        let item = item.clone();
        let cell_drop = cell.clone();
        target.connect_drop(move |_, value, x, y| {
            cell_drop.remove_css_class("drop-active");
            let Ok(list) = value.get::<gtk::gdk::FileList>() else {
                return false;
            };
            let Some(entry) = item_entry(&item) else {
                return false;
            };
            if !entry.is_dir {
                return false;
            }
            let mods = hooks.modifiers.get();
            let ask = hooks.ask_next.take() || mods.alt;
            let rect = gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1);
            (hooks.on_drop)(
                &cell_drop,
                CellDrop {
                    dest: gio::File::for_uri(&entry.uri),
                    files: list.files(),
                    ask,
                },
                rect,
            );
            true
        });
    }
    cell.add_controller(target);
}

/// True when `widget` is a list row or grid item, or sits inside one.
fn inside_item(widget: Option<gtk::Widget>) -> bool {
    let mut current = widget;
    while let Some(w) = current {
        let name = w.css_name();
        if name == "row" || name == "child" {
            return true;
        }
        current = w.parent();
    }
    false
}

/// Keep the rubberband for empty space only. A press on an item must
/// start a drag or a plain selection, never a band that selects its
/// neighbours. The guard sits on the scrolled window, so its capture
/// runs before the view's own rubberband gesture, and it toggles the
/// view for the length of the press.
pub fn guard_rubberband(
    scrolled: &gtk::ScrolledWindow,
    set_rubberband: impl Fn(bool) + Clone + 'static,
) {
    let press = gtk::GestureClick::new();
    press.set_button(0);
    press.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let set = set_rubberband.clone();
        let scrolled = scrolled.clone();
        press.connect_pressed(move |_, _, x, y| {
            let over_item = inside_item(scrolled.pick(x, y, gtk::PickFlags::DEFAULT));
            set(!over_item);
        });
    }
    {
        let set = set_rubberband.clone();
        press.connect_released(move |_, _, _, _| set(true));
    }
    press.connect_cancel(move |_, _| set_rubberband(true));
    scrolled.add_controller(press);
}
