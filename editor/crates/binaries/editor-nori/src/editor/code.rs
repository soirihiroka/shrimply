//! Keep undo, selection and scroll with the script when the inspector changes tabs.
use crate::{app::Action, view::Ui};
use nori_ui::Button;
use shrimply_code_editor_ffi::Editor;
use shrimply_code_editor_ffi::nori::CodeField;
use shrimply_components_nori::Rect;
use shrimply_inspector_core::{
    InspectorController, InspectorTarget, video::ebi_inspection::Source,
};
use shrimply_inspector_ffi::InspectorDocument;
use std::{
    collections::HashMap,
    path::PathBuf,
    rc::{Rc, Weak},
    sync::Arc,
    time::Duration,
};

const AUTOSAVE: Duration = Duration::from_millis(750);

#[derive(Default)]
pub struct Scripts {
    mounted: Option<Weak<InspectorDocument>>,
    drafts: HashMap<PathBuf, Draft>,
    active: Option<PathBuf>,
    read_error: Option<String>,
}

pub struct Draft {
    target: InspectorTarget,
    source: Source,
    external_revision: Option<(u64, Option<usize>)>,
    original: Arc<str>,
    pub view: CodeField,
    save_at: Option<Instant>,
    error: Option<String>,
}

impl Scripts {
    pub fn current(&self) -> Option<&Draft> {
        self.drafts.get(self.active.as_ref()?)
    }

    pub fn current_mut(&mut self) -> Option<&mut Draft> {
        self.drafts.get_mut(self.active.as_ref()?)
    }

    pub fn mount(
        &mut self,
        controller: &InspectorController,
        document: Option<&Rc<InspectorDocument>>,
    ) -> bool {
        let mounted = document.map(Rc::downgrade);
        if matches!((&mounted, &self.mounted), (None, None))
            || matches!((&mounted,&self.mounted),(Some(a),Some(b)) if Weak::ptr_eq(a,b))
        {
            return false;
        }
        self.mounted = mounted;
        self.read_error = None;
        let next = document.and_then(|doc| Some((&doc.target, &doc.ebi.as_ref()?.source)));
        if let Some(draft) = self.current_mut()
            && next.is_none_or(|(target, source)| {
                *target != draft.target || source.path() != draft.source.path()
            })
        {
            draft.view.focus(false);
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(inline) = &mut draft.view.inline {
                inline.close();
            }
            draft.save(controller);
        }
        let Some((target, source)) = next else {
            self.active = None;
            return true;
        };
        let revision = source.external_revision();
        if let Some(draft) = self.current()
            && draft.target == *target
            && draft.source == *source
            && draft.external_revision == revision
            && draft.error.is_none()
        {
            return false;
        }
        let path = source.path().to_owned();
        self.active = None;
        let loaded = controller.read_ebi_source(source);
        let draft = match self.drafts.entry(path.clone()) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let Ok(text) = &loaded else {
                    self.read_error = loaded.err();
                    return true;
                };
                entry.insert(Draft {
                    target: target.clone(),
                    source: source.clone(),
                    external_revision: revision,
                    original: text.clone(),
                    view: CodeField::new(
                        Editor::script(text.to_string()),
                        #[cfg(not(target_arch = "wasm32"))]
                        Some(Inline::script()),
                    ),
                    save_at: None,
                    error: None,
                })
            }
        };
        draft.external_revision = revision;
        draft.target = target.clone();
        draft.source = source.clone();
        match loaded {
            Ok(text) if draft.view.editor.source() == draft.original.as_ref() => draft.reload(text),
            Err(error) => draft.error = Some(error),
            _ => {}
        }
        self.active = Some(path);
        true
    }

    pub fn close(&mut self, controller: &InspectorController) -> Result<(), (PathBuf, String)> {
        for draft in self.drafts.values_mut() {
            draft.view.focus(false);
            draft.save(controller);
            if let Some(error) = &draft.error {
                return Err((draft.source.path().to_owned(), error.clone()));
            }
        }
        Ok(())
    }

    pub fn recover(
        &mut self,
        path: &std::path::Path,
        discard: bool,
    ) -> Result<Option<String>, String> {
        let draft = self
            .drafts
            .get(path)
            .filter(|draft| draft.error.is_some())
            .ok_or("Draft has changed")?;
        if discard {
            self.drafts.remove(path);
            self.mounted = None;
            Ok(None)
        } else {
            Ok(Some(draft.view.editor.source().to_owned()))
        }
    }

    pub fn draw(&mut self, ui: &mut Ui<'_>, mut bounds: Rect) {
        if let Some(error) = &self.read_error {
            ui.label(bounds, error, 13.);
            return;
        }
        let Some(draft) = self.current_mut() else {
            return;
        };
        if let Some(error) = &draft.error {
            let row = Rect::from_xywh(bounds.left(), bounds.top(), bounds.width(), 34.);
            ui.label(row, error, 13.);
            ui.draw(
                Button::new("Discard draft", Action::DiscardScript),
                row.translated(panko::vec2(0., 36.)),
            );
            bounds.min.y += 76.;
        }
        draft
            .view
            .show(ui, bounds, Action::Code(CodeId::Script), "Ebi source");
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum CodeId {
    Script,
    Expression(usize),
}

impl Draft {
    fn reload(&mut self, text: Arc<str>) {
        if self.view.editor.source() != text.as_ref() {
            self.view.focus(false);
            self.view.editor.synchronize(text.to_string());
        }
        self.original = text;
        self.error = None;
        self.save_at = None;
    }

    pub fn discard(&mut self, controller: &InspectorController) -> Result<(), String> {
        let text = controller.read_ebi_source(&self.source)?;
        self.reload(text);
        Ok(())
    }

    pub fn edited(&mut self) {
        if self.view.changed() {
            self.save_at = Some(Instant::now() + AUTOSAVE);
        }
    }

    pub fn save(&mut self, controller: &InspectorController) {
        if self.view.editor.composition_utf16().is_some() {
            return;
        }
        self.save_at = None;
        let text = self.view.editor.source();
        if text == self.original.as_ref() {
            self.error = None;
            return;
        }
        self.error = controller
            .save_ebi_source(&self.target, &self.source, &self.original, text)
            .err();
        if self.error.is_none() {
            self.original = Arc::from(text);
        }
    }

    pub fn poll(&mut self, controller: &InspectorController) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        let mut changed = self.view.poll();
        #[cfg(target_arch = "wasm32")]
        let mut changed = false;
        if self.save_at.is_some_and(|at| Instant::now() >= at)
            && self.view.editor.composition_utf16().is_none()
        {
            self.save(controller);
            changed = true;
        }
        changed
    }
}

use web_time::Instant;

#[cfg(not(target_arch = "wasm32"))]
use shrimply_code_editor_ffi::copilot::Inline;
