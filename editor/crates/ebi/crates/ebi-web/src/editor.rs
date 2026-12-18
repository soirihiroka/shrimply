use crate::js_err;
use ebi_core::code::Language;
use ebi_editor::{surface::Editor, web};
use ebi_lang::source::is_source_extension;
use js_sys::Array;
use nori_input::{PointerEvent, ScrollUnit};
use std::path::Path;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct CodeEditor(pub(super) Editor);

#[wasm_bindgen]
impl CodeEditor {
    #[wasm_bindgen(constructor)]
    pub fn new(source: String, path: Option<String>) -> Self {
        let editor = match path.as_deref() {
            None => Editor::script(source),
            Some(path)
                if Path::new(path)
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(is_source_extension) =>
            {
                Editor::script(source)
            }
            Some(path) => match Language::detect(path) {
                Language::Ebi | Language::Auto => Editor::script(source),
                language => Editor::external(source, language),
            },
        };
        Self(editor)
    }

    #[wasm_bindgen(getter)]
    pub fn source(&self) -> String {
        self.0.source().to_owned()
    }

    pub fn input_text(&self) -> String {
        self.0.input_text().to_owned()
    }

    pub fn input_bounds(&mut self, start: usize, end: usize) -> Vec<f32> {
        let mut cells = Vec::new();
        let mut rect = self.0.input_rect(start);
        for offset in start..end {
            let next = self.0.input_rect(offset + 1);
            cells.extend([
                rect.left(),
                rect.top(),
                (next.left() - rect.left()).max(1.),
                rect.height(),
            ]);
            rect = next;
        }
        cells
    }

    pub fn focus(&mut self, focused: bool) {
        self.0.focus(focused);
    }

    pub fn selection(&self) -> Vec<u32> {
        vec![self.0.anchor_utf16() as u32, self.0.caret_utf16() as u32]
    }

    pub fn pointer(&mut self, kind: &str, json: &str) -> Result<bool, JsError> {
        let input = web::pointer(json).map_err(js_err)?.input;
        Ok(self.0.pointer_event(match kind {
            "pointerdown" => PointerEvent::Begin(input),
            "pointermove" => PointerEvent::Hover(input),
            "pointerup" => PointerEvent::End(input),
            "pointerleave" => PointerEvent::Leave,
            "pointercancel" => PointerEvent::Cancel,
            _ => return Err(JsError::new("Unknown editor pointer event")),
        }))
    }

    pub fn scroll(&mut self, x: f32, y: f32) -> bool {
        self.0.pointer_event(PointerEvent::Scroll {
            input: Default::default(),
            delta: [x, y].into(),
            unit: ScrollUnit::Pixel,
        })
    }

    pub fn text_cursor(&mut self, x: f32, y: f32) -> bool {
        self.0.text_cursor([x, y].into())
    }

    pub fn clipboard(&mut self, event: web_sys::ClipboardEvent) {
        let Some(data) = event.clipboard_data() else {
            return;
        };
        event.prevent_default();
        let kind = event.type_();
        if kind == "paste" {
            if let Ok(text) = data.get_data("text/plain")
                && !text.is_empty()
            {
                self.0.insert(&text);
            }
        } else {
            let text = self.0.selected_text();
            if !text.is_empty() && data.set_data("text/plain", text).is_ok() && kind == "cut" {
                self.0.insert("");
            }
        }
    }

    pub fn hover(&mut self, x: f32, y: f32) -> JsValue {
        let Some(offset) = self.0.glyph_at(x, y) else {
            return JsValue::NULL;
        };
        let Some(hover) = self.0.hover_display_utf16(offset) else {
            return JsValue::NULL;
        };
        let signature = hover.signature.as_deref().map_or_else(Array::new, |text| {
            super::highlight_runs(text, &ebi_lang::parser::signature_highlights(text))
        });
        let diagnostic = hover.diagnostic.map_or(JsValue::NULL, |mark| {
            crate::js_pair(&mark.message, mark.severity.as_str()).into()
        });
        Array::of4(
            &signature,
            &JsValue::from_str(hover.documentation),
            &diagnostic,
            &JsValue::from_str(&hover.text()),
        )
        .into()
    }

    pub fn set_preview_error(&mut self, json: &str) -> Result<(), JsError> {
        self.0
            .set_preview_error(serde_json::from_str(json).map_err(js_err)?);
        Ok(())
    }

    pub fn replace(&mut self, start: usize, end: usize, text: &str, typing: bool) {
        if typing {
            self.0.select_utf16(start, end);
            self.0.type_text(text);
        } else {
            self.0
                .replace_utf16(Some(start.min(end)..start.max(end)), text);
        }
    }

    pub fn compose(&mut self, start: usize, end: usize, text: &str, anchor: usize, caret: usize) {
        self.0.compose_utf16(
            Some(start..end),
            text,
            anchor.saturating_sub(start)..caret.saturating_sub(start),
        );
    }

    pub fn commit_composition(&mut self) {
        self.0.commit_composition();
    }

    pub fn command(&mut self, action: &str, extend: bool, by_word: bool) -> bool {
        web::command(action).is_some_and(|cmd| self.0.command(cmd, extend, by_word))
    }

    pub fn shortcut(&mut self, json: &str) -> Result<bool, JsError> {
        let input = web::key(json).map_err(js_err)?;
        Ok(self.0.editing_shortcut(input) || self.0.shortcut(input))
    }
}
