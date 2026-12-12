//! File System Access adapters for the launcher's and editor's path actions.
use super::*;
mod capture;
mod export;
use crate::editor::browser::Source;
pub(super) use export::Export;
use js_sys::{Array, Promise, Reflect};
use shrimply_media_import::MediaInfo;
use shrimply_project_document::project::{self, ProjectPreparation, creation::NewProject};
use std::cell::RefCell;
use std::path::Path;
use wasm_bindgen::{JsCast, JsValue, prelude::*};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::File;
use web_sys::FileSystemFileHandle as Handle;

#[wasm_bindgen(module = "/web/files.js")]
extern "C" {
    #[wasm_bindgen(catch)]
    pub(super) async fn pick(name: &str, project: bool, multiple: bool)
    -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    async fn recent() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    async fn access(handle: &Handle) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    async fn remember(handle: &Handle, entry: JsValue) -> Result<JsValue, JsValue>;
    fn listen(canvas: &web_sys::HtmlCanvasElement, drop: &Closure<dyn Fn(Promise, f32, f32)>);
}

type Completion = Box<dyn FnOnce(&mut App) -> Result<(), String>>;

#[derive(Default)]
pub(super) struct Files {
    pub(super) busy: bool,
    completions: Rc<RefCell<Vec<Completion>>>,
    recent: Vec<(launcher::ProjectEntry, Handle)>,
    current: Option<Handle>,
    key: String,
    recording: Option<capture::Recording>,
}

impl Files {
    pub(super) fn catalog(&self) -> launcher::ProjectCatalog {
        launcher::ProjectCatalog {
            projects: self.recent.iter().map(|(p, _)| p.clone()).collect(),
            servers: Vec::new(),
        }
    }
}

pub(super) fn error(e: JsValue) -> String {
    if e.dyn_ref::<web_sys::DomException>()
        .is_some_and(|ex| ex.name() == "AbortError")
    {
        String::new()
    } else {
        format!("{e:?}")
    }
}

async fn prepare(handle: Handle) -> Result<project::PreparedProject, String> {
    access(&handle).await.map_err(error)?;
    if project::has_unpublished_edits() {
        project::save().await?;
    }
    match project::prepare_project(handle).await? {
        ProjectPreparation::Ready(p) => Ok(p),
        ProjectPreparation::FrameGridRepair(_) => {
            Err("This project needs frame grid repair before opening.".into())
        }
    }
}

impl App {
    pub(super) fn complete_later(&self) -> impl Fn(Completion) + Clone + use<> {
        let queue = self.browser.completions.clone();
        let proxy = self.proxy.clone();
        move |result| {
            queue.borrow_mut().push(result);
            let _ = proxy.send_event(Event::Wake);
        }
    }

    pub(super) fn poll_files(&mut self) {
        self.poll_capture();
        let pending = self.browser.completions.take();
        for callback in pending {
            if let Err(e) = callback(self)
                && !e.is_empty()
            {
                self.report(e);
            }
            self.window().request_redraw();
        }
    }

    pub(super) fn file_task<T: 'static>(
        &mut self,
        task: impl Future<Output = Result<T, String>> + 'static,
        finish: impl FnOnce(&mut App, T) -> Result<(), String> + 'static,
    ) {
        if self.browser.busy {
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
                    let handle = Reflect::get(&row, &"handle".into())
                        .map_err(error)?
                        .dyn_into::<Handle>()
                        .map_err(error)?;
                    rows.push((entry, handle));
                }
                rows.sort_by_key(|(entry, _)| std::cmp::Reverse(entry.opened_at));
                app.browser.recent = rows;
                app.refresh_catalog();
                Ok(())
            }));
        });
    }

    async fn remember_file(handle: &Handle, project: &project::Project) -> Result<String, String> {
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
        remember(handle, value)
            .await
            .map_err(error)?
            .as_string()
            .ok_or("Project storage unavailable".into())
    }

    fn open_file(
        &mut self,
        (handle, mut prepared): (Handle, project::PreparedProject),
    ) -> Result<(), String> {
        let duration = preferences::snapshot(&self.preferences).default_visual_duration;
        self.file_task(
            async move {
                let doc = prepared.document_mut();
                let key = Self::remember_file(&handle, doc).await?;
                let mut missing = Vec::new();
                let mut sources = Vec::new();
                for (name, asset) in doc.asset_files.iter() {
                    let id = format!("{key}:{}", doc.asset_id(name));
                    let stored = lookup(&id).await.map_err(error)?;
                    let result = async {
                        let file = resolve(stored).await?;
                        Source::open(file, asset.path().to_owned(), duration).await
                    }
                    .await;
                    let Ok((source, info)) = result else {
                        missing.push(name.clone());
                        continue;
                    };
                    sources.push((name.clone(), source, info));
                }
                for (name, _, info) in &sources {
                    Arc::make_mut(&mut doc.asset_files).insert(name.clone(), info.source.clone());
                }
                doc.bind_project_files();
                Ok((handle, prepared, key, sources, missing))
            },
            |app, (handle, prepared, key, sources, missing)| {
                let session = EditorSession::new(
                    project::activate_project(prepared),
                    app.preferences.clone(),
                )?;
                app.enter_editor(session);
                app.active_editor()?.add_sources(sources);
                app.browser.current = Some(handle);
                app.browser.key = key;
                app.load_recent();
                if !missing.is_empty() {
                    app.status = format!(
                        "Offline media: {}. Relink using File Properties.",
                        missing.join(", ")
                    );
                }
                Ok(())
            },
        );
        Ok(())
    }

    pub(super) fn open_listed(&mut self, entry: &launcher::ProjectEntry) -> Result<(), String> {
        let handle = self
            .browser
            .recent
            .iter()
            .find(|(e, _)| e.path == entry.path)
            .ok_or("Missing recent project")?
            .1
            .clone();
        self.file_task(
            async move {
                let p = prepare(handle.clone()).await?;
                Ok((handle, p))
            },
            Self::open_file,
        );
        Ok(())
    }

    pub(super) fn open_path(&mut self, action: PathAction) {
        if self.browser.recording.is_some() {
            self.report("Stop recording first");
            return;
        }
        match action {
            PathAction::New(request) => {
                self.file_task(
                    async move {
                        let (size, fps) =
                            request.settings.settings().ok_or("Invalid frame rate")?;
                        let project =
                            NewProject::from_settings(&request.name, size, fps, &request.tags)?
                                .into_document();
                        let handle = pick(&format!("{}.shrimp", project.name), true, false)
                            .await
                            .map_err(error)?
                            .dyn_into::<Handle>()
                            .map_err(error)?;
                        if project::has_unpublished_edits() {
                            project::save().await?;
                        }
                        let p = project::create_project_file(handle.clone(), project).await?;
                        Ok((handle, p))
                    },
                    Self::open_file,
                );
            }
            PathAction::Open => self.file_task(
                async {
                    let selected = pick("", true, false).await.map_err(error)?;
                    let handle = Array::from(&selected)
                        .get(0)
                        .dyn_into::<Handle>()
                        .map_err(error)?;
                    let p = prepare(handle.clone()).await?;
                    Ok((handle, p))
                },
                Self::open_file,
            ),
            PathAction::SaveAs => {
                let name = self.browser.current.as_ref().unwrap().name();
                let old = self.browser.key.clone();
                let project = project::committed_project().unwrap();
                self.file_task(
                    async move {
                        let handle = pick(&name, true, false)
                            .await
                            .map_err(error)?
                            .dyn_into::<Handle>()
                            .map_err(error)?;
                        let key = Self::remember_file(&handle, &project).await?;
                        if key != old {
                            for name in project.asset_files.keys() {
                                let id = project.asset_id(name);
                                let value = lookup(&format!("{old}:{id}")).await.map_err(error)?;
                                if !value.is_undefined() {
                                    store_file(&format!("{key}:{id}"), &value)
                                        .await
                                        .map_err(error)?;
                                }
                            }
                        }
                        project::save_as(handle.clone()).await?;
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
                            .map_err(error)
                    },
                    move |app, files| app.import_files(other, files, None, None),
                )
            }
        }
    }

    pub(super) fn close_project(&mut self) {
        if self.browser.recording.is_some() {
            self.report("Stop recording before closing the project.");
            return;
        }
        self.file_task(
            async {
                if project::has_unpublished_edits() {
                    project::save().await?;
                }
                Ok(())
            },
            |app, ()| {
                if project::has_unpublished_edits() {
                    return Err(
                        "Project changed during save. Close again to save new changes.".into(),
                    );
                }
                app.browser.current = None;
                app.ui.dialog = None;
                app.ui.controls.focus(Some(Action::Search));
                let proxy = app.proxy.clone();
                app.screen =
                    Screen::Launcher(Box::new(LauncherScreen::new(&app.reactive, move || {
                        let _ = proxy.send_event(Event::Wake);
                    })));
                app.refresh_catalog();
                Ok(())
            },
        );
    }

    pub(super) fn install_drops(&self) {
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
                let done = done.clone();
                spawn_local(async move {
                    let files = files.await;
                    done(Box::new(move |app| {
                        if app.browser.busy
                            || app.browser.recording.is_some()
                            || app.ui.dialog.is_some()
                        {
                            return Ok(());
                        }
                        let files = Array::from(&files.map_err(error)?);
                        if files.length() == 1
                            && let Some(handle) = files.get(0).dyn_ref::<Handle>().cloned()
                            && project::is_project_path(Path::new(&handle.name()))
                        {
                            app.file_task(
                                async move {
                                    let p = prepare(handle.clone()).await?;
                                    Ok((handle, p))
                                },
                                Self::open_file,
                            );
                            return Ok(());
                        }
                        let point = Vec2::new(x, y);
                        let tracks = app
                            .layout()
                            .and_then(|layout| layout.tracks)
                            .filter(|bounds| bounds.contains(point));
                        app.import_files(
                            if tracks.is_some() {
                                PathAction::ImportTrack
                            } else {
                                PathAction::ImportBin
                            },
                            files,
                            tracks.map(|rect| point - rect.min),
                            None,
                        )
                    }));
                });
            });
        listen(&crate::canvas(), &drop);
        drop.forget();
    }
}

#[wasm_bindgen(module = "/web/files.js")]
extern "C" {
    #[wasm_bindgen(catch)]
    async fn lookup(key: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch,js_name=storeFile)]
    async fn store_file(key: &str, file: &JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch,js_name=removeProject)]
    async fn remove_project(key: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch,js_name=sampleColor)]
    async fn sample_color() -> Result<JsValue, JsValue>;
}

async fn resolve(value: JsValue) -> Result<File, String> {
    if let Some(handle) = value.dyn_ref::<Handle>() {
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

impl Editor {
    fn add_sources(&mut self, entries: Vec<(String, Source, MediaInfo)>) {
        for (name, source, mut info) in entries {
            info.source = info.source.with_project_path(name.clone());
            self.media
                .sources
                .insert(info.source.path().to_path_buf(), source);
            self.timeline.media_info.insert(name, Arc::new(info));
        }
    }
}

impl App {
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
            async { sample_color().await.map_err(error) },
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

    fn import_files(
        &mut self,
        action: PathAction,
        files: Array,
        point: Option<Vec2>,
        recording: Option<capture::Recording>,
    ) -> Result<(), String> {
        if files.length() == 0 {
            return Ok(());
        }
        let key = self.browser.key.clone();
        if let Some(point) = point
            && !self.active_editor()?.timeline.external_drop_target(point)
        {
            return Err("Drop media on a timeline track".into());
        }
        let recorded = recording.is_some();
        let duration = self.active_editor()?.timeline.default_visual_duration;
        let mut candidate = self.active_editor()?.session.project.borrow().clone();
        let relink = if let PathAction::Relink(path) = &action {
            Some(path.clone())
        } else {
            None
        };
        self.file_task(
            async move {
                let mut entries = Vec::new();
                for value in files.iter() {
                    let file = resolve(value.clone()).await?;
                    let mut path = PathBuf::from(file.name());
                    if candidate.asset_files.values().any(|v| v.path() == path) {
                        path = PathBuf::from(uuid::Uuid::new_v4().to_string()).join(path);
                    }
                    let (source, info) = Source::open(file, path, duration).await?;
                    let name = if let Some(name) = &relink {
                        let origin = candidate.asset_origin(name).clone();
                        candidate.replace_asset_backing(name, info.source.clone(), origin)?;
                        name.clone()
                    } else {
                        let asset = candidate.register_asset_with_origin(
                            info.source.clone(),
                            if recorded {
                                project::AssetOrigin::Recording
                            } else {
                                project::AssetOrigin::Imported
                            },
                        )?;
                        asset.project_path().unwrap().to_owned()
                    };
                    store_file(&format!("{key}:{}", candidate.asset_id(&name)), &value)
                        .await
                        .map_err(error)?;
                    entries.push((name, source, info));
                }
                Ok((candidate, entries))
            },
            move |app, (candidate, entries)| {
                let targets = if let Some(rec) = &recording {
                    Some((vec![rec.request.key], rec.request.position))
                } else if point.is_none() && matches!(action, PathAction::ImportTrack) {
                    let req = app.pending_add.take().ok_or("Import target expired")?;
                    Some((req.import_targets, req.position))
                } else {
                    None
                };
                let editor = app.active_editor()?;
                let names = entries
                    .iter()
                    .map(|(name, _, _)| name.clone())
                    .collect::<Vec<_>>();
                if let Some(address) = recording.and_then(|r| r.address) {
                    let (name, _, info) = &entries[0];
                    let mut candidate = candidate;
                    let source = info.source.clone().with_project_path(name.clone());
                    match candidate
                        .item_mut(&address)
                        .ok_or("Live clip no longer exists")?
                    {
                        project::ItemMut::Video(item) => {
                            item.file = source;
                            item.source_width = info.video_sizes[0].x;
                            item.source_height = info.video_sizes[0].y;
                            item.source_duration = info.duration;
                            item.mark_live_recorded(Default::default(), &[]);
                        }
                        project::ItemMut::Audio(item) => {
                            item.file = source;
                            item.source_duration = info.duration;
                            item.mark_live_recorded(Default::default(), &[]);
                        }
                        _ => return Err("Unsupported recording target".into()),
                    }
                    project::commit_edit_checked(&candidate, "Record live clip")?;
                    *editor.session.project.borrow_mut() = candidate;
                    editor.add_sources(entries);
                    player_state::refresh_project(
                        &editor.session.player_state,
                        player_state::ProjectChange {
                            video: true,
                            audio: true,
                            inspector: true,
                            ..Default::default()
                        },
                    );
                    editor.reload_document();
                    return Ok(());
                }
                let refresh = matches!(action, PathAction::ImportBin | PathAction::Relink(_));
                match action {
                    PathAction::ImportBin | PathAction::Relink(_) => {
                        project::commit_edit_checked(&candidate, "Import media")?;
                        *editor.session.project.borrow_mut() = candidate;
                        editor.add_sources(entries);
                    }
                    PathAction::ImportTrack => {
                        let infos = entries
                            .iter()
                            .map(|(name, _, info)| {
                                let mut info = info.clone();
                                info.source = info.source.with_project_path(name.clone());
                                Arc::new(info)
                            })
                            .collect();
                        editor.timeline.import_media(
                            candidate,
                            infos,
                            point,
                            targets
                                .as_ref()
                                .map(|(keys, time)| (keys.as_slice(), *time)),
                        )?;
                        editor.add_sources(entries);
                    }
                    PathAction::SpeechAudio(property) => {
                        let asset = candidate.asset_files[&names[0]]
                            .clone()
                            .with_project_path(names[0].clone());
                        let previous = editor.session.project.replace(candidate);
                        if let Err(e) = editor.inspector.apply_speech_control(
                            &property.target,
                            &property.control,
                            shrimply_inspector_core::tts::Change::Audio(Some(asset)),
                        ) {
                            editor.session.project.replace(previous);
                            return Err(e);
                        }
                        editor.add_sources(entries);
                    }
                    _ => return Err("This setting needs a native file path".into()),
                }
                if refresh {
                    player_state::refresh_project(
                        &editor.session.player_state,
                        player_state::ProjectChange {
                            inspector: true,
                            ..Default::default()
                        },
                    );
                }
                editor.reload_document();
                Ok(())
            },
        );
        Ok(())
    }
}

impl App {
    pub(super) fn read_clipboard(&self) {
        let read = web_sys::window()
            .unwrap()
            .navigator()
            .clipboard()
            .read_text();
        let done = self.complete_later();
        let target = self.text_action();
        let code = self.code_focused();
        spawn_local(async move {
            let result = JsFuture::from(read).await;
            done(Box::new(move |app| {
                let text = result
                    .map_err(error)?
                    .as_string()
                    .ok_or("No clipboard text")?;
                if target != app.text_action() || code != app.code_focused() {
                    return Ok(());
                }
                crate::window::clipboard::TEXT.set(Some(text));
                let original = app.ui.modifiers;
                app.ui
                    .modifiers
                    .insert(winit::keyboard::ModifiersState::CONTROL);
                let key = winit::keyboard::Key::Character("v".into());
                if code {
                    app.code_key(&key, None);
                } else {
                    app.edit_text(&key, None);
                }
                app.ui.modifiers = original;
                crate::window::clipboard::TEXT.take();
                Ok(())
            }));
        });
    }
    pub(super) fn show_media_folder(&mut self, _path: &Path) {
        self.report("Browser file handles do not grant access to the containing folder.");
    }
}
