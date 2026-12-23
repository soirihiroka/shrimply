use super::*;
use crate::app::shortcuts::register;
use nori::input::shortcut::Handler::Sync;
use shrimply_timeline_nori as timeline;
#[cfg(not(target_arch = "wasm32"))]
use timeline::external_content::OfferedFiles;

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(super) struct LinkPaste {
    pub target: timeline::scene::ClipboardPaste,
    pub text: String,
    pub link: timeline::external_content::MediaLink,
}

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
pub(super) type FileReceiver = Box<dyn FnOnce(&mut App, OfferedFiles) -> Result<(), String>>;

#[cfg(not(target_arch = "wasm32"))]
pub(super) enum FileSource {
    Paths(Vec<PathBuf>),
    #[cfg(target_os = "linux")]
    Wayland(nori_sys::clipboard::FileDrop),
}

#[cfg(not(target_arch = "wasm32"))]
impl FileSource {
    fn matches(&self, files: &OfferedFiles) -> bool {
        match self {
            Self::Paths(paths) => paths == files.paths(),
            #[cfg(target_os = "linux")]
            Self::Wayland(_) => true,
        }
    }

    fn finish(self) {
        #[cfg(target_os = "linux")]
        if let Self::Wayland(drop) = self {
            drop.finish();
        }
    }
}

pub(super) enum Request {
    #[cfg(not(target_arch = "wasm32"))]
    FileDrop(FileSource, Option<PendingFiles>, FileReceiver),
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
            #[cfg(not(target_arch = "wasm32"))]
            Self::FileDrop(source, pending, apply) => {
                let files = if let Some(pending) = pending
                    && let Ok(Ok(files)) = pending.recv().await
                    && source.matches(&files)
                {
                    source.finish();
                    files
                } else {
                    match source {
                        FileSource::Paths(paths) => {
                            nori_signals::run_blocking(move || OfferedFiles::new(paths)).await?
                        }
                        // Some sources only provide data after release.
                        #[cfg(target_os = "linux")]
                        FileSource::Wayland(mut drop) => {
                            let reader = drop.reader();
                            let files =
                                nori_signals::run_blocking(move || read_files(reader)).await?;
                            drop.finish();
                            files
                        }
                    }
                };
                done(Box::new(move |app| apply(app, files)));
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
                #[cfg(target_os = "linux")]
                let pending = nori_signals::run_blocking(nori_sys::clipboard::reserve_png).await?;
                // A failed capture reports its own error and drops the sender.
                if let Ok(png) = receiver.recv().await {
                    #[cfg(target_os = "linux")]
                    if let Some(pending) = pending {
                        pending.finish(png);
                        return Ok(());
                    }
                    nori_signals::run_blocking(move || nori_sys::clipboard::copy_png(png)).await?;
                }
            }
            Self::Paste(paste) => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let content = nori_signals::run_blocking(read).await?;
                    done(Box::new(move |app| {
                        #[cfg(not(target_os = "android"))]
                        if let timeline::external_content::ClipboardContent::Text(value) = &content
                            && let Some(link) = timeline::external_content::MediaLink::parse(value)
                        {
                            app.active_editor()?.timeline.check_paste(&paste)?;
                            app.prompt_link_paste(paste, value.clone(), link);
                            return Ok(());
                        }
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

#[cfg(target_os = "linux")]
fn read_files(reader: nori_sys::clipboard::FileReader) -> Result<OfferedFiles, String> {
    OfferedFiles::new(timeline::external_content::uri_paths(&reader.read()?))
}

#[cfg(not(target_arch = "wasm32"))]
impl App {
    fn file_track_point(&self, point: Vec2) -> Option<Vec2> {
        Some(point - self.layout()?.track_panel_at(point)?.min)
    }

    fn start_file_hover(
        &mut self,
        point: Option<Vec2>,
        read: impl FnOnce() -> Result<OfferedFiles, String> + Send + 'static,
    ) {
        self.clear_file_hover();
        self.ui.file_drag.point = point;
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
                self.start_file_hover(Some(point), move || read_files(reader));
                self.ui.file_drag.seat = Some(drag.seat);
            }
            _ if self.ui.file_drag.seat != Some(drag.seat) => {}
            DragPhase::Motion => self.move_file_hover(point),
            DragPhase::Leave => {
                self.clear_file_hover();
            }
            DragPhase::Drop(drop) => self.drop_files(Some(point), FileSource::Wayland(drop))?,
        }
        Ok(())
    }

    fn drop_files(&mut self, point: Option<Vec2>, source: FileSource) -> Result<(), String> {
        // Winit may deliver a different set or order of files at release.
        let files = self
            .ui
            .file_drag
            .files
            .take()
            .filter(|files| source.matches(files));
        if files.is_none()
            && let Screen::Editor(editor) = &mut self.screen
        {
            editor.timeline.clear_drop_preview();
        }
        let apply = self.file_receiver(point);
        let drag = self.clear_file_hover();
        if let Some(apply) = apply? {
            if let Some(files) = files {
                source.finish();
                return apply(self, files);
            }
            self.submit_clipboard(Request::FileDrop(source, drag.pending, apply));
        }
        Ok(())
    }

    pub(super) fn clear_file_hover(&mut self) -> FileDrag {
        if let Screen::Editor(editor) = &mut self.screen {
            editor.timeline.clear_drop_preview();
        }
        std::mem::take(&mut self.ui.file_drag)
    }

    pub(super) fn poll_file_hover(&mut self) -> bool {
        let drag = &mut self.ui.file_drag;
        if !drag.dropped.is_empty() {
            let point = drag.point.or(self.ui.pointer.position);
            let paths = std::mem::take(&mut drag.dropped);
            let result = self.drop_files(point, FileSource::Paths(paths));
            self.report_err(result);
            return true;
        }
        if !self.ui.file_drag.hovered.is_empty() {
            let paths = std::mem::take(&mut self.ui.file_drag.hovered);
            let point = self.ui.file_drag.point.or(self.ui.pointer.position);
            self.start_file_hover(point, move || OfferedFiles::new(paths));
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
        let Some(files) = &self.ui.file_drag.files else {
            return;
        };
        let track_point = self.file_track_point(point);
        let Screen::Editor(editor) = &mut self.screen else {
            return;
        };
        if self.ui.no_overlay()
            && let Some(local) = track_point
        {
            editor
                .timeline
                .update_external_file_preview(Some(files), local);
        } else {
            editor.timeline.hide_drop_preview();
        }
    }
}

impl App {
    /// Resolve the target before reading a potentially delayed file list.
    #[cfg(not(target_arch = "wasm32"))]
    fn file_receiver(&mut self, point: Option<Vec2>) -> Result<Option<FileReceiver>, String> {
        if self.ui.presenter.is_some() || self.ui.file_picker.is_some() {
            return Ok(None);
        }
        self.cancel_drag();
        if let Some(field) = self.ui.dialog.as_ref().and_then(|d| d.input.as_ref()) {
            let revision = field.revision();
            return Ok(Some(Box::new(move |app, files| {
                if let Some(field) = app.ui.dialog.as_mut().and_then(|d| d.input.as_mut())
                    && field.revision() == revision
                {
                    *field = TextField::new(files.paths()[0].display().to_string());
                }
                Ok(())
            })));
        }
        if !self.ui.no_overlay() {
            return Ok(None);
        }
        let track_point = point.and_then(|point| self.file_track_point(point));
        match &mut self.screen {
            Screen::Launcher(_) => Ok(Some(Box::new(|app, files| {
                if matches!(app.screen, Screen::Launcher(_)) && app.ui.no_overlay() {
                    app.launch_editor(files.paths()[0].clone());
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
                Ok(Some(Box::new(move |app, files| {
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
                        let started = editor.timeline.enqueue_external_files(files, destination)?;
                        app.confirm_remux(started);
                        Ok(())
                    } else {
                        editor.add_bin_files(files.into_paths())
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

    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    fn prompt_link_paste(
        &mut self,
        paste: timeline::scene::ClipboardPaste,
        value: String,
        link: timeline::external_content::MediaLink,
    ) {
        use shrimply_i18n::text;
        let message = link.source().to_owned();
        let request = Rc::new(LinkPaste {
            target: paste,
            text: value,
            link,
        });
        self.ui.push_modal(
            Dialog::new(
                text("Paste Link"),
                vec![
                    Choice::new(text("Paste Text"), Command::PasteText(request.clone())).primary(),
                    Choice::new(text("Paste Media"), Command::PasteMedia(request)),
                ],
            )
            .cancel()
            .message(message),
        );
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
