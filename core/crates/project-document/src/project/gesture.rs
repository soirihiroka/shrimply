use super::active_project_path;
use super::history_revision;
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};
thread_local! {
    pub(super) static PROVISIONAL_EDIT: Cell<bool> = const { Cell::new(false) };
    static PROVISIONAL_GESTURE: RefCell<Weak<ProvisionalGesture>> = const { RefCell::new(Weak::new()) };
}

/// Owns an in-progress gesture whose preview has not been committed to history.
pub struct ProvisionalGesture {
    path: std::path::PathBuf,
    revision: u64,
}

impl ProvisionalGesture {
    pub fn is_current(&self) -> bool {
        if self.path != active_project_path() {
            return false;
        }
        self.revision == history_revision()
    }
}

pub fn provisional_gesture_active() -> bool {
    PROVISIONAL_GESTURE.with_borrow(|gesture| {
        gesture
            .upgrade()
            .is_some_and(|gesture| gesture.is_current())
    })
}

pub fn begin_provisional_gesture() -> Option<Rc<ProvisionalGesture>> {
    if provisional_gesture_active() {
        return None;
    }
    let gesture = Rc::new(ProvisionalGesture {
        path: active_project_path(),
        revision: history_revision(),
    });
    PROVISIONAL_GESTURE.replace(Rc::downgrade(&gesture));
    Some(gesture)
}

/// Preview a synchronous inspector mutation without advancing autosave or history.
/// Saved external/API writes deliberately do not participate in this scope.
pub fn with_provisional_edit<R>(edit: impl FnOnce() -> R) -> R {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            PROVISIONAL_EDIT.set(self.0);
        }
    }
    let previous = PROVISIONAL_EDIT.replace(true);
    let _restore = Restore(previous);
    edit()
}
