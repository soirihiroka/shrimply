//! A scratch document served entirely over stdio. No tsconfig or source file.
use super::*;
use nori_components::code_editor::{Command, Editor, Language};
use nori_components::{CodeEditor, lsp::LanguageServer};
use nori_input::{PointerInput, TouchPhase};

const SOURCE: &str = r#"interface Clip {
  title: string;
  duration: number;
  frameRate: number;
  muted: boolean;
}

/** Convert playback time to a whole number of frames. */
function frameCount(seconds: number, fps: number): number {
  return Math.round(seconds * fps);
}

const clip: Clip = {
  title: "Morning light",
  duration: 12.5,
  frameRate: 24,
  muted: false,
};

const frames = frameCount(clip.duration, clip.frameRate);

// Try formatTimecode for an auto-import, or fn for a snippet.

// Choose a property with ↑ ↓ and press Tab.
clip."#;

pub(super) struct Code {
    pub(super) field: CodeEditor,
    server: Option<LanguageServer>,
    started: bool,
    pub(super) entering: bool,
    ime: bool,
}

impl Default for Code {
    fn default() -> Self {
        let mut editor = Editor::external(SOURCE.into(), Language::TypeScript);
        let end = SOURCE.encode_utf16().count();
        editor.select_utf16(end, end);
        Self {
            field: CodeEditor::new(editor),
            server: None,
            started: false,
            entering: true,
            ime: false,
        }
    }
}

fn start_server(wake: impl Fn() + Send + 'static) -> Result<LanguageServer, String> {
    // Sibling virtual files let the server discover exports without a disk project.
    let mut server = LanguageServer::start(
        std::process::Command::new("deno")
            .arg("lsp")
            .current_dir(std::env::temp_dir())
            .env("DENO_NO_UPDATE_CHECK", "1"),
        "file:///tmp/nori-timeline.ts",
        "typescript",
        serde_json::json!({"enable":true}),
        wake,
    )
    .map_err(|e| e.to_string())?
    .with_snippets(nori_components::lsp::TYPESCRIPT_SNIPPETS);
    server.add_document(
        "file:///tmp/nori-time.ts",
        Editor::external(
            r#"export function formatTimecode(frames: number, fps: number): string {
  const seconds = Math.floor(frames / fps);
  return [Math.floor(seconds / 60), seconds % 60, frames % fps]
    .map(part => String(part).padStart(2, "0")).join(":");
}"#
            .into(),
            Language::TypeScript,
        ),
    )?;
    Ok(server)
}

impl Code {
    pub(super) fn suggest(&mut self) {
        self.field.focus(true);
        self.field.editor.command(Command::Complete, false, false);
    }

    pub(super) fn update(&mut self, host: &WindowHost, focused: bool) {
        self.field.focus(focused);
        if !self.started {
            self.started = true;
            let window = Arc::downgrade(&host.surface_handle());
            match start_server(move || {
                if let Some(window) = window.upgrade() {
                    window.request_redraw()
                }
            }) {
                Ok(server) => {
                    self.server = Some(server);
                    if focused {
                        self.suggest();
                    }
                }
                Err(error) => eprintln!("Cannot start deno lsp: {error}"),
            }
        }
        if let Some(server) = &mut self.server
            && let Err(error) = self.field.update_lsp(server)
        {
            eprintln!("TypeScript server unavailable: {error}");
            self.field.disconnect_lsp(server);
        }
    }

    pub(super) fn draw(
        &mut self,
        ui: &mut Frame<'_, Action, ResolvedTheme>,
        mut bounds: Rect,
        caption: f32,
        sidebar_open: bool,
    ) {
        let mut header = bounds;
        header.max.y = header.top() + ui.theme.header_style().height;
        ui.draw(
            self.field.with_lsp(
                Action::Code,
                "TypeScript source",
                header.height(),
                self.server.as_ref(),
            ),
            bounds,
        );
        bounds.min.y = header.bottom();
        if let Some(server) = &mut self.server
            && let Err(error) = self.field.type_hint(ui, bounds, server)
        {
            eprintln!("TypeScript hover unavailable: {error}");
            self.field.disconnect_lsp(server);
        }
        let (toggle, edge) = draw_sidebar_toggle(ui, header, caption, sidebar_open);
        header.min.x = toggle.right() + edge;
        let button = Button::new("Suggest", Action::Suggest)
            .style(ButtonStyle::ACTION)
            .radius(Radius::Full);
        let w = button.preferred_width();
        let area = Rect::from_xywh(header.right() - w - edge, toggle.top(), w, toggle.height());
        let status = if self.started && !self.server.as_ref().is_some_and(LanguageServer::online) {
            Some("LSP offline")
        } else if let Some(start) = self.server.as_ref().and_then(LanguageServer::pending_since) {
            let show_at = start + Duration::from_millis(200);
            if Instant::now() < show_at {
                ui.controls.redraw_at(show_at);
                None
            } else {
                Some("Loading…")
            }
        } else {
            None
        };
        if let Some(label) = status {
            Label::new(label).font(FontId::supporting()).paint_row(
                &ui.painter,
                area,
                ui.colors().foreground,
            );
        } else {
            ui.draw(button.tooltip("Show completions at the cursor"), area);
        }
        header.max.x = area.left() - edge;
        let tools = Button::new("Code", Action::CodeTools)
            .style(ButtonStyle::ACTION)
            .radius(Radius::Full);
        let width = tools.preferred_width();
        if self.server.is_some() && header.width() >= width {
            let rect =
                Rect::from_xywh(header.right() - width, toggle.top(), width, toggle.height());
            ui.draw(tools.tooltip("Editor commands and shortcuts"), rect);
            header.max.x = rect.left() - edge;
        }
        if header.width() > 0. {
            let name = self
                .server
                .as_ref()
                .and_then(|s| s.uri().rsplit('/').next())
                .unwrap_or("nori-timeline.ts");
            Sheet::leading_title(ui, header, name, ui.colors().background);
        }
    }
}

impl App {
    pub(super) fn code_pointer(&mut self, point: Vec2, phase: TouchPhase) {
        let field = &mut self.state.code.field;
        let input = PointerInput::new(point, nori_winit::modifiers(self.modifiers));
        if !field.pointer(input, phase) {
            return;
        }
        if phase != TouchPhase::Move || self.state.controls.captured() == Some(Action::Code) {
            field.changed();
        }
        self.request_redraw();
    }
    pub(super) fn code_key(&mut self, event: &winit::event::KeyEvent) -> bool {
        let field = &mut self.state.code.field;
        let modifiers = nori_winit::modifiers(self.modifiers);
        let mut key = nori_winit::keyboard_event(&event.logical_key, true, event.repeat, modifiers);
        #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
        if modifiers.primary() || modifiers.alt || modifiers.ctrl {
            use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
            key = nori_winit::keyboard_event(
                &event.key_without_modifiers(),
                true,
                event.repeat,
                modifiers,
            );
        }
        let primary = key.modifiers.primary()
            && !key.modifiers.alt
            && field.editor.composition_utf16().is_none();
        let handled = match key.key {
            _ if self.state.code.server.is_some()
                && field.language_key(key, event.text.as_deref()) =>
            {
                true
            }
            nori_input::Key::Character(c @ ('c' | 'x' | 'C' | 'X')) if primary => {
                let text = if let Some(entry) = field.prompt_entry() {
                    std::borrow::Cow::Borrowed(entry.selected_text())
                } else {
                    field.editor.clipboard_text()
                };
                if !text.is_empty()
                    && nori_sys::clipboard::copy(text.as_ref()).is_ok()
                    && c.eq_ignore_ascii_case(&'x')
                {
                    if let Some(entry) = field.prompt_entry() {
                        entry.insert("");
                    } else {
                        field.editor.cut_selection();
                    }
                }
                true
            }
            nori_input::Key::Character('v' | 'V') if primary => {
                if let Ok(text) = nori_sys::clipboard::paste()
                    && !text.is_empty()
                {
                    field.commit(&text);
                }
                true
            }
            _ => field.key(key, event.text.as_deref()),
        };
        field.changed();
        self.request_redraw();
        handled
    }
    pub(super) fn code_ime(&mut self, event: winit::event::Ime) {
        let field = &mut self.state.code.field;
        match event {
            winit::event::Ime::Preedit(text, cursor) => field.preedit(&text, cursor),
            winit::event::Ime::Commit(text) => field.commit(&text),
            winit::event::Ime::Disabled => field.editor.cancel_composition(),
            _ => return,
        }
        field.changed();
        self.request_redraw();
    }
    pub(super) fn code_frame(&mut self) {
        let Some(host) = &self.host else { return };
        let visible = self.state.section == Section::Code;
        if visible && self.state.code.entering {
            if self.state.compact && self.state.sidebar_open {
                return;
            }
            // Finish restoring the drawer's saved focus before entering the editor.
            if !self
                .state
                .controls
                .targets()
                .iter()
                .any(|t| t.action == Action::Code)
            {
                self.request_redraw();
                return;
            }
            self.state.controls.focus(Some(Action::Code));
            self.state.code.entering = false;
        }
        let focused = visible && self.state.controls.focused() == Some(Action::Code);
        let code = &mut self.state.code;
        if visible {
            code.update(host, focused);
        } else {
            code.field.focus(false);
            // Keep both unsaved documents and their histories across section changes.
        }
        if code.ime != focused {
            code.ime = focused;
            host.native().set_ime_allowed(focused);
        }
    }
}

impl Code {
    pub(super) fn position_ime(&self, host: &WindowHost) {
        if self.ime {
            let point = self.field.caret.min + host.content_origin();
            host.native().set_ime_cursor_area(
                winit::dpi::LogicalPosition::new(point.x, point.y),
                winit::dpi::LogicalSize::new(1., self.field.caret.height()),
            );
        }
    }
}
