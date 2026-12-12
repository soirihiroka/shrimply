//! A browser tab owns one active document. File I/O is explicit in the browser host.
use super::{Project, ProjectSession};
use std::{cell::RefCell, sync::Arc};

thread_local! {
    static SESSION: RefCell<Option<ProjectSession>> = const { RefCell::new(None) };
}

pub fn activate_browser_project(project: &Project) {
    SESSION.set(Some(ProjectSession::new(Arc::new(project.clone()))));
}

fn session<R>(f: impl FnOnce(&mut ProjectSession) -> R) -> R {
    SESSION.with_borrow_mut(|s| f(s.as_mut().expect("no active browser document")))
}

pub fn history_destination(redo: bool) -> Option<Project> {
    session(|s| s.history_destination(redo).map(|p| (**p).clone()))
}

pub fn history_revision() -> u64 {
    session(|s| s.revision())
}
pub fn can_undo() -> bool {
    session(|s| s.history_destination(false).is_some())
}
pub fn can_redo() -> bool {
    session(|s| s.history_destination(true).is_some())
}
pub fn undo(project: &mut Project) -> bool {
    session(|s| s.change_history(project, false))
}
pub fn redo(project: &mut Project) -> bool {
    session(|s| s.change_history(project, true))
}

pub fn commit_edit_checked(project: &Project, message: &str) -> Result<(), String> {
    project
        .validate()
        .map_err(|error| format!("{message}: {error}"))?;
    session(|s| s.commit(Arc::new(project.clone()), None));
    Ok(())
}

pub fn commit_edit(project: &Project, message: &str) -> bool {
    commit_edit_checked(project, message).expect("invalid timeline edit");
    true
}
