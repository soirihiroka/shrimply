use ika::gpu::canvas::Canvas;
use panko::{Affine2, Color, Vec2};
use shrimply_code_editor_ffi::{Command, Editor, KeyInput, Pointer, copilot::Inline};
use shrimply_surface_gl::CanvasPresenter;

#[cxx::bridge(namespace = "shrimply")]
mod ffi {
    struct EditorRange {
        anchor: usize,
        caret: usize,
    }

    struct EditorFrame {
        redraw: bool,
        pending: bool,
    }

    unsafe extern "C++" {
        include!("code_editor.h");
        fn write_editor_clipboard(text: &str);
        fn read_editor_clipboard() -> String;
    }

    extern "Rust" {
        type QtCodeEditor;
        type QtCodeCanvas;
        type QtCodePresenter;
        fn new_code_presenter() -> Box<QtCodePresenter>;
        fn present(self: &mut QtCodePresenter, frame: &QtCodeCanvas) -> bool;
        fn destroy(self: &mut QtCodePresenter);
        fn new_code_editor() -> Box<QtCodeEditor>;
        fn set_source(self: &mut QtCodeEditor, source: &str);
        fn set_names(self: &mut QtCodeEditor, names: &str);
        fn set_copilot_kind(self: &mut QtCodeEditor, kind: &str);
        fn tick_copilot(self: &mut QtCodeEditor) -> bool;
        fn tick(self: &mut QtCodeEditor) -> EditorFrame;
        fn source(self: &QtCodeEditor) -> &str;
        fn input_text(self: &QtCodeEditor) -> &str;
        fn selected_text(self: &QtCodeEditor) -> &str;
        fn copy_to_clipboard(self: &mut QtCodeEditor, cut: bool);
        fn paste_from_clipboard(self: &mut QtCodeEditor);
        fn selection(self: &QtCodeEditor) -> EditorRange;
        fn focus(self: &mut QtCodeEditor, focused: bool);
        fn changed(self: &mut QtCodeEditor) -> bool;
        fn key(self: &mut QtCodeEditor, key: &str, extend: bool, word: bool) -> bool;
        fn shortcut(self: &mut QtCodeEditor, json: &str, probe: bool) -> bool;
        fn pointer_down(self: &mut QtCodeEditor, json: &str);
        fn pointer_move(self: &mut QtCodeEditor, json: &str) -> bool;
        fn pointer_up(self: &mut QtCodeEditor, json: &str) -> bool;
        fn pointer_cancel(self: &mut QtCodeEditor, json: &str);
        fn pointer_leave(self: &mut QtCodeEditor) -> bool;
        fn set_definition_control(self: &mut QtCodeEditor, control: bool) -> bool;
        fn hover(self: &mut QtCodeEditor, json: &str) -> String;
        fn scroll(self: &mut QtCodeEditor, json: &str) -> bool;
        fn type_text(self: &mut QtCodeEditor, value: &str);
        fn insert(self: &mut QtCodeEditor, value: &str, start: i32, length: i32);
        fn compose(self: &mut QtCodeEditor, value: &str, cursor: usize);
        fn cancel_composition(self: &mut QtCodeEditor);
        fn caret(self: &mut QtCodeEditor) -> [f32; 4];
        fn record(
            self: &mut QtCodeEditor,
            width: u32,
            height: u32,
            scale: f32,
            dark: bool,
        ) -> Box<QtCodeCanvas>;
    }
}

struct QtCodeEditor(Editor, Option<Inline>);

struct QtCodeCanvas(Canvas);

// Qt publishes a recording during scene-graph synchronization, then renders it
// on the render thread. The editor model and its font layout stay on the GUI thread.
const _: fn() = || {
    fn require_send<T: Send>() {}
    require_send::<QtCodeCanvas>();
};

struct QtCodePresenter(CanvasPresenter);

fn new_code_presenter() -> Box<QtCodePresenter> {
    Box::new(QtCodePresenter(CanvasPresenter::default()))
}

impl QtCodePresenter {
    fn present(&mut self, frame: &QtCodeCanvas) -> bool {
        match self.0.present(&frame.0, Color::TRANSPARENT) {
            Ok(()) => true,
            Err(error) => {
                tracing::error!(%error, "Could not render expression editor");
                false
            }
        }
    }

    fn destroy(&mut self) {
        self.0.destroy();
    }
}

fn new_code_editor() -> Box<QtCodeEditor> {
    Box::new(QtCodeEditor(Editor::new(String::new(), Vec::new()), None))
}

impl QtCodeEditor {
    fn shortcut(&mut self, json: &str, probe: bool) -> bool {
        let Ok(input) = serde_json::from_str::<KeyInput>(json) else {
            return false;
        };
        if input.key.eq_ignore_ascii_case("space")
            && input.modifiers.control
            && input.modifiers.shift
            && !input.modifiers.alt
            && !input.modifiers.meta
            && let Some(inline) = &mut self.1
        {
            return if probe {
                inline.can_request(&self.0)
            } else {
                inline.request(&self.0)
            };
        }
        if probe {
            Command::from_key(&input).is_some()
        } else {
            self.0.shortcut(&input)
        }
    }

    fn pointer_leave(&mut self) -> bool {
        self.0.pointer_leave()
    }

    fn set_definition_control(&mut self, control: bool) -> bool {
        self.0.set_definition_control(control)
    }

    fn hover(&mut self, json: &str) -> String {
        let text = Pointer::from_json(json)
            .ok()
            .and_then(|pointer| self.0.hover_text(pointer.x, pointer.y));
        serde_json::json!({"text": text}).to_string()
    }

    fn set_source(&mut self, source: &str) {
        self.0.synchronize(source.to_owned());
    }
    fn set_names(&mut self, names: &str) {
        self.0
            .set_names(names.split_whitespace().map(str::to_owned).collect());
    }
    fn set_copilot_kind(&mut self, kind: &str) {
        self.1 = serde_json::from_str(kind)
            .ok()
            .and_then(shrimply_inspector_core::expression_editor::property_expression)
            .map(Inline::new);
    }
    fn tick_copilot(&mut self) -> bool {
        self.1.as_mut().is_some_and(|inline| inline.tick(&self.0))
    }
    fn tick(&mut self) -> ffi::EditorFrame {
        let (redraw, pending) = self.0.tick();
        ffi::EditorFrame { redraw, pending }
    }
    fn source(&self) -> &str {
        self.0.source()
    }
    fn input_text(&self) -> &str {
        self.0.input_text()
    }
    fn selected_text(&self) -> &str {
        self.0.selected_text()
    }
    fn copy_to_clipboard(&mut self, cut: bool) {
        let _ = self.0.write_clipboard(cut, |text| {
            ffi::write_editor_clipboard(text);
            Ok::<_, std::convert::Infallible>(())
        });
    }
    fn paste_from_clipboard(&mut self) {
        self.0.paste_clipboard(&ffi::read_editor_clipboard());
    }
    fn selection(&self) -> ffi::EditorRange {
        ffi::EditorRange {
            anchor: self.0.anchor_utf16(),
            caret: self.0.caret_utf16(),
        }
    }
    fn focus(&mut self, focused: bool) {
        self.0.focus(focused);
        if !focused && let Some(inline) = &mut self.1 {
            inline.close();
        }
    }
    fn changed(&mut self) -> bool {
        self.0.changed()
    }
    fn key(&mut self, key: &str, extend: bool, word: bool) -> bool {
        if let Some(inline) = &mut self.1
            && ((key == "tab" && inline.accept(&mut self.0))
                || (key == "dismiss" && inline.dismiss()))
        {
            return true;
        }
        Command::from_action(key).is_some_and(|command| self.0.command(command, extend, word))
    }
    fn pointer_down(&mut self, json: &str) {
        if let Ok(pointer) = Pointer::from_json(json) {
            self.0.pointer_down(pointer);
        }
    }
    fn pointer_move(&mut self, json: &str) -> bool {
        Pointer::from_json(json).is_ok_and(|pointer| self.0.pointer_move(pointer))
    }
    fn pointer_up(&mut self, json: &str) -> bool {
        Pointer::from_json(json).is_ok_and(|pointer| self.0.pointer_up(pointer))
    }
    fn pointer_cancel(&mut self, json: &str) {
        if let Ok(pointer) = Pointer::from_json(json) {
            self.0.pointer_cancel(pointer);
        }
    }
    fn scroll(&mut self, json: &str) -> bool {
        Pointer::from_json(json).is_ok_and(|pointer| self.0.scroll(pointer.x, pointer.y))
    }
    fn type_text(&mut self, value: &str) {
        self.0.type_text(value);
    }
    fn insert(&mut self, value: &str, start: i32, length: i32) {
        let range = if start == 0 && length == 0 {
            None
        } else {
            let base = self
                .0
                .composition_utf16()
                .map_or_else(|| self.0.caret_utf16(), |range| range.start);
            let begin = base.saturating_add_signed(start as isize);
            Some(begin..begin.saturating_add(length.max(0) as usize))
        };
        self.0.replace_utf16(range, value);
    }
    fn compose(&mut self, value: &str, cursor: usize) {
        self.0.compose_utf16(None, value, cursor..cursor);
    }
    fn cancel_composition(&mut self) {
        self.0.cancel_composition();
    }
    fn caret(&mut self) -> [f32; 4] {
        let rect = self.0.caret_rect();
        [rect.left(), rect.top(), rect.width(), rect.height()]
    }
    fn record(&mut self, width: u32, height: u32, scale: f32, dark: bool) -> Box<QtCodeCanvas> {
        let canvas = Canvas::new([width, height]);
        canvas.transform(Affine2::from_scale(Vec2::splat(scale)));
        self.0
            .viewport(width as f32 / scale, height as f32 / scale, dark);
        let ghost = self.1.as_mut().and_then(|inline| inline.ghost(&mut self.0));
        if let Err(error) = self.0.draw_with_inline(&canvas, ghost) {
            tracing::error!(%error, "Could not render expression editor");
        }
        Box::new(QtCodeCanvas(canvas))
    }
}
