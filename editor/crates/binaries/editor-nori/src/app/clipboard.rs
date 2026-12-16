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

pub(super) enum Request {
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

impl App {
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
