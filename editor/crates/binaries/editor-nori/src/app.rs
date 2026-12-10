mod commands;
mod input;
mod launcher_screen;

pub(crate) use launcher_screen::{LauncherScreen, ProjectRow, SourceRow};
pub(crate) mod settings;
mod text_input;

use crate::{
    editor::{Editor, Layout},
    gpu::Gpu,
    inspect, view,
    window::{self, DesktopWindow},
};
use ika::gpu::canvas::Canvas;
use nori::split::{Axis, Drag};
use nori_signals::{Reaction, ReadSignal, Runtime, WriteSignal};
use nori_ui::{Controls, Pointer, frame::FrameArena};
use panko::{Color, Vec2};
use shrimply_components_nori::{
    Rect,
    theme::{Style, ThemeColors},
};
use shrimply_cross_ui_core::{
    editor::{EditorSession, LoadEvent, ProjectLoader, VersionChoice, project_menu},
    launcher,
};
use shrimply_editor_state::{
    player_state,
    preferences::{self, NoriAppearance},
};
use shrimply_export_core::job::Job;
use shrimply_timeline_nori::{ContextMenuAction, TrackAddAction, scene::TrackAddMenuRequest};
use std::{
    cell::Cell,
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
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
    Window(window::Command),
    NewProject,
    OpenProject,
    Search,
    ClearSearch,
    Settings,
    Sources,
    Source(usize),
    Project(usize),
    ProjectOptions(usize),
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
    MediaFile(usize),
    Property(usize),
    AddTrack,
    Tool(usize),
    Choice(usize),
    DropdownOption(usize),
    SettingsSearchResult(usize),
    Dismiss,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Inspector,
    Preview,
    Timeline,
}

pub enum Screen {
    Launcher(Box<LauncherScreen>),
    Loading(Box<ProjectLoader>),
    Editor(Box<Editor>),
}

pub enum Event {
    Wake,
    FlushSignals,
    SettingsError(String),
    SettingsFontResolved(u64, Result<preferences::FontFamily, String>),
    Catalog(u64, Result<launcher::ProjectCatalog, String>),
    EditorClosed(Result<launcher::EditorExit, String>),
    Inspect(inspect::Request),
    #[cfg(target_os = "linux")]
    DesktopPreferences,
}

#[derive(Clone)]
enum Command {
    Project(project_menu::Action),
    Settings(settings::Page),
    ThemeColor(settings::Accent),
    SelectSource(usize),
    SettingsApply(serde_json::Value),
    SettingsInput(serde_json::Value, settings::Input),
    SettingsEditor(String, String, serde_json::Value, settings::Input),
    SettingsChoices(String, serde_json::Value),
    Trust(shrimply_trust_core::Kind),
    VersionForce,
    VersionMatch,
    ImportKdenlive,
    ImportOtio,
    Repair,
    ImportWarnings,
    Path(PathAction),
    MediaFileSync(
        Rc<shrimply_inspector_core::MediaFileSync>,
        shrimply_inspector_core::MediaSyncAction,
    ),
    MediaSyncLocation(Rc<shrimply_inspector_core::MediaFileSync>),
    Timeline(ContextMenuAction),
    Add(TrackAddAction),
    Preset(usize),
    PropertyValue(Option<String>),
    DeleteTracks,
    DeleteFoldedTrack,
    CancelExport,
    DeleteProject(shrimply_cross_ui_core::launcher::ProjectEntry),
    ConfirmDeleteProject(shrimply_cross_ui_core::launcher::ProjectEntry),
}

#[derive(Clone, Copy)]
enum PathAction {
    New,
    Open,
    SaveAs,
    ImportProject,
    ImportBin,
    ImportTrack,
    Rename,
    Export,
    Speed,
}

pub struct Choice {
    pub label: String,
    pub primary: bool,
    pub selected: bool,
    pub enabled: bool,
    selector: Option<String>,
    action: ChoiceAction,
    selection: Option<AppearanceSelection>,
}

#[derive(Clone)]
enum ChoiceAction {
    Run(Command),
    Callback(Rc<dyn Fn()>),
}

#[derive(Clone, Copy)]
enum AppearanceSelection {
    Style(Style),
    ColorScheme(Option<bool>),
}

impl Choice {
    fn new(label: impl Into<String>, command: Command) -> Self {
        Self {
            label: label.into(),
            action: ChoiceAction::Run(command),
            selection: None,
            primary: false,
            selected: false,
            enabled: true,
            selector: None,
        }
    }

    fn appearance(
        label: &str,
        id: &str,
        selection: AppearanceSelection,
        handler: impl Fn() + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            primary: false,
            selected: false,
            enabled: true,
            selector: Some(id.into()),
            action: ChoiceAction::Callback(Rc::new(handler)),
            selection: Some(selection),
        }
    }

    pub(crate) fn callback(&self) -> Option<Rc<dyn Fn()>> {
        if let ChoiceAction::Callback(callback) = &self.action {
            Some(callback.clone())
        } else {
            None
        }
    }

    fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    fn selector(mut self, id: impl Into<String>) -> Self {
        self.selector = Some(id.into());
        self
    }

    pub(crate) fn is_selected(&self, appearance: Appearance) -> bool {
        match self.selection {
            Some(AppearanceSelection::Style(style)) => style == appearance.style,
            Some(AppearanceSelection::ColorScheme(mode)) => mode == appearance.dark_override,
            None => self.selected,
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
    pub(crate) panel: Option<settings::Panel>,
    pub(crate) settings_scroll: f32,
    pub(crate) settings_scroll_limit: f32,
    pub(crate) settings_section: Option<usize>,
    pub(crate) settings_bar: Option<nori::scrollbar::Scrollbar>,
    pub(crate) settings_bar_transform: panko::Affine2,
    pub(crate) settings_slider: nori::slider::Lifecycle,
    settings_drag_origin: Option<f32>,
    pub(crate) modal_header: Option<nori_ui::canvas::Rect>,
    pub(crate) modal_bounds: Option<nori_ui::canvas::Rect>,
    pub(crate) opened_at: Instant,
    pub(crate) closed_at: Option<Instant>,
    pub(crate) input_geometry: Option<view::InputGeometry>,
    pub(crate) search_results: Vec<settings::SettingsSearchResult>,
    pub(crate) search_query: String,
    pub(crate) search_scroll: usize,
    pub(crate) search_region: Option<(nori_ui::canvas::Rect, usize)>,
    settings_return: Option<preferences::PreferencePage>,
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
            panel: None,
            settings_scroll: 0.0,
            settings_scroll_limit: 0.0,
            settings_section: None,
            settings_bar: None,
            settings_bar_transform: panko::Affine2::IDENTITY,
            settings_slider: nori::slider::Lifecycle::default(),
            settings_drag_origin: None,
            modal_header: None,
            modal_bounds: None,
            opened_at: Instant::now(),
            closed_at: None,
            input_geometry: None,
            search_results: Vec::new(),
            search_query: String::new(),
            search_scroll: 0,
            search_region: None,
            settings_return: None,
            cancel: false,
        }
    }

    fn return_to(mut self, page: preferences::PreferencePage) -> Self {
        self.settings_return = Some(page);
        self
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

pub type TextField = nori_ui::text_entry::TextEntry;

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Appearance {
    style: Style,
    colors: ThemeColors,
    dark_override: Option<bool>,
    system_dark: bool,
    system_accent: Option<Color<u8>>,
}

impl Appearance {
    fn dark(self) -> bool {
        self.dark_override.unwrap_or(self.system_dark)
    }

    fn theme(self) -> shrimply_components_nori::theme::Theme {
        let colors = ThemeColors {
            material_seed: self.colors.material_seed.or(self.system_accent),
            ..self.colors
        };
        shrimply_components_nori::theme::activate_with(self.style, self.dark(), colors)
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
    pub(crate) window: Option<DesktopWindow>,
    pub(crate) desktop_preferences: Option<window::Preferences>,
    gpu: Option<Gpu>,
    pub controls: Controls<Action>,
    pub pointer: Pointer,
    text_cursor: bool,
    pub(crate) auto_scroll: Option<nori_ui::AutoScroll>,
    pub nodes: Vec<(&'static str, &'static str, Rect)>,
    pub screen: Screen,
    launcher_layout: Cell<Option<(Vec2, bool, view::LauncherLayout)>>,
    pub dialog: Option<Dialog>,
    pub(crate) modal_parents: Vec<Dialog>,
    pub(crate) exiting_dialog: Option<Dialog>,
    pub(crate) dropdown: Option<settings::SettingsDropdown>,
    pub(crate) restore_dropdown_focus: Option<Action>,
    pub status: String,
    pub inspector_tab: InspectorTab,
    pub pane_focus: Option<Pane>,
    pub inspector_scroll: usize,
    touch_scroll: Option<(u64, Vec2, Vec2)>,
    reactive: Runtime,
    appearance: ReadSignal<Appearance>,
    set_appearance: WriteSignal<Appearance>,
    frame_reaction: Option<Reaction>,
    frame_arena: FrameArena,
    resize_pending: bool,
    last_frame: Option<Instant>,
    preferences: preferences::SharedPreferences,
    settings: settings::Settings,
    retry_present: bool,
    proxy: EventLoopProxy<Event>,
    last_canvas: Option<Canvas>,
    path: Option<PathBuf>,
    pub properties: Vec<Property>,
    pending_property: Option<Property>,
    trust_requests: Option<std::sync::mpsc::Receiver<shrimply_trust_core::Request>>,
    pending_trust: Option<shrimply_trust_core::Request>,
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
    entry_press: Option<(Instant, Vec2, u8)>,
    inspector_backend: bool,
    waiters: Vec<automation::Waiter>,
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
    let preferences = preferences::open_with_defaults();
    let style = std::env::var("SHRIMPLY_NORI_THEME")
        .ok()
        .and_then(|value| {
            Style::from_id(&value.to_ascii_lowercase()).or_else(|| {
                Style::ALL
                    .into_iter()
                    .find(|style| style.label().eq_ignore_ascii_case(&value))
            })
        })
        .or_else(|| {
            preferences::nori_appearance(&preferences, NoriAppearance::Style)
                .as_deref()
                .and_then(Style::from_id)
        })
        .unwrap_or_else(|| {
            if cfg!(target_os = "macos") {
                Style::MacOs
            } else {
                Style::default()
            }
        });
    let environment = ThemeColors::environment();
    let saved_color = |key| {
        preferences::nori_appearance(&preferences, key)
            .and_then(|value| panko::parse_css_color(&value))
            .filter(|color| color.a == 255)
    };
    let theme_colors = ThemeColors {
        primary: environment
            .primary
            .or_else(|| saved_color(NoriAppearance::Primary)),
        material_seed: environment
            .material_seed
            .or_else(|| saved_color(NoriAppearance::MaterialSeed)),
    };
    let color_scheme = preferences::nori_appearance(&preferences, NoriAppearance::ColorScheme);
    let reactive = {
        let proxy = proxy.clone();
        Runtime::new(move || {
            let _ = proxy.send_event(Event::FlushSignals);
        })
    };
    let (appearance, set_appearance) = reactive.create_signal(Appearance {
        style,
        colors: theme_colors,
        dark_override: match color_scheme.as_deref() {
            Some("light") => Some(false),
            Some("dark") => Some(true),
            _ => None,
        },
        system_dark: false,
        system_accent: None,
    });
    let mut app = App {
        screen: if editing {
            Screen::Loading(Box::new(ProjectLoader::new(
                path.clone().expect("editor project"),
            )))
        } else {
            Screen::Launcher(Box::new(LauncherScreen::new(&reactive)))
        },
        launcher_layout: Cell::new(None),
        path,
        reactive,
        appearance,
        set_appearance,
        frame_reaction: None,
        frame_arena: FrameArena::default(),
        resize_pending: false,
        last_frame: None,
        preferences,
        settings: settings::Settings::default(),
        proxy,
        retry_present: false,
        window: None,
        desktop_preferences: None,
        gpu: None,
        controls: Controls::default(),
        pointer: Pointer::default(),
        text_cursor: false,
        auto_scroll: None,
        nodes: Vec::new(),
        dialog: None,
        modal_parents: Vec::new(),
        exiting_dialog: None,
        dropdown: None,
        restore_dropdown_focus: None,
        status: String::new(),
        last_canvas: None,
        inspector_tab: InspectorTab::Inspect,
        pane_focus: None,
        inspector_scroll: 0,
        touch_scroll: None,
        properties: Vec::new(),
        pending_property: None,
        trust_requests: editing.then(shrimply_trust_core::interactive_requests),
        pending_trust: None,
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
        entry_press: None,
        inspector_backend: inspect,
        waiters: Vec::new(),
    };
    event_loop
        .run_app(&mut app)
        .map_err(|error| error.to_string())?;
    app.error.map_or(Ok(app.exit_status), Err)
}

impl App {
    pub(crate) fn appearance(&self) -> Appearance {
        self.appearance.get()
    }

    fn set_system_dark(&self, system_dark: bool) {
        let system_accent = self
            .desktop_preferences
            .as_ref()
            .and_then(window::Preferences::accent_color);
        self.set_appearance.update(|current| Appearance {
            system_dark,
            system_accent,
            ..*current
        });
    }

    fn window(&self) -> &Window {
        self.window_host().native()
    }

    pub(crate) fn window_host(&self) -> &DesktopWindow {
        self.window.as_ref().expect("active Nori window")
    }

    pub(crate) fn window_buttons(&self, style: Style) -> &window::WindowButtons {
        self.desktop_preferences
            .as_ref()
            .expect("active Nori preferences")
            .buttons(style)
    }

    fn desktop_dark(&self) -> Option<bool> {
        self.desktop_preferences
            .as_ref()
            .and_then(window::Preferences::prefer_dark)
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
        self.window_host()
            .content_size(Vec2::new(size.width, size.height))
    }

    pub(crate) fn launcher_layout(&self, size: Vec2) -> view::LauncherLayout {
        let leading = self.window_host().native_caption_inset().is_some()
            || !self
                .window_buttons(self.appearance().style)
                .leading
                .is_empty();
        if let Some((cached_size, cached_leading, layout)) = self.launcher_layout.get()
            && size == cached_size
            && leading == cached_leading
        {
            return layout;
        }
        let layout = view::LauncherLayout::new(size, leading);
        self.launcher_layout.set(Some((size, leading, layout)));
        layout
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
        if self.pending_trust.is_some() {
            self.status = error;
        } else {
            self.dialog = Some(Dialog::new("Shrimply", Vec::new()).message(error));
        }
    }

    fn redraw(&mut self) {
        self.reactive.flush();
        self.resize_pending = false;
        let size = self.window().inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        let frame_start = Instant::now();
        self.last_frame = Some(frame_start);
        let scale = self.window().scale_factor() as f32;
        let mut gpu = self.gpu.take().expect("active Nori GPU");
        let mut arena = std::mem::take(&mut self.frame_arena);
        let reaction = self
            .frame_reaction
            .as_ref()
            .expect("active Nori render reaction")
            .clone();
        let canvas = reaction.track(|| {
            let theme = self
                .appearance()
                .theme()
                .window_active(self.window().has_focus());
            let subpixel = self
                .desktop_preferences
                .as_ref()
                .and_then(window::Preferences::subpixel_order);
            nori_ui::canvas::with_subpixel_order(subpixel, || {
                nori_ui::canvas::with_typography(nori_ui::Theme::typography(&theme), || {
                    arena.frame(|scratch| {
                        view::draw(
                            self,
                            &mut gpu,
                            [size.width, size.height],
                            scale,
                            theme,
                            scratch,
                        )
                    })
                })
            })
        });
        self.frame_arena = arena;
        let recording_time = frame_start.elapsed();
        let presented = gpu.present(&canvas, Color::TRANSPARENT, || {
            self.window().pre_present_notify();
        });
        self.gpu = Some(gpu);
        self.retry_present = matches!(presented, Ok(false));
        tracing::trace!(
            width = size.width,
            height = size.height,
            record_ms = recording_time.as_secs_f64() * 1_000.0,
            frame_ms = frame_start.elapsed().as_secs_f64() * 1_000.0,
            "Nori presented frame"
        );
        if let Err(error) = presented {
            self.error = Some(error);
        }
        if self.inspector_backend {
            self.last_canvas = Some(canvas);
        }
        if self.take_timeline_requests() {
            self.window().request_redraw();
        }
        self.window().set_ime_allowed(self.accepts_text());
        let text_cursor = self.auto_scroll.is_none()
            && self
                .dropdown
                .as_ref()
                .is_none_or(|popup| popup.closed.is_some())
            && self
                .pointer
                .position
                .is_some_and(|position| self.text_hover(position));
        if text_cursor != self.text_cursor {
            self.text_cursor = text_cursor;
            self.window().set_cursor(if text_cursor {
                winit::window::CursorIcon::Text
            } else {
                winit::window::CursorIcon::Default
            });
        }
        self.poll_waiters(true);
    }

    fn close(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        if let Screen::Editor(editor) = &mut self.screen {
            editor.session.close()?;
        }
        event_loop.exit();
        Ok(())
    }

    fn tick(&mut self, event_loop: &ActiveEventLoop) {
        let resize_deadline = self.resize_deadline();
        let scrolling = self.advance_auto_scroll();
        let mut redraw = self.controls.animating || self.retry_present || scrolling;
        if let Screen::Launcher(launcher) = &mut self.screen
            && launcher.poll_search()
        {
            self.cancel_pressed_project();
            redraw = true;
        }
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
        redraw |= self.poll_settings();
        if self.dialog.is_none()
            && let Some(request) = self
                .trust_requests
                .as_ref()
                .and_then(|requests| requests.try_recv().ok())
        {
            self.dialog = Some(trust_dialog(&request.review));
            self.pending_trust = Some(request);
            redraw = true;
        }
        if let Some(error) = shrimply_trust_core::poll_edits().into_iter().next() {
            self.status = error;
            redraw = true;
        }
        self.poll_waiters(false);
        let now = Instant::now();
        let scrollbar_deadline = self
            .dialog
            .as_ref()
            .and_then(|dialog| dialog.settings_slider.fade_deadline());
        redraw |= scrollbar_deadline.is_some_and(|deadline| now >= deadline);
        if resize_deadline.map_or(redraw, |deadline| now >= deadline) {
            self.window().request_redraw();
        }
        let playing = matches!(&self.screen, Screen::Editor(editor) if player_state::snapshot(&editor.session.player_state).playing);
        let interval = if self.controls.animating || playing || self.auto_scroll.is_some() {
            FRAME
        } else {
            IDLE_POLL
        };
        let next = [resize_deadline, scrollbar_deadline]
            .into_iter()
            .flatten()
            .filter(|deadline| *deadline > now)
            .fold(now + interval, Instant::min);
        event_loop.set_control_flow(ControlFlow::WaitUntil(next));
    }

    fn resize_deadline(&self) -> Option<Instant> {
        if !self.resize_pending {
            return None;
        }
        let last = self.last_frame?;
        let interval = self
            .window()
            .current_monitor()
            .and_then(|monitor| monitor.refresh_rate_millihertz())
            .filter(|&rate| rate != 0)
            .map_or(FRAME, |rate| Duration::from_secs(1_000) / rate);
        Some(last + interval)
    }
}

impl ApplicationHandler<Event> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let editing = matches!(self.screen, Screen::Loading(_));
        let mut window = match window::create(event_loop, editing) {
            Ok(window) => window,
            Err(error) => {
                self.error = Some(error.to_string());
                event_loop.exit();
                return;
            }
        };
        let surface = window.surface_handle();
        self.desktop_preferences = Some(window::Preferences::watch(&self.proxy));
        self.set_system_dark(
            self.desktop_dark()
                .unwrap_or(window.native().theme() == Some(Theme::Dark)),
        );
        let redraw_window = surface.clone();
        self.frame_reaction = Some(
            self.reactive
                .create_reaction(move || redraw_window.request_redraw()),
        );
        match Gpu::new(surface, editing) {
            Ok(gpu) => {
                window.show(gpu.transparent_surface);
                self.gpu = Some(gpu);
            }
            Err(error) => {
                self.error = Some(format!("Initialize Nori GPU: {error}"));
                event_loop.exit();
                return;
            }
        }
        self.window = Some(window);
        match &mut self.screen {
            Screen::Loading(loader) => {
                let event = loader.begin();
                self.load_event(event, event_loop);
            }
            Screen::Launcher(launcher) => {
                self.controls.focus(Some(Action::Search));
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
            Event::FlushSignals => {
                self.reactive.flush();
                return;
            }
            Event::Wake => self.tick(event_loop),
            Event::SettingsError(error) => self.report(error),
            Event::SettingsFontResolved(request, result) => {
                self.finish_settings_font(request, result)
            }
            Event::Catalog(load, result) => self.finish_catalog(load, result),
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
            Event::Inspect(request) => {
                self.inspect(event_loop, request);
                return;
            }
            #[cfg(target_os = "linux")]
            Event::DesktopPreferences => {
                self.desktop_preferences
                    .as_mut()
                    .expect("active Nori preferences")
                    .reload();
                self.set_system_dark(
                    self.desktop_dark()
                        .unwrap_or(self.window().theme() == Some(Theme::Dark)),
                );
            }
        }
        self.window().request_redraw();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self.gpu.is_none() || self.window().id() != id || self.error.is_some() {
            return;
        }
        match event {
            WindowEvent::CloseRequested => {
                self.activate(Action::Window(window::Command::Close), event_loop)
            }
            WindowEvent::RedrawRequested => {
                if self
                    .resize_deadline()
                    .is_some_and(|deadline| Instant::now() < deadline)
                {
                    return;
                }
                self.redraw();
                if self.error.is_some() {
                    event_loop.exit();
                }
                return;
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.motion(self.window_host().content_position(position));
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
            WindowEvent::Focused(true) => {}
            WindowEvent::ThemeChanged(theme) => {
                self.set_system_dark(self.desktop_dark().unwrap_or(theme == Theme::Dark));
                return;
            }
            WindowEvent::Resized(_) => {
                self.resize_pending = true;
                if self
                    .resize_deadline()
                    .is_some_and(|deadline| Instant::now() < deadline)
                {
                    return;
                }
            }
            WindowEvent::ScaleFactorChanged { .. } | WindowEvent::Occluded(false) => {}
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
            LoadEvent::ConfirmTrust(review) => trust_dialog(&review),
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

fn trust_dialog(review: &shrimply_trust_core::Review) -> Dialog {
    use shrimply_trust_core::Kind;
    Dialog::new(
        "Trust project media?",
        vec![
            Choice::new("Trust files", Command::Trust(Kind::File)),
            Choice::new("Trust folders", Command::Trust(Kind::Folder)),
        ],
    )
    .message(format!(
        "{}\n{}",
        shrimply_trust_core::EXPLANATION,
        review.details()
    ))
}
