mod commands;
mod input;

use crate::{
    editor::{Editor, Layout},
    gpu::Gpu,
    inspect, view,
};
use ika::gpu::canvas::Canvas;
use nori::split::{Axis, Drag};
use panko::Vec2;
use shrimply_components_nori::{
    Rect,
    desktop::{Controls, Pointer},
    theme::Style,
};
use shrimply_cross_ui_core::{
    editor::{EditorSession, LoadEvent, ProjectLoader, VersionChoice, project_menu},
    launcher,
};
use shrimply_editor_state::player_state;
use shrimply_export_core::job::Job;
use shrimply_timeline_nori::{ContextMenuAction, TrackAddAction, scene::TrackAddMenuRequest};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, Ime, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::ModifiersState,
    window::{Theme, Window, WindowId},
};

const FRAME: Duration = Duration::from_micros(16_667);
const IDLE_POLL: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InspectorTab {
    Inspect,
    Files,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Minimize,
    Maximize,
    Close,
    NewProject,
    OpenProject,
    Refresh,
    Search,
    Appearance,
    Project(usize),
    ProjectMenu,
    Inspector,
    Timeline,
    Export,
    Play,
    Previous,
    Next,
    Fullscreen,
    InspectorTab(InspectorTab),
    ProjectSettings,
    ImportBin,
    Property(usize),
    AddTrack,
    Tool(usize),
    Choice(usize),
    Dismiss,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Inspector,
    Preview,
    Timeline,
}

pub enum Screen {
    Launcher(launcher::Launcher),
    Loading(Box<ProjectLoader>),
    Editor(Box<Editor>),
}

pub enum Event {
    Wake,
    Catalog(Result<launcher::ProjectCatalog, String>),
    EditorClosed(Result<launcher::EditorExit, String>),
    Inspect(inspect::Request),
}

#[derive(Clone)]
enum Command {
    Project(project_menu::Action),
    Appearance(Style),
    Trust(shrimply_trust_core::Kind),
    VersionForce,
    VersionMatch,
    ImportKdenlive,
    ImportOtio,
    Repair,
    ImportWarnings,
    Path(PathAction),
    Timeline(ContextMenuAction),
    Add(TrackAddAction),
    Preset(usize),
    PropertyValue(Option<String>),
    DeleteTracks,
    DeleteFoldedTrack,
    CancelExport,
}

#[derive(Clone, Copy)]
enum PathAction {
    New,
    Open,
    SaveAs,
    ImportProject,
    ImportBin,
    ImportTrack,
    Search,
    Rename,
    Export,
    Speed,
}

pub struct Choice {
    pub label: String,
    pub primary: bool,
    pub selected: bool,
    command: Command,
}

impl Choice {
    fn new(label: impl Into<String>, command: Command) -> Self {
        Self {
            label: label.into(),
            command,
            primary: false,
            selected: false,
        }
    }
}

pub struct Dialog {
    pub title: String,
    pub message: String,
    pub input: Option<TextField>,
    pub choices: Vec<Choice>,
    pub offset: usize,
    pub message_offset: usize,
    pub hidden_message_lines: usize,
    cancel: bool,
}

impl Dialog {
    fn new(title: impl Into<String>, choices: Vec<Choice>) -> Self {
        Self {
            title: title.into(),
            message: String::new(),
            input: None,
            choices,
            offset: 0,
            message_offset: 0,
            hidden_message_lines: 0,
            cancel: false,
        }
    }

    fn input(mut self, value: String) -> Self {
        self.input = Some(TextField::new(value));
        self.cancel = true;
        self
    }

    fn message(mut self, message: impl Into<String>) -> Self {
        self.message = message.into();
        self
    }

    pub fn dismiss_label(&self) -> &'static str {
        if self.cancel { "Cancel" } else { "Close" }
    }

    pub fn height(&self, max: f32, lines: usize) -> f32 {
        let message = lines as f32 * 22.0;
        let input = if self.input.is_some() { 44.0 } else { 0.0 };
        (108.0 + message + input + self.choices.len() as f32 * 36.0).min(max)
    }
}

pub struct TextField {
    pub text: String,
    pub cursor: usize,
    selected: bool,
}

impl TextField {
    fn new(text: String) -> Self {
        Self {
            cursor: text.len(),
            text,
            selected: false,
        }
    }

    fn insert(&mut self, text: &str) {
        if self.selected {
            self.text.clear();
            self.cursor = 0;
            self.selected = false;
        }
        let text = text.replace(['\t', '\r', '\n'], "");
        self.text.insert_str(self.cursor, &text);
        self.cursor += text.len();
    }
}

struct Divider {
    axis: Axis,
    drag: Drag,
    original: f32,
}

#[derive(Clone)]
pub struct Property {
    pub target: shrimply_inspector_core::InspectorTarget,
    pub control: shrimply_inspector_core::InspectorControl,
}

pub struct App {
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    pub controls: Controls<Action>,
    pub pointer: Pointer,
    pub nodes: Vec<(&'static str, &'static str, Rect)>,
    pub screen: Screen,
    pub dialog: Option<Dialog>,
    pub status: String,
    pub inspector_tab: InspectorTab,
    pub pane_focus: Option<Pane>,
    pub inspector_scroll: usize,
    pub launcher_list: nori::virtual_list::VirtualList,
    pub refreshing_catalog: bool,
    touch_scroll: Option<(u64, Vec2, Vec2)>,
    style: Style,
    dark: bool,
    retry_present: bool,
    proxy: EventLoopProxy<Event>,
    last_canvas: Option<Canvas>,
    path: Option<PathBuf>,
    pub properties: Vec<Property>,
    pending_property: Option<Property>,
    pub inspector_limit: usize,
    pending_add: Option<TrackAddMenuRequest>,
    pending_delete: Option<shrimply_timeline_nori::scene::TrackDeletion>,
    export: Option<Job<PathBuf>>,
    error: Option<String>,
    exit_status: u8,
    modifiers: ModifiersState,
    divider: Option<Divider>,
    timeline_capture: Option<shrimply_timeline_nori::scene::PointerButton>,
    preview_capture: bool,
    last_press: Option<(Instant, Vec2)>,
    inspector_backend: bool,
}

pub fn run() -> Result<u8, String> {
    let path = launcher::project_path_argument()?;
    let inspect = std::env::var_os("SHRIMPLY_NORI_INSPECT").is_some();
    let editing = path.is_some() && (launcher::is_editor_child() || inspect);
    shrimply_process_reporting::diagnostics::init();
    shrimply_i18n::init_system_locale();
    if editing {
        shrimply_process_reporting::crash::install();
        ffmpeg_next::init().map_err(|error| format!("Initialize FFmpeg: {error}"))?;
    }
    let event_loop = EventLoop::<Event>::with_user_event()
        .build()
        .map_err(|error| error.to_string())?;
    let proxy = event_loop.create_proxy();
    if inspect {
        inspect::listen(proxy.clone());
    }
    let style = std::env::var("SHRIMPLY_NORI_THEME")
        .ok()
        .and_then(|value| {
            Style::ALL
                .into_iter()
                .find(|style| style.label().eq_ignore_ascii_case(&value))
        })
        .unwrap_or_default();
    let mut app = App {
        screen: if editing {
            Screen::Loading(Box::new(ProjectLoader::new(
                path.clone().expect("editor project"),
            )))
        } else {
            Screen::Launcher(launcher::Launcher::default())
        },
        path,
        style,
        proxy,
        dark: false,
        retry_present: false,
        window: None,
        gpu: None,
        controls: Controls::default(),
        pointer: Pointer::default(),
        nodes: Vec::new(),
        dialog: None,
        status: String::new(),
        last_canvas: None,
        inspector_tab: InspectorTab::Inspect,
        pane_focus: None,
        inspector_scroll: 0,
        launcher_list: Default::default(),
        refreshing_catalog: false,
        touch_scroll: None,
        properties: Vec::new(),
        pending_property: None,
        inspector_limit: 0,
        pending_add: None,
        pending_delete: None,
        export: None,
        error: None,
        exit_status: 0,
        modifiers: ModifiersState::empty(),
        divider: None,
        timeline_capture: None,
        preview_capture: false,
        last_press: None,
        inspector_backend: inspect,
    };
    event_loop
        .run_app(&mut app)
        .map_err(|error| error.to_string())?;
    app.error.map_or(Ok(app.exit_status), Err)
}

impl App {
    fn window(&self) -> &Window {
        self.window.as_deref().expect("active Nori window")
    }

    pub fn maximized(&self) -> bool {
        self.window().is_maximized()
    }

    pub fn divider_axis(&self) -> Option<Axis> {
        self.divider.as_ref().map(|divider| divider.axis)
    }

    fn logical_size(&self) -> Vec2 {
        let window = self.window();
        let size = window.inner_size().to_logical::<f32>(window.scale_factor());
        Vec2::new(size.width, size.height)
    }

    fn layout(&self) -> Option<Layout> {
        let Screen::Editor(editor) = &self.screen else {
            return None;
        };
        Some(Layout::new(
            view::body(self.logical_size()),
            editor.view,
            editor.fullscreen,
        ))
    }

    fn report(&mut self, error: impl Into<String>) {
        let error = error.into();
        tracing::error!(%error, "Nori editor");
        self.dialog = Some(Dialog::new("Shrimply", Vec::new()).message(error));
    }

    fn redraw(&mut self) {
        let size = self.window().inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        let scale = self.window().scale_factor() as f32;
        let theme = self.style.activate(self.dark);
        let mut gpu = self.gpu.take().expect("active Nori GPU");
        let canvas = view::draw(self, &mut gpu, [size.width, size.height], scale, theme);
        self.window().pre_present_notify();
        let presented = gpu.present(&canvas, theme.colors.window_bg);
        self.gpu = Some(gpu);
        self.retry_present = matches!(presented, Ok(false));
        if let Err(error) = presented {
            self.error = Some(error);
        }
        if self.inspector_backend {
            self.last_canvas = Some(canvas);
        }
        if self.take_timeline_requests() {
            self.window().request_redraw();
        }
        self.window().set_ime_allowed(
            self.dialog
                .as_ref()
                .is_some_and(|dialog| dialog.input.is_some()),
        );
    }

    fn refresh_catalog(&mut self) {
        if self.refreshing_catalog {
            return;
        }
        self.refreshing_catalog = true;
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let _ = proxy.send_event(Event::Catalog(launcher::load_projects()));
        });
    }

    fn close(&mut self, event_loop: &ActiveEventLoop) {
        if let Screen::Editor(editor) = &mut self.screen
            && let Err(error) = editor.session.close()
        {
            self.report(error);
            return;
        }
        event_loop.exit();
    }

    fn watch_child(&self, editor: launcher::EditorProcess) {
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let result = editor.wait().map_err(|error| error.to_string());
            let _ = proxy.send_event(Event::EditorClosed(result));
        });
    }

    fn tick(&mut self, event_loop: &ActiveEventLoop) {
        let mut redraw = self.controls.animating || self.retry_present;
        if let Screen::Loading(loader) = &mut self.screen
            && let Some(event) = loader.poll()
        {
            self.load_event(event, event_loop);
            redraw = true;
        }
        let layout = self.layout();
        if let (Screen::Editor(editor), Some(layout)) = (&mut self.screen, layout.as_ref()) {
            let (changed, error) = editor.poll(layout);
            redraw |= changed;
            if let Some(error) = error {
                tracing::warn!(%error, "Nori session");
                self.status = error;
                redraw = true;
            }
        }
        redraw |= self.poll_export();
        if redraw {
            self.window().request_redraw();
        }
        let playing = matches!(&self.screen, Screen::Editor(editor) if player_state::snapshot(&editor.session.player_state).playing);
        let interval = if self.controls.animating || playing {
            FRAME
        } else {
            IDLE_POLL
        };
        event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + interval));
    }
}

impl ApplicationHandler<Event> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let editing = matches!(self.screen, Screen::Loading(_));
        let attributes = Window::default_attributes()
            .with_title("Shrimply")
            .with_decorations(false)
            .with_inner_size(if editing {
                LogicalSize::new(1200, 800)
            } else {
                LogicalSize::new(760, 590)
            })
            .with_min_inner_size(if editing {
                LogicalSize::new(680, 510)
            } else {
                LogicalSize::new(440, 350)
            });
        #[cfg(target_os = "linux")]
        let attributes = if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            winit::platform::wayland::WindowAttributesExtWayland::with_name(
                attributes,
                "dev.shrimply.Shrimply.Nori",
                "shrimply-nori",
            )
        } else {
            winit::platform::x11::WindowAttributesExtX11::with_name(
                attributes,
                "dev.shrimply.Shrimply.Nori",
                "shrimply-nori",
            )
        };
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                self.error = Some(error.to_string());
                event_loop.exit();
                return;
            }
        };
        self.dark = window.theme() == Some(Theme::Dark);
        self.window = Some(window.clone());
        match Gpu::new(window, editing) {
            Ok(gpu) => self.gpu = Some(gpu),
            Err(error) => {
                self.error = Some(format!("Initialize Nori GPU: {error}"));
                event_loop.exit();
                return;
            }
        }
        match &mut self.screen {
            Screen::Loading(loader) => {
                let event = loader.begin();
                self.load_event(event, event_loop);
            }
            Screen::Launcher(launcher) => {
                if let Ok(catalog) = launcher::local_catalog() {
                    launcher.set_catalog(catalog);
                }
                self.refresh_catalog();
                if let Some(path) = self.path.take() {
                    match launcher::launch_editor(&path) {
                        Ok(process) => self.watch_child(process),
                        Err(error) => self.report(error),
                    }
                } else if let Some(action) = launcher::requested_project_dialog() {
                    let action = if action == project_menu::Action::NewProject {
                        Action::NewProject
                    } else {
                        Action::OpenProject
                    };
                    self.activate(action, event_loop);
                }
            }
            Screen::Editor(_) => unreachable!(),
        }
        self.window().request_redraw();
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() && self.error.is_none() {
            self.tick(event_loop);
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: Event) {
        if self.gpu.is_none() || self.error.is_some() {
            return;
        }
        match event {
            Event::Wake => self.tick(event_loop),
            Event::Catalog(result) => {
                self.refreshing_catalog = false;
                if let Screen::Launcher(launcher) = &mut self.screen {
                    match result {
                        Ok(catalog) => launcher.set_catalog(catalog),
                        Err(error) => {
                            tracing::warn!(%error, "Could not refresh the project catalog")
                        }
                    }
                }
            }
            Event::EditorClosed(result) => {
                match result {
                    Ok(launcher::EditorExit::Stopped { message, dump }) => {
                        let message = dump.map_or(message.clone(), |path| {
                            format!("{message}\n{}", path.display())
                        });
                        self.dialog = Some(
                            Dialog::new(launcher::EDITOR_STOPPED_HEADING, Vec::new())
                                .message(message),
                        );
                    }
                    Err(error) => self.report(error),
                    Ok(_) => {}
                }
                self.refresh_catalog();
            }
            Event::Inspect(request) => self.inspect(event_loop, request),
        }
        self.window().request_redraw();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self.gpu.is_none() || self.window().id() != id || self.error.is_some() {
            return;
        }
        match event {
            WindowEvent::CloseRequested => self.close(event_loop),
            WindowEvent::RedrawRequested => {
                self.redraw();
                if self.error.is_some() {
                    event_loop.exit();
                }
                return;
            }
            WindowEvent::CursorMoved { position, .. } => {
                let position = position.to_logical::<f32>(self.window().scale_factor());
                self.motion(Vec2::new(position.x, position.y));
            }
            WindowEvent::CursorLeft { .. } => self.leave(),
            WindowEvent::MouseInput { state, button, .. } => {
                self.mouse(event_loop, button, state == ElementState::Pressed, true);
            }
            WindowEvent::MouseWheel { delta, phase, .. } => self.scroll_gesture(delta, phase),
            WindowEvent::Touch(touch) => self.touch(touch, event_loop),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                self.key(
                    event_loop,
                    event.logical_key,
                    event.text.as_deref(),
                    event.repeat,
                );
            }
            WindowEvent::Ime(Ime::Commit(text)) => self.text(&text),
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::DroppedFile(path) => self.drop_path(path),
            WindowEvent::Focused(false) => self.cancel_input(),
            WindowEvent::ThemeChanged(theme) => self.dark = theme == Theme::Dark,
            WindowEvent::Resized(_)
            | WindowEvent::ScaleFactorChanged { .. }
            | WindowEvent::Occluded(false) => {}
            _ => return,
        }
        self.window().request_redraw();
    }
}

impl App {
    fn load_event(&mut self, event: LoadEvent, event_loop: &ActiveEventLoop) {
        let choice = |label, command| Choice::new(label, command);
        let dialog = match event {
            LoadEvent::Progress(message) => {
                self.status = message.into();
                self.dialog = None;
                return;
            }
            LoadEvent::ConfirmTrust(review) => Dialog::new(
                "Trust project media?",
                vec![
                    choice(
                        "Trust files",
                        Command::Trust(shrimply_trust_core::Kind::File),
                    ),
                    choice(
                        "Trust folders",
                        Command::Trust(shrimply_trust_core::Kind::Folder),
                    ),
                ],
            )
            .message(format!(
                "{}\n{}",
                shrimply_trust_core::EXPLANATION,
                review.details()
            )),
            LoadEvent::ConfirmVersion(prompt) => {
                let mut choices = Vec::new();
                if prompt.can_open_anyway() {
                    choices.push(choice("Open Anyway", Command::VersionForce));
                }
                if let Some(action) = &prompt.action {
                    choices.push(choice(action.label(), Command::VersionMatch));
                }
                Dialog::new("Service Version Mismatch", choices).message(prompt.to_string())
            }
            LoadEvent::ConfirmKdenlive => Dialog::new(
                "Import Kdenlive project?",
                vec![choice("Convert", Command::ImportKdenlive)],
            ),
            LoadEvent::ChooseOtioSettings => Dialog::new(
                "Import OTIO",
                vec![choice("Import at 1080p, 30 fps", Command::ImportOtio)],
            ),
            LoadEvent::ConfirmFrameGridRepair => Dialog::new(
                "Repair the project frame grid?",
                vec![choice("Repair and Save a Copy", Command::Repair)],
            ),
            LoadEvent::ChooseDestination {
                title,
                suggested_name,
            } => {
                let path = self
                    .path
                    .as_deref()
                    .unwrap_or(std::path::Path::new("."))
                    .with_file_name(suggested_name);
                Dialog::new(
                    title,
                    vec![choice("Save", Command::Path(PathAction::ImportProject))],
                )
                .input(path.display().to_string())
            }
            LoadEvent::ImportWarnings(warnings) => Dialog::new(
                "Import warnings",
                vec![choice("Continue", Command::ImportWarnings)],
            )
            .message(warnings.join("\n")),
            LoadEvent::Ready {
                project, forced, ..
            } => {
                let session = match EditorSession::new(*project, &forced) {
                    Ok(session) => session,
                    Err(error) => {
                        self.exit_status = 1;
                        self.report(error);
                        return;
                    }
                };
                let proxy = self.proxy.clone();
                let wake = Arc::new(move || {
                    let _ = proxy.send_event(Event::Wake);
                });
                self.status.clear();
                self.dialog = None;
                self.screen = Screen::Editor(Box::new(Editor::new(session, wake)));
                return;
            }
            LoadEvent::Canceled => {
                self.exit_status = launcher::EDITOR_OPEN_CANCELED_EXIT_CODE;
                event_loop.exit();
                return;
            }
            LoadEvent::HandedOff => {
                event_loop.exit();
                return;
            }
            LoadEvent::Error { heading, body } => {
                self.exit_status = 1;
                Dialog::new(heading, Vec::new()).message(body)
            }
        };
        self.dialog = Some(dialog);
    }
}

mod automation;
