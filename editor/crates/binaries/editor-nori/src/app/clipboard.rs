use super::*;
use crate::app::shortcuts::register;
use nori::input::shortcut::Handler::Sync;
use shrimply_timeline_nori as timeline;

#[derive(Clone, PartialEq)]
pub(super) enum CopyText {
    Marker,
    Selection(String),
    Performance,
    Version,
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    Log(PathBuf),
}

impl CopyText {
    fn text(self) -> Result<String, String> {
        match self {
            Self::Selection(text) => Ok(text),
            Self::Marker => Ok(timeline::TIMELINE_CLIPBOARD_MARKER.into()),
            Self::Performance => Ok(shrimply_components_nori::performance::report_json()),
            Self::Version => Ok(launcher::about_version().into()),
            #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            Self::Log(path) => std::fs::read_to_string(&path)
                .map_err(|error| format!("{}: {error}", path.display())),
        }
    }

    async fn copy(self) -> Result<(), String> {
        #[cfg(not(target_arch = "wasm32"))]
        return nori_signals::run_blocking(move || nori_sys::clipboard::copy(&self.text()?)).await;
        #[cfg(target_arch = "wasm32")]
        browser::copy_text(&self.text()?).await
    }
}

type TextReceiver = Box<dyn FnOnce(&mut App, String) -> Result<(), String>>;

#[cfg(not(target_arch = "wasm32"))]
pub(super) type FileReceiver = Box<dyn FnOnce(&mut App, Vec<PathBuf>) -> Result<(), String>>;

pub(super) enum Request {
    #[cfg(target_os = "linux")]
    FileDrop(nori_sys::clipboard::FileDrop, PendingFiles, FileReceiver),
    ReadText(TextReceiver),
    Cut(String, Completion),
    Write(CopyText),
    Paste(timeline::scene::ClipboardPaste),
    #[cfg(not(target_arch = "wasm32"))]
    Image(async_channel::Receiver<Vec<u8>>),
}

impl Request {
    fn key(&self) -> Option<CopyText> {
        match self {
            Self::Write(CopyText::Selection(_)) => None,
            Self::Write(source) => Some(source.clone()),
            _ => None,
        }
    }

    async fn execute(self, done: &impl Fn(Completion)) -> Result<(), String> {
        match self {
            Self::Write(source) => source.copy().await?,
            #[cfg(target_os = "linux")]
            Self::FileDrop(mut drop, pending, apply) => {
                // Some sources only provide data after release.
                let files = match pending.recv().await {
                    Ok(Ok(files)) => files,
                    _ => {
                        let reader = drop.reader();
                        nori_signals::run_blocking(move || read_files(reader)).await?
                    }
                };
                drop.finish();
                done(Box::new(move |app| apply(app, files.paths)));
            }
            Self::ReadText(apply) => {
                #[cfg(not(target_arch = "wasm32"))]
                let text = nori_signals::run_blocking(nori_sys::clipboard::paste).await?;
                #[cfg(target_arch = "wasm32")]
                let text = browser::clipboard_text().await?;
                done(Box::new(move |app| apply(app, text)));
            }
            Self::Cut(text, remove) => {
                CopyText::Selection(text).copy().await?;
                done(remove);
            }
            #[cfg(not(target_arch = "wasm32"))]
            Self::Image(receiver) => {
                // A failed capture reports its own error and drops the sender.
                if let Ok(png) = receiver.recv().await {
                    nori_signals::run_blocking(move || nori_sys::clipboard::copy_png(png)).await?;
                }
            }
            Self::Paste(paste) => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let content = nori_signals::run_blocking(read).await?;
                    done(Box::new(move |app| {
                        if let Some(started) = app
                            .active_editor()?
                            .timeline
                            .paste_content(&paste, content)?
                        {
                            app.confirm_remux(started);
                        }
                        Ok(())
                    }));
                }
                #[cfg(target_arch = "wasm32")]
                {
                    let content = browser::read_clipboard()
                        .await
                        .map_err(crate::editor::browser::error)?;
                    done(Box::new(move |app| {
                        app.paste_browser_content(&paste, content)
                    }));
                }
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "android")]
fn read() -> Result<timeline::external_content::ClipboardContent, String> {
    timeline::external_content::ClipboardContent::text(nori_sys::clipboard::paste()?, false)
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn read() -> Result<timeline::external_content::ClipboardContent, String> {
    use nori_sys::clipboard::{self, Content};
    use timeline::external_content::{ClipboardContent, MAX_CLIPBOARD_IMAGE_BYTES};
    match clipboard::read(MAX_CLIPBOARD_IMAGE_BYTES)? {
        Content::FileUrls(text) => ClipboardContent::text(text, true),
        Content::Text(text) => ClipboardContent::text(text, false),
        Content::Image(bytes) => ClipboardContent::image(&bytes),
    }
}

#[cfg(not(target_arch = "wasm32"))]
type PendingFiles = async_channel::Receiver<Result<OfferedFiles, String>>;

#[cfg(not(target_arch = "wasm32"))]
pub(super) struct OfferedFiles {
    paths: Vec<PathBuf>,
    kinds: Option<Vec<timeline::import::FileKind>>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub(super) struct FileDrag {
    // Winit sends one event per file. Keep the order and place the batch once.
    pub hovered: Vec<PathBuf>,
    pub dropped: Vec<PathBuf>,
    point: Option<Vec2>,
    pending: Option<PendingFiles>,
    files: Option<OfferedFiles>,
    #[cfg(target_os = "linux")]
    seat: Option<u32>,
}

#[cfg(not(target_arch = "wasm32"))]
fn offered_files(paths: Vec<PathBuf>) -> Result<OfferedFiles, String> {
    if paths.is_empty() {
        return Err("Drop contains no local files".into());
    }
    let kinds = timeline::external_content::validate_dropped_files(&paths).ok();
    Ok(OfferedFiles { paths, kinds })
}

#[cfg(target_os = "linux")]
fn read_files(reader: nori_sys::clipboard::FileReader) -> Result<OfferedFiles, String> {
    offered_files(timeline::external_content::uri_paths(&reader.read()?))
}

#[cfg(not(target_arch = "wasm32"))]
impl App {
    fn start_file_hover(
        &mut self,
        read: impl FnOnce() -> Result<OfferedFiles, String> + Send + 'static,
    ) {
        let (send, pending) = async_channel::bounded(1);
        let proxy = self.proxy.clone();
        shrimply_rpc::spawn_blocking(move || {
            if send.try_send(read()).is_ok() {
                let _ = proxy.send_event(Event::Wake);
            }
        });
        self.ui.file_drag.pending = Some(pending);
    }

    #[cfg(target_os = "linux")]
    pub(super) fn wayland_drag(
        &mut self,
        drag: nori_sys::clipboard::FileDrag,
    ) -> Result<(), String> {
        use nori_sys::clipboard::DragPhase;
        let Some(position) = drag.position(self.window()) else {
            return Ok(());
        };
        let point = Vec2::from_array(position) - self.window_host().content_origin();
        match drag.phase {
            DragPhase::Enter(reader) => {
                self.clear_file_hover();
                self.ui.file_drag.seat = Some(drag.seat);
                self.ui.file_drag.point = Some(point);
                self.start_file_hover(move || read_files(reader));
            }
            _ if self.ui.file_drag.seat != Some(drag.seat) => {}
            DragPhase::Motion => self.move_file_hover(point),
            DragPhase::Leave => {
                self.clear_file_hover();
            }
            DragPhase::Drop(drop) => {
                let transfer = self.take_file_drop(Some(point))?;
                if let Some((drag, apply)) = transfer {
                    if let Some(files) = drag.files {
                        drop.finish();
                        apply(self, files.paths)?;
                    } else if let Some(pending) = drag.pending {
                        self.submit_clipboard(Request::FileDrop(drop, pending, apply));
                    }
                }
            }
        }
        Ok(())
    }

    fn take_file_drop(
        &mut self,
        point: Option<Vec2>,
    ) -> Result<Option<(FileDrag, FileReceiver)>, String> {
        let apply = self.file_receiver(point);
        let drag = self.clear_file_hover();
        Ok(apply?.map(|apply| (drag, apply)))
    }

    pub(super) fn clear_file_hover(&mut self) -> FileDrag {
        if let Screen::Editor(editor) = &mut self.screen {
            editor.timeline.clear_drop_preview();
        }
        std::mem::take(&mut self.ui.file_drag)
    }

    pub(super) fn poll_file_hover(&mut self) -> bool {
        let drag = &self.ui.file_drag;
        if !drag.dropped.is_empty() {
            // Winit delivers each path separately. Only transfer inspections for
            // the same files in the same order as the final drop.
            if drag
                .files
                .as_ref()
                .is_some_and(|files| files.paths != drag.dropped)
                && let Screen::Editor(editor) = &mut self.screen
            {
                editor.timeline.clear_drop_preview();
            }
            let point = drag.point.or(self.ui.pointer.position);
            let result = self.take_file_drop(point).and_then(|transfer| {
                transfer.map_or(Ok(()), |(drag, apply)| apply(self, drag.dropped))
            });
            self.report_err(result);
            return true;
        }
        if !self.ui.file_drag.hovered.is_empty() {
            let paths = std::mem::take(&mut self.ui.file_drag.hovered);
            let point = self.ui.file_drag.point.or(self.ui.pointer.position);
            self.clear_file_hover();
            self.ui.file_drag.point = point;
            self.start_file_hover(move || offered_files(paths));
        }
        let drag = &mut self.ui.file_drag;
        if let Some(pending) = &drag.pending
            && let Ok(Ok(files)) = pending.try_recv()
        {
            drag.pending = None;
            drag.files = Some(files);
            if let Some(point) = drag.point {
                self.move_file_hover(point);
            }
            return true;
        }
        false
    }

    pub(super) fn move_file_hover(&mut self, point: Vec2) {
        self.ui.file_drag.point = Some(point);
        let Some(OfferedFiles {
            paths,
            kinds: Some(kinds),
        }) = &self.ui.file_drag.files
        else {
            return;
        };
        let tracks = self.layout().and_then(|layout| layout.tracks);
        let Screen::Editor(editor) = &mut self.screen else {
            return;
        };
        if self.ui.no_overlay()
            && let Some(tracks) = tracks.filter(|tracks| tracks.contains(point))
        {
            editor
                .timeline
                .update_external_file_preview(paths, kinds, point - tracks.min);
        } else {
            editor.timeline.hide_drop_preview();
        }
    }
}

impl App {
    /// Resolve the target before reading a potentially delayed file list.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn file_receiver(
        &mut self,
        point: Option<Vec2>,
    ) -> Result<Option<FileReceiver>, String> {
        if self.ui.presenter.is_some() || self.ui.file_picker.is_some() {
            return Ok(None);
        }
        self.cancel_drag();
        if let Some(field) = self.ui.dialog.as_ref().and_then(|d| d.input.as_ref()) {
            let revision = field.revision();
            return Ok(Some(Box::new(move |app, paths| {
                if let Some(field) = app.ui.dialog.as_mut().and_then(|d| d.input.as_mut())
                    && field.revision() == revision
                {
                    *field = TextField::new(paths[0].display().to_string());
                }
                Ok(())
            })));
        }
        if !self.ui.no_overlay() {
            return Ok(None);
        }
        let track_point = point
            .zip(self.layout().and_then(|layout| layout.tracks))
            .filter(|(point, tracks)| tracks.contains(*point))
            .map(|(point, tracks)| point - tracks.min);
        match &mut self.screen {
            Screen::Launcher(_) => Ok(Some(Box::new(|app, paths| {
                if matches!(app.screen, Screen::Launcher(_)) && app.ui.no_overlay() {
                    app.launch_editor(paths.into_iter().next().expect("nonempty drop"));
                }
                Ok(())
            }))),
            Screen::Editor(editor) => {
                let destination = track_point
                    .map(|point| editor.timeline.external_files_destination(point))
                    .transpose()?;
                let project = Rc::downgrade(&editor.session.project);
                let path = timeline::project::active_project_path();
                let sequence = editor.session.project.borrow().active_sequence();
                Ok(Some(Box::new(move |app, paths| {
                    let Screen::Editor(editor) = &mut app.screen else {
                        return Ok(());
                    };
                    if !project.ptr_eq(&Rc::downgrade(&editor.session.project))
                        || path != timeline::project::active_project_path()
                        || sequence != editor.session.project.borrow().active_sequence()
                    {
                        return Ok(());
                    }
                    if let Some(destination) = destination {
                        let started = editor.timeline.enqueue_external_files(paths, destination)?;
                        app.confirm_remux(started);
                        Ok(())
                    } else {
                        editor.add_bin_files(paths)
                    }
                })))
            }
            Screen::Loading(_) | Screen::Revision(_) => Ok(None),
        }
    }

    pub(super) fn submit_clipboard(&self, request: Request) {
        let submit = self.clipboard.get_or_init(|| {
            let done = self.complete_later();
            Box::new(
                self.reactive
                    .queued_action_by(Request::key, async move |request| {
                        if let Err(error) = request.execute(&done).await {
                            done(Box::new(move |_| Err(error)));
                        }
                    }),
            )
        });
        submit(request);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn confirm_remux(&mut self, started: timeline::import_queue::ImportStart) {
        if started.needs_remux {
            let prompt = timeline::external_content::remux_prompt();
            self.ui.push_modal(
                Dialog::new(
                    prompt.title,
                    vec![
                        Choice::new(prompt.confirm, Command::ConfirmRemux(started.batch)).primary(),
                    ],
                )
                .cancel()
                .message(prompt.body),
            );
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Input {
    Entry(u64),
    Code(ebi_editor::surface::InputStamp),
}

register! { Text {
    TEXT_CUT ("text-cut", "Cut"): ["Primary+X"] => Sync(|app, _| app.clipboard_action(TextToolbarAction::Cut));
    TEXT_COPY ("text-copy", "Copy"): ["Primary+C"] => Sync(|app, _| app.clipboard_action(TextToolbarAction::Copy));
    TEXT_PASTE ("text-paste", "Paste"): ["Primary+V"] => Sync(|app, _| app.clipboard_action(TextToolbarAction::Paste));
}}

impl App {
    fn clipboard_input(&self) -> Option<Input> {
        if !self.accepts_text() {
            return None;
        }
        if self.code_focused() {
            return self.focused_code()?.editor.input_stamp().map(Input::Code);
        }
        let field = self.text_field()?;
        (!field.composing()).then(|| Input::Entry(field.revision()))
    }

    pub(super) fn clipboard_action(&mut self, action: TextToolbarAction) {
        let cut = action == TextToolbarAction::Cut;
        let paste = action == TextToolbarAction::Paste;
        let Some(input) = self.clipboard_input() else {
            return;
        };
        let (selected, writable) = match input {
            Input::Code(_) => (self.focused_code().unwrap().editor.clipboard_text(), true),
            Input::Entry(_) => {
                let field = self.text_field().unwrap();
                if !paste && field.is_password() {
                    return;
                }
                (
                    std::borrow::Cow::Borrowed(field.selected_text()),
                    !field.is_read_only(),
                )
            }
        };
        if !paste {
            if selected.is_empty() {
                return;
            }
            if !cut || !writable {
                self.submit_clipboard(Request::Write(CopyText::Selection(selected.into_owned())));
                return;
            }
        } else if !writable {
            return;
        }
        let copied = cut.then(|| selected.into_owned());
        // Consecutive paste gestures share an insertion point. Advance it only
        // after our own edits. Typing, moving the caret, or replacing the field
        // invalidates pending edits, even if the action ID is reused.
        let target = self
            .pending_input
            .upgrade()
            .filter(|last| last.get() == Some(input))
            .unwrap_or_else(|| Rc::new(Cell::new(Some(input))));
        self.pending_input = Rc::downgrade(&target);
        let apply = move |app: &mut App, text: &str| {
            if let Some(expected) = target.get()
                && (!cut || expected == input)
                && app.clipboard_input() == Some(expected)
            {
                if cut && matches!(expected, Input::Code(_)) {
                    app.edit_code(|draft| draft.editor.cut_selection());
                } else {
                    app.text(text);
                }
                target.set(app.clipboard_input());
            } else {
                target.set(None);
            }
            Ok(())
        };
        self.submit_clipboard(match copied {
            Some(text) => Request::Cut(text, Box::new(move |app| apply(app, ""))),
            None => Request::ReadText(Box::new(move |app, text| {
                if text.is_empty() {
                    return Ok(());
                }
                apply(app, &text)
            })),
        });
    }
}
