use ika::gpu::{canvas::Canvas, scene::GpuRenderer, wgpu};
use jni::{
    EnvUnowned,
    errors::ThrowRuntimeExAndDefault,
    jni_sig, jni_str,
    objects::{JObject, JString},
    strings::JNIString,
    sys::{JNIEnv, jboolean, jfloat, jint, jlong, jobject},
};
use ndk::native_window::NativeWindow;
use panko::Color;
use serde_json::json;
use shrimply_code_editor_ffi::{Command, Editor, KeyInput, Pointer};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

struct CodeEditor {
    editor: Editor,
    surface: Option<CodeSurface>,
}

struct CodeSurface {
    state: Arc<Mutex<SurfaceState>>,
    worker: Option<(mpsc::SyncSender<()>, JoinHandle<()>)>,
}

#[derive(Default)]
enum SurfaceUpdate {
    #[default]
    Idle,
    Hidden,
    Frame(Canvas),
}

#[derive(Default)]
struct SurfaceState {
    update: SurfaceUpdate,
    pending: bool,
    error: Option<String>,
}

impl CodeSurface {
    fn new(window: NativeWindow) -> Self {
        let state = Arc::new(Mutex::new(SurfaceState::default()));
        let shared = state.clone();
        let (wake, updates) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("shrimply-expression".into())
            .spawn(move || {
                let render = || -> Result<(), String> {
                    let context = super::shared_wgpu()?;
                    let mut presenter =
                        super::create_presenter(context, &window, wgpu::PresentMode::Mailbox)?;
                    let mut gpu = GpuRenderer::new(
                        context.device.clone(),
                        context.queue.clone(),
                        presenter.format(),
                    );
                    let mut pending = None;
                    loop {
                        if pending.is_none() {
                            if updates.recv().is_err() {
                                break;
                            }
                        } else if updates
                            .recv_timeout(Duration::from_nanos(super::FRAME_BUDGET_NS as u64))
                            == Err(mpsc::RecvTimeoutError::Disconnected)
                        {
                            break;
                        }
                        match std::mem::take(&mut shared.lock().expect("expression canvas").update)
                        {
                            SurfaceUpdate::Idle => (),
                            SurfaceUpdate::Hidden => pending = None,
                            SurfaceUpdate::Frame(canvas) => pending = Some(canvas),
                        }
                        if let Some(canvas) = pending.as_ref()
                            && presenter.present(&mut gpu, canvas, Color::TRANSPARENT)?
                        {
                            pending = None;
                            let mut state = shared.lock().expect("expression canvas");
                            if matches!(state.update, SurfaceUpdate::Idle) {
                                state.pending = false;
                            }
                        }
                    }
                    Ok(())
                };
                if let Err(error) = render() {
                    tracing::error!(%error, "Could not present Android expression editor");
                    shared.lock().expect("expression canvas").error = Some(error);
                }
            })
            .expect("start Android expression surface worker");
        Self {
            state,
            worker: Some((wake, worker)),
        }
    }

    fn submit(&self, update: SurfaceUpdate) -> Result<(), String> {
        {
            let mut state = self.state.lock().expect("expression canvas");
            state.pending = matches!(update, SurfaceUpdate::Frame(_));
            state.update = update;
        }
        let (wake, _) = self.worker.as_ref().expect("expression surface worker");
        // The canvas slot always holds the latest recording. An existing wake
        // carries it when the worker has yet to consume the notification.
        match wake.try_send(()) {
            Ok(()) | Err(mpsc::TrySendError::Full(())) => Ok(()),
            Err(mpsc::TrySendError::Disconnected(())) => {
                Err("Android expression surface stopped rendering".into())
            }
        }
    }

    fn stop(&mut self) -> Option<JoinHandle<()>> {
        let (wake, worker) = self.worker.take()?;
        self.state.lock().expect("expression canvas").update = SurfaceUpdate::Hidden;
        drop(wake);
        Some(worker)
    }
}

impl Drop for CodeSurface {
    fn drop(&mut self) {
        drop(self.stop());
    }
}

thread_local! {
    static EDITORS: RefCell<(jlong, HashMap<jlong, CodeEditor>)> = RefCell::default();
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
            editors.insert(
                *id,
                CodeEditor {
                    editor: Editor::new(source, names),
                    surface: None,
                },
            );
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
            if let Some(CodeEditor { editor, .. }) = editors.get_mut(&id) {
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
pub unsafe extern "system" fn Java_dev_shrimply_app_NativeCodeEditor_attachSurface(
    env: *mut JNIEnv,
    _: jobject,
    id: jlong,
    surface: jobject,
) {
    EDITORS.with_borrow_mut(|(_, editors)| {
        if let Some(editor) = editors.get_mut(&id) {
            assert!(editor.surface.is_none());
            let window = unsafe { NativeWindow::from_surface(env.cast(), surface.cast()) }
                .expect("retain Android expression window");
            editor.surface = Some(CodeSurface::new(window));
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NativeCodeEditor_hideSurface(
    _: EnvUnowned<'_>,
    _: JObject<'_>,
    id: jlong,
) {
    EDITORS.with_borrow(|(_, editors)| {
        if let Some(surface) = editors.get(&id).and_then(|editor| editor.surface.as_ref()) {
            let _ = surface.submit(SurfaceUpdate::Hidden);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NativeCodeEditor_detachSurface(
    _: EnvUnowned<'_>,
    _: JObject<'_>,
    id: jlong,
) -> jlong {
    EDITORS.with_borrow_mut(|(_, editors)| {
        editors
            .get_mut(&id)
            .and_then(|editor| editor.surface.take())
            .and_then(|mut surface| surface.stop())
            .map_or(0, |worker| Box::into_raw(Box::new(worker)) as jlong)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_dev_shrimply_app_NativeCodeEditor_retireSurface(
    _: EnvUnowned<'_>,
    _: JObject<'_>,
    handle: jlong,
) {
    if handle != 0 {
        // Android's retirement executor consumes each detached worker once.
        let worker = unsafe { *Box::from_raw(handle as *mut JoinHandle<()>) };
        worker
            .join()
            .expect("stop Android expression surface worker");
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_shrimply_app_NativeCodeEditor_draw(
    mut raw: EnvUnowned<'_>,
    _: JObject<'_>,
    id: jlong,
    width: jint,
    height: jint,
    scale: jfloat,
    dark: jboolean,
    animate: jboolean,
) -> jboolean {
    if width <= 0 || height <= 0 || !scale.is_finite() || scale <= 0.0 {
        return false;
    }
    let result = EDITORS.with_borrow_mut(|(_, editors)| -> Result<bool, String> {
        let Some(CodeEditor {
            editor,
            surface: Some(surface),
        }) = editors.get_mut(&id)
        else {
            return Ok(false);
        };
        editor.set_scroll_animations(animate);
        let canvas = editor.prepare_canvas([width as u32, height as u32], scale, dark);
        editor.draw(&canvas)?;
        surface.submit(SurfaceUpdate::Frame(canvas))?;
        Ok(true)
    });
    match result {
        Ok(pending) => pending,
        Err(error) => {
            raw.with_env(|env| {
                env.throw_new(
                    jni_str!("java/lang/IllegalStateException"),
                    JNIString::from(error),
                )
            })
            .resolve::<ThrowRuntimeExAndDefault>();
            false
        }
    }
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
            let Some(CodeEditor { editor, surface }) = editors.get_mut(&id) else {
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
                    let surface = surface.as_ref().map(|surface| surface.state.lock().expect("expression canvas"));
                    return json!({
                        "redraw": redraw,
                        "pending": pending || surface.as_ref().is_some_and(|state| state.pending),
                        "selection": selection != editor.selection_utf16(),
                        "surface_error": surface.as_ref().and_then(|state| state.error.as_deref()),
                    });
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
