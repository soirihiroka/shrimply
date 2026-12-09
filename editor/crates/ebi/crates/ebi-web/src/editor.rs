use ebi_editor::{Command, EditorBuffer, KeyInput, Pointer, PointerMove};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct CodeEditor(EditorBuffer);

#[wasm_bindgen]
impl CodeEditor {
    #[wasm_bindgen(constructor)]
    pub fn new(source: String) -> Self {
        Self(EditorBuffer::script(source))
    }

    #[wasm_bindgen(getter)]
    pub fn source(&self) -> String {
        self.0.source().to_owned()
    }

    pub fn highlights(&mut self) -> js_sys::Array {
        let display = self.0.display();
        super::highlight_runs(&display.text, &display.highlights)
    }

    pub fn display_offset(&mut self, offset: usize, after: bool) -> usize {
        self.0.display().offset(offset, after)
    }

    pub fn source_offset(&mut self, offset: usize) -> usize {
        self.0.display().source_offset(offset)
    }

    pub fn gutter_lines(&mut self) -> Result<String, JsError> {
        serde_json::to_string(self.0.gutter_lines()).map_err(json_error)
    }

    pub fn toggle_fold_at_line(&mut self, number: usize) -> bool {
        self.0.toggle_fold_at_line(number)
    }

    pub fn selection_drag_delta(
        &self,
        point: &[f32],
        viewport: &[f32],
        milliseconds: f64,
    ) -> Vec<f32> {
        let (Ok(point), Ok(viewport), Ok(elapsed)) = (
            point.try_into(),
            viewport.try_into(),
            std::time::Duration::try_from_secs_f64(milliseconds / 1000.),
        ) else {
            return vec![0.; 2];
        };
        ebi_core::math::scroll::selection_drag_delta(point, viewport, elapsed).to_vec()
    }

    pub fn inlay_color(&self, dark: bool) -> String {
        let [r, g, b] = ebi_editor::DisplayText::inlay_color(dark);
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    pub fn diagnostics(&mut self) -> js_sys::Array {
        use ebi_lang::LintSeverity;
        self.0
            .presentation()
            .2
            .map(|mark| {
                js_sys::Array::of3(
                    &JsValue::from_f64(mark.range.start as f64),
                    &JsValue::from_f64(mark.range.end as f64),
                    &JsValue::from_str(match mark.severity {
                        LintSeverity::Error => "error",
                        LintSeverity::Warning => "warning",
                        LintSeverity::Unused => "unused",
                    }),
                )
            })
            .collect()
    }

    pub fn caret_highlights(&mut self) -> Result<String, JsError> {
        serde_json::to_string(&self.0.caret_highlights()).map_err(json_error)
    }

    #[wasm_bindgen(getter)]
    pub fn word_wrap(&self) -> bool {
        self.0.word_wrap()
    }

    pub fn visual_line_ends(
        &mut self,
        width: f64,
        measure: &js_sys::Function,
    ) -> Result<Vec<u32>, JsValue> {
        self.0
            .display_line_ends(width, |grapheme| {
                measure
                    .call1(&JsValue::UNDEFINED, &JsValue::from_str(grapheme))?
                    .as_f64()
                    .filter(|width| width.is_finite() && *width >= 0.0)
                    .ok_or_else(|| JsValue::from_str("Invalid editor glyph width"))
            })
            .map(|ends| ends.into_iter().map(|end| end as u32).collect())
    }

    pub fn scrollbars(&self, json: &str) -> Result<String, JsError> {
        use ebi_core::{Overflow, math::scroll};

        let ([width, height], range, offset): ([f64; 2], [f64; 2], [f64; 2]) =
            serde_json::from_str(json).map_err(json_error)?;
        let pt = scroll::CSS_PIXEL_PT;
        let bars = scroll::bars(
            [0., 0., width * pt, height * pt],
            range.map(|px| px * pt),
            offset.map(|px| px * pt),
            [Overflow::Auto; 2],
        );
        let tracks: Vec<_> = bars
            .into_iter()
            .map(|bar| {
                let axis = bar.axis;
                let track = bar.track[axis];
                (
                    axis,
                    track / pt,
                    (bar.track[axis + 2] - track) / pt,
                    (bar.thumb[axis] - track) / pt,
                    (bar.thumb[axis + 2] - bar.thumb[axis]) / pt,
                )
            })
            .collect();
        serde_json::to_string(&tracks).map_err(json_error)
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

    pub fn pointer_down(&mut self, json: &str) -> Result<bool, JsError> {
        Ok(self.0.pointer_down(decode_pointer(json)?))
    }

    pub fn pointer_move(&mut self, json: &str) -> Result<bool, JsError> {
        Ok(matches!(
            self.0.pointer_move(decode_pointer(json)?),
            PointerMove::Selection
        ))
    }

    pub fn pointer_up(&mut self, json: &str) -> Result<bool, JsError> {
        Ok(self.0.pointer_up(decode_pointer(json)?))
    }

    pub fn pointer_is_tap(&self, json: &str) -> Result<bool, JsError> {
        Ok(self.0.pointer_is_tap(decode_pointer(json)?))
    }

    pub fn pointer_cancel(&mut self, json: &str) -> Result<(), JsError> {
        self.0.pointer_cancel(decode_pointer(json)?);
        Ok(())
    }

    pub fn pointer_long_press(&mut self, json: &str) -> Result<bool, JsError> {
        Ok(self.0.pointer_long_press(decode_pointer(json)?))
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

    #[wasm_bindgen(getter)]
    pub fn revision(&self) -> u64 {
        self.0.revision()
    }

    pub fn definition_link(&mut self, offset: usize) -> Option<Vec<u32>> {
        let range = self.0.definition_link(offset)?;
        Some(vec![range.start as u32, range.end as u32])
    }

    pub fn hover(&mut self, offset: usize) -> JsValue {
        let Some(hover) = self.0.hover_display_utf16(offset) else {
            return JsValue::NULL;
        };
        let signature = hover
            .signature
            .as_deref()
            .map_or_else(js_sys::Array::new, |text| {
                super::highlight_runs(text, &ebi_lang::parser::signature_highlights(text))
            });
        let diagnostic = hover.diagnostic.map_or(JsValue::NULL, |mark| {
            let severity = match mark.severity {
                ebi_lang::LintSeverity::Error => "error",
                ebi_lang::LintSeverity::Warning => "warning",
                ebi_lang::LintSeverity::Unused => "unused",
            };
            js_sys::Array::of2(
                &JsValue::from_str(&mark.message),
                &JsValue::from_str(severity),
            )
            .into()
        });
        js_sys::Array::of4(
            &signature,
            &JsValue::from_str(hover.documentation),
            &diagnostic,
            &JsValue::from_str(&hover.text()),
        )
        .into()
    }

    pub fn set_preview_error(&mut self, json: &str) -> Result<(), JsError> {
        self.0
            .set_preview_error(serde_json::from_str(json).map_err(json_error)?);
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

    pub fn shortcut(&mut self, json: &str) -> Result<bool, JsError> {
        let input: KeyInput = serde_json::from_str(json).map_err(json_error)?;
        Ok(self.0.shortcut(&input))
    }

    pub fn find_action(&mut self, json: &str) -> Result<String, JsError> {
        let action = serde_json::from_str(json).map_err(json_error)?;
        serde_json::to_string(&self.0.find_action(action)).map_err(json_error)
    }

    pub fn find_panel(&self, width: f64) -> Result<String, JsError> {
        if !self.0.find_visible() {
            return Ok("null".into());
        }
        let state = self.0.find_state();
        let controls = self
            .0
            .find_panel(width)
            .into_iter()
            .map(|(kind, bounds)| {
                serde_json::json!({
                    "kind": kind, "bounds": bounds, "label": kind.label(), "symbol": kind.symbol(),
                    "pressed": kind.pressed(&state), "enabled": kind.enabled(&state),
                })
            })
            .collect::<Vec<_>>();
        serde_json::to_string(&serde_json::json!({
            "height": EditorBuffer::FIND_PANEL_HEIGHT, "controls": controls, "state": state,
        }))
        .map_err(json_error)
    }

    pub fn find_marks(&self, start: usize, end: usize) -> Vec<u32> {
        self.0
            .find_marks(start..end)
            .flat_map(|(range, active)| [range.start as u32, range.end as u32, u32::from(active)])
            .collect()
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

fn decode_pointer(json: &str) -> Result<Pointer, JsError> {
    Pointer::from_json(json).map_err(json_error)
}

fn json_error(error: serde_json::Error) -> JsError {
    JsError::new(&error.to_string())
}
