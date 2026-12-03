use shrimply_code_editor_ffi::{ColorType, Command, Editor};

#[cxx::bridge(namespace = "shrimply")]
mod ffi {
    struct EditorRange {
        anchor: usize,
        caret: usize,
    }

    unsafe extern "C++" {
        include!("code_editor.h");
        fn write_editor_clipboard(text: &str);
        fn read_editor_clipboard() -> String;
    }

    extern "Rust" {
        type QtCodeEditor;
        fn new_code_editor() -> Box<QtCodeEditor>;
        fn set_source(self: &mut QtCodeEditor, source: &str);
        fn set_names(self: &mut QtCodeEditor, names: &str);
        fn source(self: &QtCodeEditor) -> &str;
        fn selected_text(self: &QtCodeEditor) -> &str;
        fn copy_to_clipboard(self: &mut QtCodeEditor, cut: bool);
        fn paste_from_clipboard(self: &mut QtCodeEditor);
        fn selection(self: &QtCodeEditor) -> EditorRange;
        fn focus(self: &mut QtCodeEditor, focused: bool);
        fn changed(self: &mut QtCodeEditor) -> bool;
        fn key(self: &mut QtCodeEditor, key: &str, extend: bool, word: bool) -> bool;
        fn pointer_press(self: &mut QtCodeEditor, x: f32, y: f32, milliseconds: u64, extend: bool);
        fn pointer_drag(self: &mut QtCodeEditor, x: f32, y: f32);
        fn scroll(self: &mut QtCodeEditor, dx: f32, dy: f32) -> bool;
        fn type_text(self: &mut QtCodeEditor, value: &str);
        fn insert(self: &mut QtCodeEditor, value: &str, start: i32, length: i32);
        fn compose(self: &mut QtCodeEditor, value: &str, cursor: usize);
        fn cancel_composition(self: &mut QtCodeEditor);
        fn caret(self: &mut QtCodeEditor) -> [f32; 4];
        fn draw(
            self: &mut QtCodeEditor,
            pixels: &mut [u8],
            width: i32,
            height: i32,
            stride: usize,
            scale: f32,
            dark: bool,
        );
    }
}

struct QtCodeEditor(Editor);

fn new_code_editor() -> Box<QtCodeEditor> {
    Box::new(QtCodeEditor(Editor::new(String::new(), Vec::new())))
}

impl QtCodeEditor {
    fn set_source(&mut self, source: &str) {
        self.0.synchronize(source.to_owned());
    }
    fn set_names(&mut self, names: &str) {
        self.0
            .set_names(names.split_whitespace().map(str::to_owned).collect());
    }
    fn source(&self) -> &str {
        self.0.source()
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
    }
    fn changed(&mut self) -> bool {
        self.0.changed()
    }
    fn key(&mut self, key: &str, extend: bool, word: bool) -> bool {
        Command::from_action(key).is_some_and(|command| self.0.command(command, extend, word))
    }
    fn pointer_press(&mut self, x: f32, y: f32, milliseconds: u64, extend: bool) {
        self.0
            .pointer_press_at(x, y, std::time::Duration::from_millis(milliseconds), extend);
    }
    fn pointer_drag(&mut self, x: f32, y: f32) {
        self.0.pointer_drag_at(x, y);
    }
    fn scroll(&mut self, dx: f32, dy: f32) -> bool {
        self.0.scroll(dx, dy)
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
        [rect.left, rect.top, rect.width(), rect.height()]
    }
    #[allow(clippy::too_many_arguments)]
    fn draw(
        &mut self,
        pixels: &mut [u8],
        width: i32,
        height: i32,
        stride: usize,
        scale: f32,
        dark: bool,
    ) {
        self.0.draw_bitmap(
            pixels,
            (width, height),
            stride,
            scale,
            dark,
            ColorType::BGRA8888,
        );
    }
}
