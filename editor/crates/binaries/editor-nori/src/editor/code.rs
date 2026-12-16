//! Keep undo, selection and scroll with the script when the inspector changes tabs.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod copilot;

use crate::{app::Action, view::Ui};
#[cfg(not(target_arch = "wasm32"))]
use copilot::Inline;
use ebi_editor::surface::Editor;
use nori_ui::{
    Button, Component, ResolvedTheme, Role, ScrollAxes, canvas::Affine2, text_entry::CursorTimer,
};
use shrimply_components_nori::Rect;
use shrimply_inspector_core::{
    InspectorController, InspectorDocument, InspectorTarget, video::ebi_inspection::Source,
};
use std::{
    collections::HashMap,
    path::PathBuf,
    rc::{Rc, Weak},
    sync::Arc,
    time::Duration,
};
use web_time::Instant;

pub(crate) struct CodeField {
    pub editor: Editor,
    #[cfg(not(target_arch = "wasm32"))]
    pub inline: Option<copilot::Inline>,
    pub to_local: Affine2,
    pub caret: Rect,
    pub axes: Option<ScrollAxes>,
    blink: CursorTimer,
}

impl CodeField {
    pub(crate) fn new(
        editor: Editor,
        #[cfg(not(target_arch = "wasm32"))] inline: Option<copilot::Inline>,
    ) -> Self {
        Self {
            editor,
            #[cfg(not(target_arch = "wasm32"))]
            inline,
            to_local: Affine2::IDENTITY,
            caret: Rect::default(),
            axes: None,
            blink: CursorTimer::default(),
        }
    }

    pub(crate) fn focus(&mut self, focus: bool) -> bool {
        if self.editor.focused() == focus {
            return false;
        }
        if !focus {
            self.editor.cancel_composition();
        }
        self.editor.focus(focus);
        self.blink.restart();
        true
    }

    pub(crate) fn changed(&mut self) -> bool {
        self.blink.restart();
        self.editor.changed()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn poll(&mut self) -> bool {
        self.inline
            .as_mut()
            .is_some_and(|inline| inline.tick(&self.editor))
    }

    pub(crate) fn component(&mut self, id: CodeId) -> impl Component<Action, ResolvedTheme> + '_ {
        move |ui: &mut Ui<'_>, bounds: Rect| {
            let label = match id {
                CodeId::Script => "Ebi source",
                CodeId::Expression(_) => "Expression",
            };
            if bounds.height() <= 0. || bounds.width() <= 0. {
                return;
            }
            self.to_local =
                Affine2::from_translation(-bounds.min) * ui.surface_transform().inverse();
            ui.register_control(
                Action::Code(id),
                label,
                bounds,
                Default::default(),
                Role::MultilineTextInput,
            );
            let editor = &mut self.editor;
            editor.themed_viewport(bounds.width(), bounds.height(), ui.theme.colors);
            let visible = editor.focused()
                && ui.controls.window_active
                && editor.composition_utf16().is_none()
                && editor.selected_text().is_empty();
            let (alpha, deadline) = self.blink.alpha(visible, ui.controls.cursor_blink);
            if let Some(at) = deadline {
                ui.controls.redraw_at(at);
            }
            #[cfg(not(target_arch = "wasm32"))]
            let ghost = self.inline.as_mut().and_then(|inline| inline.ghost(editor));
            #[cfg(target_arch = "wasm32")]
            let ghost = None;
            let canvas = ui.painter.canvas();
            canvas.save();
            canvas.translate(bounds.min);
            let result = editor.draw(canvas, ghost, alpha);
            canvas.restore();
            match result {
                Ok(animating) => ui.controls.animating |= animating,
                Err(error) => ui.label(bounds, &error, 13.),
            }
            self.caret = ui.surface_bounds(editor.caret_rect().translated(bounds.min));
            let (viewport, content) = editor.scroll_extents();
            self.axes = ScrollAxes::overflow(content.into(), viewport.into());
        }
    }
}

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
                        Some(Inline::new(None)),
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
        ui.draw(draft.view.component(CodeId::Script), bounds);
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
        self.error = controller
            .save_ebi_source(
                &self.target,
                &self.source,
                &mut self.original,
                self.view.editor.source(),
            )
            .err();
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
