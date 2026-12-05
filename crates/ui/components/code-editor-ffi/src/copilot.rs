//! Ebi inline suggestions shared by native editor widgets.
use crate::{Editor, InlineSnapshot};
use serde_json::Value;
use shrimply_components_core::copilot::{
    Expression,
    client::{close_editor, with_client},
};
pub use shrimply_project_evaluation::PropertyExpression;
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

const DEBOUNCE: Duration = Duration::from_millis(300);
static NEXT_VIEW: AtomicU64 = AtomicU64::new(0);

struct Preview {
    snapshot: InlineSnapshot,
    text: String,
    item: Value,
    shown: bool,
}

pub struct Inline {
    view: u64,
    context: PropertyExpression,
    generation: u64,
    version: i64,
    observed: Option<InlineSnapshot>,
    queued: Option<(Instant, bool)>,
    sent: Option<InlineSnapshot>,
    preview: Option<Preview>,
}

impl Inline {
    pub fn new(context: PropertyExpression) -> Self {
        Self {
            view: NEXT_VIEW.fetch_add(1, Ordering::Relaxed),
            context,
            generation: 0,
            version: 0,
            observed: None,
            queued: None,
            sent: None,
            preview: None,
        }
    }

    pub fn tick(&mut self, editor: &Editor) -> bool {
        let (enabled, generation) = with_client(|client| {
            client.poll();
            (client.enabled(), client.generation())
        });
        let mut redraw = false;
        if generation != self.generation {
            self.generation = generation;
            self.observed = None;
            redraw |= self.dismiss();
        }
        if !enabled {
            self.observed = None;
            return self.dismiss() || redraw;
        }
        let snapshot = InlineSnapshot::capture(editor);
        if self.observed != snapshot {
            let previous = std::mem::replace(&mut self.observed, snapshot);
            redraw |= self.dismiss();
            if snapshot.is_none() {
                close_editor(self.view);
            } else if previous.map(|value| value.revision) != snapshot.map(|value| value.revision) {
                self.queued = Some((Instant::now() + DEBOUNCE, false));
            }
        }
        if self.queued.is_some_and(|(time, _)| time <= Instant::now()) {
            let (_, manual) = self.queued.take().expect("queued Copilot request");
            if let Some(snapshot) = snapshot {
                self.version += 1;
                let source = editor.source();
                if let Some(expression) = Expression::new(
                    self.context.reference(source),
                    source,
                    snapshot.caret,
                    self.version,
                ) {
                    self.sent = Some(snapshot);
                    with_client(|client| client.suggest(self.view, expression, manual));
                }
            }
        }
        if let Some((expression, result)) = with_client(|client| client.take_completion(self.view))
            && let Some(sent) = self.sent.take().filter(|sent| Some(*sent) == snapshot)
        {
            let items = result.as_array().or_else(|| result["items"].as_array());
            if let Some((item, insertion)) = items.into_iter().flatten().find_map(|item| {
                let insertion = expression.insertion(item)?;
                self.context
                    .accepts(&insertion.source)
                    .then_some((item, insertion))
            }) {
                self.preview = Some(Preview {
                    snapshot: sent,
                    text: insertion.text,
                    item: item.clone(),
                    shown: false,
                });
                redraw = true;
            }
        }
        redraw
    }

    pub fn can_request(&self, editor: &Editor) -> bool {
        InlineSnapshot::capture(editor).is_some() && with_client(|client| client.enabled())
    }

    pub fn request(&mut self, editor: &Editor) -> bool {
        self.tick(editor);
        if !self.can_request(editor) {
            return false;
        }
        self.dismiss();
        self.observed = InlineSnapshot::capture(editor);
        self.queued = Some((Instant::now(), true));
        self.tick(editor);
        true
    }

    pub fn ghost(&mut self, editor: &mut Editor) -> Option<&str> {
        let preview = self.preview.as_mut()?;
        if !with_client(|client| client.enabled() && client.generation() == self.generation)
            || editor.completion().is_some()
            || InlineSnapshot::capture(editor) != Some(preview.snapshot)
            || !editor.inline_visible(&preview.text)
        {
            return None;
        }
        if !preview.shown {
            with_client(|client| client.shown(&preview.item));
            preview.shown = true;
        }
        Some(&preview.text)
    }

    pub fn accept(&mut self, editor: &mut Editor) -> bool {
        if !self.preview.as_ref().is_some_and(|preview| preview.shown)
            || self.ghost(editor).is_none()
        {
            return false;
        }
        let preview = self.preview.take().expect("displayed Copilot preview");
        editor.replace_utf16(None, &preview.text);
        with_client(|client| client.accepted(&preview.item));
        true
    }

    pub fn dismiss(&mut self) -> bool {
        let preview = self.preview.take().is_some();
        let queued = self.queued.take().is_some();
        let sent = self.sent.take().is_some();
        if sent {
            with_client(|client| client.cancel_suggestion(Some(self.view)));
        }
        preview || queued || sent
    }

    pub fn close(&mut self) {
        self.dismiss();
        self.observed = None;
        close_editor(self.view);
    }
}

impl Drop for Inline {
    fn drop(&mut self) {
        close_editor(self.view);
    }
}
