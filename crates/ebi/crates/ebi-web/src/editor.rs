use ebi_editor::{Command, EditorBuffer};
use std::time::Duration;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct CodeEditor(EditorBuffer);

#[wasm_bindgen]
impl CodeEditor {
    #[wasm_bindgen(constructor)]
    pub fn new(source: String) -> Self {
        Self(EditorBuffer::new(source, Vec::new()))
    }

    #[wasm_bindgen(getter)]
    pub fn source(&self) -> String {
        self.0.source().to_owned()
    }

    pub fn highlights(&mut self) -> js_sys::Array {
        let (source, highlights) = self.0.highlighted_source();
        super::highlight_runs(source, highlights)
    }

    pub fn focus(&mut self, focused: bool) {
        self.0.focus(focused);
    }

    pub fn selection(&self) -> Vec<u32> {
        vec![self.0.anchor_utf16() as u32, self.0.caret_utf16() as u32]
    }

    pub fn move_caret(&mut self, offset: usize, extend: bool) {
        self.0.move_utf16(offset, extend);
    }

    pub fn pointer_press(&mut self, event: web_sys::PointerEvent, offset: usize) {
        if let Ok(time) = Duration::try_from_secs_f64(event.time_stamp() / 1000.) {
            self.0.pointer_press(
                offset,
                [event.client_x() as f32, event.client_y() as f32],
                time,
                event.shift_key(),
            );
        }
    }

    pub fn pointer_drag(&mut self, event: web_sys::PointerEvent, offset: usize) {
        self.0
            .pointer_drag(offset, [event.client_x() as f32, event.client_y() as f32]);
    }

    pub fn clipboard(&mut self, event: web_sys::ClipboardEvent) {
        let Some(data) = event.clipboard_data() else {
            return;
        };
        event.prevent_default();
        let kind = event.type_();
        if kind == "paste" {
            if let Ok(text) = data.get_data("text/plain") {
                self.0.paste_clipboard(&text);
            }
        } else {
            let _ = self
                .0
                .write_clipboard(kind == "cut", |text| data.set_data("text/plain", text));
        }
    }

    pub fn hover(&mut self, offset: usize) -> Vec<String> {
        self.0
            .hover_utf16(offset)
            .map_or_else(Vec::new, |(signature, description)| {
                vec![signature, description.to_owned()]
            })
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

    pub fn command(
        &mut self,
        action: &str,
        extend: bool,
        by_word: bool,
        vertical: Option<usize>,
    ) -> bool {
        Command::from_action(action)
            .is_some_and(|command| self.0.command(command, extend, by_word, vertical))
    }

    pub fn completions(&self) -> js_sys::Array {
        let result = js_sys::Array::new();
        if let Some((items, selected)) = self.0.completion() {
            result.push(&JsValue::from_f64(selected as f64));
            for item in items {
                result.push(&js_sys::Array::of2(
                    &JsValue::from_str(&item.name),
                    &JsValue::from_str(item.kind.label()),
                ));
            }
        }
        result
    }

    pub fn accept_completion(&mut self, index: usize) {
        self.0.accept_completion(index);
    }
}
