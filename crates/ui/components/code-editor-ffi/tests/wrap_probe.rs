use shrimply_code_editor_ffi::{Command, Editor};
use std::time::Duration;

#[test]
fn visual_row_boundaries_keep_words_clusters_and_source_offsets() {
    let editor = Editor::new("aa bbbbb\ne\u{301}🙂x\n".into(), Vec::new());
    let widths = |_: &str| Ok::<_, ()>(1.0);
    assert_eq!(
        editor.visual_line_ends(4.0, widths).unwrap(),
        [3, 7, 8, 14, 15]
    );
    assert_eq!(
        editor.visual_line_ends(1.0, widths).unwrap().last(),
        Some(&15)
    );
    assert_eq!(editor.source(), "aa bbbbb\ne\u{301}🙂x\n");
}

#[test]
fn native_wrapped_caret_and_scrollbar_work_at_each_width() {
    let text = "x".repeat(300);
    let mut editor = Editor::new(text.clone(), Vec::new());
    editor.viewport(118.0, 90.0, true);
    editor.focus(true);
    assert!(editor.command(Command::Down, false, false));
    assert!(editor.caret_utf16() > 0);
    assert!(editor.caret_utf16() < 300);
    editor.select_utf16(0, 0);
    editor.pointer_press_at(106.0, 12.0, Duration::ZERO, false);
    editor.pointer_drag_at(106.0, 76.0);
    assert_eq!(editor.caret_utf16(), 0);
    assert!(editor.scroll(0.0, -10_000.0));
    editor.select_utf16(300, 300);
    assert!(editor.caret_rect().bottom() <= 90.0);
    editor.viewport(4096.0, 90.0, true);
    assert!(!editor.scroll(0.0, -10_000.0));
    editor.viewport(118.0, 90.0, true);
    assert!(editor.command(Command::ToggleWordWrap, false, false));
    assert!(editor.scroll(-10_000.0, 0.0));
    assert!(!editor.scroll(0.0, 10_000.0));
    editor.select_utf16(300, 300);
    assert!(editor.caret_rect().right() <= 118.0);
    assert_eq!(editor.source(), text);
}

#[test]
fn script_scroll_shows_the_whole_last_line_in_a_short_viewport() {
    let source = format!("{}# {}gyp🙂", "wait(1s)\n".repeat(32), "x".repeat(60));
    let end = source.encode_utf16().count();
    let mut editor = Editor::script(source);
    editor.use_native_scrollbars();
    for wrap in [true, false] {
        assert_eq!(editor.word_wrap(), wrap);
        editor.viewport(100.0, 36.0, true);
        editor.select_utf16(end, end);
        let [horizontal, vertical] = editor.scroll_metrics();
        assert_eq!(horizontal[2] > horizontal[1], !wrap);
        assert!(vertical[2] > vertical[1]);
        editor.set_scroll_offset(1, vertical[2]);
        let last_line = editor.caret_rect();
        assert!(last_line.top() >= 0.0);
        assert!(last_line.bottom() <= vertical[1]);
        assert_eq!(
            editor.offset_at_utf16(last_line.left(), last_line.center().y),
            end
        );
        editor.command(Command::ToggleWordWrap, false, false);
    }
}

#[test]
fn native_hover_follows_the_highlighted_glyph_at_each_scroll_offset() {
    let source = "# 🙂\n\n\n\n\nlet badName = 1";
    let mut editor = Editor::new(source.into(), Vec::new());
    editor.viewport(250.0, 60.0, true);
    let end = source[..source.find(" =").unwrap()].encode_utf16().count();
    editor.select_utf16(end - 1, end - 1);
    let start = editor.caret_rect();
    editor.select_utf16(end, end);
    let end = editor.caret_rect();
    let x = start.left() + (end.left() - start.left()) * 0.75;
    let y = end.center().y;
    assert!(editor.hover_text(x, y).unwrap().contains("Use snake_case"));
    assert!(editor.hover_text(220.0, y).is_none());
    assert!(editor.scroll(0.0, -1000.0));
    assert!(editor.hover_text(x, y).is_none());
}
