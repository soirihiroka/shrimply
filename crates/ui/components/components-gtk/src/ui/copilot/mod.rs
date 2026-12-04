mod session;

use session::Session;
pub use session::{account_button, completion_toggle};

use adw::prelude::*;
use gtk::glib;
use serde_json::{Value, json};
use shrimply_code_editor_ffi::Editor;
use shrimply_components_core::copilot::Expression;
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    time::Duration,
};

const DEBOUNCE: Duration = Duration::from_millis(300);
const COMPLETION_TIMEOUT: Duration = Duration::from_secs(8);
const MAX_EXPRESSION_BYTES: usize = 16 * 1024;

thread_local! {
    static NEXT_VIEW: Cell<u64> = const { Cell::new(0) };
}

#[derive(Clone)]
pub struct Context {
    reference: Rc<dyn Fn(&str) -> String>,
    accepts: Rc<dyn Fn(&str) -> bool>,
}

impl Context {
    pub fn new(
        reference: impl Fn(&str) -> String + 'static,
        accepts: impl Fn(&str) -> bool + 'static,
    ) -> Self {
        Self {
            reference: Rc::new(reference),
            accepts: Rc::new(accepts),
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) struct Snapshot {
    revision: u64,
    caret: usize,
}

impl Snapshot {
    pub(super) fn capture(editor: &Editor) -> Option<Self> {
        let caret = editor.caret_byte();
        let after = &editor.source()[caret..];
        (editor.focused()
            && editor.selection_utf16().is_empty()
            && editor.composition_utf16().is_none()
            && editor.source().len() <= MAX_EXPRESSION_BYTES
            && (after.is_empty() || after.starts_with(['\r', '\n'])))
        .then(|| Self {
            revision: editor.revision(),
            caret,
        })
    }
}

struct Preview {
    session: Weak<Session>,
    snapshot: Snapshot,
    text: String,
    item: Value,
    shown: bool,
}

pub(super) struct Inline {
    view: u64,
    context: Context,
    timer: Cell<Option<glib::SourceId>>,
    pending: RefCell<Option<(Weak<Session>, u64)>>,
    preview: RefCell<Option<Preview>>,
    doc_version: Cell<i64>,
}

impl Inline {
    pub(super) fn new(context: Context) -> Rc<Self> {
        Rc::new(Self {
            view: NEXT_VIEW.with(|next| next.replace(next.get() + 1)),
            context,
            timer: Cell::new(None),
            pending: RefCell::new(None),
            preview: RefCell::new(None),
            doc_version: Cell::new(0),
        })
    }

    pub(super) fn model_updated(
        self: &Rc<Self>,
        area: &gtk::GLArea,
        model: &Rc<RefCell<Editor>>,
        before: Option<Snapshot>,
        after: Option<Snapshot>,
    ) {
        if before == after {
            return;
        }
        if after.is_none() {
            self.close();
        } else if after.map(|snapshot| snapshot.revision)
            == before.map(|snapshot| snapshot.revision)
        {
            self.dismiss();
        } else {
            self.schedule(area, model, false);
        }
    }

    pub(super) fn schedule(
        self: &Rc<Self>,
        area: &gtk::GLArea,
        model: &Rc<RefCell<Editor>>,
        manual: bool,
    ) -> bool {
        if Session::active().is_none() || Snapshot::capture(&model.borrow()).is_none() {
            return false;
        }
        self.dismiss();
        let area = area.downgrade();
        let model = Rc::downgrade(model);
        let weak = Rc::downgrade(self);
        let timer = glib::timeout_add_local_once(
            if manual { Duration::ZERO } else { DEBOUNCE },
            move || {
                let Some(inline) = weak.upgrade() else {
                    return;
                };
                inline.timer.take();
                let Some(area) = area.upgrade().filter(WidgetExt::has_focus) else {
                    return;
                };
                let (Some(model), Some(session)) = (model.upgrade(), Session::active()) else {
                    return;
                };
                let editor = model.borrow();
                let Some(snapshot) = Snapshot::capture(&editor) else {
                    return;
                };
                let source = editor.source();
                let version = inline.doc_version.get() + 1;
                inline.doc_version.set(version);
                let Some(expression) = Expression::new(
                    (inline.context.reference)(source),
                    source,
                    snapshot.caret,
                    version,
                ) else {
                    return;
                };
                let Some(document) = session.sync(&inline, &area, &expression) else {
                    return;
                };
                let area = area.downgrade();
                let model = Rc::downgrade(&model);
                let id = session.request(
                    "textDocument/inlineCompletion",
                    json!({
                        "textDocument": document, "position": expression.position(),
                        "context": {"triggerKind": if manual { 1 } else { 2 }},
                        "formattingOptions": {"tabSize":4, "insertSpaces":true}
                    }),
                    COMPLETION_TIMEOUT,
                    move |session, result| {
                        let Some(inline) = weak.upgrade() else {
                            return;
                        };
                        inline.pending.take();
                        let (Ok(result), Some(model), Some(area)) =
                            (result, model.upgrade(), area.upgrade())
                        else {
                            return;
                        };
                        if !session.suggestions_enabled()
                            || !area.has_focus()
                            || Snapshot::capture(&model.borrow()) != Some(snapshot)
                        {
                            return;
                        }
                        let items = result.as_array().or_else(|| result["items"].as_array());
                        if let Some((item, insertion)) =
                            items.into_iter().flatten().find_map(|item| {
                                let insertion = expression.insertion(item)?;
                                (inline.context.accepts)(&insertion.source)
                                    .then_some((item, insertion))
                            })
                        {
                            inline.preview.replace(Some(Preview {
                                session: Rc::downgrade(session),
                                snapshot,
                                text: insertion.text,
                                item: item.clone(),
                                shown: false,
                            }));
                            area.queue_render();
                        }
                    },
                );
                if let Some(id) = id {
                    inline.pending.replace(Some((Rc::downgrade(&session), id)));
                }
            },
        );
        self.timer.set(Some(timer));
        true
    }

    pub(super) fn ghost(&self, area: &gtk::GLArea, editor: &mut Editor) -> Option<String> {
        let mut state = self.preview.borrow_mut();
        let preview = state.as_mut()?;
        let session = preview
            .session
            .upgrade()
            .filter(|session| session.suggestions_enabled())?;
        if !area.has_focus()
            || editor.completion().is_some()
            || Snapshot::capture(editor) != Some(preview.snapshot)
            || !editor.inline_visible(&preview.text)
        {
            return None;
        }
        if !preview.shown {
            session.notify(
                "textDocument/didShowCompletion",
                json!({"item":preview.item}),
            );
            preview.shown = true;
        }
        Some(preview.text.clone())
    }

    pub(super) fn accept(&self, editor: &mut Editor) -> bool {
        if editor.completion().is_some() {
            return false;
        }
        let Some(preview) = self.preview.take() else {
            return false;
        };
        let Some(session) = preview
            .session
            .upgrade()
            .filter(|session| session.suggestions_enabled())
        else {
            return false;
        };
        if !preview.shown
            || Snapshot::capture(editor) != Some(preview.snapshot)
            || !editor.inline_visible(&preview.text)
        {
            return false;
        }
        editor.replace_utf16(None, &preview.text);
        let command = &preview.item["command"];
        if command["command"] == "github.copilot.didAcceptCompletionItem" {
            session.request(
                "workspace/executeCommand",
                command.clone(),
                COMPLETION_TIMEOUT,
                |_, _| {},
            );
        }
        true
    }

    pub(super) fn dismiss(&self) -> bool {
        let timer = self.timer.take();
        let pending = self.pending.take();
        let preview = self.preview.take();
        let existed = timer.is_some() || pending.is_some() || preview.is_some();
        if let Some(timer) = timer {
            timer.remove();
        }
        if let Some((session, id)) = pending
            && let Some(session) = session.upgrade()
        {
            session.cancel(id);
        }
        existed
    }

    pub(super) fn close(&self) {
        if !Session::active().is_some_and(|session| session.close_document(Some(self.view))) {
            self.dismiss();
        }
    }
}

impl Drop for Inline {
    fn drop(&mut self) {
        // GTK can drop its view state during thread-local teardown.
        self.dismiss();
    }
}
