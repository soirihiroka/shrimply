//! File System Access adapters for the launcher's and editor's path actions.
use super::*;
mod capture;
pub(super) use capture::recording_sources;
mod export;
use crate::editor::browser::{Source, error};
pub(super) use export::Export;
use js_sys::{Array, Promise, Reflect};
use shrimply_media_import::MediaInfo;
use shrimply_project_document::project::{self, ProjectPreparation, creation::NewProject};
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
    async fn access(handle: &Handle, mode: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    async fn remember(
        handle: &Handle,
        entry: JsValue,
        copy_from: Option<&str>,
    ) -> Result<JsValue, JsValue>;
    fn listen(canvas: &web_sys::HtmlCanvasElement, drop: &Closure<dyn Fn(Promise, f32, f32)>);
}

#[derive(Default)]
pub(super) struct Files {
    pub(super) busy: bool,
    recent: Vec<(launcher::ProjectEntry, Handle)>,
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
            projects: self.recent.iter().map(|(p, _)| p.clone()).collect(),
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

async fn prepare(handle: Handle) -> Result<(Handle, ProjectPreparation), String> {
    access(&handle, "readwrite").await.map_err(error)?;
    if project::has_unpublished_edits() {
        project::save().await?;
    }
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
        if self.export.is_none()
            && !self.browser.busy
            && self.browser.recording.is_none()
            && self.browser.revision != project::history_revision()
        {
            self.browser.revision = project::history_revision();
            if self.status.starts_with("Offline media: ") {
                self.refresh_offline_media();
            }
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
        if self.browser.busy || self.browser.recording.is_some() || self.export.is_some() {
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
                let handle = pick(&format!("{stem}-fix.shrimp"), true, false)
                    .await
                    .map_err(picker_error)?
                    .dyn_into::<Handle>()
                    .map_err(error)?;
                if JsFuture::from(handle.is_same_entry(&source))
                    .await
                    .map_err(error)?
                    .is_truthy()
                {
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

    fn refresh_offline_media(&mut self) {
        let Screen::Editor(editor) = &self.screen else {
            return;
        };
        let doc = editor.session.project.borrow();
        let missing: Vec<_> = doc
            .asset_files
            .iter()
            .filter(|(_, asset)| !editor.media.sources.borrow().contains_key(asset.path()))
            .map(|(name, _)| name.as_str())
            .collect();
        if !missing.is_empty() {
            self.status = format!(
                "Offline media: {}. Relink using File Properties.",
                missing.join(", ")
            );
        } else if self.status.starts_with("Offline media: ") {
            self.status.clear();
        }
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
        let duration = preferences::snapshot(&self.preferences).default_visual_duration;
        self.file_task(
            async move {
                let doc = prepared.document_mut();
                let key = Self::remember_file(&handle, doc, None).await?;
                let mut sources = Vec::new();
                for (name, asset) in doc.asset_files.iter() {
                    let stored = stored_file(&key, doc, name).await?;
                    let result = async {
                        let file = resolve(stored).await?;
                        Source::open(file, asset.path().to_owned(), duration).await
                    }
                    .await;
                    match result {
                        Ok((source, info)) => sources.push(entry(name.clone(), source, info)),
                        Err(error) => tracing::warn!("Could not open linked media {name}: {error}"),
                    }
                }
                for (name, _, info) in &sources {
                    Arc::make_mut(&mut doc.asset_files)
                        .insert(name.clone(), info.snapshot.asset().clone());
                }
                doc.bind_project_files();
                Ok((handle, prepared, key, sources))
            },
            |app, (handle, prepared, key, sources)| {
                if project::has_unpublished_edits() {
                    return Err(
                        "The current project changed while opening. Save and try again.".into(),
                    );
                }
                let session = EditorSession::with_preferences(
                    project::activate_project(prepared),
                    app.preferences.clone(),
                )?;
                app.enter_editor(session);
                app.active_editor()?.add_sources(sources);
                app.browser.current = Some(handle);
                app.browser.key = key;
                app.load_recent();
                app.refresh_offline_media();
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
        self.file_task(prepare(handle), Self::open_file);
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
                            .map_err(picker_error)?
                            .dyn_into::<Handle>()
                            .map_err(error)?;
                        if project::has_unpublished_edits() {
                            project::save().await?;
                        }
                        let p = project::create_project_file(handle.clone(), project).await?;
                        Ok((handle, ProjectPreparation::Ready(p)))
                    },
                    Self::open_file,
                );
            }
            PathAction::Open => self.file_task(
                async {
                    let selected = pick("", true, false).await.map_err(picker_error)?;
                    let handle = Array::from(&selected)
                        .get(0)
                        .dyn_into::<Handle>()
                        .map_err(error)?;
                    prepare(handle).await
                },
                Self::open_file,
            ),
            PathAction::SaveAs => {
                let name = self.browser.current.as_ref().unwrap().name();
                let old = self.browser.key.clone();
                let current = self.browser.current.clone().unwrap();
                self.file_task(
                    async move {
                        let handle = pick(&name, true, false)
                            .await
                            .map_err(picker_error)?
                            .dyn_into::<Handle>()
                            .map_err(error)?;
                        if JsFuture::from(handle.is_same_entry(&current))
                            .await
                            .map_err(error)?
                            .is_truthy()
                        {
                            project::save().await?;
                            return Ok((handle, old));
                        }
                        let key = project::save_to(Some(handle.clone()), async |target, doc| {
                            Self::remember_file(target, doc, Some(&old)).await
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
                        if app.ui.dialog.is_some() {
                            return Err("Close the dialog before dropping files".into());
                        }
                        let files = Array::from(&files.map_err(error)?);
                        if files.length() == 1
                            && let Some(handle) = files.get(0).dyn_ref::<Handle>().cloned()
                            && project::is_project_path(Path::new(&handle.name()))
                        {
                            app.file_task(prepare(handle), Self::open_file);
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
    #[wasm_bindgen(catch,js_name=storeFiles)]
    async fn store_files(bindings: &Array) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch,js_name=removeProject)]
    async fn remove_project(key: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch,js_name=sampleColor)]
    async fn sample_color() -> Result<JsValue, JsValue>;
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

type Entry = (String, Source, Arc<MediaInfo>);
fn entry(name: String, source: Source, mut info: MediaInfo) -> Entry {
    info.source = info.source.with_project_path(name.clone());
    (name, source, Arc::new(info))
}

impl Editor {
    fn add_sources(&mut self, entries: Vec<Entry>) {
        for (_, source, info) in entries {
            let path = info.source.path().to_owned();
            if info.source.has_bound_reader() {
                project::media_stored(&path);
            }
            self.media.sources.borrow_mut().insert(path.clone(), source);
            self.timeline.media_info.insert(path, info);
        }
        if let Err(error) = self.sync_browser_waveforms(true) {
            tracing::warn!(%error, "Could not read browser audio waveform");
        }
    }
}

impl App {
    pub(super) fn attach_generated_audio(&mut self, save: bool) -> Result<(), String> {
        let Screen::Editor(editor) = &self.screen else {
            return Ok(());
        };
        let project = editor.session.project.borrow();
        let mut pending = Vec::new();
        for (name, asset) in project.asset_files.iter() {
            if asset.has_bound_reader() && !editor.media.sources.borrow().contains_key(asset.path())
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
                self.file_task(project::save(), |_, ()| Ok(()));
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
                store_files(&bindings).await.map_err(|e| {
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
                    app.file_task(project::save(), |_, ()| Ok(()));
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
                            shrimply_inspector_core::tts::Change::Audio(Some(asset)),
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
                let bindings = Array::new();
                for value in files.iter() {
                    let file = resolve(value.clone()).await?;
                    let mut path = PathBuf::from(file.name());
                    if relink.is_some() || candidate.asset_files.values().any(|v| v.path() == path)
                    {
                        path = PathBuf::from(uuid::Uuid::new_v4().to_string()).join(path);
                    }
                    let (source, info) = Source::open(file, path, duration).await?;
                    let name = if let Some(name) = &relink {
                        if shrimply_media_import::file_kind(candidate.asset_files[name].path())
                            != shrimply_media_import::file_kind(info.source.path())
                        {
                            return Err("Choose a replacement of the same media type".into());
                        }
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
                    bindings.push(&Array::of2(
                        &media_key(&key, &candidate, &name).into(),
                        &value,
                    ));
                    entries.push(entry(name, source, info));
                }
                store_files(&bindings).await.map_err(error)?;
                Ok((candidate, entries))
            },
            move |app, (candidate, entries)| {
                use capture::Destination;
                let destination = recording.map(|rec| rec.destination(&candidate));
                let targets = match &destination {
                    Some(Destination::Track(req)) => Some((vec![req.key], req.position)),
                    None if point.is_none() && matches!(action, PathAction::ImportTrack) => {
                        let req = app.pending_add.take().ok_or("Import target expired")?;
                        Some((req.import_targets, req.position))
                    }
                    _ => None,
                };
                let lost_target = matches!(destination, Some(Destination::Bin));
                let action = if lost_target {
                    PathAction::ImportBin
                } else {
                    action
                };
                let editor = app.active_editor()?;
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
                let mut notice =
                    lost_target.then(|| "Recording target or device changed".to_owned());
                let bin = match action {
                    PathAction::ImportBin | PathAction::Relink(_) => Some(candidate),
                    PathAction::ImportTrack => {
                        let infos = entries.iter().map(|(_, _, info)| info.clone()).collect();
                        // A new take can overlap an existing clip. Retain its
                        // media even if the timeline rejects the placement.
                        let fallback = recorded.then(|| candidate.clone());
                        match editor.timeline.import_media(
                            candidate,
                            infos,
                            point,
                            targets
                                .as_ref()
                                .map(|(keys, time)| (keys.as_slice(), *time)),
                        ) {
                            Ok(()) => None,
                            Err(e) if recorded => {
                                notice = Some(e);
                                fallback
                            }
                            Err(e) => return Err(e),
                        }
                    }
                    _ => return Err("This setting needs a native file path".into()),
                };
                let refresh = bin.is_some();
                if let Some(candidate) = bin {
                    project::commit_edit_checked(&candidate, "Import media")?;
                    *editor.session.project.borrow_mut() = candidate;
                }
                editor.add_sources(entries);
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
                app.refresh_offline_media();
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
}

impl App {
    pub(super) fn show_media_folder(&mut self, _path: &Path) {
        self.report("Browser file handles do not grant access to the containing folder.");
    }
}
