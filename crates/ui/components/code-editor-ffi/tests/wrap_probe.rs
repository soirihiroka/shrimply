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
    assert!(editor.caret_rect().bottom <= 90.0);
    editor.viewport(4096.0, 90.0, true);
    assert!(!editor.scroll(0.0, -10_000.0));
    editor.viewport(118.0, 90.0, true);
    assert!(editor.command(Command::ToggleWordWrap, false, false));
    assert!(editor.scroll(-10_000.0, 0.0));
    assert!(!editor.scroll(0.0, 10_000.0));
    editor.select_utf16(300, 300);
    assert!(editor.caret_rect().right <= 118.0);
    assert_eq!(editor.source(), text);
}
