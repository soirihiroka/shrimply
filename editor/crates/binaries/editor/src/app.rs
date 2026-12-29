#[cfg(not(target_arch = "wasm32"))]
mod accessibility;
pub(crate) use shrimply_preview_interaction::surface::paint_toolbar::Action as PaintAction;
mod code;
use panko::code_theme::CodeTheme;
pub(crate) mod drag;
mod dropdown;
pub(crate) use dropdown::Anchor as MenuAnchor;
mod export;
pub(crate) mod fonts;
mod graph;
pub(crate) mod property;
mod windows;
#[cfg(not(target_arch = "wasm32"))]
use crate::app::session::{LoadEvent, ProjectLoader, VersionChoice};
#[cfg(not(target_arch = "wasm32"))]
use crate::inspect;
#[cfg(not(target_arch = "wasm32"))]
use nori_winit::accessibility as access;
#[cfg(not(target_arch = "wasm32"))]
mod benchmark;
#[cfg(target_arch = "wasm32")]
mod browser;
mod caption;
mod clipboard;
mod commands;
mod creation;
#[cfg(not(any(target_arch = "wasm32", target_os = "macos", target_os = "android")))]
mod desktop_open;
#[cfg(not(target_arch = "wasm32"))]
mod frame;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod history;
mod input;
pub(crate) mod launcher;
mod launcher_screen;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod location;
#[cfg(not(target_arch = "wasm32"))]
mod media_recovery;
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod menu_bar;
pub(crate) mod picker;
mod screen_color;
pub(crate) mod session;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_nori_components::color_picker::ColorSelection;
use shrimply_nori_components::color_picker::{ColorPicker, PickerAction};

pub(crate) use launcher_screen::{LauncherScreen, ProjectRow, SourceRow};
pub(crate) mod settings;
mod shortcuts;
mod text_input;

use crate::editor::layout::Divider;
use crate::{
    editor::{Editor, Layout, Player, code::CodeId, expression::ResultText},
    gpu::Gpu,
    view,
    window::{self, WindowHost},
};
#[cfg(not(target_arch = "wasm32"))]
use ika::gpu::canvas::Canvas;
use nori_signals::{Reaction, ReadSignal, Runtime, WriteSignal};
use nori_ui::{Controls, Pointer, frame::FrameArena};
use panko::{Color, Vec2};
use session::{EditorSession, project_menu};
use shrimply_editor_state::{
    app_settings::{self, NoriAppearance},
    playback_state,
};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_export::job::Job;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_inspector::{MediaFileSync, MediaSyncAction};
use shrimply_nori_components::{
    Rect,
    theme::{Style, ThemeColors},
};
use shrimply_preview_render::scopes::Mode as ScopeMode;
use shrimply_timeline::{ContextMenuAction, TrackAddAction, scene::TrackAddMenuRequest};
use std::{cell::Cell, path::PathBuf, rc::Rc, sync::Arc, time::Duration};
use web_time::Instant;
use winit::{
    application::ApplicationHandler,
    event::{ElementState, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::PhysicalKey,
    window::{Theme, Window, WindowId},
};

const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 60);
const ACTIVE_POLL: Duration = Duration::from_millis(50);
const EDITOR_IDLE_POLL: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Toast,
    DismissToast,
    Window(window::Command),
    NewProject,
    OpenProject,
    Entry,
    Picker(PickerAction),
    Font(usize),
    FontFamily(usize, fonts::FamilyAction),
    Field(usize),
    SubmitForm,
    Nearby,
    #[cfg(any(target_os = "linux", target_arch = "wasm32"))]
    SampleScreen,
    ResetColor,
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
    Play(Player),
    Previous(Player),
    Next(Player),
    InspectInfo,
    Fullscreen,
    MediaSearch,
    Category(usize),
    EbiPreview(bool),
    Code(CodeId),
    ExpandExpression(usize),
    InspectorText(usize),
    ExpressionText(usize, ResultText),
    DiscardScript,
    Rename,
    SaveError,
    Scopes,
    ScopeMenu,
    Scope(ScopeMode),
    CopyConsole,
    ClearConsole,
    PickElement,
    SelectElement(usize, nori_ui::tree_view::RowPart),
    FoldElement(usize),
    ToggleControlTree(usize),
    Guides,
    Paint(PaintAction),
    PaintSize,
    TextSelection,
    TextToolbar(TextToolbarAction),
    PreviewText,
    Performance,
    ClearPerformance,
    CopyPerformance,
    Seek(Player),
    ProjectSettings,
    SequenceBack,
    #[cfg(not(target_arch = "wasm32"))]
    RecordNotes,
    MediaFile(usize),
    Property(usize, usize),
    CurvePoint(usize),
    EqPlot(usize),
    EqBand(usize, usize),
    ColorGrading(usize, nori_ui::GradingAction),
    Animation(usize, shrimply_inspector::control::TimelineToggle),
    Graph(usize),
    GraphCommand(usize, crate::framegraph::FrameGraphCommand),
    InspectNode(usize),
    SelectInspectNode(usize),
    ExpandSection(usize),
    Section(usize, shrimply_inspector::HeaderCommand),
    LockComponents(usize),
    BinMenu,
    Tool(usize),
    Choice(usize),
    DropdownOption(usize),
    DropdownSearch,
    SettingsBack,
    SettingsSearchResult(usize),
    Dismiss,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum TextTarget {
    Field(Action),
    PreviewOcr,
}

#[derive(Clone, Copy)]
pub(super) struct ActiveTextTouch {
    pub(super) id: u64,
    pub(super) target: TextTarget,
    pub(super) origin: Vec2,
}

#[cfg_attr(target_os = "android", derive(serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextToolbarAction {
    Cut,
    Copy,
    Paste,
    SelectAll,
    Highlight,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Inspector,
    Preview,
    Timeline,
}

#[cfg(not(target_arch = "wasm32"))]
pub struct Loading {
    loader: ProjectLoader,
    pub status: String,
    pub filename: String,
    pub image: crate::view::LoadingImage,
    pending_editor: Option<EditorSession>,
}

#[cfg(not(target_arch = "wasm32"))]
enum GpuWarmup {
    Idle,
    Pending(async_channel::Receiver<Result<(), String>>),
    Ready,
    Failed(String),
}

pub enum Screen {
    Launcher(Box<LauncherScreen>),
    #[cfg(not(target_arch = "wasm32"))]
    Loading(Box<Loading>),
    Editor(Box<Editor>),
    #[cfg(not(target_arch = "wasm32"))]
    Revision(Box<crate::editor::inspect::RevisionWindow>),
}

pub enum Event {
    #[cfg(target_os = "android")]
    LoginEdit(settings::form::LoginEdit),
    #[cfg(target_os = "linux")]
    WaylandDrag(nori_sys::clipboard::FileDrag),
    #[cfg(target_arch = "wasm32")]
    BrowserIme(winit::event::Ime),
    #[cfg(not(target_arch = "wasm32"))]
    Accessibility(access::Event),
    #[cfg(target_os = "android")]
    FrameReady,
    #[cfg(target_os = "android")]
    Back,
    #[cfg(target_os = "android")]
    BackProgress(f32, u8, f32),
    #[cfg(target_os = "android")]
    BackCancel,
    #[cfg(target_os = "android")]
    WindowInsets([f32; 4], [f32; 3]),
    Wake,
    FlushSignals,
    ReportError(String),
    Alert(String),
    #[cfg(not(target_arch = "wasm32"))]
    ProjectCreated(Result<PathBuf, String>),
    #[cfg(not(target_arch = "wasm32"))]
    DefaultBranch(Result<PathBuf, String>),
    #[cfg(not(target_arch = "wasm32"))]
    CloseFlushed(Result<(), String>),
    #[cfg(not(target_arch = "wasm32"))]
    BranchResolved(Result<shrimply_editing_runtime::attached::BranchResolution, String>),
    #[cfg(not(target_arch = "wasm32"))]
    SaveAsFinished(Result<Option<PathBuf>, String>),
    #[cfg(not(target_arch = "wasm32"))]
    MediaDownloaded(Result<(), String>),
    #[cfg(not(target_arch = "wasm32"))]
    MediaRelinked(u64, Result<Box<shrimply_project_document::Project>, String>),
    #[cfg(not(target_arch = "wasm32"))]
    ProjectDeleted(Result<(), String>),
    #[cfg(not(target_arch = "wasm32"))]
    ProjectProperties(Result<launcher::SavedProperties, String>),
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    EditorClosed(Result<launcher::EditorExit, String>),
    #[cfg(not(target_arch = "wasm32"))]
    FileChosen(WindowId, Option<PathBuf>),
    #[cfg(not(target_arch = "wasm32"))]
    Inspect(inspect::Request),
    #[cfg(not(target_arch = "wasm32"))]
    WindowPreferences,
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    MenuBar(usize),
}

#[derive(Clone)]
enum Command {
    About(About),
    Project(project_menu::Action),
    Submenu(Vec<Choice>),
    MenuBack,
    #[cfg(not(target_arch = "wasm32"))]
    SaveAs(&'static str),
    ReplaceFile(PathAction, PathBuf),
    BinAction(shrimply_inspector::InspectorControlAction),
    Options(Vec<Choice>),
    SetProjectOption(creation::OptionField, usize),
    CreateProject,
    RecoverScript(PathBuf, bool),
    RetryClose,
    PromptQuitWithoutSaving,
    QuitWithoutSaving,
    Scope(ScopeMode),
    Preview(shrimply_preview_render::playback::toolbar::ContextAction),
    TextToolbar(TextTarget, TextToolbarAction),
    CodeMenu(CodeId, ebi_editor::surface::InputStamp, shortcuts::Command),
    Settings(settings::Page),
    Appearance(AppearanceSelection),
    ThemeColor,
    SelectSource(usize),
    SettingsApply(app_settings::remote::SettingsCommand),
    UseShortcuts(Rc<app_settings::shortcuts::Shortcuts>),
    ShortcutFile(shortcuts::FileAction),
    ExportSet(String, serde_json::Value),
    ApplyColor(app_settings::SettingId),
    Spin(
        String,
        shrimply_nori_components::number::NumberConfig,
        settings::NumberTarget,
    ),
    Caption(caption::Edit),
    OpenFonts(String, bool),
    SettingsForm(app_settings::remote::FormTarget),
    UseServer(String),
    EditColor(String, Color<u8>, app_settings::SettingId),
    #[cfg(not(target_arch = "wasm32"))]
    Trust(shrimply_trust::Kind),
    VersionForce,
    VersionMatch,
    #[cfg(not(target_arch = "wasm32"))]
    Repair,
    #[cfg(target_arch = "wasm32")]
    RepairCopy(
        web_sys::FileSystemFileHandle,
        Rc<shrimply_project_document::project::Project>,
    ),
    ImportWarnings,
    Speed,
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    CopyLog(PathBuf),
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    PasteText(Rc<clipboard::LinkPaste>),
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    PasteMedia(Rc<clipboard::LinkPaste>),
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    ShowDump(PathBuf),
    #[cfg(not(target_arch = "wasm32"))]
    MediaFileSync(Arc<MediaFileSync>, MediaSyncAction),
    #[cfg(not(target_arch = "wasm32"))]
    RecoverMedia(media_recovery::Action),
    Timeline(ContextMenuAction),
    Add(TrackAddAction),
    #[cfg(not(target_arch = "wasm32"))]
    History(crate::app::history::Action),
    #[cfg(not(target_arch = "wasm32"))]
    SaveConflictBranch,
    #[cfg(not(target_arch = "wasm32"))]
    PromptReloadBranch,
    #[cfg(not(target_arch = "wasm32"))]
    ReloadBranch,
    ProjectSetting(settings::ProjectSetting),
    PropertyValue(Rc<Property>, Option<String>),
    PropertyOptions(Rc<Property>),
    InspectorBasic(shrimply_inspector::BasicInspectorAction),
    ApplyPreset(uuid::Uuid),
    PromptRenamePreset(uuid::Uuid, String),
    RenamePreset(uuid::Uuid),
    DeletePreset(uuid::Uuid),
    ResetPropertyAtPlayhead(Rc<Property>),
    ClearPropertyKeyframes(Rc<Property>),
    Graph(usize, Rc<Property>, graph::Menu),
    #[cfg(target_arch = "wasm32")]
    Relink(String),
    #[cfg(target_arch = "wasm32")]
    Download(web_sys::File),
    #[cfg(not(target_arch = "wasm32"))]
    ShowFolder(PathBuf),
    ClearSpeechAudio(Rc<Property>),
    NewSequence,
    CreateSequence {
        from_selection: bool,
    },
    OpenSequence(uuid::Uuid),
    FileProperties(Box<str>),
    RemoveBin(shrimply_project_document::project::BinItem, Option<u64>),
    DeleteTracks,
    ChooseExport,
    CancelExport,
    EditProject(Rc<launcher::ProjectEntry>),
    ProjectProperties(Rc<launcher::ProjectEntry>),
    DeleteProject(Rc<launcher::ProjectEntry>),
    ConfirmDeleteProject(Rc<launcher::ProjectEntry>),
}

#[derive(Clone)]
enum PathAction {
    ShortcutFile(shortcuts::FileAction),
    New(Box<creation::Request>),
    Open,
    SaveAs(&'static str),
    #[cfg(not(target_arch = "wasm32"))]
    ImportProject(Option<Box<creation::Request>>),
    #[cfg(not(target_arch = "wasm32"))]
    LocateMedia(Option<usize>),
    #[cfg(target_arch = "wasm32")]
    Relink(String),
    ImportBin,
    ImportTrack,
    #[cfg(not(target_arch = "wasm32"))]
    Export(&'static str),
    #[cfg(not(target_arch = "wasm32"))]
    SaveFrame(Rc<frame::Snapshot>),
    #[cfg(not(target_arch = "wasm32"))]
    MediaSync(Arc<MediaFileSync>, MediaSyncAction),
    #[cfg(not(target_arch = "wasm32"))]
    Puppet {
        target: shrimply_inspector::InspectorTarget,
        modifier_id: uuid::Uuid,
    },
    #[cfg(not(target_arch = "wasm32"))]
    GenerationMedia {
        target: shrimply_inspector::InspectorTarget,
        model: u64,
        input: usize,
    },
    SpeechAudio(Rc<Property>),
    CaptionAudio(usize),
    #[cfg(not(target_arch = "wasm32"))]
    Settings(Box<app_settings::remote::SourcePicker>),
}

#[derive(Clone)]
pub struct Choice {
    pub label: String,
    pub primary: bool,
    pub selected: bool,
    pub enabled: bool,
    pub trailing_icon: Option<String>,
    selector: Option<String>,
    action: Command,
}

#[derive(Clone, Copy)]
enum AppearanceSelection {
    Style(Style),
    ColorScheme(Option<bool>),
    CodeTheme(CodeTheme),
}

impl Choice {
    pub(crate) fn about_target(&self) -> About {
        let Command::About(target) = self.action else {
            unreachable!("About row")
        };
        target
    }

    fn new(label: impl Into<String>, action: Command) -> Self {
        Self {
            label: label.into(),
            action,
            primary: false,
            selected: false,
            enabled: true,
            trailing_icon: None,
            selector: None,
        }
    }

    pub(crate) fn destructive(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if matches!(self.action, Command::ReloadBranch) {
            return true;
        }
        matches!(
            self.action,
            Command::ConfirmDeleteProject(_)
                | Command::ReplaceFile(..)
                | Command::RemoveBin(..)
                | Command::DeleteTracks
                | Command::PromptQuitWithoutSaving
                | Command::QuitWithoutSaving
        )
    }

    fn primary(mut self) -> Self {
        self.primary = true;
        self
    }

    fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub(super) fn trailing_icon(mut self, icon: Option<String>) -> Self {
        self.trailing_icon = icon;
        self
    }

    fn selector(mut self, id: impl Into<String>) -> Self {
        self.selector = Some(id.into());
        self
    }

    fn maybe_selector(self, id: Option<&str>) -> Self {
        match id {
            Some(key) => self.selector(key),
            None => self,
        }
    }

    fn push_to(self, choices: &mut Vec<Choice>) -> usize {
        let index = choices.len();
        choices.push(self);
        index
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn take_task<T>(slot: &mut Option<nori_signals::Task<T>>) -> Option<T> {
    let result = slot.as_ref().and_then(nori_signals::Task::try_take)?;
    *slot = None;
    Some(result)
}

pub(crate) struct FocusTarget {
    pub action: Action,
    pub range: Option<std::ops::Range<f32>>,
    pub tab_stop: bool,
}

pub(crate) fn push_focus(
    order: &mut Vec<FocusTarget>,
    action: Action,
    range: Option<std::ops::Range<f32>>,
) {
    order.push(FocusTarget {
        action,
        range,
        tab_stop: true,
    });
}

fn invalidate_code(editor: &Editor, dialog: Option<&Dialog>) {
    if let Some(view) = dialog.and_then(|d| d.expression.as_ref()) {
        view.layer.invalidate();
    } else {
        editor.layers.inspector.invalidate();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum About {
    Overview,
    Details,
    Credits,
    Legal,
    Version,
    Link(&'static str),
}

pub struct Dialog {
    pub(crate) about: Option<About>,
    pub(crate) previous_page: Option<Box<Dialog>>,
    pub(crate) navigation: nori_ui::NavigationPage,
    pub(crate) slide: nori_ui::NavigationSlide,
    pub(crate) creation: Option<Box<creation::Draft>>,
    #[cfg(not(target_arch = "wasm32"))]
    recovery: Option<Box<media_recovery::Recovery>>,
    export_page: Option<Box<export::Page>>,
    pub(crate) export_rows: Vec<shrimply_export::media::ProgressRow>,
    pub(crate) export_bars: Vec<nori_ui::LinearProgress>,
    caption: Option<Box<caption::Page>>,
    speech_job: Option<caption::Job>,
    pub title: String,
    pub message: String,
    pub(crate) status_icon: &'static str,
    pub(crate) busy: bool,
    pub input: Option<TextField>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) location: Option<Box<location::Browser>>,
    pub(crate) picker: Option<picker::Session>,
    pub choices: Vec<Choice>,
    pub(crate) panel: Option<settings::Panel>,
    pub(crate) scroll: nori::virtual_list::VirtualList,
    pub(crate) focus_order: Vec<FocusTarget>,
    pub(crate) settings_section: Option<(usize, Option<usize>)>,
    pub(crate) modal_bounds: Option<nori_ui::canvas::Rect>,
    pub(crate) sheet_swipe: Option<nori_ui::modal::SheetSwipe>,
    pub(crate) opened_at: Option<Instant>,
    pub(crate) closed_at: Option<Instant>,
    pub(crate) form: Option<Box<settings::form::Form>>,
    pub(crate) fonts: Option<Box<fonts::Fonts>>,
    pub(crate) expression: Option<crate::editor::expression::Expanded>,
    pub(crate) number_edit: Option<(usize, TextField)>,
    pub(crate) search_expanded: bool,
    pub(crate) search_reveal: nori_ui::layout::Revealer,
    pub(crate) search_results: Vec<settings::SettingsSearchResult>,
    pub(crate) search_query: String,
    pub(crate) search_scroll: nori::virtual_list::VirtualList,
    pub(crate) back_preview: Option<nori_ui::BackPreview>,
    settings_return: Option<settings::Page>,
    cancel: bool,
}

impl Dialog {
    pub(crate) fn opening_elapsed(&self) -> Duration {
        self.opened_at.map_or(Duration::ZERO, |t| t.elapsed())
    }

    fn visible_title(&self) -> &str {
        if self.navigation == nori_ui::NavigationPage::Sidebar
            && let Some(panel) = self.panel.as_ref().filter(|panel| !panel.pages.is_empty())
        {
            return panel.title();
        }
        &self.title
    }

    fn new(title: impl Into<String>, choices: Vec<Choice>) -> Self {
        Self {
            title: title.into(),
            about: None,
            previous_page: None,
            navigation: Default::default(),
            slide: Default::default(),
            creation: None,
            #[cfg(not(target_arch = "wasm32"))]
            recovery: None,
            export_page: None,
            export_rows: Vec::new(),
            export_bars: Vec::new(),
            caption: None,
            speech_job: None,
            message: String::new(),
            status_icon: if choices.is_empty() {
                "dialog-information-symbolic"
            } else {
                "dialog-question-symbolic"
            },
            busy: false,
            input: None,
            #[cfg(not(target_arch = "wasm32"))]
            location: None,
            picker: None,
            choices,
            panel: None,
            scroll: Default::default(),
            focus_order: Vec::new(),
            settings_section: None,
            modal_bounds: None,
            sheet_swipe: None,
            opened_at: None,
            closed_at: None,
            form: None,
            fonts: None,
            expression: None,
            number_edit: None,
            search_expanded: false,
            search_reveal: Default::default(),
            search_results: Vec::new(),
            search_query: String::new(),
            search_scroll: Default::default(),
            back_preview: None,
            settings_return: None,
            cancel: false,
        }
    }

    fn single(title: impl Into<String>, label: impl Into<String>, command: Command) -> Self {
        Self::new(title, vec![Choice::new(label, command)])
    }

    fn return_to(mut self, page: app_settings::SettingPage) -> Self {
        self.settings_return = Some(settings::Page::Category(page));
        self
    }

    fn input(mut self, value: String) -> Self {
        self.input = Some(TextField::new(value));
        self.cancel = true;
        self
    }

    pub(crate) const ERROR_ICON: &'static str = "dialog-error-symbolic";

    fn error(title: impl Into<String>, choices: Vec<Choice>) -> Self {
        Self {
            status_icon: Self::ERROR_ICON,
            ..Self::new(title, choices)
        }
    }

    fn warning(mut self) -> Self {
        self.status_icon = "dialog-warning-symbolic";
        self
    }

    fn cancel(mut self) -> Self {
        self.cancel = true;
        self
    }

    fn message(mut self, message: impl Into<String>) -> Self {
        self.message = message.into();
        self
    }

    pub fn dismiss_label(&self) -> &'static str {
        if self.cancel || self.choices.iter().any(Choice::destructive) {
            "Cancel"
        } else {
            "Close"
        }
    }

    fn repair(command: Command) -> Self {
        Self::single(
            shrimply_i18n::text("Repair the project frame grid?"),
            shrimply_i18n::text("Repair and Save a Copy"),
            command,
        )
    }

    fn has_location(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.location.is_some()
        }
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
    }
}

pub type TextField = nori_ui::text_entry::TextEntry;

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Appearance {
    code_theme: CodeTheme,
    style: Style,
    accent_override: Option<Color<u8>>,
    dark_override: Option<bool>,
    system_dark: bool,
    system_accent: Option<Color<u8>>,
    system_material: Option<[panko::perceptual::material::Expressive; 2]>,
    glass: nori_ui::theme::GlassSettings,
}

impl Appearance {
    pub(crate) fn dark(self) -> bool {
        self.dark_override.unwrap_or(self.system_dark)
    }

    pub(crate) fn has_system_theme_color(self) -> bool {
        self.system_accent.is_some()
            || (self.style == Style::MaterialExpressive && self.system_material.is_some())
    }

    // Material derives its primary role from this seed. Feeding that role
    // back into the picker would change the palette on each confirmation.
    pub(crate) fn theme_color(self) -> Color<u8> {
        if let Some(color) = self.accent_override.or(self.system_accent) {
            return color;
        }
        if self.style == Style::MaterialExpressive {
            return self.system_material.map_or(
                panko::perceptual::material::Expressive::DEFAULT_SEED,
                |roles| Color::from_srgba(roles[usize::from(self.dark())].primary.to_array()),
            );
        }
        let tokens = self.style.tokens(self.dark(), None);
        let accent = tokens
            .palette
            .map_or(nori_ui::theme::Colors::new(self.dark()).accent_bg, |p| {
                p.accent_bg
            });
        Color::from_srgba(accent.to_array())
    }

    fn theme(self) -> shrimply_nori_components::theme::Theme {
        let colors = ThemeColors {
            accent: self.accent_override.or(self.system_accent),
            material: self
                .accent_override
                .is_none()
                .then_some(self.system_material)
                .flatten(),
            glass: self.glass,
        };
        let mut theme =
            shrimply_nori_components::theme::activate_with(self.style, self.dark(), colors);
        theme.code_theme = self.code_theme;
        theme
    }
}

#[derive(Clone)]
pub struct Property {
    pub target: shrimply_inspector::InspectorTarget,
    pub control: shrimply_inspector::InspectorControl,
}

#[derive(Clone, Copy)]
pub(crate) enum TrackpadTarget {
    Graph(usize),
    Timeline,
    Preview,
}

#[derive(Default)]
pub(crate) enum Gesture {
    #[default]
    None,
    Trackpad {
        target: TrackpadTarget,
        anchor: Vec2,
    },
    Seek(crate::editor::inspect::SeekDrag),
    StepRepeat(Action, Instant, Option<PhysicalKey>),
    Scrub {
        scrub: Box<property::Scrub>,
        lock: Option<nori_winit::PointerLock>,
    },
    EqBand(Box<property::EqBandDrag>),
    ColorGrading(Box<property::ColorGradingDrag>),
    Divider(Divider),
    Timeline {
        button: nori::input::PointerButton,
        lock: Option<nori_winit::PointerLock>,
    },
    Preview(nori::input::PointerButton),
    AutoScroll(nori_ui::AutoScroll),
}

impl Gesture {
    pub(crate) fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }

    pub(crate) fn auto_scroll(&self) -> Option<&nori_ui::AutoScroll> {
        match self {
            Self::AutoScroll(scroll) => Some(scroll),
            _ => None,
        }
    }

    fn auto_scroll_mut(&mut self) -> Option<&mut nori_ui::AutoScroll> {
        match self {
            Self::AutoScroll(scroll) => Some(scroll),
            _ => None,
        }
    }

    fn pointer_lock(&self) -> Option<&nori_winit::PointerLock> {
        match self {
            Self::Scrub { lock, .. } | Self::Timeline { lock, .. } => lock.as_ref(),
            _ => None,
        }
    }

    fn pointer_lock_mut(&mut self) -> Option<&mut nori_winit::PointerLock> {
        match self {
            Self::Scrub { lock, .. } | Self::Timeline { lock, .. } => lock.as_mut(),
            _ => None,
        }
    }

    fn step_deadline(&self) -> Option<Instant> {
        match *self {
            Self::StepRepeat(_, at, _) => Some(at),
            _ => None,
        }
    }

    pub(crate) fn divider(&self) -> Option<&Divider> {
        match self {
            Self::Divider(divider) => Some(divider),
            _ => None,
        }
    }

    fn preview_button(&self) -> Option<nori::input::PointerButton> {
        match *self {
            Self::Preview(button) => Some(button),
            _ => None,
        }
    }

    fn timeline_button(&self) -> Option<nori::input::PointerButton> {
        match *self {
            Self::Timeline { button, .. } => Some(button),
            _ => None,
        }
    }

    fn is_scrub(&self) -> bool {
        matches!(self, Self::Scrub { .. })
    }
}

/// Input, focus, retained controls and accessibility belong to one native
/// window. Documents, signals and the GPU device belong to the application.
#[derive(Default)]
pub(crate) struct WindowState {
    file_picker: Option<(PathAction, nori_signals::LocalTask)>,
    #[cfg(not(target_arch = "wasm32"))]
    close_after_picker: bool,
    pub(crate) presenter: Option<ika::gpu::scene::SurfacePresenter>,
    closed: bool,
    pub(crate) gesture: Gesture,
    dispatching_key: Option<(PhysicalKey, bool)>,
    #[cfg(not(target_arch = "wasm32"))]
    access_adapter: Option<access::Adapter>,
    #[cfg(not(target_arch = "wasm32"))]
    access_tree: access::Tree<accessibility::Key>,
    pub(crate) window: Option<WindowHost>,
    pub controls: Controls<Action>,
    pub toasts: nori_ui::ToastOverlay,
    pub(crate) chrome: Option<nori_ui::Layer<Action, (bool, [u8; 3])>>,
    pub pointer: Pointer,
    last_cursor: winit::window::CursorIcon,
    refresh_monitor: Option<winit::monitor::MonitorHandle>,
    refresh_interval: Duration,
    pub nodes: Vec<(&'static str, &'static str, Rect)>,
    pub dialog: Option<Dialog>,
    pub(crate) modal_parents: Vec<Dialog>,
    pub(crate) dialog_background: Option<ika::gpu::canvas::VectorTile>,
    pub(crate) exiting_dialog: Option<Dialog>,
    pub(crate) dropdown: Option<dropdown::Popup>,
    pub(crate) restore_dropdown_focus: Option<Action>,
    pub(crate) drag: drag::InspectorDrag,
    #[cfg(not(target_arch = "wasm32"))]
    file_drag: clipboard::FileDrag,
    touch_scroll: nori::input::scroll::TouchScroll,
    trackpad: Option<nori_ui::scale::ScrollGesture<Action>>,
    cursor_hidden: bool,
    #[cfg(target_arch = "wasm32")]
    pointer_lock_granted: Option<bool>,
    touch_pointer: Option<u64>,
    touch_text: Option<ActiveTextTouch>,
    touch_code: Option<(CodeId, Vec2, Instant)>,
    pub(crate) text_toolbar_bounds: Option<Rect>,
    frame_reaction: Option<Reaction>,
    retry_present: bool,
    occluded: bool,
    scroll_session: nori::input::scroll::ScrollSession,
    #[cfg(target_os = "macos")]
    pending_menu_command: Option<Command>,
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    menu_bar: Option<menu_bar::SystemMenuBar>,
    #[cfg(target_os = "linux")]
    wayland_trackpad: Option<nori_winit::Trackpad>,
    #[cfg(windows)]
    precision_touchpad: Option<nori_winit::Trackpad>,
    #[cfg(not(target_arch = "wasm32"))]
    last_canvas: Option<(Canvas, Color)>,
    modifiers: nori::input::Modifiers,
    #[cfg(target_arch = "wasm32")]
    submitted_frames: Arc<std::sync::atomic::AtomicUsize>,
    last_frame: Option<Instant>,
    deferred_redraw: bool,
    last_press: nori::input::pointer::ClickSequence,
    entry_press: nori::input::pointer::ClickSequence,
    #[cfg(target_os = "android")]
    pub(crate) back_gesture: Option<BackGesture>,
    #[cfg(target_os = "android")]
    android_frame_pending: bool,
    #[cfg(target_os = "android")]
    android_back_intercept: Option<bool>,
    #[cfg(target_os = "android")]
    android_login: Option<settings::form::LoginState>,
    #[cfg(target_os = "android")]
    android_system_bars: Option<&'static str>,
    #[cfg(target_os = "android")]
    android_caption_exclusions: Vec<[i32; 4]>,
}

#[cfg(target_os = "android")]
#[derive(Clone, Copy, PartialEq, Eq)]
enum BackTarget {
    Menu(Instant, usize),
    Dialog(Option<Instant>, nori_ui::NavigationPage, Option<About>),
    Fullscreen,
    Blocked,
}

#[cfg(target_os = "android")]
#[derive(Clone, Copy)]
pub(crate) struct BackGesture {
    target: BackTarget,
    start_progress: f32,
    progress: f32,
    swipe_edge: u8,
    initial_y: f32,
    touch_y: f32,
    cancel: Option<(Instant, f32)>,
}

#[cfg(target_os = "android")]
impl BackGesture {
    // AOSP MaterialBackAnimationHelper.CANCEL_DURATION_DEFAULT = 100ms
    const CANCEL_DURATION: Duration = Duration::from_millis(100);

    fn preview(self) -> Option<nori_ui::BackPreview> {
        let progress = if let Some((started, from)) = self.cancel {
            let t = started.elapsed().div_duration_f64(Self::CANCEL_DURATION) as f32;
            if t >= 1.0 {
                return None;
            }
            let eased = panko_interpolation::cubic_bezier(t, 0.4, 0.0, 0.2, 1.0);
            from * (1.0 - eased)
        } else {
            self.progress
        };
        Some(nori_ui::BackPreview {
            progress: progress.clamp(0.0, 1.0),
            swipe_edge: self.swipe_edge,
            delta_y: self.touch_y - self.initial_y,
        })
    }

    pub(crate) fn animating(&self) -> bool {
        self.cancel.is_some()
    }
}

impl WindowState {
    pub(super) fn panel(&self) -> Option<&settings::Panel> {
        self.dialog.as_ref()?.panel.as_ref()
    }

    pub(super) fn editing_number(&self) -> Option<usize> {
        Some(self.dialog.as_ref()?.number_edit.as_ref()?.0)
    }

    pub(super) fn cancel_controls(&mut self) {
        self.controls.dispatch(nori_ui::ControlEvent::Cancel);
    }

    pub(super) fn no_overlay(&self) -> bool {
        self.dialog.is_none() && self.exiting_dialog.is_none() && self.dropdown.is_none()
    }

    pub(super) fn active_dropdown(&self) -> Option<&dropdown::Popup> {
        self.dropdown.as_ref().filter(|p| p.closed.is_none())
    }

    pub(super) fn active_dropdown_mut(&mut self) -> Option<&mut dropdown::Popup> {
        self.dropdown.as_mut().filter(|p| p.closed.is_none())
    }

    pub(super) fn target_bounds(&self, action: Action) -> Option<Rect> {
        self.controls
            .targets()
            .iter()
            .find(|t| t.action == action)
            .map(|t| t.bounds)
    }

    pub(super) fn has_target(&self, action: Action) -> bool {
        self.controls.targets().iter().any(|t| t.action == action)
    }

    fn push_modal(&mut self, dialog: Dialog) {
        self.dropdown = None;
        self.restore_dropdown_focus = None;
        if let Some(parent) = self.dialog.replace(dialog) {
            self.modal_parents.push(parent);
        }
    }

    pub(super) fn sync_refresh_interval(&mut self, force: bool) {
        let Some(window) = &self.window else {
            return;
        };
        let monitor = window.native().current_monitor();
        if force || monitor != self.refresh_monitor {
            self.refresh_interval = monitor_refresh_interval(monitor.as_ref());
            self.refresh_monitor = monitor;
        }
    }
}

fn monitor_refresh_interval(monitor: Option<&winit::monitor::MonitorHandle>) -> Duration {
    monitor
        .and_then(|monitor| monitor.refresh_rate_millihertz())
        .filter(|&mhz| mhz >= 30_000)
        .map_or(FRAME, |mhz| {
            Duration::from_nanos(1_000_000_000_000 / u64::from(mhz))
        })
}

type Completion = Box<dyn FnOnce(&mut App) -> Result<(), String>>;

pub struct App {
    #[cfg(target_arch = "wasm32")]
    browser: browser::Files,
    pub(crate) ui: Box<WindowState>,
    children: Vec<windows::Child>,
    pub(crate) window_preferences: Option<window::Preferences>,
    gpu: Option<Gpu>,
    #[cfg(not(target_arch = "wasm32"))]
    gpu_warmup: GpuWarmup,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) overlays: Option<nori_signals::Resource<()>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) settings_text: Option<nori_signals::Resource<()>>,
    pub screen: Screen,
    launcher_layout: Cell<Option<(view::LauncherMetrics, view::LauncherLayout)>>,
    pub inspector_tab: usize,
    pub pane_focus: Option<Pane>,
    pub inspector_scroll: nori::virtual_list::VirtualList,
    pending_input: std::rc::Weak<Cell<Option<clipboard::Input>>>,
    clipboard: std::cell::OnceCell<Box<dyn Fn(clipboard::Request)>>,
    completions: Rc<std::cell::RefCell<Vec<Completion>>>,
    reactive: Runtime,
    appearance: ReadSignal<Appearance>,
    set_appearance: WriteSignal<Appearance>,
    frame_arena: FrameArena,
    app_settings: app_settings::SharedSettings,
    prefs: ReadSignal<app_settings::SettingsSnapshot>,
    command_tasks: Vec<nori_signals::LocalTask>,
    shortcuts: nori_signals::Memo<Rc<shortcuts::Keymap>>,
    settings: settings::Settings,
    proxy: EventLoopProxy<Event>,
    _process_observer: shrimply_resource_pipeline::process::ProcessObserver,
    #[cfg(not(target_arch = "wasm32"))]
    path: Option<PathBuf>,
    #[cfg(not(target_arch = "wasm32"))]
    trust_requests: Option<std::sync::mpsc::Receiver<shrimply_trust::Request>>,
    #[cfg(not(target_arch = "wasm32"))]
    pending_trust: Option<shrimply_trust::Request>,
    pending_add: Option<TrackAddMenuRequest>,
    pending_delete: Option<shrimply_timeline::scene::TrackDeletion>,
    #[cfg(not(target_arch = "wasm32"))]
    capture: Option<Job<Option<PathBuf>>>,
    #[cfg(not(target_arch = "wasm32"))]
    export: Option<Job<shrimply_export::media::Completion>>,
    #[cfg(target_arch = "wasm32")]
    export: Option<browser::Export>,
    error: Option<String>,
    exit_status: u8,
    #[cfg(not(target_arch = "wasm32"))]
    benchmark: Option<Box<benchmark::Run>>,
    #[cfg(not(target_arch = "wasm32"))]
    inspector_backend: bool,
    #[cfg(not(target_arch = "wasm32"))]
    waiters: Vec<automation::Waiter>,
    #[cfg(not(target_arch = "wasm32"))]
    pending_file_op: bool,
    deferred_alerts: std::collections::VecDeque<Dialog>,
    #[cfg(target_os = "android")]
    pending_launcher: Option<String>,
}

pub fn run(
    #[cfg(target_arch = "wasm32")] gpu: Gpu,
    #[cfg(target_os = "android")] activity: winit::platform::android::activity::AndroidApp,
) -> Result<u8, String> {
    shrimply_process_reporting::diagnostics::init_editor();
    #[cfg(not(target_arch = "wasm32"))]
    let benchmark = benchmark::Run::from_env()?;
    #[cfg(not(target_arch = "wasm32"))]
    let (path, editing, inspect) = {
        #[cfg(target_os = "android")]
        let path = nori_sys::android::call("project", "")?.map(PathBuf::from);
        #[cfg(not(target_os = "android"))]
        let path = launcher::project_path_argument()?;
        let inspect = std::env::var_os("SHRIMPLY_NORI_INSPECT").is_some();
        let editing = path.is_some()
            && (cfg!(target_os = "android")
                || launcher::is_editor_child()
                || inspect
                || benchmark.is_some());
        if let Ok(cache_dir) = shrimply_paths::cache_directory() {
            ika::gpu::wgpu_util::set_default_pipeline_cache_dir(cache_dir.join("wgpu-pipelines"));
        }
        if editing {
            shrimply_process_reporting::crash::install();
            ffmpeg_next::init().map_err(|error| format!("Initialize FFmpeg: {error}"))?;
        }
        (path, editing, inspect)
    };
    let mut builder = EventLoop::<Event>::with_user_event();
    #[cfg(target_os = "android")]
    {
        use winit::platform::android::EventLoopBuilderExtAndroid;
        builder.with_android_app(activity);
    }
    let event_loop = builder.build().map_err(|error| error.to_string())?;
    let proxy = event_loop.create_proxy();
    #[cfg(target_os = "android")]
    crate::EVENTS
        .set(proxy.clone())
        .expect("one Android event loop");
    #[cfg(not(target_arch = "wasm32"))]
    if inspect {
        inspect::listen(proxy.clone());
    }
    let app_settings = app_settings::open_with_defaults();
    let initial = app_settings::snapshot(&app_settings);
    let apply_language = |language| {
        shrimply_i18n::apply_language(language, sys_locale::get_locales);
        ika::fonts::portable::configure_locale(&shrimply_i18n::current_locale());
    };
    apply_language(initial.language);
    let language = Cell::new(initial.language);
    #[cfg(not(target_arch = "wasm32"))]
    shrimply_rpc::spawn_blocking(ika::fonts::portable::preload_system_fonts);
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
            app_settings::nori_appearance(&app_settings, NoriAppearance::Style)
                .as_deref()
                .and_then(Style::from_id)
        })
        .unwrap_or_default();
    let environment = ThemeColors::environment();
    let accent_override = environment.accent.or_else(|| {
        app_settings::nori_appearance(&app_settings, NoriAppearance::Primary)
            .and_then(|value| panko::parse_css_color(&value))
            .filter(|color| color.a == 255)
    });
    let gib_to_bytes = |gib: panko_core::Fraction| {
        gib.numer()
            .zip(gib.denom())
            .filter(|&(n, d)| *n > 0 && *d > 0)
            .map(|(n, d)| {
                (u128::from(*n).saturating_mul(1024 * 1024 * 1024) / u128::from(*d))
                    .min(u128::from(u64::MAX)) as u64
            })
    };
    if let Some(host_bytes) = gib_to_bytes(app_settings::physical_system_memory_gib()) {
        ika::gpu::memory::register_host_memory_bytes(host_bytes);
    }
    let apply_gpu_budget = move |snap: &app_settings::SettingsSnapshot| {
        ika::gpu::memory::set_user_gpu_memory_budget_bytes(gib_to_bytes(snap.gpu_host_memory_gib));
        #[cfg(target_arch = "wasm32")]
        ika::video::set_decoder_limit(snap.temporal_decoder_pool_size as usize);
    };
    let color_scheme = app_settings::nori_appearance(&app_settings, NoriAppearance::ColorScheme);
    let reactive = {
        let proxy = proxy.clone();
        Runtime::new(move || {
            let _ = proxy.send_event(Event::FlushSignals);
        })
    };
    let (prefs, set_prefs) = reactive.create_signal(initial);
    prefs.with(apply_gpu_budget);
    app_settings::connect(&app_settings, move |snapshot| {
        if language.replace(snapshot.language) != snapshot.language {
            apply_language(snapshot.language);
        }
        apply_gpu_budget(&snapshot);
        set_prefs.set(snapshot);
    });
    let bindings = reactive.derive(&prefs, |snapshot| snapshot.shortcuts.clone());
    let shortcuts = reactive.create_memo(move || {
        bindings.with(|custom| {
            Rc::new(
                shortcuts::REGISTRY.keymap(shortcuts::ShortcutStyle::CURRENT, &custom.overrides),
            )
        })
    });
    let (appearance, set_appearance) = reactive.create_signal(Appearance {
        style,
        accent_override,
        code_theme: app_settings::nori_appearance(&app_settings, NoriAppearance::CodeTheme)
            .as_deref()
            .and_then(CodeTheme::from_name)
            .unwrap_or_default(),
        dark_override: match color_scheme.as_deref() {
            Some("light") => Some(false),
            Some("dark") => Some(true),
            _ => None,
        },
        system_dark: false,
        system_accent: None,
        system_material: None,
        glass: nori_ui::theme::GlassSettings::default(),
    });
    let launcher = || {
        let wake = proxy.clone();
        Screen::Launcher(Box::new(LauncherScreen::new(&reactive, move || {
            let _ = wake.send_event(Event::Wake);
        })))
    };
    let process_observer = {
        let wake = proxy.clone();
        shrimply_resource_pipeline::process::subscribe_changes(move || {
            let _ = wake.send_event(Event::Wake);
        })
    };
    let mut app = App {
        ui: Box::default(),
        children: Vec::new(),
        #[cfg(not(target_arch = "wasm32"))]
        screen: if editing {
            let project = path.as_ref().expect("editor project");
            Screen::Loading(Box::new(Loading {
                loader: ProjectLoader::new(project.clone()),
                status: String::new(),
                filename: shrimply_project_document::project::database_path(project)
                    .unwrap_or(project)
                    .file_name()
                    .unwrap_or(project.as_os_str())
                    .to_string_lossy()
                    .into_owned(),
                image: Default::default(),
                pending_editor: None,
            }))
        } else {
            launcher()
        },
        #[cfg(target_arch = "wasm32")]
        screen: launcher(),
        #[cfg(target_arch = "wasm32")]
        browser: Default::default(),
        launcher_layout: Cell::new(None),
        #[cfg(not(target_arch = "wasm32"))]
        path,
        pending_input: Default::default(),
        clipboard: Default::default(),
        completions: Default::default(),
        reactive,
        prefs,
        shortcuts,
        command_tasks: Vec::new(),
        appearance,
        set_appearance,
        frame_arena: FrameArena::default(),
        app_settings,
        settings: settings::Settings::default(),
        proxy,
        _process_observer: process_observer,
        window_preferences: None,
        #[cfg(not(target_arch = "wasm32"))]
        gpu: None,
        #[cfg(target_arch = "wasm32")]
        gpu: Some(gpu),
        #[cfg(not(target_arch = "wasm32"))]
        gpu_warmup: GpuWarmup::Idle,
        #[cfg(not(target_arch = "wasm32"))]
        overlays: None,
        #[cfg(not(target_arch = "wasm32"))]
        settings_text: None,
        inspector_tab: 0,
        pane_focus: None,
        inspector_scroll: Default::default(),
        #[cfg(not(target_arch = "wasm32"))]
        trust_requests: editing.then(shrimply_trust::interactive_requests),
        #[cfg(not(target_arch = "wasm32"))]
        pending_trust: None,
        pending_add: None,
        pending_delete: None,
        #[cfg(not(target_arch = "wasm32"))]
        capture: None,
        export: None,
        error: None,
        exit_status: 0,
        #[cfg(not(target_arch = "wasm32"))]
        benchmark,
        #[cfg(not(target_arch = "wasm32"))]
        inspector_backend: inspect,
        #[cfg(not(target_arch = "wasm32"))]
        waiters: Vec::new(),
        #[cfg(not(target_arch = "wasm32"))]
        pending_file_op: false,
        deferred_alerts: Default::default(),
        #[cfg(target_os = "android")]
        pending_launcher: None,
    };
    #[cfg(target_arch = "wasm32")]
    {
        use winit::platform::web::EventLoopExtWebSys;
        event_loop.spawn_app(app);
        Ok(0)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        event_loop
            .run_app(&mut app)
            .map_err(|error| error.to_string())?;
        app.error.map_or(Ok(app.exit_status), Err)
    }
}

impl App {
    pub(crate) fn appearance(&self) -> Appearance {
        self.appearance.get()
    }

    pub(super) fn refresh_system_theme(&mut self, fallback: Option<Theme>) {
        let dark_override = self.appearance().dark_override;
        self.refresh_system_theme_with_override(fallback, dark_override);
    }

    pub(super) fn refresh_system_theme_with_override(
        &mut self,
        fallback: Option<Theme>,
        dark_override: Option<bool>,
    ) {
        let system_dark = self.system_dark().unwrap_or(fallback == Some(Theme::Dark));
        #[cfg(target_os = "macos")]
        {
            let effective_dark = dark_override.unwrap_or(system_dark);
            if let Some(prefs) = self.window_preferences.as_mut() {
                prefs.reload_macos(effective_dark);
            }
        }
        #[cfg(not(target_os = "macos"))]
        let _ = dark_override;
        let system_accent = self.window_preferences.as_ref().and_then(|p| p.accent);
        let system_material = self.window_preferences.as_ref().and_then(|p| p.material);
        let glass = self
            .window_preferences
            .as_ref()
            .map_or_else(Default::default, |p| p.glass);
        self.set_appearance.update(|current| Appearance {
            system_dark,
            system_accent,
            system_material,
            glass,
            ..*current
        });
    }

    fn window(&self) -> &Window {
        self.window_host().native()
    }

    pub(super) fn set_cursor(&mut self, cursor: winit::window::CursorIcon) {
        if self.ui.last_cursor != cursor {
            self.ui.last_cursor = cursor;
            self.window().set_cursor(cursor);
        }
    }

    fn on_window_geometry_changed(&mut self, force_refresh: bool) {
        self.ui.sync_refresh_interval(force_refresh);
        #[cfg(not(target_arch = "wasm32"))]
        if self.ui.presenter.is_none()
            && let Some(gpu) = &mut self.gpu
        {
            gpu.backdrop.invalidate_geometry();
        }
    }

    pub(crate) fn window_host(&self) -> &WindowHost {
        self.ui.window.as_ref().expect("active Nori window")
    }

    fn prefs(&self) -> &window::Preferences {
        self.window_preferences
            .as_ref()
            .expect("active Nori preferences")
    }

    fn click_settings(&self) -> nori_winit::Titlebar {
        self.prefs().titlebar
    }

    pub(crate) fn window_buttons(&self) -> &window::WindowButtons {
        self.prefs()
            .buttons
            .for_header(self.appearance().style.header_style())
    }

    fn system_dark(&self) -> Option<bool> {
        self.window_preferences.as_ref().and_then(|p| p.dark)
    }

    fn logical_size(&self) -> Vec2 {
        let window = self.window();
        let size = window.inner_size().to_logical::<f32>(window.scale_factor());
        self.window_host()
            .content_size(Vec2::new(size.width, size.height))
    }

    pub(crate) fn header_style(&self) -> nori_ui::theme::HeaderStyle {
        let mut style = self.appearance().style.header_style();
        let caption = self
            .ui
            .window
            .as_ref()
            .map_or(0.0, |window| window.caption_insets()[2]);
        if caption > 0.0 {
            style.height = caption.max(40.0);
        }
        style
    }

    pub(crate) fn launcher_layout(&self, size: Vec2) -> view::LauncherLayout {
        let leading = self.window_host().native_caption_insets().map_or_else(
            || !self.window_buttons().leading.is_empty(),
            |(leading, _)| leading > 0.0,
        );
        let metrics = view::LauncherMetrics {
            size,
            leading,
            header_height: self.header_style().height,
            style: self.appearance().style,
            text: self.text_options(),
            fonts: ika::fonts::portable::epoch(),
        };
        if let Some((cached, layout)) = self.launcher_layout.get()
            && cached == metrics
        {
            return layout;
        }
        let layout = metrics.layout();
        self.launcher_layout.set(Some((metrics, layout)));
        layout
    }

    fn layout(&self) -> Option<Layout> {
        if self.ui.presenter.is_some() {
            return None;
        }
        let Screen::Editor(editor) = &self.screen else {
            return None;
        };
        Some(editor.layout(
            self.logical_size(),
            self.header_style().height,
            self.ui.gesture.divider(),
        ))
    }

    fn is_loading(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            matches!(self.screen, Screen::Loading(_))
        }
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
    }
    fn is_revision(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            matches!(self.screen, Screen::Revision(_))
        }
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
    }
    fn enter_editor(&mut self, session: EditorSession) {
        let proxy = self.proxy.clone();
        let wake = Arc::new(move || {
            let _ = proxy.send_event(Event::Wake);
        });
        self.ui.toasts = Default::default();
        self.ui.dialog = None;
        self.screen = Screen::Editor(Box::new(Editor::new(
            session,
            wake,
            &self.reactive,
            self.prefs.clone(),
            self.window_host().surface_handle(),
        )));
        #[cfg(not(target_arch = "wasm32"))]
        self.show_missing_media(false);
    }
    fn show_missing_media(&mut self, requested: bool) {
        let mut dialog = Dialog::new(shrimply_i18n::text("Missing Media"), vec![]);
        if self.populate_missing_media(&mut dialog) {
            self.ui.dialog = Some(dialog);
        } else if requested {
            self.ui.dialog = Some(Dialog::new(shrimply_i18n::text("No missing media"), vec![]));
        }
    }

    fn report(&mut self, error: impl Into<Box<str>>) {
        let error = error.into();
        tracing::warn!(%error, "Nori editor");
        self.ui.toasts.push(error);
    }

    fn alert(&mut self, title: &'static str, error: String) {
        self.show_alert(Dialog::error(shrimply_i18n::text(title), Vec::new()).message(error));
    }

    // These operations own their dialog until the worker replies.
    fn alert_blocked(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if self.pending_file_op || self.pending_trust.is_some() {
            return true;
        }
        self.export.is_some()
    }

    fn show_alert(&mut self, dialog: Dialog) {
        tracing::error!(error = %dialog.message, "Nori editor");
        if self.alert_blocked() {
            self.deferred_alerts.push_back(dialog);
        } else {
            self.ui.push_modal(dialog);
        }
    }

    fn save_result<T>(&mut self, result: Result<T, String>) -> Option<T> {
        result
            .map_err(|error| self.alert("Save failed", error))
            .ok()
    }

    fn is_close_save_dialog(dialog: &Dialog) -> bool {
        dialog.choices.iter().any(|choice| {
            matches!(
                choice.action,
                Command::RetryClose | Command::QuitWithoutSaving
            )
        })
    }

    pub(super) fn close_save_failed(&mut self, error: String) {
        #[cfg(target_os = "android")]
        {
            self.pending_launcher = None;
        }
        self.deferred_alerts
            .retain(|dialog| !Self::is_close_save_dialog(dialog));
        if self
            .ui
            .dialog
            .as_ref()
            .is_some_and(Self::is_close_save_dialog)
        {
            self.ui.dialog = None;
        }
        self.show_alert(
            Dialog::error(
                shrimply_i18n::text("Save failed"),
                vec![
                    Choice::new(
                        shrimply_i18n::text("Quit anyway"),
                        Command::PromptQuitWithoutSaving,
                    ),
                    Choice::new(shrimply_i18n::text("Retry"), Command::RetryClose).primary(),
                ],
            )
            .message(error),
        );
    }

    fn report_err(&mut self, result: Result<(), String>) {
        if let Err(error) = result {
            self.report(error);
        }
    }

    fn text_options(&self) -> nori_ui::canvas::TextOptions {
        self.window_preferences
            .as_ref()
            .map(|prefs| prefs.text)
            .unwrap_or_default()
    }

    fn redraw(&mut self, event_loop: &ActiveEventLoop) {
        if let Gesture::Seek(seek) = &mut self.ui.gesture {
            seek.flush();
        }
        self.flush_scrub();
        if let Screen::Editor(editor) = &mut self.screen {
            editor.surface.synchronize_history();
        }
        self.reactive.flush();
        if self.window_closed() || self.ui.occluded {
            return;
        }
        #[cfg(target_os = "linux")]
        if let Some(dialog) = &mut self.ui.dialog {
            dialog.sync_picker();
        }
        // Canvas acquisition does not throttle WebGPU like a native swapchain.
        // Keep one frame rendering and one queued. Coalesce further redraws
        // before recording a composite or retaining more decoder surfaces.
        #[cfg(target_arch = "wasm32")]
        if self
            .ui
            .submitted_frames
            .load(std::sync::atomic::Ordering::Relaxed)
            >= 2
        {
            self.window().request_redraw();
            return;
        }
        let size = self.window().inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        self.sync_menu_bar();
        let frame_start = Instant::now();
        let scale = self.window().scale_factor() as f32;
        let mut gpu = self.gpu.take().expect("active Nori GPU");
        let mut arena = std::mem::take(&mut self.frame_arena);
        let reaction = self
            .ui
            .frame_reaction
            .as_ref()
            .expect("active Nori render reaction")
            .clone();
        // Starting or replacing a worker resource writes pending state.
        // Complete that phase before tracking the frame's signal reads.
        if self.ui.presenter.is_none() {
            self.prepare_inspector();
            let appearance = self.appearance();
            let glass =
                appearance.style == Style::LiquidGlass && !appearance.glass.reduce_transparency;
            // The glass transport only samples a strip of the video. Keep the same
            // swapchain as controls hide and reappear during fullscreen playback.
            if glass
                && matches!(&self.screen, Screen::Editor(editor) if editor.fullscreen)
                && let Some(presenter) = &mut gpu.presenter
            {
                presenter.request_backdrop_copy();
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let pane = (matches!(self.screen, Screen::Launcher(_)) && glass)
                    .then(|| self.launcher_layout(self.logical_size()).sidebar);
                gpu.backdrop.update(
                    self.window_host(),
                    &self.reactive,
                    pane,
                    gpu.transparent_surface,
                    self.window_preferences
                        .as_ref()
                        .and_then(|prefs| prefs.wallpaper.as_ref()),
                );
            }
        }
        let pixels = [size.width, size.height];
        let acquire_time = if (self.ui.controls.animating || self.ui.controls.captured().is_some())
            && let Some(presenter) = self.ui.presenter.as_mut().or(gpu.presenter.as_mut())
        {
            let start = Instant::now();
            presenter.begin_frame(pixels);
            start.elapsed()
        } else {
            Duration::ZERO
        };
        // A frame can finish while the window waits for its next drawable.
        #[cfg(not(target_arch = "wasm32"))]
        if self.ui.presenter.is_none()
            && let Screen::Editor(editor) = &mut self.screen
            && (editor.is_preview_playing()
                || playback_state::preview_pending(&editor.session.playback_state))
        {
            for error in editor.poll_preview().1 {
                self.ui.toasts.push(error);
            }
        }
        let (canvas, clear) = reaction.track(|| {
            let theme = self
                .appearance()
                .theme()
                .window_active(self.window_host().active());
            self.text_options().scope(|| {
                nori_ui::canvas::with_typography(nori_ui::Theme::typography(&theme), || {
                    arena.frame(|scratch| {
                        view::draw(event_loop, self, &mut gpu, pixels, scale, theme, scratch)
                    })
                })
            })
        });
        self.frame_arena = arena;
        if let Gesture::Seek(seek) = &self.ui.gesture
            && self.ui.controls.captured() != Some(Action::Seek(seek.player))
        {
            self.ui.gesture = Gesture::None;
        }
        if self.ui.presenter.is_none()
            && self.ui.no_overlay()
            && let Screen::Editor(editor) = &self.screen
            && (editor
                .property_edit
                .as_ref()
                .is_some_and(|edit| self.ui.controls.focused() != Some(edit.action))
                || (editor.preview_text.is_some()
                    && self.ui.controls.focused() != Some(Action::PreviewText)))
        {
            self.finish_edit(true);
            self.window().request_redraw();
        }
        if self
            .ui
            .editing_number()
            .is_some_and(|i| self.ui.controls.focused() != Some(Action::Choice(i)))
        {
            self.finish_number_edit(0);
            self.window().request_redraw();
        }

        #[cfg(not(target_arch = "wasm32"))]
        self.update_accessibility(scale);
        #[cfg(target_os = "android")]
        {
            self.sync_android_chrome();
            // Register the next animation pulse before a swapchain wait can
            // carry us past vsync. Idle frames never schedule a successor.
            if self.ui.controls.animating
                || self.ui.touch_scroll.animating()
                || self.ui.back_gesture.is_some_and(|g| g.animating())
            {
                self.request_android_frame();
            }
        }
        // FIFO acquisition already paces Metal. Queue the next animation
        // before submitting so scheduler jitter cannot cost a refresh.
        #[cfg(target_os = "macos")]
        if self.ui.controls.animating {
            self.window().request_redraw();
        }
        let recording_time = frame_start.elapsed().saturating_sub(acquire_time);
        let native = self.window_host().surface_handle();
        let first_or_retry = self.ui.last_frame.is_none() || self.ui.retry_present;
        // Winit gates Wayland redraws on the previous frame callback. That
        // callback can stall even as the transport and preview keep advancing.
        // Pace the editor locally, including the transition out of loading.
        #[cfg(target_os = "linux")]
        let notify_compositor = self.ui.presenter.is_some()
            || !matches!(self.screen, Screen::Loading(_) | Screen::Editor(_));
        #[cfg(not(target_os = "linux"))]
        let notify_compositor = true;
        let notify = || {
            if notify_compositor && !first_or_retry {
                native.pre_present_notify();
            }
        };
        let presented = if let Some(presenter) = &mut self.ui.presenter {
            presenter.present_with(&mut gpu.renderer, &canvas, clear, notify)
        } else {
            gpu.present(&canvas, clear, notify, || {
                #[cfg(not(target_arch = "wasm32"))]
                if let Screen::Editor(editor) = &self.screen
                    && editor.layers.preview_drawn
                {
                    let frame = editor.media.frame_presented();
                    if let Some(run) = &mut self.benchmark {
                        run.present(editor, frame, native.has_focus());
                    }
                }
            })
        };
        #[cfg(target_arch = "wasm32")]
        if matches!(presented, Ok(true)) {
            use std::sync::atomic::Ordering::Relaxed;
            let submitted = self.ui.submitted_frames.clone();
            submitted.fetch_add(1, Relaxed);
            gpu.renderer.queue().on_submitted_work_done(move || {
                submitted.fetch_sub(1, Relaxed);
            });
            if first_or_retry {
                crate::startup_status().set_attribute("hidden", "").unwrap();
            }
        }
        self.gpu = Some(gpu);
        self.ui.last_frame = Some(frame_start);
        self.ui.deferred_redraw = false;
        self.ui.retry_present = matches!(presented, Ok(false));
        tracing::trace!(
            width = size.width,
            height = size.height,
            early_acquire_us = acquire_time.as_micros() as u64,
            record_ms = recording_time.as_secs_f64() * 1_000.0,
            frame_ms = frame_start.elapsed().as_secs_f64() * 1_000.0,
            "Nori presented frame"
        );
        if let Err(error) = presented {
            #[cfg(target_arch = "wasm32")]
            crate::startup_error(&error);
            self.error = Some(error);
            event_loop.exit();
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.inspector_backend {
            self.ui.last_canvas = Some((canvas, clear));
        }
        if self.ui.presenter.is_none() && self.take_timeline_requests() {
            self.window().request_redraw();
        }
        self.update_ime();
        #[cfg(target_os = "android")]
        self.sync_login();
        if self.ui.gesture.is_none()
            && self.ui.drag.is_idle()
            && self.ui.active_dropdown().is_none()
            && let Some(position) = self.ui.pointer.position
        {
            let text = self.text_cursor_at(position);
            if text != (self.ui.last_cursor == winit::window::CursorIcon::Text) {
                self.set_text_cursor(text);
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.poll_waiters(true);
    }

    fn close(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        // Native chooser backends may export the raw parent handle on a
        // worker. Keep the window and its task alive through the response.
        #[cfg(not(target_arch = "wasm32"))]
        if self.ui.file_picker.is_some()
            || self.ui.presenter.is_none()
                && self
                    .children
                    .iter()
                    .any(|child| child.ui.file_picker.is_some())
        {
            self.ui.close_after_picker = true;
            return Ok(());
        }
        if self.ui.presenter.is_some() {
            self.ui.dialog = None;
            self.ui.closed = true;
            return Ok(());
        }
        if let Screen::Editor(editor) = &mut self.screen {
            #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
            if editor.timeline.recording_track() {
                return Err("Stop track recording before closing the editor".into());
            }
            editor.finish_text(true)?;
            if let Err((path, error)) = editor.code.close(&editor.inspector) {
                self.ui.dialog = Some(
                    Dialog::error(
                        shrimply_i18n::text("Save failed"),
                        vec![
                            Choice::new(
                                shrimply_i18n::text("Copy draft"),
                                Command::RecoverScript(path.clone(), false),
                            ),
                            Choice::new(
                                shrimply_i18n::text("Discard draft and close"),
                                Command::RecoverScript(path.clone(), true),
                            ),
                        ],
                    )
                    .message(format!("{}: {error}", path.display())),
                );
                return Ok(());
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                if self.pending_file_op || editor.session.branch_conflict().is_some() {
                    return Ok(());
                }
                if shrimply_project_document::project::has_unpublished_edits() {
                    let flush = match shrimply_project_document::project::request_flush() {
                        Ok(flush) => flush,
                        Err(error) => {
                            self.close_save_failed(error);
                            return Ok(());
                        }
                    };
                    self.begin_file_op("Saving project…", async move {
                        Event::CloseFlushed(nori_signals::run_blocking(move || flush.wait()).await)
                    });
                    return Ok(());
                }
            }
            #[cfg(target_arch = "wasm32")]
            self.close_project();
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.finish_close(event_loop, true);
        Ok(())
    }

    #[cfg(target_os = "android")]
    fn return_to_launcher(
        &mut self,
        target: String,
        event_loop: &ActiveEventLoop,
    ) -> Result<(), String> {
        self.pending_launcher = Some(target);
        let result = self.close(event_loop);
        if !self.pending_file_op {
            self.pending_launcher = None;
        }
        result
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn open_branch(&mut self, path: PathBuf, _event_loop: &ActiveEventLoop) -> Result<(), String> {
        #[cfg(target_os = "android")]
        if matches!(self.screen, Screen::Editor(_)) {
            return self.return_to_launcher(path.to_string_lossy().into_owned(), _event_loop);
        }
        self.launch_editor(path);
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn finish_close(&mut self, event_loop: &ActiveEventLoop, save: bool) {
        #[cfg(target_os = "android")]
        let launcher = self.pending_launcher.take();
        if let Screen::Editor(editor) = &self.screen
            && let Err(error) = editor.session.close(save)
        {
            self.close_save_failed(error);
            return;
        }
        #[cfg(target_os = "android")]
        if let Some(target) = launcher
            && let Err(error) = nori_sys::android::call("launcher", &target)
        {
            // The session is already shut down. Exit after acknowledging the error.
            self.exit_status = 1;
            self.alert("Shrimply", error);
            return;
        }
        event_loop.exit();
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn begin_file_op(
        &mut self,
        title: &str,
        work: impl Future<Output = Event> + Send + 'static,
    ) {
        if self.pending_file_op {
            return;
        }
        let mut progress = Dialog::new(shrimply_i18n::text(title), vec![]);
        progress.busy = true;
        self.ui.dialog = Some(progress);
        self.pending_file_op = true;
        let proxy = self.proxy.clone();
        if let Err(error) = shrimply_rpc::spawn(async move {
            let _ = proxy.send_event(work.await);
        }) {
            self.finish_file_op();
            let _ = self.proxy.send_event(Event::Alert(error.to_string()));
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn finish_file_op(&mut self) {
        self.pending_file_op = false;
        if self.ui.dialog.as_ref().is_some_and(|d| d.busy) {
            self.ui.dialog = None;
        }
    }

    fn run_pending(
        &mut self,
        start: impl FnOnce(&mut Self) -> Result<Option<nori::input::shortcut::Pending>, String>,
    ) -> Result<(), String> {
        let Some(work) = start(self)? else {
            return Ok(());
        };
        self.command_tasks.retain(|task| !task.is_finished());
        let proxy = self.proxy.clone();
        self.command_tasks
            .push(self.reactive.spawn_local(async move {
                if let Err(error) = work.await {
                    let _ = proxy.send_event(Event::Alert(error));
                }
            }));
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn start_save_as(&mut self, path: PathBuf) -> Result<(), String> {
        if self.pending_file_op {
            return Ok(());
        }
        let prepared = self.active_editor()?.session.prepare_save_as(path);
        let Some(prepared) = self.save_result(prepared) else {
            return Ok(());
        };
        let Some(crate::app::session::PreparedSaveAs {
            path,
            source,
            flush,
        }) = prepared
        else {
            return self.run_pending(Self::save_project);
        };
        self.begin_file_op("Saving project…", async move {
            let result = async {
                nori_signals::run_blocking(move || flush.wait()).await?;
                shrimply_editing_runtime::attached::save_as(path, source).await
            }
            .await;
            Event::SaveAsFinished(result)
        });
        Ok(())
    }

    fn idle_poll_interval(&self) -> Option<Duration> {
        let dialog_active = self.ui.dialog.as_ref().is_some_and(|dialog| {
            dialog.busy
                || dialog.speech_job.is_some()
                || dialog.caption.is_some()
                || dialog.fonts.is_some()
                || dialog.form.as_ref().is_some_and(|f| f.pending)
                || (dialog.panel.is_some() && self.settings.has_pending_changes())
        });
        let dialog_settings = self
            .ui
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.panel.is_some());
        let active_job = self.export.is_some() || !self.children.is_empty() || dialog_active;
        #[cfg(not(target_arch = "wasm32"))]
        let loading_project = matches!(
            &self.screen,
            Screen::Loading(loading) if loading.pending_editor.is_none()
        );
        #[cfg(not(target_arch = "wasm32"))]
        let active_job =
            active_job || self.capture.is_some() || !self.waiters.is_empty() || loading_project;
        #[cfg(not(target_arch = "wasm32"))]
        if matches!(&self.screen, Screen::Editor(editor) if editor.timeline.recording_track())
            || shrimply_editor_state::live_state::is_recording()
        {
            return Some(ACTIVE_POLL);
        }
        if self.ui.occluded {
            return active_job.then_some(EDITOR_IDLE_POLL);
        }
        if active_job {
            return Some(ACTIVE_POLL);
        }
        if dialog_settings {
            return Some(EDITOR_IDLE_POLL);
        }
        match &self.screen {
            Screen::Launcher(launcher) => launcher.refreshing().then_some(ACTIVE_POLL),
            #[cfg(not(target_arch = "wasm32"))]
            Screen::Loading(_) => None,
            Screen::Editor(editor) if editor.has_background_work() => Some(ACTIVE_POLL),
            #[cfg(not(target_arch = "wasm32"))]
            Screen::Revision(revision)
                if revision
                    .playback
                    .as_ref()
                    .is_some_and(|p| p.video.media.media_status().pending()) =>
            {
                Some(ACTIVE_POLL)
            }
            _ => Some(EDITOR_IDLE_POLL),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn poll_gpu_warmup(&mut self) -> bool {
        let result = match &self.gpu_warmup {
            GpuWarmup::Pending(rx) => match rx.try_recv() {
                Ok(result) => result,
                Err(async_channel::TryRecvError::Empty) => return false,
                Err(async_channel::TryRecvError::Closed) => {
                    Err("GPU startup worker stopped unexpectedly".into())
                }
            },
            _ => return false,
        };
        match result {
            Ok(()) => {
                self.gpu_warmup = GpuWarmup::Ready;
                if let Screen::Loading(loading) = &mut self.screen
                    && let Some(session) = loading.pending_editor.take()
                {
                    self.enter_editor(session);
                    return true;
                }
                false
            }
            Err(error) => {
                tracing::error!(%error, "GPU warmup failed");
                self.gpu_warmup = GpuWarmup::Failed(error.clone());
                if let Screen::Loading(loading) = &mut self.screen
                    && loading.pending_editor.take().is_some()
                {
                    self.exit_status = 1;
                    self.alert("Shrimply", error);
                    return true;
                }
                false
            }
        }
    }

    fn complete_later(&self) -> impl Fn(Completion) + Clone + use<> {
        let queue = self.completions.clone();
        let proxy = self.proxy.clone();
        move |result| {
            queue.borrow_mut().push(result);
            let _ = proxy.send_event(Event::Wake);
        }
    }

    // Winit has no Android monitor refresh rate. Coalesce touch samples and
    // animation work into one Choreographer callback, only while needed.
    #[cfg(target_os = "android")]
    fn request_android_frame(&mut self) {
        if !self.ui.occluded && !self.ui.android_frame_pending {
            nori_sys::android::request_frame();
            self.ui.android_frame_pending = true;
        }
    }

    // Coalesce meter and playhead redraws from both ticks and direct signal
    // invalidations. A completed video frame is already paced by the transport.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn pace_playback_redraw(&self) -> bool {
        self.ui.presenter.is_none()
            && matches!(&self.screen, Screen::Editor(editor)
                if playback_state::snapshot(&editor.session.playback_state).playing
                    && !(editor.layers.preview_drawn && editor.media.presentation_pending()))
    }

    fn tick(&mut self, event_loop: &ActiveEventLoop) {
        #[cfg(target_arch = "wasm32")]
        self.poll_files();
        let mut paced = std::mem::take(&mut self.ui.deferred_redraw);
        #[cfg(target_arch = "wasm32")]
        let mut playback_due = false;
        let mut redraw = false;
        #[cfg(target_os = "macos")]
        if let Some(command) = self.ui.pending_menu_command.take() {
            let res = self.command(command, None, event_loop);
            self.report_err(res);
            redraw = true;
        }
        let pending = self.completions.take();
        for callback in pending {
            if let Err(e) = callback(self)
                && !e.is_empty()
            {
                self.report(e);
            }
            redraw = true;
        }
        if cfg!(target_os = "android") && self.ui.touch_scroll.animating() {
            paced = true;
        } else {
            redraw |= self.advance_scroll();
        }
        redraw |= self.poll_text_touch();
        #[cfg(not(target_arch = "wasm32"))]
        {
            redraw |= self.poll_catalog();
        }
        #[cfg(target_os = "android")]
        let back_animating = self.ui.back_gesture.is_some_and(|g| g.animating());
        #[cfg(not(target_os = "android"))]
        let back_animating = false;
        redraw |= self.repeat_step(event_loop);
        let timed_animation = self.ui.timed_animation();
        paced |= timed_animation || self.ui.retry_present || back_animating;
        if let Screen::Launcher(launcher) = &mut self.screen {
            redraw |= launcher.poll_refresh_hold();
            if launcher.poll_search() {
                self.cancel_pressed_project();
                redraw = true;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            redraw |= self.poll_gpu_warmup();
            if let Screen::Loading(loading) = &mut self.screen
                && loading.pending_editor.is_none()
                && let Some(event) = loading.loader.poll()
            {
                self.load_event(event, event_loop);
                redraw = true;
            }
        }
        let layout = self.layout();
        if let (Screen::Editor(editor), Some(layout)) = (&mut self.screen, layout.as_ref()) {
            if editor
                .code
                .current_mut()
                .is_some_and(|draft| draft.poll(&editor.inspector))
            {
                editor.layers.inspector.invalidate();
                redraw = true;
            }
            #[cfg(not(target_arch = "wasm32"))]
            let mut updated = false;
            #[cfg(not(target_arch = "wasm32"))]
            for expr in editor
                .inspector_state
                .graphs
                .expressions
                .active
                .values_mut()
            {
                updated |= expr.field.poll();
            }
            #[cfg(not(target_arch = "wasm32"))]
            if updated {
                invalidate_code(editor, self.ui.dialog.as_ref());
                redraw = true;
            }
            let (changed, recording_error) = editor.poll(layout, &mut self.ui.toasts);
            #[cfg(target_arch = "wasm32")]
            if self.export.is_none() {
                let state = playback_state::snapshot(&editor.session.playback_state);
                playback_due = changed
                    && state.playing
                    && !state.scrubbing
                    && editor.media.video.needs_frame(state)
                    && editor.media.video.uses_external_textures();
                if let Err(e) = editor.media.audio(&editor.session.project.borrow(), state) {
                    self.ui.toasts.push(e);
                    redraw = true;
                    playback_state::set_playing(&editor.session.playback_state, false);
                }
            }
            redraw |= changed;
            if let Some(error) = recording_error {
                self.alert("Shrimply", error);
                redraw = true;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(run) = &mut self.benchmark {
            match run.tick(
                &self.screen,
                self.ui
                    .dialog
                    .as_ref()
                    .map(|dialog| dialog.message.as_str()),
            ) {
                Ok(false) => {}
                result => {
                    // Pending wake events can still tick before the event loop exits.
                    self.benchmark = None;
                    self.error = result.err();
                    event_loop.exit();
                    return;
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.ui.dialog.is_none()
            && !self.alert_blocked()
            && let Screen::Editor(editor) = &self.screen
            && let Some(conflict) = editor.session.branch_conflict()
        {
            self.ui.dialog = Some(Dialog::error(shrimply_i18n::text("Conflicting edits"), vec![
                Choice::new(shrimply_i18n::text("Reload Branch…"), Command::PromptReloadBranch),
                Choice::new(shrimply_i18n::text("Save as New Branch"), Command::SaveConflictBranch).primary(),
            ]).message(format!("Another edit conflicts with yours. Save your work on a separate branch or reload to discard it.\n\n{conflict}")));
            redraw = true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(point) = self.ui.pointer.position
            && self.ui.drag.target().is_some()
            && let Screen::Editor(editor) = &mut self.screen
            && editor.timeline.drop_inspection_changed()
        {
            redraw |= self.drag_inspector(point, false);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            redraw |= self.poll_file_hover();
        }
        redraw |= self.poll_graph();
        redraw |= self.poll_export();
        redraw |= self.poll_caption();
        #[cfg(not(target_arch = "wasm32"))]
        {
            redraw |= self.poll_capture();
            redraw |= self.poll_media_search();
        }
        redraw |= self.poll_settings();
        redraw |= self.poll_fonts();
        redraw |= self.poll_form();
        #[cfg(not(target_arch = "wasm32"))]
        if (self.ui.dialog.is_none()
            || self.pending_file_op && self.ui.dialog.as_ref().is_some_and(|d| d.busy))
            && let Some(request) = self
                .trust_requests
                .as_ref()
                .and_then(|requests| requests.try_recv().ok())
        {
            self.ui.dialog = Some(trust_dialog(&request.review));
            self.pending_trust = Some(request);
            redraw = true;
        }
        if self.ui.dialog.is_none()
            && !self.alert_blocked()
            && let Some(dialog) = self.deferred_alerts.pop_front()
        {
            self.ui.push_modal(dialog);
            redraw = true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        for error in shrimply_trust::poll_edits() {
            self.report(error);
            redraw = true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.poll_waiters(false);
        let now = Instant::now();
        let mut deadline = self
            .ui
            .deadline()
            .into_iter()
            .chain(self.text_touch_deadline())
            .min();
        if let Screen::Editor(editor) = &mut self.screen
            && let Some((_, at)) = &editor.inspector_state.pending_text
        {
            if now >= *at {
                let res = editor.finish_text(true);
                self.report_err(res);
                redraw = true;
            } else {
                deadline = deadline.into_iter().chain(Some(*at)).min();
            }
        }
        paced |= deadline.is_some_and(|at| now >= at);
        let mut child_deadline = None;
        let mut child_active = false;
        #[cfg(not(target_arch = "wasm32"))]
        for index in 0..self.children.len() {
            self.in_child(index, |app| {
                let revision = if let Screen::Revision(view) = &mut app.screen {
                    view.poll(app.ui.window.as_ref().unwrap().native())
                } else {
                    false
                };
                let mut active = app.advance_scroll();
                active |= app.poll_file_hover();
                active |= app.poll_text_touch();
                active |= app.repeat_step(event_loop)
                    || revision
                    || app.ui.timed_animation()
                    || app.ui.retry_present;
                let next = app
                    .ui
                    .deadline()
                    .into_iter()
                    .chain(app.text_touch_deadline())
                    .min();
                child_deadline = child_deadline.into_iter().chain(next).min();
                child_active |= active;
                if active || next.is_some_and(|at| now >= at) {
                    app.window().request_redraw();
                }
            });
        }
        let frame_interval = if self.ui.refresh_interval.is_zero() {
            FRAME
        } else {
            self.ui.refresh_interval
        };
        let frame_due = self.ui.last_frame.map_or(now, |last| last + frame_interval);
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if redraw && now < frame_due && self.pace_playback_redraw() {
            paced = true;
            redraw = false;
        }
        #[cfg(target_os = "android")]
        if redraw || paced {
            self.request_android_frame();
        }
        // The playback timer already woke us at the project frame boundary.
        // Imported decoder textures can be presented without waiting another
        // refresh. Keep slower copies paced by the browser's animation frame.
        #[cfg(target_arch = "wasm32")]
        if playback_due && !self.ui.occluded {
            self.redraw(event_loop);
            redraw = false;
            paced = false;
        }
        #[cfg(not(target_os = "android"))]
        if !self.ui.occluded {
            if redraw || (paced && now >= frame_due) {
                self.window().request_redraw();
            } else if paced {
                self.ui.deferred_redraw = true;
            }
        }
        #[cfg(target_arch = "wasm32")]
        if self.export.is_some() {
            event_loop.set_control_flow(ControlFlow::Poll);
            return;
        }
        // Anchor both players to their own clocks. A redraw for an older
        // picture must not move the next playback tick by a refresh interval.
        let playback = match &self.screen {
            Screen::Editor(editor) if !self.ui.occluded || cfg!(target_arch = "wasm32") => {
                let main = &editor.session.playback_state;
                let inspection = editor
                    .inspection
                    .as_ref()
                    .map(|i| &i.state)
                    .filter(|state| !Rc::ptr_eq(main, state));
                std::iter::once(main)
                    .chain(inspection)
                    .filter_map(|state| playback_state::next_update(state, frame_interval))
                    .min()
                    .map(|delay| Instant::now() + delay)
            }
            _ => None,
        };

        let animating = child_active
            || (!self.ui.occluded
                && (timed_animation
                    || self.ui.gesture.auto_scroll().is_some()
                    || self.ui.touch_scroll.animating()
                    || back_animating));
        let scheduled = [
            (!self.ui.occluded).then_some(deadline).flatten(),
            child_deadline,
            #[cfg(not(target_arch = "wasm32"))]
            self.benchmark.as_ref().map(|run| run.deadline),
        ]
        .into_iter()
        .flatten()
        .filter(|at| *at > now)
        .chain(playback)
        .min();
        let next = if !cfg!(target_os = "android") && (animating || self.ui.deferred_redraw) {
            let target = frame_due.max(now + Duration::from_millis(1));
            Some(scheduled.map_or(target, |at| at.min(target)))
        } else if let Some(poll) = self.idle_poll_interval() {
            Some(scheduled.map_or(now + poll, |at| at.min(now + poll)))
        } else {
            scheduled
        };
        event_loop.set_control_flow(match next {
            Some(at) => ControlFlow::WaitUntil(at),
            None => ControlFlow::Wait,
        });
    }
}

impl ApplicationHandler<Event> for App {
    #[cfg(not(target_arch = "wasm32"))]
    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.capture = None;
        self.children.clear();
        if let Screen::Editor(editor) = &mut self.screen {
            #[cfg(target_os = "android")]
            {
                let _ = editor.finish_text(true);
                let _ = editor.code.close(&editor.inspector);
                let _ = editor.session.close(true);
            }
            editor.stop_previews();
        }
        shrimply_preview_render::shutdown_visual_workers();
    }

    #[cfg(target_os = "android")]
    fn suspended(&mut self, _: &ActiveEventLoop) {
        if self.ui.window.is_some() {
            self.cancel_input();
        }
        self.ui.android_frame_pending = false;
        self.ui.occluded = true;
        if let Some(gpu) = &mut self.gpu {
            gpu.suspend();
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.ui.window.is_some() {
            #[cfg(target_os = "android")]
            {
                let window = self.window_host().surface_handle();
                if let Some(gpu) = &mut self.gpu
                    && let Err(error) = gpu.resume(window)
                {
                    self.error = Some(error);
                    event_loop.exit();
                    return;
                }
                self.ui.occluded = false;
                self.ui.sync_refresh_interval(true);
                self.sync_android_insets();
                self.sync_android_chrome();
                self.window().request_redraw();
            }
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        let editing = matches!(self.screen, Screen::Loading(_));
        #[cfg(target_arch = "wasm32")]
        let editing = false;
        let window = match window::create(event_loop, editing) {
            Ok(window) => window,
            Err(error) => {
                #[cfg(target_arch = "wasm32")]
                crate::startup_error(&error.to_string());
                self.error = Some(error.to_string());
                event_loop.exit();
                return;
            }
        };
        // Overlap the loader's I/O with GPU startup. Process the first
        // event only after the window is attached so prompts have a host.
        #[cfg(not(target_arch = "wasm32"))]
        let initial_load = match &mut self.screen {
            Screen::Loading(loading) => Some(loading.loader.begin()),
            Screen::Launcher(_) => {
                self.refresh_catalog();
                self.reactive.flush();
                None
            }
            _ => None,
        };
        #[cfg(not(target_arch = "wasm32"))]
        let surface = window.surface_handle();
        self.window_preferences = Some(window::Preferences::watch(&self.proxy));
        self.refresh_system_theme(window.native().theme());
        #[cfg(not(target_arch = "wasm32"))]
        match Gpu::new(surface) {
            Ok(gpu) => {
                let wake = window.surface_handle();
                self.overlays = Some(self.reactive.resource(
                    move || wake.request_redraw(),
                    gpu.renderer.prepare_layer_pipeline(),
                ));
                self.ui = self.attach_window(event_loop, window, gpu.transparent_surface);
                #[cfg(target_os = "linux")]
                {
                    self.ui.wayland_trackpad = nori_winit::Trackpad::attach(self.window());
                }
                self.gpu = Some(gpu);
                if editing {
                    let (warmup_tx, warmup_rx) = async_channel::bounded(1);
                    let warmup_proxy = self.proxy.clone();
                    std::thread::spawn(move || {
                        let result = ika_video_render::Renderer::new().and_then(|mut r| r.warmup());
                        let _ = warmup_tx.send_blocking(result);
                        let _ = warmup_proxy.send_event(Event::Wake);
                    });
                    self.gpu_warmup = GpuWarmup::Pending(warmup_rx);
                }
            }
            Err(error) => {
                self.error = Some(format!("Initialize Nori GPU: {error}"));
                event_loop.exit();
                return;
            }
        }

        #[cfg(target_arch = "wasm32")]
        {
            self.ui = self.attach_window(event_loop, window, false);
            self.install_browser_input();
        }
        self.reactive.flush();
        #[cfg(not(target_arch = "wasm32"))]
        {
            let wake = self.window_host().surface_handle();
            let size = self.logical_size();
            let scale = self.window().scale_factor() as f32;
            let appearance = self.appearance();
            let theme = appearance.theme();
            let document = self
                .settings
                .snapshot_page(&self.app_settings, app_settings::SettingPage::Appearance);
            let text = self.text_options();
            self.settings_text = Some(self.reactive.resource_with(
                move || wake.request_redraw(),
                move || {
                    let mut dialog = settings::model::panel_dialog(
                        settings::Page::Category(app_settings::SettingPage::Appearance),
                        &document,
                    );
                    text.scope(|| {
                        nori_ui::Frame::prepare_text(theme, size, scale, |ui, bounds| {
                            view::settings::draw(
                                &mut dialog,
                                ui,
                                bounds,
                                Default::default(),
                                appearance,
                            );
                        })
                    })
                },
                nori_ui::canvas::PreparedText::install,
            ));
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(event) = initial_load {
            self.load_event(event, event_loop);
        }
        if matches!(self.screen, Screen::Launcher(_)) {
            #[cfg(target_arch = "wasm32")]
            self.refresh_catalog();
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(path) = self.path.take() {
                self.launch_editor(path);
            } else if let Some(action) = launcher::requested_project_dialog() {
                let action = if action == project_menu::Action::NewProject {
                    Action::NewProject
                } else {
                    Action::OpenProject
                };
                self.activate(action, event_loop);
            }
        }
        #[cfg(target_os = "android")]
        {
            self.sync_android_insets();
            self.sync_android_chrome();
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        self.init_menu_bar();
        self.window().request_redraw();
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() && self.error.is_none() {
            #[cfg(not(target_arch = "wasm32"))]
            if self.gpu.as_ref().is_some_and(Gpu::popup_closed) && self.close_dropdown() {
                self.ui.dropdown = None;
                self.window().request_redraw();
            }
            #[cfg(target_os = "linux")]
            self.poll_wayland_trackpad();
            self.tick(event_loop);
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: Event) {
        if self.gpu.is_none() || self.error.is_some() {
            return;
        }
        match event {
            #[cfg(target_arch = "wasm32")]
            Event::BrowserIme(event) => {
                self.dispatch_window_event(event_loop, WindowEvent::Ime(event));
                return;
            }
            #[cfg(target_os = "linux")]
            Event::WaylandDrag(drag) => {
                let result = self.wayland_drag(drag);
                self.report_err(result);
            }
            Event::FlushSignals => {
                self.reactive.flush();
                return;
            }
            #[cfg(not(target_arch = "wasm32"))]
            Event::Accessibility(event) => {
                if let Some(index) = self.child_index(event.window_id) {
                    self.in_child(index, |app| {
                        app.accessibility(event, event_loop);
                        app.window().request_redraw();
                    });
                    return;
                }
                self.accessibility(event, event_loop)
            }
            #[cfg(target_os = "android")]
            Event::FrameReady => {
                self.ui.android_frame_pending = false;
                if self.ui.occluded {
                    return;
                }
                if self.ui.touch_scroll.animating() {
                    self.advance_scroll();
                }
            }
            #[cfg(target_os = "android")]
            Event::LoginEdit(edit) => self.login_edit(edit),
            #[cfg(target_os = "android")]
            Event::Back => self.navigate_back(event_loop),
            #[cfg(target_os = "android")]
            Event::BackProgress(progress, swipe_edge, touch_y) => {
                let scale = self.window().scale_factor() as f32;
                let logical_y = if scale > 0.0 {
                    touch_y / scale
                } else {
                    touch_y
                };
                let target = self.back_target().unwrap_or(BackTarget::Blocked);
                let (target, initial_y, start_progress) = match self.ui.back_gesture {
                    Some(g) if g.cancel.is_none() => (g.target, g.initial_y, g.start_progress),
                    previous => {
                        self.cancel_input();
                        let start = previous
                            .filter(|g| g.target == target)
                            .and_then(BackGesture::preview)
                            .map_or(0., |b| b.progress);
                        (target, logical_y, start)
                    }
                };
                self.ui.back_gesture = Some(BackGesture {
                    target,
                    start_progress,
                    progress: start_progress + (1. - start_progress) * progress,
                    swipe_edge,
                    initial_y,
                    touch_y: logical_y,
                    cancel: None,
                });
            }
            #[cfg(target_os = "android")]
            Event::BackCancel => {
                if let Some(gesture) = &mut self.ui.back_gesture
                    && gesture.cancel.is_none()
                {
                    if gesture.progress <= 0.0 {
                        self.ui.back_gesture = None;
                    } else {
                        gesture.cancel = Some((Instant::now(), gesture.progress));
                    }
                }
            }
            #[cfg(target_os = "android")]
            Event::WindowInsets(safe, caption) => {
                let host = self.window_host();
                if !(host.set_safe_insets(safe) | host.set_caption_insets(caption)) {
                    return;
                }
            }
            Event::Wake => {
                self.reactive.flush();
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.tick(event_loop);
                    return;
                }
                #[cfg(target_arch = "wasm32")]
                if self.ui.occluded {
                    return;
                }
            }
            Event::ReportError(error) => self.report(error),
            Event::Alert(error) => self.alert("Shrimply", error),
            #[cfg(not(target_arch = "wasm32"))]
            Event::DefaultBranch(result) => {
                self.finish_file_op();
                match result {
                    Ok(path) => self.launch_editor(path),
                    Err(error) => self.alert("Could not open branch", error),
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            Event::ProjectCreated(result) => {
                self.refresh_catalog();
                match result {
                    Ok(path) => self.launch_editor(path),
                    Err(error) => self.report(error),
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            Event::BranchResolved(result) => {
                self.finish_file_op();
                let resolved = result.and_then(|mut resolution| {
                    let fork = resolution.fork.take();
                    self.active_editor()?.session.reload_branch(resolution)?;
                    if let Some(path) = fork {
                        self.open_branch(path, event_loop)?;
                    }
                    Ok::<_, String>(())
                });
                if let Err(error) = resolved {
                    self.alert("Could not resolve conflicting edits", error);
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            Event::CloseFlushed(result) => {
                self.finish_file_op();
                match result {
                    Ok(()) => self.finish_close(event_loop, true),
                    Err(error) => self.close_save_failed(error),
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            Event::SaveAsFinished(result) => {
                self.finish_file_op();
                if let Some(Some(path)) = self.save_result(result) {
                    let result = self.open_branch(path, event_loop);
                    self.report_err(result);
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            Event::MediaRelinked(revision, result) => {
                self.finish_file_op();
                let result = result.and_then(|project| self.finish_relink(revision, *project));
                let recovery = self.ui.modal_parents.pop();
                if let Err(error) = result {
                    self.ui.dialog = recovery;
                    self.report(error);
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            Event::MediaDownloaded(result) => {
                self.finish_file_op();
                self.report_err(result);
            }
            #[cfg(not(target_arch = "wasm32"))]
            Event::ProjectProperties(result) => {
                self.finish_file_op();
                match result {
                    Ok(properties) => self.ui.dialog = Some(Dialog::saved_properties(properties)),
                    Err(error) => self.report(error),
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            Event::ProjectDeleted(result) => {
                self.finish_file_op();
                self.refresh_catalog();
                self.report_err(result);
            }
            #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            Event::EditorClosed(result) => {
                match result {
                    Ok(launcher::EditorExit::Stopped { message, dump }) => {
                        let mut choices = Vec::new();
                        let mut message = message;
                        if let Some(path) = dump {
                            message.push_str(&format!("\n\n{}", path.display()));
                            choices.push(Choice::new(
                                launcher::SHOW_DUMP_LABEL,
                                Command::ShowDump(path.clone()),
                            ));
                            choices.push(Choice::new(
                                shrimply_i18n::text("Copy Log"),
                                Command::CopyLog(path),
                            ));
                        }
                        self.show_alert(
                            Dialog::error(launcher::EDITOR_STOPPED_HEADING, choices)
                                .message(message),
                        );
                    }
                    Err(error) => self.alert("Shrimply", error),
                    Ok(_) => {}
                }
                self.refresh_catalog();
            }
            #[cfg(not(target_arch = "wasm32"))]
            Event::FileChosen(id, path) => {
                if let Some(index) = self.child_index(id) {
                    self.in_child(index, |app| app.file_chosen(path, event_loop));
                    if std::mem::take(&mut self.ui.close_after_picker) {
                        let res = self.close(event_loop);
                        self.report_err(res);
                    }
                } else if id == self.window().id() {
                    self.file_chosen(path, event_loop);
                }
                return;
            }
            #[cfg(not(target_arch = "wasm32"))]
            Event::Inspect(request) => {
                if let Some(index) = self.children.len().checked_sub(1) {
                    self.in_child(index, |app| app.inspect(event_loop, request));
                    if self.children.is_empty() {
                        self.redraw(event_loop);
                    }
                } else {
                    self.inspect(event_loop, request);
                }
                return;
            }
            #[cfg(not(target_arch = "wasm32"))]
            Event::WindowPreferences => {
                #[cfg(any(target_os = "linux", windows, target_os = "android"))]
                self.window_preferences
                    .as_mut()
                    .expect("active Nori preferences")
                    .reload();
                self.refresh_system_theme(self.window().theme());
            }
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            Event::MenuBar(id) => {
                self.dispatch_menu_bar(id, event_loop);
            }
        }
        self.window().request_redraw();
    }

    fn device_event(
        &mut self,
        _: &ActiveEventLoop,
        _: winit::event::DeviceId,
        event: winit::event::DeviceEvent,
    ) {
        // The pointermove starting a drag also bubbles as raw motion.
        #[cfg(target_arch = "wasm32")]
        if self.ui.pointer_lock_granted != Some(true) {
            return;
        }
        if self
            .ui
            .gesture
            .pointer_lock()
            .is_some_and(nori_winit::PointerLock::uses_raw_motion)
            && let winit::event::DeviceEvent::MouseMotion { delta: (dx, dy) } = event
        {
            self.relative_motion(
                Vec2::new(dx as f32, dy as f32) / self.window().scale_factor() as f32,
            );
            self.window().request_redraw();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self.gpu.is_none() || self.error.is_some() {
            return;
        }
        if let Some(index) = self.child_index(id) {
            self.in_child(index, |app| app.dispatch_window_event(event_loop, event));
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        let event = if self.window().id() != id {
            let Some(offset) = self.gpu.as_ref().and_then(|gpu| gpu.popup_offset(id)) else {
                return;
            };
            let translate = |point: &mut winit::dpi::PhysicalPosition<f64>| {
                point.x += f64::from(offset.x);
                point.y += f64::from(offset.y);
            };
            let mut event = event;
            match &mut event {
                WindowEvent::CursorMoved { position, .. } => translate(position),
                WindowEvent::Touch(touch) => translate(&mut touch.location),
                WindowEvent::MouseInput { .. }
                | WindowEvent::MouseWheel { .. }
                | WindowEvent::CursorLeft { .. }
                | WindowEvent::KeyboardInput { .. }
                | WindowEvent::Ime(_) => {}
                WindowEvent::Focused(false) => {
                    if let Screen::Editor(editor) = &mut self.screen {
                        editor.timeline.silence_keys();
                    }
                    if !self.window().has_focus() {
                        self.close_dropdown();
                        self.window().request_redraw();
                    }
                    return;
                }
                WindowEvent::RedrawRequested => {
                    self.window().request_redraw();
                    return;
                }
                _ => return,
            }
            event
        } else {
            event
        };
        self.dispatch_window_event(event_loop, event);
    }
}

impl App {
    fn dispatch_window_event(&mut self, event_loop: &ActiveEventLoop, event: WindowEvent) {
        #[cfg(not(target_arch = "wasm32"))]
        let busy = self.ui.file_picker.is_some();
        #[cfg(target_arch = "wasm32")]
        let busy = self.browser.busy;
        if busy
            && matches!(
                event,
                WindowEvent::MouseInput { .. }
                    | WindowEvent::KeyboardInput { .. }
                    | WindowEvent::Touch(_)
                    | WindowEvent::MouseWheel { .. }
                    | WindowEvent::PinchGesture { .. }
                    | WindowEvent::Ime(_)
                    | WindowEvent::HoveredFile(_)
                    | WindowEvent::DroppedFile(_)
            )
        {
            return;
        }
        self.window_host().process_event(&event);
        #[cfg(not(target_arch = "wasm32"))]
        if let (Some(adapter), Some(window)) = (&mut self.ui.access_adapter, &self.ui.window) {
            adapter.process_event(window.native(), &event);
        }
        match event {
            WindowEvent::CloseRequested => {
                self.activate(Action::Window(window::Command::Close), event_loop)
            }
            WindowEvent::RedrawRequested => {
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                if self
                    .ui
                    .last_frame
                    .is_some_and(|last| last.elapsed() < self.ui.refresh_interval)
                    && self.pace_playback_redraw()
                {
                    self.ui.deferred_redraw = true;
                    return;
                }
                self.redraw(event_loop);
                return;
            }
            WindowEvent::CursorLeft { .. } if self.ui.gesture.pointer_lock().is_some() => return,
            WindowEvent::CursorMoved { position, .. }
                if self.ui.gesture.pointer_lock().is_some() =>
            {
                if let Some(delta) = self
                    .ui
                    .gesture
                    .pointer_lock_mut()
                    .and_then(|lock| lock.cursor_moved(position))
                {
                    self.relative_motion(delta);
                    self.window().request_redraw();
                }
                return;
            }
            WindowEvent::CursorMoved { position, .. } => {
                let point = self.window_host().content_position(position);
                let previous = self.ui.pointer.position;
                self.motion(point);
                self.capture_relative_drag(point);
                // Skip redraws on pointer motion when no control or scrollbar hover boundary changed.
                let pure_controls = match (&self.screen, &self.ui.dialog) {
                    (Screen::Launcher(launcher), dialog)
                        if dialog.as_ref().is_none_or(|d| d.creation.is_some()) =>
                    {
                        !launcher.projects.dragging()
                            && !launcher.sources.dragging()
                            && launcher.projects.hit(previous.unwrap_or(point))
                                == launcher.projects.hit(point)
                            && launcher.sources.hit(previous.unwrap_or(point))
                                == launcher.sources.hit(point)
                    }
                    (_, Some(dialog))
                        if dialog.expression.is_none()
                            && dialog.picker.is_none()
                            && dialog.fonts.is_none() =>
                    {
                        !dialog.scroll.dragging()
                            && !dialog.search_scroll.dragging()
                            && dialog.scroll.hit(previous.unwrap_or(point))
                                == dialog.scroll.hit(point)
                            && dialog.search_scroll.hit(previous.unwrap_or(point))
                                == dialog.search_scroll.hit(point)
                    }
                    _ => false,
                };
                if pure_controls
                    && let Some(old) = previous
                    && !self.ui.pointer.pressed
                    && self.ui.controls.captured().is_none()
                    && self.ui.gesture.is_none()
                    && self.ui.dropdown.is_none()
                    && self.ui.controls.targets().iter().all(|target| {
                        target.hover_bounds.contains(old) == target.hover_bounds.contains(point)
                            && target.bounds.contains(old) == target.bounds.contains(point)
                    })
                {
                    return;
                }
            }
            WindowEvent::CursorLeft { .. } => self.leave(),
            WindowEvent::MouseInput { state, button, .. } => {
                self.mouse(event_loop, button, state == ElementState::Pressed, true);
            }
            WindowEvent::MouseWheel { delta, phase, .. } => self.scroll_gesture(delta, phase),
            WindowEvent::PinchGesture { delta, phase, .. } => self.trackpad_pinch(delta, phase),
            WindowEvent::Touch(touch) => {
                if !self.touch(self.window_host().touch_change(touch), event_loop) {
                    return;
                }
                #[cfg(target_os = "android")]
                {
                    self.request_android_frame();
                    return;
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                // The step timer owns repeats. Discard OS repeats before they
                // can queue more commands or request redraws.
                if let Gesture::StepRepeat(_, _, Some(key)) = self.ui.gesture {
                    if event.repeat && event.physical_key == key {
                        return;
                    }
                    if event.physical_key == key
                        || !event.repeat && event.state == ElementState::Pressed
                    {
                        self.end_transport();
                    }
                }
                let mut keyboard = nori_winit::keyboard_event(
                    &event.logical_key,
                    event.state == ElementState::Pressed,
                    event.repeat,
                    self.ui.modifiers,
                );
                keyboard.physical_digit = nori_winit::physical_digit(event.physical_key);
                if keyboard.state == nori::input::KeyState::Pressed {
                    self.ui.dispatching_key = Some((event.physical_key, event.repeat));
                    self.key(event_loop, keyboard, event.text.as_deref());
                    self.ui.dispatching_key = None;
                } else {
                    let played = if let Screen::Editor(editor) = &mut self.screen {
                        editor
                            .timeline
                            .roll_key(keyboard, input::piano_pitch(event.physical_key))
                    } else {
                        false
                    };
                    if !played && (self.ui.presenter.is_some() || !self.preview_key(keyboard)) {
                        return;
                    }
                }
            }
            WindowEvent::Ime(event) => self.ime(event),
            WindowEvent::ModifiersChanged(modifiers) => {
                self.ui.modifiers = nori_winit::modifiers(modifiers.state());
                if let Some(position) = self.ui.pointer.position {
                    self.ui
                        .controls
                        .slider_modifiers(position, self.ui.modifiers.shift);
                }
                if let Screen::Editor(editor) = &mut self.screen {
                    editor.timeline.set_modifiers(self.ui.modifiers);
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            WindowEvent::FileDragMoved(position) => {
                let point = self.window_host().content_position(position);
                self.move_file_hover(point);
            }
            #[cfg(not(target_arch = "wasm32"))]
            WindowEvent::HoveredFile(path) => self.ui.file_drag.hovered.push(path),
            #[cfg(not(target_arch = "wasm32"))]
            WindowEvent::HoveredFileCancelled => {
                self.clear_file_hover();
            }
            #[cfg(not(target_arch = "wasm32"))]
            WindowEvent::DroppedFile(path) => self.ui.file_drag.dropped.push(path),
            WindowEvent::Focused(false) => {
                if let Screen::Editor(editor) = &mut self.screen {
                    editor.timeline.silence_keys();
                }
                #[cfg(not(target_arch = "wasm32"))]
                let popup_focused = self.gpu.as_ref().is_some_and(Gpu::popup_has_focus);
                #[cfg(target_arch = "wasm32")]
                let popup_focused = false;
                if !popup_focused {
                    self.cancel_input();
                    if self.ui.dropdown.is_some() {
                        self.close_dropdown();
                    }
                }
            }
            WindowEvent::Moved(_) => {
                self.on_window_geometry_changed(false);
                if !(self.ui.dropdown.is_some()
                    || (matches!(self.screen, Screen::Launcher(_))
                        && self.appearance().style == Style::LiquidGlass
                        && self.gpu.as_ref().is_some_and(|g| g.transparent_surface)))
                {
                    return;
                }
            }
            WindowEvent::Focused(true) => {
                #[cfg(target_os = "macos")]
                self.refresh_system_theme(self.window().theme());
                #[cfg(target_os = "android")]
                {
                    if let Some(prefs) = self.window_preferences.as_mut() {
                        prefs.reload();
                    }
                    self.refresh_system_theme(self.window().theme());
                    if matches!(self.screen, Screen::Launcher(_)) {
                        self.refresh_catalog();
                        match nori_sys::android::call("dialog", "")
                            .ok()
                            .flatten()
                            .as_deref()
                        {
                            Some("new") => self.activate(Action::NewProject, event_loop),
                            Some("open") => self.activate(Action::OpenProject, event_loop),
                            Some(path) if std::path::Path::new(path).is_absolute() => {
                                self.launch_editor(path.into())
                            }
                            _ => {}
                        }
                    }
                }
            }
            WindowEvent::ThemeChanged(theme) => {
                #[cfg(any(windows, target_os = "android"))]
                if let Some(prefs) = self.window_preferences.as_mut() {
                    prefs.reload();
                }
                self.refresh_system_theme(Some(theme));
                return;
            }
            WindowEvent::Occluded(occluded) => {
                let was_occluded = std::mem::replace(&mut self.ui.occluded, occluded);
                if occluded {
                    if !was_occluded {
                        self.cancel_input();
                    }
                    return;
                }
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                self.on_window_geometry_changed(matches!(
                    event,
                    WindowEvent::ScaleFactorChanged { .. }
                ));
                // Redraw synchronously on resize so live-resize loops on macOS,
                // Windows, and Linux animate smoothly without stretching or stalling.
                self.redraw(event_loop);
                return;
            }
            _ => return,
        }
        if !self.ui.occluded {
            self.window().request_redraw();
        }
    }

    #[cfg(target_os = "android")]
    fn back_target(&self) -> Option<BackTarget> {
        if self.ui.exiting_dialog.is_some() || self.pending_file_op {
            return Some(BackTarget::Blocked);
        }
        if let Some(popup) = &self.ui.dropdown {
            return Some(if popup.closed.is_some() || popup.pages.leaving.is_some() {
                BackTarget::Blocked
            } else {
                BackTarget::Menu(popup.opened, popup.pages.depth())
            });
        }
        if let Some(d) = &self.ui.dialog {
            return Some(
                if d.slide.exiting() || d.form.as_ref().is_some_and(|f| f.pending) {
                    BackTarget::Blocked
                } else {
                    BackTarget::Dialog(d.opened_at, d.navigation, d.about)
                },
            );
        }
        matches!(&self.screen, Screen::Editor(editor) if editor.fullscreen)
            .then_some(BackTarget::Fullscreen)
    }

    #[cfg(target_os = "android")]
    pub(crate) fn back_preview(&mut self) -> Option<nori_ui::BackPreview> {
        let gesture = self.ui.back_gesture?;
        let preview = gesture.preview();
        if preview.is_none() {
            self.ui.back_gesture = None;
        }
        preview.filter(|_| {
            gesture.target != BackTarget::Blocked && Some(gesture.target) == self.back_target()
        })
    }

    #[cfg(target_os = "android")]
    fn navigate_back(&mut self, event_loop: &ActiveEventLoop) {
        let gesture = self.ui.back_gesture.take();
        let target = self.back_target();
        // A callback queued before an overlay changed must never close its parent.
        if gesture.is_some_and(|g| Some(g.target) != target) {
            return;
        }
        let preview = gesture.and_then(BackGesture::preview);
        match target {
            Some(BackTarget::Menu(..)) => {
                let popup = self.ui.active_dropdown_mut().unwrap();
                popup.exit_preview = preview;
                if !popup.back() {
                    self.close_dropdown();
                }
            }
            Some(BackTarget::Dialog(_, page, about)) => {
                let settings = page == nori_ui::NavigationPage::Detail;
                if settings || about.is_some_and(|page| page != About::Overview) {
                    if let Some(preview) = preview {
                        self.ui.dialog.as_mut().unwrap().slide.seed_back(preview);
                    }
                    self.activate(
                        if settings {
                            Action::SettingsBack
                        } else {
                            Action::Choice(0)
                        },
                        event_loop,
                    );
                } else {
                    self.dismiss(event_loop);
                    if let Some(dialog) = &mut self.ui.exiting_dialog {
                        dialog.back_preview = preview;
                    }
                }
            }
            Some(BackTarget::Fullscreen) => self.activate(Action::Fullscreen, event_loop),
            Some(BackTarget::Blocked) | None => {}
        }
    }

    #[cfg(target_os = "android")]
    fn sync_android_chrome(&mut self) {
        let intercept = self.back_target().is_some();
        if self.ui.android_back_intercept != Some(intercept) {
            self.ui.android_back_intercept = Some(intercept);
            let _ =
                nori_sys::android::call("backIntercept", if intercept { "true" } else { "false" });
        }
        if !intercept {
            self.ui.back_gesture = None;
        }
        let bars = if matches!(&self.screen, Screen::Editor(editor) if editor.fullscreen) {
            "fullscreen"
        } else if self.appearance().dark() {
            "dark"
        } else {
            "light"
        };
        if self.ui.android_system_bars != Some(bars) {
            self.ui.android_system_bars = Some(bars);
            let _ = nori_sys::android::call("systemBars", bars);
        }
        let mut exclusions = Vec::new();
        let caption = self.window_host().caption_insets();
        if caption[2] > 0.0 {
            let scale = self.window().scale_factor() as f32;
            let origin = self.window_host().content_origin();
            let safe = self.window_host().safe_insets();
            let size = self.window().inner_size();
            let cap_left = ((origin.x + caption[0]) * scale).round() as i32;
            let cap_right =
                (size.width as i32 - ((safe[2] + caption[1]) * scale).round() as i32).max(cap_left);
            let cap_top = (origin.y * scale).round() as i32;
            let cap_bottom = cap_top + (caption[2] * scale).round() as i32;
            for target in self.ui.controls.targets().iter() {
                if target.disabled || target.bounds.width() <= 0.0 || target.bounds.height() <= 0.0
                {
                    continue;
                }
                let il = (((target.bounds.left() + origin.x) * scale).floor() as i32).max(cap_left);
                let it = (((target.bounds.top() + origin.y) * scale).floor() as i32).max(cap_top);
                let ir =
                    (((target.bounds.right() + origin.x) * scale).ceil() as i32).min(cap_right);
                let ib =
                    (((target.bounds.bottom() + origin.y) * scale).ceil() as i32).min(cap_bottom);
                if ir > il && ib > it {
                    exclusions.push([il, it, ir, ib]);
                }
            }
        }
        if self.ui.android_caption_exclusions != exclusions {
            self.ui.android_caption_exclusions = exclusions;
            let encoded = self
                .ui
                .android_caption_exclusions
                .iter()
                .map(|[l, t, r, b]| format!("{l},{t},{r},{b}"))
                .collect::<Vec<_>>()
                .join(";");
            let _ = nori_sys::android::call("captionExclusions", &encoded);
        }
    }

    #[cfg(target_os = "android")]
    fn sync_android_insets(&self) {
        if let Ok(Some(raw)) = nori_sys::android::call("insets", "") {
            let mut parts = raw.split(',').filter_map(|p| p.parse::<f32>().ok());
            if let (Some(l), Some(t), Some(r), Some(b), Some(cl), Some(cr), Some(ch)) = (
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
            ) {
                let host = self.window_host();
                host.set_safe_insets([l, t, r, b]);
                host.set_caption_insets([cl, cr, ch]);
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn load_event(&mut self, event: LoadEvent, event_loop: &ActiveEventLoop) {
        let dialog = match event {
            LoadEvent::Progress(message) => {
                if let Screen::Loading(loading) = &mut self.screen {
                    loading.status = message.into();
                }
                self.ui.dialog = None;
                return;
            }
            LoadEvent::ConfirmTrust(review) => trust_dialog(&review),
            LoadEvent::ConfirmVersion(prompt) => {
                let mut choices = Vec::new();
                if prompt.can_open_anyway() {
                    choices.push(Choice::new(
                        shrimply_i18n::text("Open Anyway"),
                        Command::VersionForce,
                    ));
                }
                if let Some(action) = &prompt.action {
                    let mut response = Choice::new(action.label(), Command::VersionMatch);
                    if matches!(action, crate::app::session::MatchVersion::RestartService(_)) {
                        response = response.primary();
                    }
                    choices.push(response);
                }
                Dialog::new(shrimply_i18n::text("Service Version Mismatch"), choices)
                    .warning()
                    .message(prompt.to_string())
            }
            LoadEvent::ConfigureImport {
                name,
                tags,
                settings,
            } => {
                use shrimply_nori_components::project_settings::ProjectSettings;
                if let Screen::Loading(loading) = &mut self.screen {
                    loading.status.clear();
                }
                Dialog::project_form(
                    Vec::new(),
                    creation::Request {
                        name,
                        tags,
                        settings: settings
                            .map(|(canvas, fps)| ProjectSettings::from_values(canvas, fps))
                            .unwrap_or_default(),
                    },
                )
            }
            LoadEvent::ConfirmFrameGridRepair => Dialog::repair(Command::Repair),
            LoadEvent::ChooseDestination {
                title,
                suggested_name,
            } => {
                let path = self
                    .path
                    .as_deref()
                    .unwrap_or(std::path::Path::new("."))
                    .with_file_name(suggested_name);
                self.ui.dialog = None;
                self.choose_project_destination(PathAction::ImportProject(None), title, &path);
                return;
            }
            LoadEvent::ImportWarnings(warnings) => Dialog::single(
                shrimply_i18n::text("Import warnings"),
                shrimply_i18n::text("Continue"),
                Command::ImportWarnings,
            )
            .warning()
            .message(warnings.join("\n")),
            LoadEvent::Ready {
                project, forced, ..
            } => {
                let _ = self.poll_gpu_warmup();
                let mut session = match EditorSession::with_settings(
                    *project,
                    &forced,
                    self.app_settings.clone(),
                ) {
                    Ok(session) => session,
                    Err(error) => {
                        self.exit_status = 1;
                        self.alert("Shrimply", error);
                        return;
                    }
                };
                session.persist_view_state = self.benchmark.is_none();
                match &self.gpu_warmup {
                    GpuWarmup::Ready | GpuWarmup::Idle => self.enter_editor(session),
                    GpuWarmup::Pending(_) => {
                        if let Screen::Loading(loading) = &mut self.screen {
                            loading.pending_editor = Some(session);
                            loading.status =
                                shrimply_i18n::text("Preparing GPU renderer…").into_owned();
                            self.ui.dialog = None;
                        } else {
                            self.enter_editor(session);
                        }
                    }
                    GpuWarmup::Failed(error) => {
                        let error = error.clone();
                        self.exit_status = 1;
                        self.alert("Shrimply", error);
                    }
                }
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
                Dialog::error(heading, Vec::new()).message(body)
            }
        };
        self.ui.dialog = Some(dialog);
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod automation;

#[cfg(not(target_arch = "wasm32"))]
fn trust_dialog(review: &shrimply_trust::Review) -> Dialog {
    use shrimply_trust::Kind;
    Dialog::new(
        shrimply_i18n::text("Trust project media?"),
        vec![
            Choice::new(
                shrimply_i18n::text("Trust files"),
                Command::Trust(Kind::File),
            ),
            Choice::new(
                shrimply_i18n::text("Trust folders"),
                Command::Trust(Kind::Folder),
            ),
        ],
    )
    .warning()
    .message(format!(
        "{}\n{}",
        shrimply_i18n::text(shrimply_trust::EXPLANATION),
        review.details()
    ))
}
