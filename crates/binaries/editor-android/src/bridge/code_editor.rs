use jni::{
    EnvUnowned,
    errors::ThrowRuntimeExAndDefault,
    objects::{JByteBuffer, JObject, JString},
    sys::{jboolean, jfloat, jint, jlong},
};
use serde_json::json;
use shrimply_components_skia::code_editor::{ColorType, Command, Editor};
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    static EDITORS: RefCell<(jlong, HashMap<jlong, Editor>)> = RefCell::default();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NativeCodeEditor_create<'a>(
    mut raw: EnvUnowned<'a>,
    _: JObject<'a>,
    source: JString<'a>,
    names: JString<'a>,
) -> jlong {
    raw.with_env(|env| -> jni::errors::Result<jlong> {
        let source = source.try_to_string(env)?;
        let names = names
            .try_to_string(env)?
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        Ok(EDITORS.with_borrow_mut(|(id, editors)| {
            *id += 1;
            editors.insert(*id, Editor::new(source, names));
            *id
        }))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NativeCodeEditor_close(
    _: EnvUnowned<'_>,
    _: JObject<'_>,
    id: jlong,
) {
    EDITORS.with_borrow_mut(|(_, editors)| {
        editors.remove(&id);
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NativeCodeEditor_draw<'a>(
    mut raw: EnvUnowned<'a>,
    _: JObject<'a>,
    id: jlong,
    pixels: JByteBuffer<'a>,
    width: jint,
    height: jint,
    stride: jint,
    scale: jfloat,
    dark: jboolean,
) {
    raw.with_env(|env| -> jni::errors::Result<()> {
        let address = env.get_direct_buffer_address(&pixels)?;
        let length = env.get_direct_buffer_capacity(&pixels)?;
        if width > 0 && height > 0 && stride > 0 && scale > 0.0 {
            // The calling view allocated this direct buffer and neither reads nor writes it
            // before this synchronous draw returns.
            let pixels = unsafe { std::slice::from_raw_parts_mut(address, length) };
            EDITORS.with_borrow_mut(|(_, editors)| {
                if let Some(editor) = editors.get_mut(&id) {
                    editor.draw_bitmap(
                        pixels,
                        (width, height),
                        stride as usize,
                        scale,
                        dark,
                        ColorType::RGBA8888,
                    );
                }
            });
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NativeCodeEditor_event<'a>(
    mut raw: EnvUnowned<'a>,
    _: JObject<'a>,
    id: jlong,
    event: JString<'a>,
    first: jint,
    second: jint,
    flags: jint,
    text: JString<'a>,
) -> JString<'a> {
    raw.with_env(|env| {
        let event = event.try_to_string(env)?;
        let text = text.try_to_string(env)?;
        let reply = EDITORS.with_borrow_mut(|(_, editors)| {
            let Some(editor) = editors.get_mut(&id) else {
                return json!(null);
            };
            let range = || first.max(0) as usize..second.max(0) as usize;
            let mut handled = true;
            match event.as_str() {
                "sync" => editor.synchronize(text),
                "names" => editor.set_names(text.split_whitespace().map(str::to_owned).collect()),
                "focus" => editor.focus(first != 0),
                "type" => editor.type_text(&text),
                "insert" => editor.insert(&text),
                "replace" => editor.replace_utf16(Some(range()), &text),
                "commit" | "compose" => {
                    let start = editor
                        .composition_utf16()
                        .unwrap_or_else(|| editor.selection_utf16())
                        .start;
                    let length = text.encode_utf16().count();
                    if event == "commit" {
                        editor.insert(&text);
                    } else {
                        editor.compose_utf16(None, &text, length..length);
                    }
                    if first != 1 {
                        let position = if first > 0 {
                            start
                                .saturating_add(length)
                                .saturating_add(first as usize - 1)
                        } else {
                            start.saturating_add_signed(first as isize)
                        };
                        editor.select_utf16(position, position);
                    }
                }
                "delete_around" => editor.delete_around_utf16(range().start, range().end),
                "compose_region" => editor.begin_composition(range()),
                "finish_compose" => editor.commit_composition(),
                "selection" => editor.select_utf16(range().start, range().end),
                "pointer" => editor.pointer(
                    f32::from_bits(first as u32),
                    f32::from_bits(second as u32),
                    flags != 0,
                ),
                "word" => editor
                    .select_word_at(f32::from_bits(first as u32), f32::from_bits(second as u32)),
                "scroll" => handled = editor.scroll(f32::from_bits(first as u32)),
                "query" => {}
                key => {
                    let Some(command) = Command::from_action(key) else {
                        return json!(null);
                    };
                    handled = editor.command(command, flags & 1 != 0, flags & 2 != 0);
                }
            }
            let selection = editor.selection_utf16();
            let marked = editor.composition_utf16();
            let caret = editor.caret_rect();
            json!({"text":editor.source(), "start":selection.start,"end":selection.end,
                "anchor":editor.anchor_utf16(),"caret":editor.caret_utf16(),
                "x":caret.left, "y":caret.top, "height":caret.height(),
                "marked_start":marked.as_ref().map_or(-1, |range| range.start as i32),
                "marked_end":marked.as_ref().map_or(-1, |range| range.end as i32),
                "changed":editor.changed(), "handled":handled})
        });
        env.new_string(reply.to_string())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}
