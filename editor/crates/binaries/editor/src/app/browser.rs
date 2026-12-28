//! File System Access adapters for the launcher's and editor's path actions.
use super::*;
use futures_util::{StreamExt, stream};
use ika::video::WORKER_LANES;
mod capture;
pub(super) use capture::recording_sources;
mod export;
use crate::editor::browser::{Source, Sources, error};
pub(super) use export::Export;
use js_sys::{Array, Promise, Reflect};
use shrimply_media_import::{FileKind, MediaInfo, VisualMediaKind, file_kind};
use shrimply_project_document::project::{self, ProjectPreparation, creation::NewProject};
use shrimply_visual::imported_masks::{self, Imported};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use wasm_bindgen::{JsCast, JsValue, prelude::*};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::File;
use web_sys::FileSystemFileHandle as Handle;

#[wasm_bindgen(raw_module = "./ime.js")]
extern "C" {
    fn install(
        canvas: &web_sys::HtmlCanvasElement,
        send: &Closure<dyn Fn(String, bool)>,
        fullscreen: &Closure<dyn Fn(bool)>,
    );
    pub(super) fn input_method(enabled: bool, password: bool, x: f32, y: f32, height: f32);
}

#[wasm_bindgen(raw_module = "./files.js")]
extern "C" {
    #[wasm_bindgen(catch)]
    pub(super) async fn pick(name: &str, project: bool, multiple: bool)
    -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = browserFile)]
    async fn browser_file(name: &str) -> Result<Handle, JsValue>;
    #[wasm_bindgen(js_name = canPickSave)]
    pub(super) fn can_pick_save() -> bool;
    #[wasm_bindgen(catch, js_name = projectHandle)]
    async fn project_handle(file: &JsValue) -> Result<Handle, JsValue>;
    #[wasm_bindgen(catch)]
    async fn download(handle: &Handle) -> Result<(), JsValue>;
    #[wasm_bindgen(catch, js_name = downloadFile)]
    pub(super) fn download_file(file: &File) -> Result<(), JsValue>;
    #[wasm_bindgen(catch, js_name = finishOutput)]
    async fn finish_output(handle: &Handle, save: bool) -> Result<(), JsValue>;
    #[wasm_bindgen(catch)]
    async fn recent() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = openRecent)]
    async fn open_recent(key: &str) -> Result<Handle, JsValue>;
    #[wasm_bindgen(catch)]
    async fn access(handle: &Handle, mode: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    async fn remember(
        handle: &Handle,
        entry: JsValue,
        copy_from: Option<&str>,
    ) -> Result<JsValue, JsValue>;
    fn listen(canvas: &web_sys::HtmlCanvasElement, drop: &Closure<dyn Fn(Promise, f32, f32)>);
    #[wasm_bindgen(catch)]
    async fn lookup(key: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = storeFile)]
    async fn store_file(key: &str, file: &JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = storeFiles)]
    async fn store_files(bindings: &Array, remove: bool) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = removeProject)]
    async fn remove_project(key: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = readClipboard)]
    pub(super) async fn read_clipboard() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = sampleColor)]
    async fn sample_color() -> Result<JsValue, JsValue>;
}

impl Choice {
    pub(super) fn download(sources: &Sources, path: &Path) -> Option<Self> {
        let file = sources.borrow().files.get(path)?.file.clone();
        Some(
            Self::new(shrimply_i18n::text("Download"), Command::Download(file))
                .selector("download"),
        )
    }
}

#[derive(Default)]
pub(super) struct Files {
    pub(super) busy: bool,
    recent: Vec<launcher::ProjectEntry>,
    current: Option<Handle>,
    key: String,
    recording: Option<capture::Recording>,
    revision: u64,
}

impl Files {
    pub(super) fn recording(&self) -> bool {
        self.recording.is_some()
    }

    pub(super) fn catalog(&self) -> launcher::ProjectCatalog {
        launcher::ProjectCatalog {
            projects: self.recent.clone(),
            servers: Vec::new(),
        }
    }
}

fn picker_error(e: JsValue) -> String {
    if e.dyn_ref::<web_sys::DomException>()
        .is_some_and(|ex| ex.name() == "AbortError")
    {
        String::new()
    } else {
        error(e)
    }
}

async fn pick_handle(name: &str, project: bool) -> Result<Handle, String> {
    pick(name, project, false)
        .await
        .map_err(picker_error)?
        .dyn_into::<Handle>()
        .map_err(error)
}

async fn same_entry(a: &Handle, b: &Handle) -> Result<bool, String> {
    Ok(JsFuture::from(a.is_same_entry(b))
        .await
        .map_err(error)?
        .is_truthy())
}

async fn save_if_dirty() -> Result<(), String> {
    if project::has_unpublished_edits() {
        project::save().await?;
    }
    Ok(())
}

async fn prepare_selected(file: JsValue) -> Result<(Handle, ProjectPreparation), String> {
    let handle = project_handle(&file).await.map_err(error)?;
    let result = prepare(handle.clone()).await;
    if result.is_err() {
        finish_output(&handle, false).await.map_err(error)?;
    }
    result
}

async fn prepare(handle: Handle) -> Result<(Handle, ProjectPreparation), String> {
    access(&handle, "readwrite").await.map_err(error)?;
    save_if_dirty().await?;
    let prepared = project::prepare_project(handle.clone()).await?;
    Ok((handle, prepared))
}

fn clipboard() -> Result<web_sys::Clipboard, String> {
    let clipboard = web_sys::window().unwrap().navigator().clipboard();
    if clipboard.is_undefined() || clipboard.is_null() {
        return Err("Clipboard access requires a secure browser context".into());
    }
    Ok(clipboard)
}

pub(super) async fn clipboard_text() -> Result<String, String> {
    JsFuture::from(clipboard()?.read_text())
        .await
        .map_err(error)?
        .as_string()
        .ok_or_else(|| "No clipboard text".into())
}

pub(super) async fn copy_text(text: &str) -> Result<(), String> {
    JsFuture::from(clipboard()?.write_text(text))
        .await
        .map(drop)
        .map_err(error)
}

impl App {
    pub(super) fn poll_files(&mut self) {
        self.poll_capture();
        if self.can_capture() && self.browser.revision != project::history_revision() {
            self.browser.revision = project::history_revision();
            if let Err(e) = self.attach_generated_audio(false) {
                self.report(e);
            }
        }
    }

    pub(super) fn file_task<T: 'static>(
        &mut self,
        task: impl Future<Output = Result<T, String>> + 'static,
        finish: impl FnOnce(&mut App, T) -> Result<(), String> + 'static,
    ) {
        if !self.can_capture() {
            self.report("Finish the current operation first");
            return;
        }
        self.browser.busy = true;
        let done = self.complete_later();
        spawn_local(async move {
            let result = task.await;
            done(Box::new(move |app| {
                app.browser.busy = false;
                finish(app, result?)
            }));
        });
    }

    fn write_task<T: 'static>(
        &mut self,
        task: impl Future<Output = Result<T, String>> + 'static,
        finish: impl FnOnce(&mut App, T) -> Result<(), String> + 'static,
    ) {
        self.file_task(async move { Ok(task.await) }, |app, result| {
            let result = result.and_then(|value| finish(app, value));
            if !matches!(&result, Err(error) if error.is_empty()) {
                app.save_result(result);
            }
            Ok(())
        });
    }

    fn load_recent(&self) {
        let done = self.complete_later();
        spawn_local(async move {
            let result = recent().await;
            done(Box::new(move |app| {
                let mut rows = Vec::new();
                for row in Array::from(&result.map_err(error)?).iter() {
                    let entry = Reflect::get(&row, &"entry".into()).map_err(error)?;
                    let entry: launcher::ProjectEntry = serde_json::from_str(&String::from(
                        js_sys::JSON::stringify(&entry).map_err(error)?,
                    ))
                    .map_err(|e| e.to_string())?;
                    rows.push(entry);
                }
                rows.sort_by_key(|entry| std::cmp::Reverse(entry.opened_at));
                app.browser.recent = rows;
                app.refresh_catalog();
                Ok(())
            }));
        });
    }

    async fn remember_file(
        handle: &Handle,
        project: &project::Project,
        copy_from: Option<&str>,
    ) -> Result<String, String> {
        let entry = launcher::ProjectEntry {
            name: project.name.clone(),
            tags: project.tags.clone(),
            remote: None,
            path: Some(PathBuf::from(uuid::Uuid::new_v4().to_string()).join(handle.name())),
            opened_at: Some((js_sys::Date::now() / 1000.) as i64),
        };
        let value =
            js_sys::JSON::parse(&serde_json::to_string(&entry).expect("project catalog entry"))
                .unwrap();
        remember(handle, value, copy_from)
            .await
            .map_err(error)?
            .as_string()
            .ok_or("Project storage unavailable".into())
    }

    pub(super) fn repair_copy(&mut self, source: Handle, doc: Rc<project::Project>) {
        self.file_task(
            async move {
                let name = source.name();
                let stem = Path::new(&name).file_stem().unwrap().to_string_lossy();
                let handle = pick_handle(&format!("{stem}-fix.shrimp"), true).await?;
                if same_entry(&handle, &source).await? {
                    return Err("Choose a different file for the repaired copy".into());
                }
                let mut project = Rc::unwrap_or_clone(doc);
                project.ensure_ids();
                project.normalize_media_relative_transforms();
                let mut prepared = project::create_project_file(handle.clone(), project).await?;
                let project = prepared.document_mut();
                let original = Self::remember_file(&source, project, None).await?;
                Self::remember_file(&handle, project, Some(&original)).await?;
                Ok((handle, ProjectPreparation::Ready(prepared)))
            },
            Self::open_file,
        );
    }

    fn offline_media(&self) -> Vec<String> {
        let Screen::Editor(editor) = &self.screen else {
            return Vec::new();
        };
        let doc = editor.session.project.borrow();
        doc.asset_files
            .iter()
            .filter(|(_, asset)| {
                asset.browser_media::<Vec<u8>>().is_none()
                    && !bound_modifier(asset)
                    && !editor
                        .media
                        .sources
                        .borrow()
                        .files
                        .contains_key(asset.path())
            })
            .map(|(name, _)| name.clone())
            .collect()
    }

    pub(super) fn populate_missing_media(&mut self, dialog: &mut Dialog) -> bool {
        use settings::{
            Page, Panel,
            model::{Group, Row},
        };

        let missing = self.offline_media();
        if missing.is_empty() {
            return false;
        }
        let rows = missing
            .into_iter()
            .enumerate()
            .map(|(index, name)| {
                let choice = Choice::new(
                    shrimply_i18n::text("Locate…"),
                    Command::Relink(name.clone()),
                )
                .selector(format!("locate.{index}"))
                .push_to(&mut dialog.choices);
                Row::combo(name, "", choice)
            })
            .collect();
        dialog.panel = Some(Panel {
            groups: vec![Group::rows(rows)],
            ..Panel::standalone(Page::MissingMedia)
        });
        true
    }

    fn open_file(
        &mut self,
        (handle, prepared): (Handle, ProjectPreparation),
    ) -> Result<(), String> {
        let mut prepared = match prepared {
            ProjectPreparation::Ready(p) => p,
            ProjectPreparation::FrameGridRepair(doc) => {
                self.ui.dialog = Some(Dialog::repair(Command::RepairCopy(handle, Rc::new(doc))));
                return Ok(());
            }
        };
        let duration = self.prefs.with(|prefs| prefs.default_visual_duration);
        self.file_task(
            async move {
                let doc = prepared.document_mut();
                let key = Self::remember_file(&handle, doc, None).await?;
                let mut sources = Vec::new();
                {
                    let doc = &*doc;
                    let key = &key;
                    let linked = doc.asset_files.iter().filter(|(name, asset)| {
                        !companion_file(name, asset.path()) || transport_stream(asset.path())
                    });
                    let mut opening = stream::iter(linked.map(|(name, asset)| async move {
                        let stored = stored_file(key, doc, name).await?;
                        let result = async {
                            let file = resolve(stored).await?;
                            Source::open(file, asset.path().to_owned(), duration).await
                        }
                        .await;
                        Ok::<_, String>((name, result))
                    }))
                    .buffered(WORKER_LANES);
                    while let Some(opened) = opening.next().await {
                        let (name, result) = opened?;
                        match result {
                            Ok((source, info)) => sources.push(entry(name.clone(), source, info)),
                            Err(error) => {
                                tracing::warn!("Could not open linked media {name}: {error}")
                            }
                        }
                    }
                }
                for (name, _, info) in &sources {
                    Arc::make_mut(&mut doc.asset_files)
                        .insert(name.clone(), info.snapshot.asset().clone());
                }
                bind_project_resources(&key, doc, &HashMap::new()).await?;
                doc.bind_project_files();
                Ok((handle, prepared, key, sources))
            },
            |app, (handle, prepared, key, sources)| {
                if project::has_unpublished_edits() {
                    return Err(
                        "The current project changed while opening. Save and try again.".into(),
                    );
                }
                let session = EditorSession::with_settings(
                    project::activate_project(prepared),
                    app.app_settings.clone(),
                )?;
                app.enter_editor(session);
                app.active_editor()?.add_sources(sources);
                app.browser.current = Some(handle);
                app.browser.key = key;
                app.load_recent();
                app.show_missing_media(false);
                Ok(())
            },
        );
        Ok(())
    }

    pub(super) fn open_listed(
        &mut self,
        entry: &launcher::ProjectEntry,
        properties: bool,
    ) -> Result<(), String> {
        let key = entry
            .path
            .as_ref()
            .ok_or("Missing recent project")?
            .to_string_lossy()
            .into_owned();
        let handle = async move { open_recent(&key).await.map_err(error) };
        if properties {
            self.file_task(
                async move {
                    let handle = handle.await?;
                    access(&handle, "read").await.map_err(error)?;
                    let name = handle.name();
                    let ProjectPreparation::Ready(mut prepared) =
                        project::prepare_project(handle).await?
                    else {
                        return Err("Project needs frame-grid repair. Open and save it in the editor first.".into());
                    };
                    Ok(launcher::SavedProperties {
                        categories: shrimply_inspector::saved_project_properties(
                            prepared.document_mut(),
                            Path::new(&name),
                        ),
                    })
                },
                |app, saved| {
                    if matches!(app.screen, Screen::Launcher(_))
                        && app.ui.dialog.is_none()
                        && !app.popup_active()
                    {
                        app.ui.dialog = Some(Dialog::saved_properties(saved));
                    }
                    Ok(())
                },
            );
        } else {
            self.file_task(async move { prepare(handle.await?).await }, Self::open_file);
        }
        Ok(())
    }

    pub(super) fn open_path(&mut self, action: PathAction) {
        if self.browser.recording.is_some() {
            self.report("Stop recording first");
            return;
        }
        match action {
            PathAction::ShortcutFile(shortcuts::FileAction::Import) => self.file_task(
                async {
                    let selected = pick("", false, false).await.map_err(picker_error)?;
                    let file = resolve(Array::from(&selected).get(0)).await?;
                    read_text_file(&file).await
                },
                |app, source| app.import_shortcuts(&source),
            ),
            PathAction::ShortcutFile(shortcuts::FileAction::Export) => {
                let result = self.export_shortcuts().and_then(|source| {
                    let file = File::new_with_str_sequence(
                        &Array::of1(&source.into()),
                        shortcuts::FileAction::NAME,
                    )
                    .map_err(error)?;
                    download_file(&file).map_err(error)
                });
                self.report_err(result);
            }
            PathAction::New(request) => {
                self.file_task(
                    async move {
                        let (size, fps) =
                            request.settings.settings().ok_or("Invalid frame rate")?;
                        let project =
                            NewProject::from_settings(&request.name, size, fps, &request.tags)?
                                .into_document();
                        let name =
                            format!("{}.shrimp", project::creation::filename_stem(&project.name));
                        let handle = if request.in_browser {
                            browser_file(&name).await.map_err(error)?
                        } else {
                            pick_handle(&name, true).await?
                        };
                        save_if_dirty().await?;
                        let p = project::create_project_file(handle.clone(), project).await?;
                        Ok((handle, ProjectPreparation::Ready(p)))
                    },
                    Self::open_file,
                );
            }
            PathAction::Open => self.file_task(
                async {
                    let selected = pick("", true, false).await.map_err(picker_error)?;
                    prepare_selected(Array::from(&selected).get(0)).await
                },
                Self::open_file,
            ),
            PathAction::SaveAs(ext) => {
                debug_assert_eq!(ext, "shrimp");
                let name = self.browser.current.as_ref().unwrap().name();
                let old = self.browser.key.clone();
                let current = self.browser.current.clone().unwrap();
                self.write_task(
                    async move {
                        let handle = pick_handle(&name, true).await?;
                        if same_entry(&handle, &current).await? {
                            project::save().await?;
                            return Ok((handle, old));
                        }
                        let key = project::save_to(Some(handle.clone()), async |target, doc| {
                            let key = Self::remember_file(target, doc, Some(&old)).await?;
                            if !can_pick_save() {
                                download(target).await.map_err(error)?;
                            }
                            Ok(key)
                        })
                        .await?;
                        Ok((handle, key))
                    },
                    |app, (handle, key)| {
                        app.browser.current = Some(handle);
                        app.browser.key = key;
                        app.load_recent();
                        Ok(())
                    },
                );
            }
            other => {
                let multiple = matches!(other, PathAction::ImportBin | PathAction::ImportTrack);
                self.file_task(
                    async move {
                        pick("", false, multiple)
                            .await
                            .map(|v| Array::from(&v))
                            .map_err(picker_error)
                    },
                    move |app, files| app.import_files(other, files, None, None),
                )
            }
        }
    }

    pub(super) fn finish_close_project(&mut self) {
        project::discard_history();
        self.browser.current = None;
        self.ui.toasts = Default::default();
        self.ui.dialog = None;
        self.ui.modal_parents.clear();
        self.ui.controls.focus(None);
        let proxy = self.proxy.clone();
        self.screen = Screen::Launcher(Box::new(LauncherScreen::new(&self.reactive, move || {
            let _ = proxy.send_event(Event::Wake);
        })));
        self.refresh_catalog();
    }

    pub(super) fn close_project(&mut self) {
        if self.browser.recording.is_some() {
            self.report("Stop recording before closing the project.");
            return;
        }
        self.file_task(async move { Ok(save_if_dirty().await) }, |app, result| {
            let result = result.and_then(|()| {
                if project::has_unpublished_edits() {
                    Err("Project changed during save. Close again to save new changes.".into())
                } else {
                    Ok(())
                }
            });
            match result {
                Ok(()) => app.finish_close_project(),
                Err(error) => app.close_save_failed(error),
            }
            Ok(())
        });
    }

    pub(super) fn install_browser_input(&self) {
        use winit::event::Ime;
        let proxy = self.proxy.clone();
        let send = Closure::<dyn Fn(String, bool)>::new(move |text: String, commit: bool| {
            let event = if commit && !text.is_empty() {
                Ime::Commit(text)
            } else {
                let end = text.len();
                Ime::Preedit(text, Some((end, end)))
            };
            let _ = proxy.send_event(Event::BrowserIme(event));
        });
        let done = self.complete_later();
        let fullscreen = Closure::<dyn Fn(bool)>::new(move |active| {
            done(Box::new(move |app| {
                if let Screen::Editor(editor) = &mut app.screen {
                    editor.fullscreen = active;
                    editor.reveal_controls();
                }
                Ok(())
            }));
        });
        install(&crate::canvas(), &send, &fullscreen);
        fullscreen.forget();
        send.forget();
        // Winit returns success before the browser grants or refuses pointer
        // lock. Reconcile the actual owner after the current input dispatch.
        let document = web_sys::window().unwrap().document().unwrap();
        let done = self.complete_later();
        let sync_lock = Closure::<dyn Fn(web_sys::Event)>::new(move |event: web_sys::Event| {
            let rejected = event.type_() == "pointerlockerror";
            done(Box::new(move |app| {
                let document = web_sys::window().unwrap().document().unwrap();
                let locked =
                    document.pointer_lock_element().as_ref() == Some(crate::canvas().as_ref());
                if app.ui.gesture.pointer_lock().is_none() {
                    if locked {
                        // The button was released while the request was pending.
                        document.exit_pointer_lock();
                    }
                } else if locked {
                    app.ui.pointer_lock_granted = Some(true);
                } else if app.ui.pointer_lock_granted == Some(true) {
                    // Escape releases at the OS cursor, which may be far from
                    // the wrapped software cursor. End the gesture there.
                    app.cancel_input();
                } else if rejected {
                    // Continue with absolute positions until the next press.
                    app.ui.pointer_lock_granted = Some(false);
                    app.release_timeline_pointer();
                    if let Gesture::Scrub { lock, .. } = &mut app.ui.gesture {
                        *lock = None;
                    }
                    app.window().request_redraw();
                }
                Ok(())
            }));
        });
        for event in ["pointerlockchange", "pointerlockerror"] {
            document
                .add_event_listener_with_callback(event, sync_lock.as_ref().unchecked_ref())
                .unwrap();
        }
        sync_lock.forget();
        let guard = Closure::<dyn Fn(web_sys::Event)>::new(|event: web_sys::Event| {
            if project::has_unpublished_edits() {
                event.prevent_default();
            }
        });
        web_sys::window()
            .unwrap()
            .add_event_listener_with_callback("beforeunload", guard.as_ref().unchecked_ref())
            .unwrap();
        guard.forget();
        self.load_recent();
        self.watch_devices();
        let done = self.complete_later();
        let drop =
            Closure::<dyn Fn(Promise, f32, f32)>::new(move |files: Promise, x: f32, y: f32| {
                let files = JsFuture::from(files);
                done(Box::new(move |app| {
                    app.file_task(
                        async move { files.await.map_err(error) },
                        move |app, files| {
                            if app.ui.dialog.is_some() {
                                return Err("Close the dialog before dropping files".into());
                            }
                            let files = Array::from(&files);
                            if files.length() == 1
                                && let Ok(name) = Reflect::get(&files.get(0), &"name".into())
                                && name
                                    .as_string()
                                    .is_some_and(|s| project::is_project_path(Path::new(&s)))
                            {
                                app.file_task(prepare_selected(files.get(0)), Self::open_file);
                                return Ok(());
                            }
                            if !matches!(app.screen, Screen::Editor(_)) {
                                return Err("Open a project before dropping media".into());
                            }
                            let point = Vec2::new(x, y);
                            let tracks = app
                                .layout()
                                .and_then(|layout| layout.tracks)
                                .filter(|bounds| bounds.contains(point));
                            let placement = if let Some(rect) = tracks {
                                let timeline = &app.active_editor()?.timeline;
                                let point = point - rect.min;
                                Some(
                                    timeline
                                        .external_drop_placement(point)
                                        .ok_or("Drop media on a timeline track")?,
                                )
                            } else {
                                None
                            };
                            app.import_files(
                                if placement.is_some() {
                                    PathAction::ImportTrack
                                } else {
                                    PathAction::ImportBin
                                },
                                files,
                                placement,
                                None,
                            )
                        },
                    );
                    Ok(())
                }));
            });
        listen(&crate::canvas(), &drop);
        drop.forget();
    }
}

async fn read_text_file(file: &File) -> Result<String, String> {
    if file.size() > project::MAX_TEXT_FILE_BYTES as f64 {
        return Err(format!("{} exceeds the text file size limit", file.name()));
    }
    let data = JsFuture::from(file.array_buffer()).await.map_err(error)?;
    String::from_utf8(js_sys::Uint8Array::new(&data).to_vec())
        .map_err(|_| format!("{} requires UTF-8 text", file.name()))
}

async fn resolve(value: JsValue) -> Result<File, String> {
    if let Some(handle) = value.dyn_ref::<Handle>() {
        access(handle, "read").await.map_err(error)?;
        return JsFuture::from(handle.get_file())
            .await
            .map_err(error)?
            .dyn_into()
            .map_err(error);
    }
    value
        .dyn_into::<File>()
        .map_err(|_| "Choose a media file".into())
}

fn media_key(key: &str, doc: &project::Project, name: &str) -> String {
    format!(
        "{key}:{}:{}",
        doc.asset_id(name),
        doc.asset_files[name].path().display()
    )
}

async fn stored_file(key: &str, doc: &project::Project, name: &str) -> Result<JsValue, String> {
    let id = media_key(key, doc, name);
    let mut stored = lookup(&id).await.map_err(error)?;
    if stored.is_undefined() {
        let legacy = format!("{key}:{}", doc.asset_id(name));
        stored = lookup(&legacy).await.map_err(error)?;
        if !stored.is_undefined() {
            store_file(&id, &stored).await.map_err(error)?;
        }
    }
    Ok(stored)
}

// .ts may be TypeScript source or a playable MPEG transport stream.
fn transport_stream(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("ts"))
}

// A companion file (for example CSV or NumPy) has no timeline decoder.
fn bound_modifier(asset: &project::Asset) -> bool {
    asset
        .browser_media::<Arc<ika::compositing::CubeLut>>()
        .is_some()
        || asset.browser_media::<Imported>().is_some()
}
fn modifier_file(path: &Path) -> bool {
    imported_masks::accepts(path) || lut_file(path)
}
fn lut_file(path: &Path) -> bool {
    path.extension().is_some_and(|ext| {
        ["cube", "spi1d", "spi3d"]
            .iter()
            .any(|s| ext.eq_ignore_ascii_case(s))
    })
}

fn companion_file(name: &str, path: &Path) -> bool {
    modifier_file(path)
        || name.starts_with("ebi/")
            && (matches!(
                file_kind(path),
                None | Some(FileKind::Visual(VisualMediaKind::Manim))
            ) || transport_stream(path))
}

// Ebi resolves data and image dependencies synchronously while preparing a scene.
// Keep bounded encoded inputs, never a readback of the preview bitmap.
async fn bind_project_resources(
    key: &str,
    project: &mut project::Project,
    selected: &HashMap<String, File>,
) -> Result<(), String> {
    if project.text_files.iter().next().is_none()
        && !project
            .asset_files
            .values()
            .any(|asset| modifier_file(asset.path()))
    {
        return Ok(());
    }
    let mut remaining = 64 * 1024 * 1024usize;
    for asset in project.asset_files.values() {
        if let Some(bytes) = asset.browser_media::<Vec<u8>>() {
            remaining = remaining.saturating_sub(bytes.len());
        } else if bound_modifier(asset) {
            remaining = remaining.saturating_sub(asset.snapshot()?.len() as usize);
        }
    }
    let files = project.asset_files.clone();
    // Give required data precedence over opportunistic image caching on reopen.
    let mut pending = files
        .iter()
        .filter(|(_, asset)| {
            !asset.has_bound_reader()
                && !bound_modifier(asset)
                && asset.browser_media::<Vec<u8>>().is_none()
                && asset.browser_media::<ika::video::Source>().is_none()
        })
        .collect::<Vec<_>>();
    pending.sort_by_key(|(name, asset)| !companion_file(name, asset.path()));
    for (name, asset) in pending {
        if !companion_file(name, asset.path())
            && !matches!(
                file_kind(asset.path()),
                Some(FileKind::Visual(
                    VisualMediaKind::Image | VisualMediaKind::Svg | VisualMediaKind::Asciinema
                ))
            )
        {
            continue;
        }
        let file = if let Some(file) = selected.get(name) {
            file.clone()
        } else if let Ok(file) = resolve(stored_file(key, project, name).await?).await {
            file
        } else {
            continue;
        };
        if file.size() > remaining as f64 {
            if selected.contains_key(name) && companion_file(name, asset.path()) {
                return Err(format!(
                    "Data file {name} exceeds the remaining resource budget of {remaining} bytes"
                ));
            }
            continue;
        }
        let data = JsFuture::from(file.array_buffer()).await.map_err(error)?;
        let bytes = js_sys::Uint8Array::new(&data).to_vec();
        if transport_stream(asset.path())
            && (bytes.contains(&0) || std::str::from_utf8(&bytes).is_err())
        {
            if selected.contains_key(name) {
                return Err(format!(
                    "{name} is neither a supported video nor UTF-8 source"
                ));
            }
            continue;
        }
        remaining = remaining.saturating_sub(bytes.len());
        let mut backing = asset.clone();
        if !backing.is_bound() {
            backing = project::Asset::browser_file(asset.path(), bytes.len() as u64);
        }
        if imported_masks::accepts(asset.path()) {
            // Let input and rendering run between batches of mask decodes.
            let mut start = js_sys::Date::now();
            let cooperate = async || {
                if js_sys::Date::now() - start >= 4. {
                    let timer = Promise::new(&mut |resolve, reject| {
                        if let Err(e) = web_sys::window()
                            .unwrap()
                            .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 0)
                        {
                            let _ = reject.call1(&JsValue::UNDEFINED, &e);
                        }
                    });
                    JsFuture::from(timer).await.map_err(error)?;
                    start = js_sys::Date::now();
                }
                Ok(())
            };
            let saved = if selected.contains_key(name) {
                None
            } else {
                let id = format!("{}:analysis", media_key(key, project, name));
                let Some(inputs) = lookup(&id).await.map_err(error)?.as_string() else {
                    tracing::warn!("Relink {name} to validate its analysis inputs");
                    continue;
                };
                Some(serde_json::from_str(&inputs).map_err(|e| e.to_string())?)
            };
            match Imported::read(asset.path(), bytes, project, saved, cooperate).await {
                Ok(cache) => backing.bind_browser_media(cache),
                Err(e) if selected.contains_key(name) => return Err(e),
                Err(e) => tracing::warn!("Cannot reopen analysis {name}: {e}"),
            }
        } else if lut_file(asset.path()) {
            let lut = match std::str::from_utf8(&bytes)
                .map_err(|_| "invalid UTF-8")
                .and_then(|text| ika::compositing::grading::parse_lut(asset.path(), text))
            {
                Ok(lut) => lut,
                Err(reason) if selected.contains_key(name) => {
                    return Err(format!("LUT {name}: {reason}"));
                }
                Err(reason) => {
                    tracing::warn!("LUT {name}: {reason}");
                    continue;
                }
            };
            backing.bind_browser_media(lut);
        } else {
            backing.bind_browser_media(bytes);
        }
        Arc::make_mut(&mut project.asset_files).insert(name.clone(), backing);
    }
    Ok(())
}

type Entry = (String, Source, Arc<MediaInfo>);
fn entry(name: String, source: Source, mut info: MediaInfo) -> Entry {
    info.source = info.source.with_project_path(name.clone());
    (name, source, Arc::new(info))
}

// Ebi modules and media referenced by a dropped scene belong in the bin.
// Inspect the entire batch before reporting errors, since a module need
// not be valid as a standalone animation.
fn dropped_clips(
    project: &project::Project,
    entries: &[Entry],
    scripts: Vec<(usize, String)>,
    duration: project::Time,
) -> Result<Vec<Arc<MediaInfo>>, String> {
    let mut dependencies = HashSet::new();
    let mut clips: Vec<_> = entries
        .iter()
        .map(|(name, _, info)| (name.clone(), Ok(info.clone())))
        .collect();
    for (index, name) in scripts {
        let clip = shrimply_media_import::inspect_project_ebi_bundle(project, &name, duration).map(
            |(info, paths)| {
                dependencies.extend(paths.into_iter().filter(|path| *path != name));
                Arc::new(info)
            },
        );
        clips.insert(index, (name, clip));
    }
    clips
        .into_iter()
        .filter(|(name, _)| !dependencies.contains(name))
        .map(|(_, clip)| clip)
        .collect()
}

impl Editor {
    fn add_sources(&mut self, entries: Vec<Entry>) {
        for (_, source, info) in entries {
            let path = info.source.path().to_owned();
            if info.source.has_bound_reader() {
                project::media_stored(&path);
            }
            self.media
                .sources
                .borrow_mut()
                .files
                .insert(path.clone(), source);
            self.timeline.media_info.insert(path, info);
        }
        if let Err(error) = self.sync_browser_waveforms(true) {
            tracing::warn!(%error, "Could not read browser audio waveform");
        }
    }
}

impl App {
    pub(super) fn prepare_ebi_resources(&mut self) -> Result<(), String> {
        let mut doc = self.active_editor()?.session.project.borrow().clone();
        if doc.asset_files.is_empty() {
            return Ok(());
        }
        let original = doc.asset_files.clone();
        let key = self.browser.key.clone();
        self.file_task(
            async move {
                bind_project_resources(&key, &mut doc, &HashMap::new()).await?;
                Ok(doc.asset_files)
            },
            move |app, files| {
                let editor = app.active_editor()?;
                let mut project = editor.session.project.borrow_mut();
                if Arc::ptr_eq(&original, &project.asset_files) && !Arc::ptr_eq(&original, &files) {
                    project.asset_files = files;
                    drop(project);
                    playback_state::refresh_project(
                        &editor.session.playback_state,
                        playback_state::ProjectChange {
                            video: true,
                            inspector: true,
                            ..Default::default()
                        },
                    );
                }
                Ok(())
            },
        );
        Ok(())
    }

    pub(super) fn attach_generated_audio(&mut self, save: bool) -> Result<(), String> {
        let Screen::Editor(editor) = &self.screen else {
            return Ok(());
        };
        let project = editor.session.project.borrow();
        let mut pending = Vec::new();
        for (name, asset) in project.asset_files.iter() {
            if asset.has_bound_reader()
                && !editor
                    .media
                    .sources
                    .borrow()
                    .files
                    .contains_key(asset.path())
            {
                let bytes = asset.read()?;
                let options = web_sys::FilePropertyBag::new();
                if let Some(mime) = &asset.browser_mime {
                    options.set_type(mime);
                }
                let file = File::new_with_u8_array_sequence_and_options(
                    &Array::of1(&js_sys::Uint8Array::from(bytes.as_slice())),
                    &asset.path().to_string_lossy(),
                    &options,
                )
                .map_err(error)?;
                pending.push((
                    media_key(&self.browser.key, &project, name),
                    name.clone(),
                    asset.path().to_owned(),
                    file,
                ));
            }
        }
        drop(project);
        if pending.is_empty() {
            if save {
                self.write_task(project::save(), |_, ()| Ok(()));
            }
            return Ok(());
        }
        self.file_task(
            async move {
                let mut sources = Vec::new();
                let bindings = Array::new();
                for (key, name, path, file) in pending {
                    bindings.push(&Array::of2(&key.into(), &file));
                    let (source, info) = Source::open(file, path, project::Time::ZERO).await?;
                    sources.push(entry(name, source, info));
                }
                store_files(&bindings, false).await.map_err(|e| {
                    format!(
                        "Could not store audio. {}\nRetry Save before closing.",
                        error(e)
                    )
                })?;
                Ok(sources)
            },
            move |app, sources| {
                app.active_editor()?.add_sources(sources);
                if save {
                    app.write_task(project::save(), |_, ()| Ok(()));
                }
                Ok(())
            },
        );
        Ok(())
    }

    pub(super) fn delete_project(&mut self, entry: launcher::ProjectEntry) -> Result<(), String> {
        let key = entry
            .path
            .ok_or("No project file")?
            .to_string_lossy()
            .to_string();
        self.file_task(
            async move { remove_project(&key).await.map_err(error) },
            |app, _| {
                app.load_recent();
                Ok(())
            },
        );
        Ok(())
    }
    pub(super) fn sample_screen(&mut self) {
        self.file_task(
            async { sample_color().await.map_err(picker_error) },
            |app, color| {
                if let Some(dialog) = &mut app.ui.dialog {
                    dialog.input = Some(TextField::new(
                        color.as_string().ok_or("No color selected")?,
                    ));
                    dialog.edit_color();
                }
                Ok(())
            },
        )
    }

    pub(super) fn paste_browser_content(
        &mut self,
        paste: &shrimply_timeline::scene::ClipboardPaste,
        content: JsValue,
    ) -> Result<(), String> {
        let timeline = &mut self.active_editor()?.timeline;
        if let Some(text) = content.as_string() {
            return timeline.paste_text_at(paste, text);
        }
        let placement = timeline.check_paste(paste)?;
        self.import_files(
            PathAction::ImportTrack,
            Array::of1(&content),
            Some(placement),
            None,
        )
    }

    // Binding keys include the new asset ID or a unique relink path.
    fn discard_import(
        &mut self,
        bindings: Array,
        finish: impl FnOnce(&mut App) -> Result<(), String> + 'static,
    ) -> Result<(), String> {
        if bindings.length() == 0 {
            return finish(self);
        }
        self.file_task(
            async move { store_files(&bindings, true).await.map_err(error) },
            move |app, _| finish(app),
        );
        Ok(())
    }

    fn import_files(
        &mut self,
        action: PathAction,
        files: Array,
        placement: Option<shrimply_timeline::import_queue::Placement>,
        recording: Option<capture::Recording>,
    ) -> Result<(), String> {
        if files.length() == 0 {
            return Ok(());
        }
        let key = self.browser.key.clone();
        if matches!(
            action,
            PathAction::SpeechAudio(_) | PathAction::CaptionAudio(_)
        ) {
            self.file_task(
                async move {
                    let value = files.get(0);
                    let file = resolve(value).await?;
                    let path = PathBuf::from(uuid::Uuid::new_v4().to_string()).join(file.name());
                    let (_, info) = Source::open(file, path, project::Time::ZERO).await?;
                    if info.visual_kind.is_some() || info.audio_streams != 1 {
                        return Err("Choose an audio file for the speech reference".into());
                    }
                    Ok(info.source)
                },
                move |app, asset| match action {
                    PathAction::CaptionAudio(i) => {
                        app.edit_caption(caption::Edit::Audio(i, Some(asset)))
                    }
                    PathAction::SpeechAudio(property) => {
                        let editor = app.active_editor()?;
                        editor.inspector.apply_speech_control(
                            &property.target,
                            &property.control,
                            shrimply_inspector::tts::Change::Audio(Some(asset)),
                        )?;
                        editor.reload_document();
                        Ok(())
                    }
                    _ => unreachable!(),
                },
            );
            return Ok(());
        }
        let recorded = recording.is_some();
        let track = matches!(action, PathAction::ImportTrack);
        let duration = self.active_editor()?.timeline.default_visual_duration();
        let revision = project::history_revision();
        let mut candidate = self.active_editor()?.session.project.borrow().clone();
        let relink = if let PathAction::Relink(path) = &action {
            Some(path.clone())
        } else {
            None
        };
        let relinking = relink.is_some();
        self.file_task(
            async move {
                let mut entries = Vec::new();
                let mut resolved = Vec::new();
                let mut first_script = None;
                let bindings = Array::new();
                for value in files.iter() {
                    let (relative, value) = if Array::is_array(&value) {
                        let pair = Array::from(&value);
                        (pair.get(0).as_string(), pair.get(1))
                    } else {
                        (None, value)
                    };
                    let file = resolve(value.clone()).await?;
                    let path = PathBuf::from(relative.unwrap_or_else(|| file.name()));
                    let script = relink.is_none()
                        && file_kind(&path) == Some(FileKind::Visual(VisualMediaKind::Ebi));
                    if script {
                        first_script.get_or_insert(path.clone());
                    }
                    resolved.push((value, file, path, script));
                }
                let prefix = first_script
                    .map(|path| {
                        let names = resolved
                            .iter()
                            .map(|(_, _, path, _)| path.to_string_lossy().into_owned())
                            .collect::<Vec<_>>();
                        shrimply_editing_api::ebi_files::prefix(&candidate, &path, &names)
                    })
                    .transpose()?;
                let mut script_entries = Vec::new();
                let mut selected = HashMap::new();
                for (value, file, mut path, script) in resolved {
                    // Ordinary media directories often include unrelated text files.
                    if prefix.is_none()
                        && !modifier_file(&path)
                        && path.components().count() > 1
                        && file_kind(&path).is_none()
                        && !file.type_().starts_with("audio/")
                    {
                        continue;
                    }
                    let logical = prefix
                        .as_ref()
                        .map(|prefix| format!("{prefix}/{}", path.display()))
                        .or_else(|| {
                            let name = format!("ebi/{}", path.display());
                            (!track
                                && relink.is_none()
                                && !recorded
                                && companion_file(&name, &path)
                                && candidate
                                    .text_files
                                    .iter()
                                    .any(|(p, _)| p.starts_with("ebi/")))
                            .then_some(name)
                        })
                        .filter(|_| {
                            !file.type_().starts_with("audio/") || file_kind(&path).is_some()
                        });
                    if script {
                        let name = logical.expect("Ebi source directory");
                        let text = read_text_file(&file).await?;
                        candidate
                            .text_files
                            .write(name.clone(), text.into(), None)?;
                        script_entries.push((entries.len() + script_entries.len(), name));
                        continue;
                    }
                    if relink.is_some() || candidate.asset_files.values().any(|v| v.path() == path)
                    {
                        path = PathBuf::from(uuid::Uuid::new_v4().to_string()).join(path);
                    }
                    let input = file.clone();
                    let data = modifier_file(&path)
                        || logical
                            .as_ref()
                            .or(relink.as_ref())
                            .is_some_and(|name| companion_file(name, &path));
                    let media = if data && !transport_stream(&path) {
                        None
                    } else {
                        match Source::open(file, path.clone(), duration).await {
                            Ok(media) => Some(media),
                            Err(_) if data => None,
                            Err(e) => return Err(e),
                        }
                    };
                    let asset = match &media {
                        Some((_, info)) => info.source.clone(),
                        None => project::Asset::browser_file(path, input.size() as u64),
                    };
                    let name = if let Some(name) = &relink {
                        let previous = candidate
                            .asset_files
                            .get(name)
                            .ok_or("Relink target no longer exists")?;
                        let was_data = if !companion_file(name, previous.path()) {
                            Some(false)
                        } else if !transport_stream(previous.path())
                            || previous.browser_media::<Vec<u8>>().is_some()
                        {
                            Some(true)
                        } else if previous.browser_media::<ika::video::Source>().is_some()
                            || candidate
                                .video_items()
                                .any(|item| item.file.path() == previous.path())
                            || candidate
                                .audio_items()
                                .any(|item| item.file.path() == previous.path())
                        {
                            Some(false)
                        } else {
                            // An offline, bin-only .ts has no known role until it is reopened.
                            None
                        };
                        if was_data.is_some_and(|data| data != media.is_none())
                            || !shrimply_media_import::bin_file_accepts_source(
                                previous.path(),
                                asset.path(),
                            )
                        {
                            return Err("Choose a replacement of the same media type".into());
                        }
                        let origin = candidate.asset_origin(name).clone();
                        candidate.replace_asset_backing(name, asset, origin)?;
                        name.clone()
                    } else if let Some(name) = logical {
                        candidate.insert_asset(name.clone(), asset)?;
                        name
                    } else {
                        let asset = candidate.register_asset_with_origin(
                            asset,
                            if recorded {
                                project::AssetOrigin::Recording
                            } else {
                                project::AssetOrigin::Imported
                            },
                        )?;
                        asset.project_path().unwrap().to_owned()
                    };
                    selected.insert(name.clone(), input);
                    bindings.push(&Array::of2(
                        &media_key(&key, &candidate, &name).into(),
                        &value,
                    ));
                    if let Some((source, info)) = media {
                        entries.push(entry(name, source, info));
                    }
                }
                if selected.is_empty() && script_entries.is_empty() {
                    return Err("No supported media in the dropped folder".into());
                }
                bind_project_resources(&key, &mut candidate, &selected).await?;
                // Store the original inputs in the same IndexedDB transaction as
                // the file. Reopening an edited project must not bless stale masks.
                for name in selected.keys() {
                    if let Some(cache) = candidate.asset_files[name].browser_media::<Imported>() {
                        let id = format!("{}:analysis", media_key(&key, &candidate, name));
                        let inputs =
                            serde_json::to_string(&cache.inputs).map_err(|e| e.to_string())?;
                        bindings.push(&Array::of2(&id.into(), &inputs.into()));
                    }
                }
                let infos = if track && (!entries.is_empty() || !script_entries.is_empty()) {
                    dropped_clips(&candidate, &entries, script_entries, duration)?
                } else {
                    Vec::new()
                };
                if bindings.length() > 0 {
                    store_files(&bindings, false).await.map_err(error)?;
                }
                Ok((candidate, entries, infos, bindings, files))
            },
            move |app, (candidate, entries, infos, bindings, files)| {
                use capture::Destination;
                if project::history_revision() != revision {
                    return app.discard_import(bindings, move |app| {
                        // A recording has no external copy the user can re-import.
                        if recording.is_some() {
                            return app.import_files(action, files, placement, recording);
                        }
                        Err("Project changed during import. Please try again.".into())
                    });
                }
                let destination = recording.map(|rec| rec.destination(&candidate));
                let targets = match &destination {
                    Some(Destination::Track(req)) => Some((vec![req.key], req.position)),
                    None if placement.is_none() && matches!(action, PathAction::ImportTrack) => {
                        let req = app.pending_add.take().ok_or("Import target expired")?;
                        Some((req.import_targets, req.position))
                    }
                    _ => None,
                };
                let lost_target = matches!(destination, Some(Destination::Bin));
                let action = if lost_target
                    || matches!(action, PathAction::ImportTrack) && infos.is_empty()
                {
                    PathAction::ImportBin
                } else {
                    action
                };
                let editor = app.active_editor()?;
                let mut notice =
                    lost_target.then(|| "Recording target or device changed".to_owned());
                let (commit, refresh_media) =
                    if let Some(Destination::Live(address, offset)) = destination {
                        let (_, _, info) = &entries[0];
                        let mut candidate = candidate;
                        let source = info.source.clone();
                        match candidate
                            .item_mut(&address)
                            .ok_or("Live clip no longer exists")?
                        {
                            project::ItemMut::Video(item) => {
                                item.file = source;
                                item.source_width = info.video_sizes[0].x;
                                item.source_height = info.video_sizes[0].y;
                                item.source_duration = info.duration;
                                item.time_offset = offset;
                                item.mark_live_recorded(Default::default(), &[]);
                            }
                            project::ItemMut::Audio(item) => {
                                item.file = source;
                                item.source_duration = info.duration;
                                item.time_offset = offset;
                                item.mark_live_recorded(Default::default(), &[]);
                            }
                            _ => return Err("Unsupported recording target".into()),
                        }
                        (Some((candidate, "Record live clip")), true)
                    } else {
                        let bin = match action {
                            PathAction::ImportBin | PathAction::Relink(_) => Some(candidate),
                            PathAction::ImportTrack => {
                                // A new take can overlap an existing clip. Retain its
                                // media even if the timeline rejects the placement.
                                let fallback = recorded.then(|| candidate.clone());
                                match editor.timeline.import_media(
                                    candidate,
                                    infos,
                                    placement,
                                    targets
                                        .as_ref()
                                        .map(|(keys, time)| (keys.as_slice(), *time)),
                                ) {
                                    Ok(()) => None,
                                    Err(e) if recorded => {
                                        notice = Some(e);
                                        fallback
                                    }
                                    Err(e) => {
                                        return app.discard_import(bindings, move |_| Err(e));
                                    }
                                }
                            }
                            _ => return Err("This setting needs a native file path".into()),
                        };
                        let label = if relinking {
                            "Relink media"
                        } else {
                            "Import media"
                        };
                        (bin.map(|c| (c, label)), false)
                    };
                let refresh = commit.is_some();
                if let Some((candidate, label)) = commit {
                    project::commit_edit_checked(&candidate, label)?;
                    *editor.session.project.borrow_mut() = candidate;
                }
                editor.add_sources(entries);
                if refresh {
                    playback_state::refresh_project(
                        &editor.session.playback_state,
                        playback_state::ProjectChange {
                            video: true,
                            audio: refresh_media || relinking,
                            audio_beats: relinking,
                            audio_waveforms: relinking,
                            asset_contents: relinking,
                            inspector: true,
                            ..Default::default()
                        },
                    );
                }
                editor.reload_document();
                if relinking
                    && app
                        .ui
                        .dialog
                        .as_ref()
                        .and_then(|dialog| dialog.panel.as_ref())
                        .is_some_and(|panel| panel.category == settings::Page::MissingMedia)
                {
                    app.ui.dialog = None;
                    app.show_missing_media(false);
                } else if !refresh_media {
                    let missing = app.offline_media();
                    if !missing.is_empty() {
                        app.ui.toasts.push(format!(
                            "Offline media: {}. Relink using File Properties.",
                            missing.join(", ")
                        ));
                    }
                }
                if let Some(reason) = notice {
                    app.report(format!(
                        "{reason}. The recording was saved in the media bin."
                    ));
                }
                Ok(())
            },
        );
        Ok(())
    }

    pub(super) fn show_media_folder(&mut self, _path: &Path) {
        self.report("Browser file handles do not grant access to the containing folder.");
    }
}
