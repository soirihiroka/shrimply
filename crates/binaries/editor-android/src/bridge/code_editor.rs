use jni::{
    EnvUnowned,
    errors::ThrowRuntimeExAndDefault,
    jni_sig, jni_str,
    objects::{JByteBuffer, JObject, JString},
    sys::{jboolean, jfloat, jint, jlong},
};
use serde_json::json;
use shrimply_code_editor_ffi::{Command, Editor, KeyInput, PixelOrder, Pointer};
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
pub extern "system" fn Java_dev_shrimply_app_NativeCodeEditor_copyToClipboard<'a>(
    mut raw: EnvUnowned<'a>,
    _: JObject<'a>,
    id: jlong,
    clipboard: JObject<'a>,
    cut: jboolean,
) {
    raw.with_env(|env| -> jni::errors::Result<()> {
        EDITORS.with_borrow_mut(|(_, editors)| {
            if let Some(editor) = editors.get_mut(&id) {
                editor.write_clipboard(cut, |text| -> jni::errors::Result<()> {
                    let label = env.new_string("Source")?;
                    let text = env.new_string(text)?;
                    let clip = env.call_static_method(
                        jni_str!("android/content/ClipData"),
                        jni_str!("newPlainText"),
                        jni_sig!("(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;"),
                        &[(&label).into(), (&text).into()],
                    )?.l()?;
                    env.call_method(
                        &clipboard,
                        jni_str!("setPrimaryClip"),
                        jni_sig!("(Landroid/content/ClipData;)V"),
                        &[(&clip).into()],
                    )?;
                    Ok(())
                })?;
            }
            Ok(())
        })
    }).resolve::<ThrowRuntimeExAndDefault>()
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
    animate: jboolean,
) -> jboolean {
    raw.with_env(|env| -> jni::errors::Result<jboolean> {
        let address = env.get_direct_buffer_address(&pixels)?;
        let length = env.get_direct_buffer_capacity(&pixels)?;
        if width > 0 && height > 0 && stride > 0 && scale > 0.0 {
            // The calling view allocated this direct buffer and neither reads nor writes it
            // before this synchronous draw returns.
            let pixels = unsafe { std::slice::from_raw_parts_mut(address, length) };
            return Ok(EDITORS.with_borrow_mut(|(_, editors)| {
                let Some(editor) = editors.get_mut(&id) else {
                    return false;
                };
                editor.set_scroll_animations(animate);
                let pending = editor.tick().1;
                if let Err(error) = editor.draw_bitmap(
                    pixels,
                    (width, height),
                    stride as usize,
                    scale,
                    dark,
                    PixelOrder::Rgba,
                ) {
                    tracing::error!(%error, "Could not render expression editor");
                }
                pending
            }));
        }
        Ok(false)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NativeCodeEditor_event<'a>(
    mut raw: EnvUnowned<'a>,
    _: JObject<'a>,
    id: jlong,
    event: JString<'a>,
) -> JString<'a> {
    raw.with_env(|env| {
        let Ok(input) = serde_json::from_str::<serde_json::Value>(&event.try_to_string(env)?)
        else {
            return env.new_string("null");
        };
        let event = input["op"].as_str().unwrap_or_default();
        let number = |field: &str| input[field].as_i64().unwrap_or_default() as i32;
        let (first, second, flags) = (number("first"), number("second"), number("flags"));
        let text = input["text"].as_str().unwrap_or_default();
        let reply = EDITORS.with_borrow_mut(|(_, editors)| {
            let Some(editor) = editors.get_mut(&id) else {
                return json!(null);
            };
            let range = || first.max(0) as usize..second.max(0) as usize;
            let mut handled = true;
            match event {
                "sync" => editor.synchronize(text.to_owned()),
                "names" => editor.set_names(text.split_whitespace().map(str::to_owned).collect()),
                "focus" => editor.focus(first != 0),
                "frame" => {
                    let selection = editor.selection_utf16();
                    let (redraw, pending) = editor.tick();
                    return json!({"redraw": redraw, "pending": pending, "selection": selection != editor.selection_utf16()});
                }
                "type" => editor.type_text(text),
                "insert" => editor.insert(text),
                "paste" => editor.paste_clipboard(text),
                "replace" => editor.replace_utf16(Some(range()), text),
                "commit" | "compose" => {
                    let start = editor
                        .composition_utf16()
                        .unwrap_or_else(|| editor.selection_utf16())
                        .start;
                    let length = text.encode_utf16().count();
                    if event == "commit" {
                        editor.insert(text);
                    } else {
                        editor.compose_utf16(None, text, length..length);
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
                "shortcut" => {
                    if !serde_json::from_value::<KeyInput>(input["key"].clone())
                        .is_ok_and(|key| editor.shortcut(&key))
                    {
                        return json!({"handled": false});
                    }
                }
                "hover_leave" => return json!({"redraw": editor.pointer_leave()}),
                "pointer_down" | "pointer_move" | "pointer_up" | "pointer_cancel"
                | "pointer_long_press" | "hover" | "scroll" => {
                    let Ok(pointer) = serde_json::from_value::<Pointer>(input["pointer"].clone())
                    else {
                        return json!(null);
                    };
                    match event {
                        "pointer_down" => editor.pointer_down(pointer),
                        "pointer_move" => handled = editor.pointer_move(pointer),
                        "pointer_up" => handled = editor.pointer_up(pointer),
                        "pointer_cancel" => editor.pointer_cancel(pointer),
                        "pointer_long_press" => handled = editor.pointer_long_press(pointer),
                        "hover" => {
                            let redraw = editor.pointer_move(pointer);
                            return json!({"text": editor.hover_text(pointer.x, pointer.y), "redraw": redraw});
                        }
                        _ => handled = editor.scroll(pointer.x, pointer.y),
                    }
                }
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
            json!({"source":editor.source(), "text":editor.input_text(), "start":selection.start,"end":selection.end,
                "anchor":editor.anchor_utf16(),"caret":editor.caret_utf16(),
                "x":caret.left(), "y":caret.top(), "height":caret.height(),
                "marked_start":marked.as_ref().map_or(-1, |range| range.start as i32),
                "marked_end":marked.as_ref().map_or(-1, |range| range.end as i32),
                "changed":editor.changed(), "handled":handled})
        });
        env.new_string(reply.to_string())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}
