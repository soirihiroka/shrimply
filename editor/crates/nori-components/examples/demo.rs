//! Interactive Nori component & layout showcase. Use CODE=0 for a media-free build.
//! Build with `make nori-demo` and run `./target/debug/examples/demo`.

#[cfg(feature = "lsp")]
#[path = "demo/code.rs"]
mod code;
#[path = "demo/grading.rs"]
mod grading;
#[path = "demo/settings.rs"]
mod settings;
#[path = "demo/touch.rs"]
mod touch;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use ika::gpu::{
    canvas::{Canvas, VectorTile},
    scene::{GpuRenderer, SurfacePresenter},
    wgpu,
};
use nori::{
    split::Axis,
    virtual_list::{ScrollInput, VirtualList},
};
use nori_components::{
    AlertDialog, Button, ButtonStyle, CheckButton, ComboRow, ControlEvent, Controls, Dispatch,
    Dropdown, DropdownOption, DropdownState, Expander, Frame, Icon, Label, ListItem, Modal,
    ModalState, Pointer, Progress, PropertyLayout, PropertyRow, Readout, RecycledList,
    ResolvedTheme, Role, RowGroup, ScrollEdgeStyle, ScrollView, ScrollViewEffects, Sheet,
    SheetResponse, SidebarItem, SpinRow, Spinner, SplitView, Style, Switch, TextField, Theme,
    ToggleGroup, ToolRail, ValueRow, WindowHeader,
    button::Radius,
    canvas::{FontId, Rect, Vec2, vec2, with_typography},
    dropdown::DropdownKey,
    frame::FrameArena,
    layout::Revealer,
    scale::Scale,
    text_entry::{Movement, TextEntry},
    theme::{GlassSettings, MaterialNavigation},
};
use nori_winit::{ResizeBorder, WindowBuilder, WindowHost};
use panko::{Affine2, Color};
use winit::{
    application::ApplicationHandler,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, ModifiersState, NamedKey},
    window::{CursorIcon, Window, WindowId},
};

const SIDEBAR_MIN: f32 = 180.;
const DETAIL_MIN: f32 = 420.;
const COMBO_OPTIONS: [&str; 4] = ["System", "Light", "Dark", "High Contrast"];
const SEARCH_PRESETS: [&str; 12] = [
    "4K Cinema 24fps",
    "1080p Broadcast 60fps",
    "Vertical Short 9:16",
    "Square Social 1:1",
    "ProRes 4444 Alpha",
    "HEVC 10-bit HDR",
    "WebM VP9 Draft",
    "GIF Loop 15fps",
    "Audio Podcast 48kHz",
    "Spatial Audio Stem",
    "Proxy Edit 720p",
    "Archive Master",
];
const TOOL_ITEMS: [(&str, &str); 7] = [
    ("Select", "pointer-left-symbolic"),
    ("Move", "move-tool-symbolic"),
    ("Draw", "draw-symbolic"),
    ("Shape", "draw-square-symbolic"),
    ("Magic Wand", "magic-wand-symbolic"),
    ("Zoom In", "zoom-in-symbolic"),
    ("Zoom Out", "zoom-out-symbolic"),
];

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Section {
    All,
    Settings,
    Dividers,
    Buttons,
    Controls,
    ColorGrading,
    Forms,
    Overlays,
    Layouts,
    #[cfg(feature = "lsp")]
    Code,
}

impl Section {
    const ALL: &'static [Self] = &[
        Self::All,
        Self::Settings,
        Self::Dividers,
        Self::Buttons,
        Self::Controls,
        Self::ColorGrading,
        Self::Forms,
        Self::Overlays,
        Self::Layouts,
        #[cfg(feature = "lsp")]
        Self::Code,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::All => "All Components",
            Self::Settings => "Settings",
            Self::Dividers => "Dividers",
            Self::Buttons => "Buttons & Loading",
            Self::Controls => "Controls & Sliders",
            Self::ColorGrading => "Color Grading",
            Self::Forms => "Forms & Inputs",
            Self::Overlays => "Overlays & Popups",
            Self::Layouts => "Layouts & Lists",
            #[cfg(feature = "lsp")]
            Self::Code => "Code Editor",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::All => "view-grid-symbolic",
            Self::Settings => "preferences-color-symbolic",
            Self::Dividers => "sidebar-show-symbolic",
            Self::Buttons => "applications-graphics-symbolic",
            Self::Controls => "sliders-symbolic",
            Self::ColorGrading => "preferences-color-symbolic",
            Self::Forms => "document-edit-symbolic",
            Self::Overlays => "layers-symbolic",
            Self::Layouts => "view-list-symbolic",
            #[cfg(feature = "lsp")]
            Self::Code => "code-symbolic",
        }
    }

    fn includes(self, target: Self) -> bool {
        self == Self::All || self == target
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Action {
    #[cfg(feature = "lsp")]
    Code,
    #[cfg(feature = "lsp")]
    Suggest,
    #[cfg(feature = "lsp")]
    CodeTools,
    ToggleSidebar,
    ToggleToolRail,
    SelectSection(Section),
    Page(Option<settings::Page>),
    Category(settings::Page),
    Channel(usize),
    Tool(usize),
    Search,
    ClearSearch,
    TopPopupMenu,
    OverlayPopupMenu,
    OpenSheet,
    OpenAlert,
    OpenDestructiveAlert,
    OpenSearchDropdown,
    StepBack,
    PlayPause,
    StepForward,
    StyleGlass,
    StyleAdwaita,
    StyleMaterial,
    DarkMode,
    SimulateUnfocused,
    FollowSystemGlass,
    FrosterSlider,
    ReduceTransparency,
    SwitchOne,
    SwitchTwo,
    SwitchBusy,
    SwitchDisabled,
    CheckOne,
    CheckTwo,
    CheckDisabled,
    Radio(u8),
    SliderMain,
    SliderFine,
    SliderVertical,
    Grading(grading::GradingDemoAction),
    Segment(u8),
    SpinEdit,
    SpinDec,
    SpinInc,
    Combo,
    ValueRowClick,
    PropertyName,
    ProjectInput,
    ExpanderToggle,
    ExpanderReset,
    ExpanderSwitch,
    ExpanderSlider,
    GroupTool(u8),
    StandalonePrimary,
    StandaloneNeutral,
    StandaloneError,
    StdPrimary,
    StdSurface,
    StdText,
    StdError,
    StdDisabled,
    LoadingToggle,
    ExportProgress,
    Card(usize),
    CardMenu(usize),
    BottomBack,
    BottomPlay,
    BottomForward,
    BottomScrub,
    // Overlay actions
    DropdownSearch,
    DropdownClearSearch,
    DropdownPick(usize),
    AlertInput,
    AlertConfirm,
    CloseOverlay,
    SheetSwitch(usize),
    SheetApply,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DropdownKind {
    Combo,
    CommandMenu,
    Searchable,
    CardMenu(usize),
    #[cfg(feature = "lsp")]
    CodeMenu(bool),
}

struct ActiveDropdown {
    kind: DropdownKind,
    anchor: Rect,
    arrow: Option<Rect>,
    opened_at: Instant,
    closing_at: Option<Instant>,
    state: DropdownState,
    filtered: Vec<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActiveModal {
    AlertInput,
    AlertDestructive,
    Sheet,
}

#[cfg(target_os = "macos")]
fn system_glass_settings() -> GlassSettings {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSUserDefaults, ns_string};

    let defaults = NSUserDefaults::standardUserDefaults();
    let raw = defaults.doubleForKey(ns_string!("NSGlassTintAmount"));
    let tint = if raw.is_finite() {
        raw.clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let reduce_transparency =
        NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency();
    GlassSettings {
        tint,
        reduce_transparency,
    }
}

#[cfg(not(target_os = "macos"))]
fn system_glass_settings() -> GlassSettings {
    GlassSettings::default()
}

struct Gpu {
    presenter: SurfacePresenter,
    renderer: GpuRenderer,
}

impl Gpu {
    fn new(window: Arc<Window>) -> Result<Self, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance
            .create_surface(window)
            .map_err(|error| error.to_string())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .map_err(|error| error.to_string())?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("Nori demo"),
            required_features: ika::gpu::wgpu_util::pipeline_cache_features(&adapter),
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .map_err(|error| error.to_string())?;
        let formats = [
            wgpu::TextureFormat::Bgra8Unorm,
            wgpu::TextureFormat::Rgba8Unorm,
        ];
        let presenter = SurfacePresenter::with_alpha_mode(
            surface,
            &adapter,
            &formats,
            wgpu::PresentMode::Fifo,
            None,
        )?
        .with_low_latency();
        let renderer = GpuRenderer::new(device, queue, presenter.format());
        Ok(Self {
            presenter,
            renderer,
        })
    }
}

const DEFAULT_SWITCHES: [bool; 6] = [true, false, true, true, false, true];

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScrollPane {
    Main,
    #[cfg(feature = "lsp")]
    Code,
    Sidebar,
    Sheet,
    Dropdown,
}

struct PreviousPage {
    section: Section,
    page: Option<settings::Page>,
    scroll: VirtualList,
    search: Option<TextEntry>,
}

enum Resize {
    Sidebar(f32),
    Example(nori::split::Drag),
}

struct DemoState {
    #[cfg(feature = "lsp")]
    code: code::Code,
    navigation: nori_components::PageTransition<PreviousPage>,
    grading: grading::GradingDemo,
    settings: settings::Settings,
    style: Style,
    dark: bool,
    window_active: bool,
    simulate_unfocused: bool,
    follow_system_glass: bool,
    glass: GlassSettings,
    section: Section,
    compact: bool,
    sidebar_open: bool,
    drawer: nori::animation::Transition,
    sidebar_width: f32,
    sidebar_bounds: Option<Rect>,
    scroll_owner: Option<ScrollPane>,
    sidebar_scroll: VirtualList,
    resize: Option<Resize>,
    grip: nori::animation::Transition,
    split_hit: Option<Rect>,
    rail: nori::animation::Transition,
    tool_rail_open: bool,
    active_tool: usize,
    search: TextEntry,
    project_name: TextEntry,
    property_codec: TextEntry,
    alert_password: TextEntry,
    playing: bool,
    loading_active: bool,
    switches: [bool; 3],
    checks: [bool; 2],
    radio: u8,
    slider_main: f32,
    slider_fine: f32,
    slider_vertical: f32,
    segment: usize,
    spin_value: i32,
    combo_index: usize,
    preset_index: usize,
    menu_auto_save: bool,
    menu_quality: usize,
    expander_open: bool,
    expander_reveal: Revealer,
    expander_switch: bool,
    expander_slider: f32,
    scrub: f32,
    scroll: VirtualList,
    card_list: RecycledList<Action, (usize, bool)>,
    sheet_scroll: VirtualList,
    sheet_switches: [bool; 6],
    sheet_draft: [bool; 6],
    dropdown: Option<ActiveDropdown>,
    modal: ModalState<ActiveModal>,
    modal_background: Option<VectorTile>,
    preview: nori::animation::Transition,
    swipe: Option<nori_components::modal::SheetSwipe>,
    refresh_until: Option<Instant>,
    refresh_count: u32,
    scroll_session: nori::input::scroll::ScrollSession,
    controls: Controls<Action>,
    arena: FrameArena,
    pointer: Pointer,
    status: String,
}

impl Default for DemoState {
    fn default() -> Self {
        let glass = system_glass_settings();
        Self {
            #[cfg(feature = "lsp")]
            code: Default::default(),
            grading: Default::default(),
            settings: Default::default(),
            navigation: Default::default(),
            style: Style::LiquidGlass,
            dark: false,
            window_active: true,
            simulate_unfocused: false,
            follow_system_glass: true,
            glass,
            section: Section::All,
            compact: false,
            sidebar_open: true,
            drawer: nori::animation::Transition::new(1.),
            sidebar_width: 204.0,
            sidebar_bounds: None,
            scroll_owner: None,
            sidebar_scroll: VirtualList::default(),
            resize: None,
            grip: Default::default(),
            split_hit: None,
            rail: nori::animation::Transition::new(1.),
            tool_rail_open: true,
            active_tool: 0,
            search: TextEntry::new(String::new()),
            project_name: TextEntry::new("Shrimply Reel 01".into()),
            property_codec: TextEntry::new("Apple ProRes 422 HQ · 24 fps".into()),
            alert_password: TextEntry::new(String::new()).password(true),
            playing: false,
            loading_active: true,
            switches: [true, false, true],
            checks: [true, false],
            radio: 0,
            slider_main: 0.42,
            slider_fine: 0.68,
            slider_vertical: 0.60,
            segment: 0,
            spin_value: 24,
            combo_index: 0,
            preset_index: 0,
            menu_auto_save: true,
            menu_quality: 1,
            expander_open: true,
            expander_reveal: Revealer::new(true),
            expander_switch: true,
            expander_slider: 0.55,
            scrub: 0.35,
            scroll: VirtualList::default(),
            card_list: RecycledList::default(),
            sheet_scroll: VirtualList::default(),
            sheet_switches: DEFAULT_SWITCHES,
            sheet_draft: DEFAULT_SWITCHES,
            dropdown: None,
            modal: ModalState::default(),
            modal_background: None,
            preview: Default::default(),
            swipe: None,
            refresh_until: None,
            refresh_count: 0,
            scroll_session: Default::default(),
            controls: Controls::default(),
            arena: FrameArena::default(),
            pointer: Pointer::default(),
            status: Section::All.title().into(),
        }
    }
}

impl DemoState {
    #[cfg(target_os = "android")]
    fn reload_preferences(&mut self) {
        let prefs = nori_sys::android::preferences();
        nori_input::set_touch_settings(prefs.slop, prefs.tap_timeout);
        self.dark = prefs.dark;
        self.settings.system_accent = Some(prefs.accent);
        self.settings.material = prefs.material;
    }

    fn settings_visible(&self) -> bool {
        self.section == Section::Settings
    }

    fn effective_active(&self) -> bool {
        self.window_active && !self.simulate_unfocused
    }

    fn theme(&self) -> ResolvedTheme {
        ResolvedTheme::from_tokens(
            self.style,
            self.dark,
            self.style.tokens_with_material(
                self.dark,
                self.settings.accent.or(self.settings.system_accent),
                self.settings
                    .material
                    .filter(|_| self.settings.accent.is_none()),
            ),
        )
        .with_glass_settings(self.glass)
        .window_active(self.effective_active())
    }

    fn refreshing(&self) -> bool {
        self.scroll.refresh_held()
            || self
                .refresh_until
                .is_some_and(|until| Instant::now() < until)
    }

    fn start_refresh(&mut self) {
        self.refresh_until = Some(Instant::now() + Duration::from_millis(1200));
    }

    fn divider_at(&self, point: Vec2) -> Option<Resize> {
        if self.dropdown.is_some() || self.modal.is_active() || self.sidebar_scroll.hit(point) {
            return None;
        }
        if let Some((split, hit)) = &self.settings.split
            && hit.contains(point)
        {
            return Some(Resize::Example(split.begin_drag(point)));
        }
        let sidebar = self.sidebar_bounds?;
        self.split_hit
            .filter(|r| r.contains(point))
            .map(|_| Resize::Sidebar(point.x - sidebar.right()))
    }

    fn scroll_lists(&mut self) -> impl Iterator<Item = (ScrollPane, &mut VirtualList)> {
        use ScrollPane::*;
        [
            (Main, &mut self.scroll),
            (Sidebar, &mut self.sidebar_scroll),
            (Sheet, &mut self.sheet_scroll),
        ]
        .into_iter()
        .chain(
            self.dropdown
                .as_mut()
                .map(|d| (Dropdown, &mut d.state.list)),
        )
    }

    fn scroll_at(&self, point: Vec2) -> Option<ScrollPane> {
        use ScrollPane::*;
        if let Some(menu) = &self.dropdown {
            return menu.state.bounds?.contains(point).then_some(Dropdown);
        }
        if self.modal.is_active() {
            return (self.modal.current() == Some(&ActiveModal::Sheet)
                && self.modal.surface?.contains(point))
            .then_some(Sheet);
        }
        if let Some(bounds) = self.sidebar_bounds {
            if bounds.contains(point) {
                return Some(Sidebar);
            }
            if self.compact {
                return None;
            }
        }
        #[cfg(feature = "lsp")]
        if self.section == Section::Code {
            return (self.controls.hit(point) == Some(Action::Code)).then_some(Code);
        }
        Some(Main)
    }

    fn scroll_target(&mut self) -> Option<&mut VirtualList> {
        let owner = self.scroll_owner?;
        self.scroll_lists()
            .find_map(|(pane, list)| (pane == owner).then_some(list))
    }

    fn begin_scrollbar_drag(&mut self, point: Vec2) -> bool {
        let owner = self.scroll_at(point);
        self.scroll_lists()
            .any(|(pane, list)| Some(pane) == owner && list.hit(point) && list.begin_drag(point))
    }

    fn cancel_pointer(&mut self) {
        self.pointer.pressed = false;
        self.resize = None;
        self.grading.release();
        if let Some(list) = self.dragged_scrollbar() {
            list.end_drag();
        }
        if let Some(entry) = self.active_text_entry() {
            entry.release();
        }
        #[cfg(feature = "lsp")]
        if self.controls.captured() == Some(Action::Code) {
            self.code
                .field
                .editor
                .pointer_event(nori_input::PointerEvent::Cancel);
        }
        self.controls.dispatch(ControlEvent::Cancel);
    }

    fn dragged_scrollbar(&mut self) -> Option<&mut VirtualList> {
        self.scroll_lists()
            .map(|(_, list)| list)
            .find(|list| list.dragging())
    }

    // Delta carries logical pixels. On touch release, pass the fling velocity.
    fn scroll_event(&mut self, event: nori::input::scroll::ScrollEvent, motion: Vec2) {
        use nori::input::scroll::ScrollEvent;
        if matches!(
            event,
            ScrollEvent::Begin | ScrollEvent::Delta(ScrollInput::Wheel)
        ) {
            self.scroll_owner = self
                .pointer
                .position
                .and_then(|point| self.scroll_at(point));
        }
        #[cfg(feature = "lsp")]
        if self.scroll_owner == Some(ScrollPane::Code) {
            self.code.field.scroll(&event, motion);
            return;
        }
        if let ScrollEvent::Delta(input) = event {
            let dy = motion.y;
            let behavior = self.style.scroll_behavior();
            let refreshing = self.refreshing();
            let refreshable =
                self.scroll_owner == Some(ScrollPane::Main) && !self.settings_visible();
            let Some(list) = self.scroll_target() else {
                return;
            };
            if refreshable && input == ScrollInput::Gesture {
                list.set_scroll_behavior(behavior);
                if list.pull_to_refresh(dy, refreshing) {
                    self.start_refresh();
                }
            } else {
                list.scroll_view(dy, behavior, input, false);
            }
            return;
        }
        match event {
            ScrollEvent::Begin => self
                .scroll_lists()
                .for_each(|(_, list)| list.catch_scroll()),
            ScrollEvent::End { cancelled } => {
                if self
                    .scroll_target()
                    .is_some_and(|list| list.release(cancelled, motion.y))
                {
                    self.start_refresh();
                }
            }
            ScrollEvent::EndMomentum => self
                .scroll_lists()
                .for_each(|(_, list)| list.end_momentum()),
            ScrollEvent::Delta(_) => unreachable!(),
        }
    }

    fn close_dropdown(&mut self) -> bool {
        let Some(dropdown) = &mut self.dropdown else {
            return false;
        };
        dropdown.closing_at.get_or_insert_with(Instant::now);
        true
    }

    fn sheet_swipe(&mut self) -> Option<(&mut nori_components::modal::SheetSwipe, Rect, bool)> {
        if let Some(menu) = &mut self.dropdown {
            if !menu.state.bottom_sheet || menu.closing_at.is_some() {
                return None;
            }
            return Some((
                &mut menu.state.swipe,
                menu.state.bounds?,
                menu.state.list.offset() == 0.,
            ));
        }
        if self.modal.current() != Some(&ActiveModal::Sheet) || !self.modal.is_open() {
            return None;
        }
        Some((
            self.swipe.as_mut()?,
            self.modal.surface?,
            self.sheet_scroll.offset() == 0.,
        ))
    }

    fn open_dropdown(&mut self, kind: DropdownKind, trigger: Action) {
        let (anchor, arrow) = if kind == DropdownKind::Combo {
            self.controls
                .dropdown_anchor(trigger)
                .map(|(a, ar)| (a, Some(ar)))
                .unwrap_or_else(|| (Rect::from_xywh(300.0, 220.0, 220.0, 36.0), None))
        } else {
            let rect = self
                .controls
                .targets()
                .iter()
                .find(|t| t.action == trigger)
                .map(|t| t.bounds)
                .unwrap_or_else(|| Rect::from_xywh(420.0, 64.0, 140.0, 36.0));
            (rect, None)
        };
        self.open_dropdown_at(kind, anchor, arrow);
    }

    fn open_dropdown_at(&mut self, kind: DropdownKind, anchor: Rect, arrow: Option<Rect>) {
        self.preview = Default::default();
        let mut state = DropdownState::default();
        let filtered = match kind {
            DropdownKind::Combo => (0..COMBO_OPTIONS.len()).collect(),
            DropdownKind::CommandMenu => {
                state.command_menu();
                state.accelerator(0, "⌘N".into());
                state.accelerator(1, "⌘O".into());
                state.section_before(2);
                state.checkable(2);
                state.section_before(3);
                state.radio(3);
                state.radio(4);
                state.radio(5);
                state.section_before(6);
                state.accelerator(6, "⌘,".into());
                (0..7).collect()
            }
            DropdownKind::Searchable => {
                state.search = Some(Box::new(TextEntry::new(String::new())));
                (0..SEARCH_PRESETS.len()).collect()
            }
            #[cfg(feature = "lsp")]
            DropdownKind::CodeMenu(_) => {
                self.code.menu_items(&mut state);
                (0..self.code.menu.len()).collect()
            }
            DropdownKind::CardMenu(_) => {
                state.command_menu();
                state.accelerator(0, "↩".into());
                state.accelerator(1, "⌘D".into());
                state.section_before(3);
                state.accelerator(3, "⌫".into());
                (0..4).collect()
            }
        };
        self.dropdown = Some(ActiveDropdown {
            kind,
            anchor,
            arrow,
            opened_at: Instant::now(),
            closing_at: None,
            state,
            filtered,
        });
    }

    fn text_changed(&mut self, action: Action) {
        if action == Action::Search {
            if self.settings_visible() && self.sidebar_bounds.is_some() {
                self.sidebar_scroll.set_offset(0.);
            } else {
                self.scroll.set_offset(0.);
            }
            return;
        }
        if action != Action::DropdownSearch {
            return;
        }
        let Some(dropdown) = &mut self.dropdown else {
            return;
        };
        let query = dropdown
            .state
            .search
            .as_deref()
            .map(|e| e.text().trim().to_ascii_lowercase())
            .unwrap_or_default();
        dropdown.filtered = (0..SEARCH_PRESETS.len())
            .filter(|&i| {
                query.is_empty() || SEARCH_PRESETS[i].to_ascii_lowercase().contains(&query)
            })
            .collect();
        dropdown.state.reset_results();
    }

    fn text_entry_mut(&mut self, action: Action) -> Option<&mut TextEntry> {
        match action {
            Action::Search => Some(&mut self.search),
            Action::ProjectInput => Some(&mut self.project_name),
            Action::PropertyName => Some(&mut self.property_codec),
            Action::AlertInput => Some(&mut self.alert_password),
            Action::DropdownSearch => self
                .dropdown
                .as_mut()
                .and_then(|d| d.state.search.as_deref_mut()),
            _ => None,
        }
    }

    fn active_text_entry(&mut self) -> Option<&mut TextEntry> {
        let action = self.controls.focused()?;
        self.text_entry_mut(action)
    }

    fn navigate(&mut self, section: Section, page: Option<settings::Page>) {
        let changed_section = self.section != section;
        let changed_search = self.settings_visible() != (section == Section::Settings);
        if changed_search {
            self.sidebar_scroll = VirtualList::default();
        }
        if changed_search || (changed_section && self.style == Style::MaterialExpressive) {
            self.drawer = nori::animation::Transition::new(f64::from(self.sidebar_open));
        }
        let search = changed_search
            .then(|| std::mem::replace(&mut self.search, TextEntry::new(String::new())));
        let scroll = std::mem::take(&mut self.scroll);
        let motion = if changed_section {
            self.settings.history.clear();
            MaterialNavigation::FadeThrough
        } else if page.is_some() {
            self.settings
                .history
                .push((self.settings.page, scroll.offset()));
            MaterialNavigation::Forward
        } else {
            MaterialNavigation::Backward
        };
        let page = if motion == MaterialNavigation::Backward
            && let Some((parent, offset)) = self.settings.history.pop()
        {
            self.scroll.offset = offset;
            parent
        } else {
            page
        };
        if self.style == Style::MaterialExpressive
            && (changed_section || self.settings.page != page)
        {
            self.navigation.start(
                PreviousPage {
                    section: self.section,
                    page: self.settings.page,
                    scroll,
                    search,
                },
                motion,
            );
        }
        self.section = section;
        self.settings.page = page;
        self.settings.split = None;
        self.split_hit = None;
        self.sidebar_bounds = None;
        self.resize = None;
        self.controls.focus(None);
        #[cfg(feature = "lsp")]
        if section == Section::Code {
            self.code.entering = true;
        }
    }

    fn activate(&mut self, action: Action) {
        match action {
            #[cfg(feature = "lsp")]
            Action::CodeTools => {
                self.controls.focus(Some(Action::Code));
                self.code.field.code_tools();
            }
            #[cfg(feature = "lsp")]
            Action::Suggest => {
                self.controls.focus(Some(Action::Code));
                self.code.suggest();
            }
            Action::Page(page) => self.navigate(self.section, page),
            Action::Category(page) => {
                if self.settings.page != Some(page) {
                    self.navigate(Section::Settings, Some(page));
                }
                self.settings.history.clear();
            }
            Action::ToggleSidebar => self.sidebar_open = !self.sidebar_open,
            Action::ToggleToolRail => self.tool_rail_open = !self.tool_rail_open,
            Action::SelectSection(section) => {
                if self.compact {
                    self.sidebar_open = false;
                }
                if section == Section::Dividers {
                    self.navigate(Section::Settings, Some(settings::Page::Dividers));
                } else {
                    self.navigate(section, None);
                }
                self.status = format!("Viewing {}", section.title());
            }
            Action::Tool(index) => {
                self.active_tool = index;
                self.status = format!("Active tool: {}", TOOL_ITEMS[index].0);
            }
            Action::ClearSearch | Action::DropdownClearSearch => {
                let search = if action == Action::ClearSearch {
                    Action::Search
                } else {
                    Action::DropdownSearch
                };
                if let Some(entry) = self.text_entry_mut(search) {
                    entry.select_all();
                    entry.insert("");
                    self.controls.focus(Some(search));
                    self.text_changed(search);
                }
            }
            Action::TopPopupMenu | Action::OverlayPopupMenu => {
                self.open_dropdown(DropdownKind::CommandMenu, action)
            }
            Action::OpenSearchDropdown => self.open_dropdown(DropdownKind::Searchable, action),
            Action::OpenSheet => {
                self.preview = Default::default();
                self.swipe = None;
                self.sheet_scroll = VirtualList::default();
                self.dropdown = None;
                self.sheet_draft = self.sheet_switches;
                self.modal.open(ActiveModal::Sheet);
            }
            Action::OpenAlert => {
                self.dropdown = None;
                self.alert_password = TextEntry::new(String::new()).password(true);
                self.modal.open(ActiveModal::AlertInput);
            }
            Action::OpenDestructiveAlert => {
                self.dropdown = None;
                self.modal.open(ActiveModal::AlertDestructive);
            }
            Action::StepBack | Action::BottomBack => {
                self.scrub = (self.scrub - 0.05).clamp(0., 1.);
                self.status = format!("Step back -> {:.0}%", self.scrub * 100.);
            }
            Action::PlayPause | Action::BottomPlay => {
                self.playing = !self.playing;
                self.status = if self.playing { "Playing" } else { "Paused" }.into();
            }
            Action::StepForward | Action::BottomForward => {
                self.scrub = (self.scrub + 0.05).clamp(0., 1.);
                self.status = format!("Step forward -> {:.0}%", self.scrub * 100.);
            }
            Action::StyleGlass => self.style = Style::LiquidGlass,
            Action::StyleAdwaita => self.style = Style::Adwaita,
            Action::StyleMaterial => self.style = Style::MaterialExpressive,
            Action::DarkMode => self.dark = !self.dark,
            Action::SimulateUnfocused => self.simulate_unfocused = !self.simulate_unfocused,
            Action::FollowSystemGlass => self.follow_system_glass = !self.follow_system_glass,
            Action::ReduceTransparency => {
                self.follow_system_glass = false;
                self.glass.reduce_transparency = !self.glass.reduce_transparency;
            }
            Action::SwitchOne => self.switches[0] = !self.switches[0],
            Action::SwitchTwo => self.switches[1] = !self.switches[1],
            Action::SwitchBusy => self.switches[2] = !self.switches[2],
            Action::CheckOne => self.checks[0] = !self.checks[0],
            Action::CheckTwo => self.checks[1] = !self.checks[1],
            Action::Radio(index) => self.radio = index,
            Action::Segment(index) => self.segment = usize::from(index),
            Action::SpinDec => self.spin_value = (self.spin_value - 1).max(8),
            Action::SpinInc => self.spin_value = (self.spin_value + 1).min(96),
            Action::Combo => self.open_dropdown(DropdownKind::Combo, Action::Combo),
            Action::ValueRowClick => {
                self.open_dropdown(DropdownKind::Searchable, Action::ValueRowClick)
            }
            Action::ExpanderToggle => self.expander_open = !self.expander_open,
            Action::ExpanderReset => {
                self.expander_switch = true;
                self.expander_slider = 0.55;
                self.status = "Reset Expander controls".into();
            }
            Action::ExpanderSwitch => self.expander_switch = !self.expander_switch,
            Action::GroupTool(i) => self.status = format!("Clicked grouped tool #{}", i + 1),
            Action::StandalonePrimary => self.status = "Clicked Primary action".into(),
            Action::StandaloneNeutral => self.status = "Clicked Neutral action".into(),
            Action::StandaloneError => {
                self.modal.open(ActiveModal::AlertDestructive);
            }
            Action::StdPrimary => self.status = "Clicked Contained Primary button".into(),
            Action::StdSurface => self.status = "Clicked Surface button".into(),
            Action::StdText => self.status = "Clicked Text button".into(),
            Action::StdError => self.status = "Clicked Error button".into(),
            Action::LoadingToggle => {
                self.loading_active = !self.loading_active;
                self.status = if self.loading_active {
                    "Indeterminate loading active"
                } else {
                    "Indeterminate loading paused"
                }
                .into();
            }
            Action::ExportProgress => {
                self.slider_main = (self.slider_main + 0.15) % 1.0;
                self.status = format!("Export progress -> {:.0}%", self.slider_main * 100.0);
            }
            Action::Card(i) => self.status = format!("Opened Project Card #{}", i + 1),
            Action::CardMenu(i) => {
                self.open_dropdown(DropdownKind::CardMenu(i), Action::CardMenu(i))
            }
            Action::DropdownPick(idx) => {
                let Some(dropdown) = self.dropdown.take() else {
                    return;
                };
                match dropdown.kind {
                    DropdownKind::Combo => {
                        self.combo_index = idx.min(COMBO_OPTIONS.len() - 1);
                        self.status = format!("Color Scheme: {}", COMBO_OPTIONS[self.combo_index]);
                    }
                    DropdownKind::CommandMenu => match idx {
                        0 => self.activate(Action::OpenSheet),
                        1 => self.status = "Command: Open Project".into(),
                        2 => {
                            self.menu_auto_save = !self.menu_auto_save;
                            self.status = format!(
                                "Auto-Save: {}",
                                if self.menu_auto_save { "On" } else { "Off" }
                            );
                        }
                        3..=5 => {
                            self.menu_quality = idx - 3;
                            self.status = format!(
                                "Render Quality: {}",
                                ["Draft", "Balanced", "Master"][self.menu_quality]
                            );
                        }
                        _ => self.activate(Action::OpenAlert),
                    },
                    DropdownKind::Searchable => {
                        if let Some(&preset) = dropdown.filtered.get(idx) {
                            self.preset_index = preset;
                            self.status = format!("Preset: {}", SEARCH_PRESETS[preset]);
                        }
                    }
                    #[cfg(feature = "lsp")]
                    DropdownKind::CodeMenu(_) => {
                        self.controls.focus(Some(Action::Code));
                        self.code.choose(idx);
                    }
                    DropdownKind::CardMenu(card) => {
                        let label = ["Open", "Duplicate", "Share", "Delete"][idx.min(3)];
                        self.status = format!("Card #{}: {}", card + 1, label);
                        if idx == 3 {
                            self.modal.open(ActiveModal::AlertDestructive);
                        }
                    }
                }
            }
            Action::AlertConfirm => {
                let kind = self.modal.current().copied();
                self.modal.close();
                self.status = match kind {
                    Some(ActiveModal::AlertDestructive) => "Confirmed destructive delete".into(),
                    _ => "Alert dialog confirmed".into(),
                };
            }
            Action::SheetSwitch(i) => self.sheet_draft[i] = !self.sheet_draft[i],
            Action::SheetApply => {
                self.sheet_switches = self.sheet_draft;
                self.modal.close();
                self.status = "Applied sheet settings".into();
            }
            Action::Grading(action) => {
                if let Some(status) = self.grading.activate(action) {
                    self.status = status;
                }
            }
            Action::CloseOverlay => {
                self.modal.close();
                self.dropdown = None;
            }
            _ => {}
        }
    }

    fn apply_slider(&mut self, action: Action, value: f32) {
        let value = value.clamp(0., 1.);
        match action {
            Action::FrosterSlider => {
                self.follow_system_glass = false;
                self.glass.tint = value;
            }
            Action::Channel(index) => self.settings.set_channel(index, value, self.theme()),
            Action::SliderMain => self.slider_main = value,
            Action::SliderFine => self.slider_fine = value,
            Action::SliderVertical => self.slider_vertical = value,
            Action::ExpanderSlider => self.expander_slider = value,
            Action::BottomScrub => self.scrub = value,
            Action::Grading(inner) => {
                self.grading.apply_slider(inner, value);
            }
            _ => {}
        }
    }

    fn draw(
        &mut self,
        canvas: &Canvas,
        size: Vec2,
        caption_inset: f32,
        format: wgpu::TextureFormat,
    ) -> Color {
        let theme = self.theme();
        if self.dropdown.as_ref().is_some_and(|menu| {
            menu.closing_at
                .is_some_and(|start| start.elapsed() >= menu.state.exit_duration(&theme))
        }) {
            self.dropdown = None;
        }
        let behavior = theme.scroll_behavior();
        if let Some(until) = self.refresh_until
            && Instant::now() >= until
        {
            self.refresh_until = None;
            self.refresh_count += 1;
            self.status = format!("Refreshed (#{})", self.refresh_count);
        }
        let refreshing = self.refreshing();
        self.scroll.set_scroll_behavior(behavior);
        self.compact = !self.settings_visible() && size.x < SIDEBAR_MIN + DETAIL_MIN;
        self.scroll
            .set_refreshing(refreshing, nori_theme::RefreshIndicator::RADIAL_INSET);
        let window_active = self.effective_active();
        self.controls.window_active = window_active;
        self.controls.modal_top_inset = if self.style == Style::LiquidGlass
            && caption_inset > 0.
            && self.modal.current() == Some(&ActiveModal::Sheet)
        {
            theme.header_style().height
        } else {
            0.
        };
        self.controls.begin();
        if let Some(until) = self.refresh_until {
            self.controls.redraw_at(until);
        }
        self.controls.animating |= self.grip.advance(
            Instant::now(),
            f64::from(self.resize.is_some()),
            theme.button_appearance().spatial_timing,
        );
        let grip = self.grip.value() as f32;
        if self.preview.pending() {
            self.controls.animating |=
                self.preview
                    .advance(Instant::now(), 0., theme.sheet_style().navigation);
        }
        let progress = self.preview.value() as f32;
        let back = (progress > 0.).then_some(nori_components::BackPreview {
            progress,
            swipe_edge: 0,
            delta_y: 0.,
        });

        let values = settings::Values {
            page: self.settings.page,
            caption_inset,
            wide: false,
            dark: self.dark,
            spin: self.spin_value,
            enabled: self.switches[0],
            slider: self.slider_main,
            playing: self.playing,
            checked: self.checks[0],
            combo: self.combo_index,
            grip,
            scrub: self.scrub,
        };
        if self.settings_visible() && self.style == Style::MaterialExpressive {
            self.settings.prepare(
                theme,
                size,
                canvas.pixel_scale().x,
                values,
                self.search.text(),
            );
        }

        let mut arena = std::mem::take(&mut self.arena);
        let pointer = self.pointer;
        arena.frame(|scratch| {
            with_typography(theme.typography(), || {
                let mut ui = Frame::new(canvas, scratch, theme, pointer, &mut self.controls);
                let bounds = Rect::from_min_size(Vec2::ZERO, size);

                let style = self.style;
                self.navigation.show(&mut ui, bounds, |ui, previous| {
                    let (section, page, scroll, search) = match previous {
                        Some(old) => (old.section, old.page, &mut old.scroll, old.search.as_mut().unwrap_or(&mut self.search)),
                        None => (self.section, self.settings.page, &mut self.scroll, &mut self.search),
                    };
                    if section == Section::Settings {
                        let split = SplitView::settings(bounds.width());
                        let wide = style == Style::LiquidGlass && split.fits(bounds);
                        let panes = wide.then(|| self.settings.sidebar_width.map_or(split, |width| split.width(width)).resolve(bounds));
                        let detail = panes.as_ref().map_or(bounds, |panes| panes.split.trailing);
                        let mut page = page;
                        if wide {
                            page.get_or_insert(settings::Page::Appearance);
                            if ui.is_interactive() {
                                self.settings.page = page;
                            }
                        }
                        if ui.is_interactive() {
                            self.settings.split = None;
                        }
                        self.settings.draw(ui, detail, scroll, settings::Values {
                            page, wide, caption_inset: (caption_inset - detail.left()).max(0.), ..values
                        }, search);
                        let hit = panes.as_ref().map(|panes| {
                            panes.paint_sidebar(ui);
                            let mut nav = panes.split.leading;
                            if caption_inset > 0. {
                                nav.min.y += theme.header_style().height;
                            }
                            settings::Settings::index(ui, nav, &mut self.sidebar_scroll, page, search);
                            ui.resize_handle_progress(&panes.split, grip)
                        });
                        if ui.is_interactive() {
                            if !wide {
                                self.sidebar_scroll.detach();
                            }
                            self.sidebar_bounds = panes.map(|panes| panes.split.leading);
                            self.split_hit = hit;
                        }
                    } else {
                        ui.controls.animating |= self.drawer.advance(
                            Instant::now(),
                            f64::from(self.sidebar_open),
                            theme.sheet_style().navigation,
                        );
                        let panes = SplitView::new(SIDEBAR_MIN, DETAIL_MIN)
                            .width(self.sidebar_width)
                            .reveal(self.drawer.value() as f32)
                            .resolve(bounds);

                        let top_bar_h = theme.header_style().height;
                        // Adwaita paints each border one logical pixel inside its pane.
                        let adwaita = style == Style::Adwaita;
                        let sidebar_edge = |ui: &Frame<'_, Action, ResolvedTheme>, x, active: bool| {
                            let edge = Rect::from_xywh(x, bounds.top(), 1., bounds.height());
                            if adwaita && !active {
                                ui.painter.rect_filled(edge, 0., ui.colors().sidebar_border);
                            } else {
                                ui.divider(edge, active);
                            }
                        };

                        let detail_caption_inset = (caption_inset - panes.split.trailing.left()).max(0.);
                        match section {
                            #[cfg(feature = "lsp")]
                            Section::Code => self.code.draw(
                                ui, panes.split.trailing, detail_caption_inset, self.sidebar_open, self.dropdown.is_some(),
                            ),
                            _ => {
                                let bottom_bar_h = 56.0;
                                ui.controls.animating |= self.rail.advance(
                                    Instant::now(), f64::from(self.tool_rail_open), theme.sheet_style().navigation,
                                );
                                let rail = nori::split::Split::reveal_trailing(
                                    Axis::Horizontal, panes.split.trailing, ToolRail::WIDTH, self.rail.value() as f32,
                                );
                                let detail_bounds = rail.leading;

                                // Main detail pane with unified ScrollView::with_chrome
                                let playing = self.playing;
                                let scrub = self.scrub;
                                let dark = self.dark;
                                let simulate_unfocused = self.simulate_unfocused;
                                let follow_system_glass = self.follow_system_glass;
                                let loading_active = self.loading_active;
                                let switches = self.switches;
                                let checks = self.checks;
                                let radio = self.radio;
                                let slider_main = self.slider_main;
                                let slider_fine = self.slider_fine;
                                let slider_vertical = self.slider_vertical;
                                let segment = self.segment;
                                let spin_value = self.spin_value;
                                let combo_index = self.combo_index;
                                let preset_index = self.preset_index;
                                let expander_open = self.expander_open;
                                let expander_switch = self.expander_switch;
                                let expander_slider = self.expander_slider;
                                let search_height = if panes.split.trailing.width() - ToolRail::WIDTH - detail_caption_inset < DETAIL_MIN {
                                    let sheet = theme.sheet_style();
                                    sheet.sidebar_search.unwrap_or(sheet.control_height) + theme.header_style().gap
                                } else {
                                    0.
                                };
                                let search_query = search.text().to_owned();

                                ScrollView::new(detail_bounds)
                                    .padding(vec2(20., 16.))
                                    .edge_styles(ScrollEdgeStyle::Hard, ScrollEdgeStyle::Fade)
                                    .with_chrome(
                                    ui,
                                    scroll,
                                    (top_bar_h + search_height, |ui, bar| {
                                        draw_top_bar(
                                            ui,
                                            bar,
                                            detail_caption_inset,
                                            playing,
                                            self.sidebar_open,
                                            self.tool_rail_open,
                                            search,
                                        );
                                    }),
                                    (bottom_bar_h, |ui, bar| {
                                        draw_bottom_bar(ui, bar, playing, scrub);
                                    }),
                                    |ui, view, scroll| {
                                        draw_scroll_content(
                                            ui,
                                            view,
                                            scroll,
                                            &mut self.card_list,
                                            &mut self.grading,
                                            section,
                                            style,
                                            dark,
                                            window_active,
                                            simulate_unfocused,
                                            follow_system_glass,
                                            loading_active,
                                            switches,
                                            checks,
                                            radio,
                                            slider_main,
                                            slider_fine,
                                            slider_vertical,
                                            segment,
                                            spin_value,
                                            combo_index,
                                            preset_index,
                                            expander_open,
                                            &mut self.expander_reveal,
                                            expander_switch,
                                            expander_slider,
                                            &mut self.project_name,
                                            &mut self.property_codec,
                                            &search_query,
                                            &self.status,
                                        );
                                        ui.draw(ScrollViewEffects::refresh(scroll, refreshing), view.safe_viewport());
                                    },
                                );

                                // Trailing ToolRail
                                if rail.trailing.width() > 0. {
                                    let rail_rect = rail.trailing;
                                    ui.with_clip(rail_rect, |ui| {
                                        ui.painter
                                            .rect_filled(rail_rect, 0., ui.colors().sidebar);
                                        sidebar_edge(ui, rail_rect.left(), false);
                                        let content_rect = Rect::from_min_max(
                                            vec2(rail_rect.left(), rail_rect.top() + top_bar_h),
                                            vec2(rail_rect.left() + ToolRail::WIDTH, rail_rect.bottom()),
                                        );
                                        let mut rail = ToolRail::new(content_rect);
                                        for (i, (label, icon_name)) in TOOL_ITEMS.iter().enumerate() {
                                            if i == 5 {
                                                rail.divider(ui);
                                            }
                                            let slot = rail.slot();
                                            ui.draw(
                                                ToolRail::button(label, Action::Tool(i))
                                                    .selected(self.active_tool == i)
                                                    .child(Icon::new(icon_name)),
                                                slot,
                                            );
                                        }
                                    });
                                }
                            }
                        }

                        // SplitView Sidebar (painted last if overlay, or beside detail)
                        let sidebar_bounds = if panes.split.leading.right() > bounds.left() {
                            if panes.overlay {
                                ui.controls.modal();
                            }
                            if adwaita && panes.overlay {
                                panes.paint(ui, ui.colors().background);
                            } else {
                                panes.paint_sidebar(ui);
                            }
                            ui.with_clip(panes.split.leading, |ui| draw_sidebar(
                                ui,
                                panes.leading_content,
                                caption_inset,
                                top_bar_h,
                                section,
                                &mut self.sidebar_scroll,
                            ));
                            Some(panes.split.leading)
                        } else {
                            self.sidebar_scroll.detach();
                            None
                        };

                        let hit = panes.handle().map(|split| {
                            if adwaita {
                                sidebar_edge(ui, split.leading.right() - 1., self.resize.is_some());
                                split.hit_bounds()
                            } else {
                                ui.resize_handle_progress(split, grip)
                            }
                        });
                        if ui.is_interactive() {
                            self.sidebar_bounds = sidebar_bounds;
                            self.split_hit = hit;
                        }
                    }
                });

                if style == Style::LiquidGlass
                    && (self.modal.is_active() || self.dropdown.is_some())
                    && !ui.controls.animating
                    && ui.controls.next_redraw().is_none()
                {
                    canvas.retain_background(&mut self.modal_background, theme.colors.window_bg, format);
                } else {
                    self.modal_background = None;
                }
                // Active Modal (AlertDialog or Sheet, animated open & close via ModalState)
                if let Some(&modal_kind) = self.modal.current() {
                    match modal_kind {
                        ActiveModal::AlertInput => {
                            let alert = AlertDialog::new(
                                &ui.theme,
                                bounds,
                                "Authenticate Showcase Action",
                                "Enter a passphrase to test Nori's Liquid Glass, Adwaita, and Material alert dialog layout.",
                                ["Cancel", "OK"].into_iter(),
                            )
                            .with_input();
                            self.modal.show(alert.modal(), &mut ui, bounds, pointer, |ui, panel| {
                                let (_, extra) = alert.draw(ui, panel, |ui, icon_rect| {
                                    ui.painter.rect_filled(
                                        icon_rect,
                                        icon_rect.height() * 0.5,
                                        ui.colors().primary.alpha_multiply(0.14),
                                    );
                                    let glyph = Rect::from_center_size(
                                        icon_rect.center(),
                                        Vec2::splat(icon_rect.height() * 0.5),
                                    );
                                    nori_components::icon(
                                        &ui.painter,
                                        "security-high-symbolic",
                                        glyph,
                                        ui.colors().primary,
                                    );
                                });
                                TextField::new(&mut self.alert_password)
                                    .placeholder("Passphrase")
                                    .show_alert(ui, extra, Action::AlertInput, "Passphrase");
                                ui.draw(
                                    Button::new("Cancel", Action::CloseOverlay)
                                        .style(alert.style.normal)
                                        .radius(alert.style.response_radius),
                                    alert.response(panel, 0),
                                );
                                ui.draw(
                                    Button::new("OK", Action::AlertConfirm)
                                        .style(alert.style.suggested)
                                        .radius(alert.style.response_radius),
                                    alert.response(panel, 1),
                                );
                            });
                        }
                        ActiveModal::AlertDestructive => {
                            let alert = AlertDialog::new(
                                &ui.theme,
                                bounds,
                                "Delete Selected Project?",
                                "This demonstrates a destructive AlertDialog with theme-native response placement and button styling.",
                                ["Cancel", "Delete"].into_iter(),
                            );
                            self.modal.show(alert.modal(), &mut ui, bounds, pointer, |ui, panel| {
                                alert.draw(ui, panel, |ui, icon_rect| {
                                    ui.painter.rect_filled(
                                        icon_rect,
                                        icon_rect.height() * 0.5,
                                        ui.colors().error.alpha_multiply(0.14),
                                    );
                                    let glyph = Rect::from_center_size(
                                        icon_rect.center(),
                                        Vec2::splat(icon_rect.height() * 0.5),
                                    );
                                    nori_components::icon(
                                        &ui.painter,
                                        "dialog-warning-symbolic",
                                        glyph,
                                        ui.colors().error,
                                    );
                                });
                                ui.draw(
                                    Button::new("Cancel", Action::CloseOverlay)
                                        .style(alert.style.normal)
                                        .radius(alert.style.response_radius),
                                    alert.response(panel, 0),
                                );
                                ui.draw(
                                    Button::new("Delete", Action::AlertConfirm)
                                        .style(alert.style.destructive)
                                        .radius(alert.style.response_radius),
                                    alert.response(panel, 1),
                                );
                            });
                        }
                        ActiveModal::Sheet => {
                            let labels = [
                                ("Hardware Decode", "Use Metal video acceleration"),
                                ("Live Previews", "Render thumbnails while scrubbing"),
                                ("Auto-Backup", "Snapshot project every 5 minutes"),
                                ("Color Managed", "Display P3 wide gamut output"),
                                ("Optical Flow", "Smooth retiming for slow motion"),
                                ("Reduce Motion", "Prefer fades over springs"),
                            ];
                            let sheet_style = theme.sheet_style();
                            let group = RowGroup::new(&theme);
                            let (row_h, padding) = if style == Style::MaterialExpressive {
                                (sheet_style.two_line_height, vec2(sheet_style.footer.inset, 8.))
                            } else {
                                (48., vec2(18., 14.))
                            };
                            let rows_h = group.extent(labels.len(), row_h);
                            let height = if style == Style::MaterialExpressive {
                                sheet_style.header_height + rows_h + 2. * padding.y + sheet_style.footer.height
                            } else {
                                420.
                            };
                            let natural = vec2(520., height);
                            let margin = 16.;
                            let mut modal = Modal::new(natural).margin(margin).opaque();
                            let compact = if style == Style::LiquidGlass {
                                size.x < natural.x
                            } else {
                                (theme.modal_style().bottom_sheet)(size, natural, false).is_some()
                            };
                            if compact {
                                let pull = self.swipe.get_or_insert_default().progress(
                                    &mut ui.controls.animating, sheet_style.navigation, !self.modal.is_open());
                                modal = modal.bottom_sheet(pull).back_preview(back);
                            } else {
                                self.swipe = None;
                            }
                            self.modal.show(modal, &mut ui, bounds, pointer, |ui, panel| {
                                let sheet = Sheet::with_content(
                                    ui,
                                    panel,
                                    panel,
                                    false,
                                    SheetResponse::confirm(
                                        Button::new("Apply", Action::SheetApply),
                                        Action::CloseOverlay,
                                    ),
                                    |ui, content, [top_chrome, bottom_chrome]| {
                                        let view = ScrollView::new(content)
                                            .edge_insets(top_chrome, bottom_chrome)
                                            .padding(padding);
                                        view.show(ui, &mut self.sheet_scroll, rows_h, |ui, area, offset| {
                                            let rect = Rect::from_xywh(
                                                area.left(),
                                                area.top() - offset,
                                                area.width(),
                                                rows_h,
                                            );
                                            group.show(
                                                ui,
                                                rect,
                                                &[0usize, 1, 2, 3, 4, 5],
                                                |_| row_h,
                                                |ui, &idx, slot| {
                                                    let (title, sub) = labels[idx];
                                                    Switch::new(title, Action::SheetSwitch(idx))
                                                        .checked(self.sheet_draft[idx])
                                                        .show_row(ui, slot, sub);
                                                },
                                            );
                                        });
                                    },
                                );
                                Sheet::title(ui, sheet.header, "Settings", ui.colors().dialog);
                            });
                        }
                    }
                }

                // Active Dropdown Popup
                if let Some(dropdown) = &mut self.dropdown {
                    dropdown.state.bottom_sheet = (theme.modal_style().bottom_sheet)(size, size, false).is_some();
                    #[cfg(feature = "lsp")]
                    if matches!(dropdown.kind, DropdownKind::CodeMenu(true)) {
                        dropdown.state.bottom_sheet = true;
                    }
                    let elapsed = dropdown.opened_at.elapsed();
                    let kind = dropdown.kind;
                    let anchor = dropdown.anchor;
                    let arrow = dropdown.arrow;
                    let filtered = &dropdown.filtered;
                    let combo_index = self.combo_index;
                    let preset_index = self.preset_index;
                    let menu_auto_save = self.menu_auto_save;
                    let menu_quality = self.menu_quality;
                    let (count, selected) = match kind {
                        DropdownKind::Combo => (COMBO_OPTIONS.len(), Some(combo_index)),
                        DropdownKind::CommandMenu => (7, None),
                        DropdownKind::Searchable => (
                            filtered.len(),
                            filtered.iter().position(|&p| p == preset_index),
                        ),
                        DropdownKind::CardMenu(_) => (4, None),
                        #[cfg(feature = "lsp")]
                        DropdownKind::CodeMenu(_) => (filtered.len(),None),
                    };
                    let option_fn = |index: usize| -> DropdownOption<'_, Action> {
                        match kind {
                            DropdownKind::Combo => DropdownOption {
                                action: Action::DropdownPick(index),
                                label: COMBO_OPTIONS[index],
                                selected: index == combo_index,
                                disabled: false,
                                trailing_icon: None,
                            },
                            DropdownKind::CommandMenu => {
                                let (label, selected, trailing_icon) = match index {
                                    0 => ("New Sheet…", false, None),
                                    1 => ("Open Recent", false, Some("folder-open-symbolic")),
                                    2 => ("Auto-Save Project", menu_auto_save, None),
                                    3 => ("Draft Quality", menu_quality == 0, None),
                                    4 => ("Balanced Quality", menu_quality == 1, None),
                                    5 => ("Master Quality", menu_quality == 2, None),
                                    _ => ("Authenticate…", false, Some("security-high-symbolic")),
                                };
                                DropdownOption {
                                    action: Action::DropdownPick(index),
                                    label,
                                    selected,
                                    disabled: false,
                                    trailing_icon,
                                }
                            }
                            DropdownKind::Searchable => {
                                let preset = filtered[index];
                                DropdownOption {
                                    action: Action::DropdownPick(index),
                                    label: SEARCH_PRESETS[preset],
                                    selected: preset == preset_index,
                                    disabled: false,
                                    trailing_icon: None,
                                }
                            }
                            #[cfg(feature = "lsp")]
                            DropdownKind::CodeMenu(_) => {
                                let item = &self.code.menu[index];
                                DropdownOption {
                                    action: Action::DropdownPick(index),
                                    label: item.label,
                                    selected: false,
                                    disabled: !item.enabled,
                                    trailing_icon: None,
                                }
                            }
                            DropdownKind::CardMenu(_) => {
                                let (label, icon_name) = match index {
                                    0 => ("Open Card", Some("document-open-symbolic")),
                                    1 => ("Duplicate", Some("edit-copy-symbolic")),
                                    2 => ("Share…", Some("share-symbolic")),
                                    _ => ("Delete…", Some("user-trash-symbolic")),
                                };
                                DropdownOption {
                                    action: Action::DropdownPick(index),
                                    label,
                                    selected: false,
                                    disabled: false,
                                    trailing_icon: icon_name,
                                }
                            }
                        }
                    };
                    let mut widget = Dropdown::indexed(count, selected, anchor, &option_fn)
                        .opening_elapsed(elapsed)
                        .exit_elapsed(dropdown.closing_at.map(|t| t.elapsed()))
                        .back_preview(back);
                    if let Some(ar) = arrow {
                        widget = widget.arrow_anchor(ar);
                    }
                    match (kind, style) {
                        #[cfg(feature = "lsp")]
                        (DropdownKind::CodeMenu(_),_) => widget = widget.context_menu().stable_labels(),
                        (DropdownKind::CommandMenu, Style::MaterialExpressive)
                        | (DropdownKind::CardMenu(_), Style::Adwaita | Style::MaterialExpressive) => {
                            widget = widget.context_menu().stable_labels();
                        }
                        (DropdownKind::Searchable, _) => {
                            widget = widget.searchable(
                                "Filter presets…",
                                Action::DropdownSearch,
                                Action::DropdownClearSearch,
                            );
                        }
                        _ => widget = widget.stable_labels(),
                    }
                    widget.show(&mut ui, bounds, &mut dropdown.state);
                }

                // Renders pending hover tooltips cleanly outside scrolled/modal layers.
                ui.finish(bounds);
            });
        });
        self.arena = arena;
        theme.colors.window_bg
    }
}

fn inset_row(slot: Rect) -> Rect {
    Rect::from_min_max(
        vec2(slot.left() + 16.0, slot.top()),
        vec2((slot.right() - 16.0).max(slot.left() + 16.0), slot.bottom()),
    )
}

fn draw_project_card(ui: &mut Frame<'_, Action, ResolvedTheme>, idx: usize, card: Rect) {
    let subtitles = [
        "Cinema · 4K 24fps · Scrolls smoothly under glass bars",
        "Motion · Virtualized RecycledList + ListItem layout",
        "Audio · Click trailing ⋮ button for context Dropdown",
    ];
    let icons = [
        "folder-symbolic",
        "video-x-generic-symbolic",
        "audio-x-generic-symbolic",
    ];
    let badge_colors = if ui.theme.style == Style::Adwaita {
        [
            Color::ACCENT_BLUE,
            Color::ACCENT_GREEN,
            Color::ACCENT_ORANGE,
            Color::ACCENT_RED,
            Color::ACCENT_PURPLE,
            Color::ACCENT_PINK,
        ]
    } else {
        [
            Color::from_rgb8(0x00, 0x7a, 0xff),
            Color::from_rgb8(0x34, 0xc7, 0x59),
            Color::from_rgb8(0xff, 0x95, 0x00),
            Color::from_rgb8(0xff, 0x3b, 0x30),
            Color::from_rgb8(0xaf, 0x52, 0xde),
            Color::from_rgb8(0xff, 0x2d, 0x55),
        ]
    };
    let title = format!("Project Card {}", idx + 1);
    let badge = badge_colors[idx % badge_colors.len()];
    let icon_name = icons[idx % icons.len()];
    ui.draw(
        ListItem::new(&title, Action::Card(idx))
            .subtitle(subtitles[idx % subtitles.len()])
            .leading(
                move |ui: &mut Frame<'_, Action, ResolvedTheme>, slot: Rect| {
                    let box_rect = Rect::from_center_size(slot.center(), vec2(32.0, 32.0));
                    ui.painter.rect_filled(box_rect, 8.0, badge);
                    let icon_rect = Rect::from_center_size(slot.center(), vec2(16.0, 16.0));
                    nori_components::icon(&ui.painter, icon_name, icon_rect, Color::WHITE);
                },
            )
            .trailing(
                Button::new("Card Options", Action::CardMenu(idx))
                    .tooltip("Card Context Menu")
                    .style(ButtonStyle::TEXT)
                    .child(Icon::new("view-more-symbolic")),
            ),
        card,
    );
}

fn draw_sidebar(
    ui: &mut Frame<'_, Action, ResolvedTheme>,
    bounds: Rect,
    caption_inset: f32,
    top_bar_h: f32,
    active: Section,
    scroll: &mut VirtualList,
) {
    let header_y = if caption_inset > 0.0 {
        bounds.top() + top_bar_h + 4.0
    } else {
        bounds.top() + 14.0
    };
    let heading = |ui: &mut Frame<'_, Action, ResolvedTheme>, y| {
        Label::new("NORI SHOWCASE")
            .font(FontId::supporting().semibold())
            .paint_row(
                &ui.painter,
                Rect::from_xywh(bounds.left() + 14., y, bounds.width() - 28., 22.),
                ui.colors().on_sidebar.alpha_multiply(0.55),
            );
    };
    let list_top = header_y + 28.;
    let footer_h = 48.0;
    let glass = ui.theme.header_style().glass_actions;
    let view = if glass {
        let caption = if caption_inset > 0. { top_bar_h } else { 0. };
        ScrollView::sidebar(bounds, caption, footer_h)
    } else {
        heading(ui, header_y);
        ScrollView::new(Rect::from_min_max(
            vec2(bounds.left(), list_top),
            vec2(bounds.right(), (bounds.bottom() - footer_h).max(list_top)),
        ))
    };
    let row_h = ui.theme.sheet_style().control_height;
    let stride = row_h + 4.;
    let content_h = list_top - view.content.top() + Section::ALL.len() as f32 * stride + 8.;
    view.show(ui, scroll, content_h, |ui, area, offset| {
        if glass {
            heading(ui, header_y - offset);
        }
        let mut y = list_top - offset;
        for &section in Section::ALL {
            let slot = Rect::from_xywh(area.left() + 8.0, y, area.width() - 16.0, row_h);
            ui.draw(
                SidebarItem::new(
                    section.title(),
                    Action::SelectSection(section),
                    section.icon(),
                )
                .selected(section == active),
                slot,
            );
            y += stride;
        }
    });
    let footer = Rect::from_xywh(
        bounds.left() + 14.0,
        bounds.bottom() - 44.0,
        bounds.width() - 28.0,
        34.0,
    );
    Label::new("Drag divider to resize SplitView")
        .font(FontId::supporting())
        .paint_row(
            &ui.painter,
            footer,
            ui.colors()
                .on_sidebar
                .alpha_multiply(if ui.theme.style == Style::Adwaita {
                    ui.colors().dim_opacity
                } else {
                    0.50
                }),
        );
}

fn draw_transport_group(
    ui: &mut Frame<'_, Action, ResolvedTheme>,
    bounds: Rect,
    playing: bool,
    actions: [Action; 3],
) {
    let item_h = bounds.height();
    ui.action_group(bounds, |ui, group_radius| {
        let play_icon = if playing {
            "media-playback-pause-symbolic"
        } else {
            "media-playback-start-symbolic"
        };
        for (i, (action, label, icon_name)) in [
            (actions[0], "Step Back", "media-skip-backward-symbolic"),
            (actions[1], "Play / Pause", play_icon),
            (actions[2], "Step Forward", "media-skip-forward-symbolic"),
        ]
        .into_iter()
        .enumerate()
        {
            let slot = Rect::from_xywh(
                bounds.left() + i as f32 * WindowHeader::ACTION_STRIDE,
                bounds.top(),
                item_h,
                item_h,
            );
            ui.draw(
                Button::new(label, action)
                    .tooltip(label)
                    .style(ButtonStyle::ACTION)
                    .radius(group_radius)
                    .child(Icon::new(icon_name)),
                slot,
            );
        }
    });
}

fn draw_sidebar_toggle(
    ui: &mut Frame<'_, Action, ResolvedTheme>,
    bar: Rect,
    caption_inset: f32,
    sidebar_open: bool,
) -> (Rect, f32) {
    let item_h = WindowHeader::ACTION_SIZE;
    let header = ui.theme.header_style();
    let y = (bar.top() + (header.height - item_h) * 0.5).round();
    let edge = if header.glass_actions {
        y - bar.top()
    } else {
        12.
    };
    let gap = if !header.glass_actions && caption_inset > 0. {
        16.
    } else {
        edge
    };
    let left_x = bar.left() + caption_inset + gap;
    let sidebar_btn = Rect::from_xywh(left_x, y, item_h, item_h);
    ui.draw(
        Button::new("Toggle Sidebar", Action::ToggleSidebar)
            .tooltip(if sidebar_open {
                "Hide Sidebar"
            } else {
                "Show Sidebar"
            })
            .style(ButtonStyle::ACTION)
            .radius(Radius::Full)
            .child(Icon::new("sidebar-show-symbolic")),
        sidebar_btn,
    );
    (sidebar_btn, edge)
}

fn draw_top_bar(
    ui: &mut Frame<'_, Action, ResolvedTheme>,
    bar: Rect,
    caption_inset: f32,
    playing: bool,
    sidebar_open: bool,
    tool_rail_open: bool,
    search: &mut TextEntry,
) {
    let (sidebar_btn, edge) = draw_sidebar_toggle(ui, bar, caption_inset, sidebar_open);
    let y = sidebar_btn.top();
    let item_h = sidebar_btn.height();
    let header = ui.theme.header_style();
    let play_group = Rect::from_min_size(
        vec2(sidebar_btn.right() + 8.0, y),
        WindowHeader::action_group_size(3),
    );
    let rail_rect = Rect::from_xywh(bar.right() - edge - item_h, y, item_h, item_h);
    let menu_rect = Rect::from_xywh(rail_rect.left() - 8.0 - item_h, y, item_h, item_h);
    let sheet_rect = Rect::from_xywh(menu_rect.left() - 8.0 - item_h, y, item_h, item_h);
    if play_group.right() < sheet_rect.left() {
        draw_transport_group(
            ui,
            play_group,
            playing,
            [Action::StepBack, Action::PlayPause, Action::StepForward],
        );
    }
    let separate = bar.height() > header.height + 0.5;
    let search_rect = if separate {
        Rect::from_min_max(
            vec2(bar.left() + edge, bar.top() + header.height + header.gap),
            vec2(rail_rect.right(), bar.bottom()),
        )
    } else {
        let right = sheet_rect.left() - 8.;
        let width = (right - play_group.right() - 8.).clamp(0., 240.);
        Rect::from_xywh(right - width, y, width, item_h)
    };

    TextField::new(search)
        .placeholder(if separate {
            "Search components"
        } else {
            "Search"
        })
        .show_search(
            ui,
            search_rect,
            Action::Search,
            Action::ClearSearch,
            "Search components",
        );

    ui.draw(
        Button::new("Open Sheet", Action::OpenSheet)
            .tooltip("Open Modal Sheet")
            .style(ButtonStyle::ACTION_PRIMARY)
            .radius(Radius::Full)
            .child(Icon::new("list-add-symbolic")),
        sheet_rect,
    );
    ui.draw(
        Button::new("Command Menu", Action::TopPopupMenu)
            .tooltip("Open Popup Dropdown Menu")
            .style(ButtonStyle::ACTION)
            .radius(Radius::Full)
            .child(Icon::new("open-menu-symbolic")),
        menu_rect,
    );
    ui.draw(
        Button::new("Toggle Tool Rail", Action::ToggleToolRail)
            .tooltip(if tool_rail_open {
                "Hide Tool Rail"
            } else {
                "Show Tool Rail"
            })
            .style(ButtonStyle::ACTION)
            .radius(Radius::Full)
            .child(Icon::new("sidebar-show-right-symbolic")),
        rail_rect,
    );
}

fn draw_bottom_bar(
    ui: &mut Frame<'_, Action, ResolvedTheme>,
    bar: Rect,
    playing: bool,
    scrub: f32,
) {
    let pill_h = WindowHeader::ACTION_SIZE;
    let y = (bar.top() + (bar.height() - pill_h) * 0.5).round();
    let total_w = (bar.width() - 32.0).min(540.0);
    let x0 = (bar.left() + (bar.width() - total_w) * 0.5).round();
    let group_rect = Rect::from_min_size(vec2(x0, y), WindowHeader::action_group_size(3));
    draw_transport_group(
        ui,
        group_rect,
        playing,
        [
            Action::BottomBack,
            Action::BottomPlay,
            Action::BottomForward,
        ],
    );

    let scrub_pill = Rect::from_min_max(
        vec2(group_rect.right() + 10.0, y),
        vec2(x0 + total_w, y + pill_h),
    );
    ui.action_pill_surface(scrub_pill, pill_h * 0.5, 1.0);
    let secs = (scrub * 120.0).round() as u32;
    let tc = format!("{:02}:{:02} / 02:00", secs / 60, secs % 60);
    let tc_w = (FontId::monospace().width("0") * tc.len() as f32).ceil();
    let slider_rect = Rect::from_min_max(
        vec2(scrub_pill.left() + 14.0, scrub_pill.top()),
        vec2(
            (scrub_pill.right() - tc_w - 16.0).max(scrub_pill.left() + 40.0),
            scrub_pill.bottom(),
        ),
    );
    ui.draw(
        Scale::new("Playback Scrub", Action::BottomScrub, scrub),
        slider_rect,
    );
    ui.draw(
        Readout {
            text: &tc,
            trailing: true,
        },
        Rect::from_min_max(
            vec2(slider_rect.right() + 4.0, scrub_pill.top()),
            vec2(scrub_pill.right() - 12.0, scrub_pill.bottom()),
        ),
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_scroll_content(
    ui: &mut Frame<'_, Action, ResolvedTheme>,
    view: ScrollView,
    scroll: &mut VirtualList,
    card_list: &mut RecycledList<Action, (usize, bool)>,
    grading: &mut grading::GradingDemo,
    section: Section,
    style: Style,
    dark: bool,
    window_active: bool,
    simulate_unfocused: bool,
    follow_system_glass: bool,
    loading_active: bool,
    switches: [bool; 3],
    checks: [bool; 2],
    radio: u8,
    slider_main: f32,
    slider_fine: f32,
    slider_vertical: f32,
    segment: usize,
    spin_value: i32,
    combo_index: usize,
    preset_index: usize,
    expander_open: bool,
    expander_reveal: &mut Revealer,
    expander_switch: bool,
    expander_slider: f32,
    project_name: &mut TextEntry,
    property_codec: &mut TextEntry,
    search_text: &str,
    status: &str,
) {
    let query = search_text.trim().to_ascii_lowercase();
    let matches = |keywords: &str| query.split_whitespace().all(|word| keywords.contains(word));

    let show_appearance = section == Section::All
        && matches("appearance theme dark light froster glass transparency unfocused system");
    let show_buttons = section.includes(Section::Buttons)
        && matches(
            "buttons action groups primary neutral delete glass standard disabled text surface error undo redo refresh",
        );
    let show_loading = section.includes(Section::Buttons)
        && matches("spinner loading progress activity indicator busy fetch export");
    let show_controls = section.includes(Section::Controls)
        && matches(
            "controls switches toggle slider scale vertical checkbox radio segment tabs snap loop lock",
        );
    let show_grading = section.includes(Section::ColorGrading)
        && matches(
            "color grading wheels lift gamma gain offset kelvin temperature tint exposure contrast midpoint highlights shadows saturation vibrance hue shift qualifier luma mix preset",
        );
    let show_forms = section.includes(Section::Forms)
        && matches(
            "forms stepper spin combo value property text field input expander disclosure codec project title advanced optics preset",
        );
    let show_overlays = section.includes(Section::Overlays)
        && matches("popup dropdown search menu alert dialog modal sheet tooltip context");
    let show_cards = section.includes(Section::Layouts);

    let mut card_indices = ui.scratch.vec();
    if show_cards {
        card_indices.extend((0..24).filter(|i| {
            query.is_empty()
                || format!("project card {}", i + 1).contains(&query)
                || (i % 3 == 0 && "cinema 4k".contains(&query))
                || (i % 3 == 1 && "motion layout".contains(&query))
                || (i % 3 == 2 && "audio refresh".contains(&query))
        }));
    }

    let content_width = view.content.width().min(680.0);
    let x0 = view.content.center().x - content_width * 0.5;
    let group = RowGroup::new(&ui.theme);
    let (row_h, toggle_height, choice_height) = if style == Style::MaterialExpressive {
        let sheet = ui.theme.sheet_style();
        let target = 48.;
        let toggle = if nori_theme::MATERIAL_DESKTOP {
            sheet.control_height
        } else {
            target
        };
        (sheet.two_line_height, toggle, target)
    } else {
        (46., 28., 36.)
    };
    let appearance_h = group.extent(5, row_h);
    let controls_h = group.extent(3, row_h);
    let section_gap = 18.0;
    let prop_layout = PropertyLayout::measure(
        &ui.theme,
        "Codec (PropertyRow)",
        property_codec,
        content_width - 32.0,
        32,
    );
    let form_h = group.extent(5, row_h) - row_h + prop_layout.height;
    let expander = Expander::new(content_width, 64.0);
    let reveal = expander_reveal.progress(
        &mut ui.controls.animating,
        expander_open,
        Duration::from_millis(250),
    );
    let expander_h = expander.header_height() + (96.0 * reveal).round();

    if section == Section::Layouts && !card_indices.is_empty() {
        card_list.show_uniform(
            ui,
            view,
            scroll,
            card_indices.len(),
            64.0,
            8.0,
            0.0,
            |pos| (card_indices[pos], dark),
            |ui, pos, slot| {
                let idx = card_indices[pos];
                let card = Rect::from_xywh(x0, slot.top(), content_width, 56.0);
                draw_project_card(ui, idx, card);
            },
        );
        return;
    }

    let choices = [
        CheckButton::new("Snap", Action::CheckOne).checked(checks[0]),
        CheckButton::new("Loop", Action::CheckTwo).checked(checks[1]),
        CheckButton::new("Lock", Action::CheckDisabled)
            .checked(true)
            .disabled(true),
        CheckButton::new("Clear", Action::Radio(0))
            .radio(true)
            .checked(radio == 0),
        CheckButton::new("Balanced", Action::Radio(1))
            .radio(true)
            .checked(radio == 1),
        CheckButton::new("Tinted", Action::Radio(2))
            .radio(true)
            .checked(radio == 2),
    ];
    let columns = if content_width >= 660. {
        6
    } else if content_width >= 330. {
        3
    } else {
        1
    };
    let choices_height = choices.len().div_ceil(columns) as f32 * choice_height;
    let compact = content_width < 500.;
    let showcase_h = if compact { 112. } else { 68. };
    let button_columns = if compact { 3 } else { 5 };
    let overlay_columns = if compact { 2 } else { 5 };
    let buttons_h = 44. * 5usize.div_ceil(button_columns) as f32;
    let overlay_h = 52. + 44. * 5usize.div_ceil(overlay_columns) as f32;
    // Layout and culling use the same ranges. Offscreen controls should
    // neither submit paint commands nor keep spinner animations awake.
    let mut total_height = 0.;
    let mut layout = |show: bool, height: f32| {
        let start = total_height;
        if show {
            total_height += height + section_gap;
        }
        start..total_height
    };
    let heading = layout(true, 34. + toggle_height);
    let appearance = layout(show_appearance, appearance_h);
    let buttons = layout(show_buttons, 24.0 + showcase_h + 12.0 + buttons_h);
    let loading = layout(show_loading, 24.0 + controls_h);
    let controls = layout(
        show_controls,
        24.0 + controls_h + 14.0 + 146.0 + 14.0 + toggle_height + 12.0 + choices_height,
    );
    let grading_range = layout(
        show_grading,
        if show_grading {
            grading.height(&ui.theme, content_width)
        } else {
            0.0
        },
    );
    let forms = layout(show_forms, 24.0 + form_h + 14.0 + expander_h);
    let overlays = layout(show_overlays, 24.0 + overlay_h);
    let cards_top = total_height;
    let empty = cards_top == heading.end && card_indices.is_empty();
    if !card_indices.is_empty() {
        total_height += 28.0 + card_indices.len() as f32 * 64.0 + 20.0;
    } else if empty {
        total_height += 64.0;
    }

    scroll.set_extent(total_height, view.content.height());
    let offset = scroll.visual_offset();
    let muted_fg = ui
        .colors()
        .foreground
        .alpha_multiply(ui.colors().dim_opacity);

    let section_heading = |ui: &mut Frame<'_, Action, ResolvedTheme>, y: f32, text: &str| {
        ui.draw(
            Label::new(text)
                .font(FontId::supporting().semibold())
                .color(muted_fg),
            Rect::from_xywh(x0, y, content_width, 20.0),
        );
    };

    let viewport = view.viewport();
    view.scrolled(scroll).clip(ui, |ui, content| {
        let origin = content.top() - offset;
        let visible = |range: std::ops::Range<f32>| {
            (!range.is_empty() && origin + range.end > viewport.top()
                && origin + range.start < viewport.bottom())
                .then_some(origin + range.start)
        };
        let glass = ui.theme.glass_settings();
        if let Some(mut y) = visible(heading) {
            let header_text = format!(
                "{}  ·  {}  ·  Froster {:.0}%  ·  Reduce Transparency {}",
                status,
                if window_active { "Focused" } else { "Unfocused" },
                glass.tint * 100.0,
                if glass.reduce_transparency { "On" } else { "Off" },
            );
            Label::new(&header_text)
                .font(FontId::supporting())
                .paint_row(&ui.painter, Rect::from_xywh(x0, y, content_width, 24.0), muted_fg);
            y += 34.0;

            // Theme switcher (always visible at top)
            theme_switch(ui,Rect::from_xywh(x0, y, content_width.min(440.0), toggle_height),style);
        }

        // 1. Appearance & Platform Settings
        if let Some(y) = visible(appearance) {
            let rect = Rect::from_xywh(x0, y, content_width, appearance_h);
            group.show(
                ui,
                rect,
                &[0u8, 1, 2, 3, 4],
                |_| row_h,
                |ui, item, slot| match item {
                    0 => Switch::new("Dark Appearance", Action::DarkMode)
                        .checked(dark)
                        .show_row(ui, slot, "Switch Light / Dark across all themes"),
                    1 => Switch::new("Simulate Unfocused Window", Action::SimulateUnfocused)
                        .checked(simulate_unfocused)
                        .show_row(ui, slot, "Preview inactive window flat glass & muted controls"),
                    2 => Switch::new("Follow macOS Froster & Transparency", Action::FollowSystemGlass)
                        .checked(follow_system_glass)
                        .show_row(ui, slot, "Reads NSGlassTintAmount & Reduce Transparency"),
                    3 => {
                        let inner = inset_row(slot);
                        let label_rect = Rect::from_xywh(inner.left(), inner.top(), 170.0, inner.height());
                        let label = format!("Glass Froster ({:.0}%)", glass.tint * 100.0);
                        Label::new(&label).paint_row(&ui.painter, label_rect, ui.colors().foreground);
                        let slider = Rect::from_min_max(
                            vec2(label_rect.right() + 12.0, inner.top() + 5.0),
                            vec2(inner.right(), inner.bottom() - 5.0),
                        );
                        ui.draw(Scale::new("Glass Froster", Action::FrosterSlider, glass.tint), slider);
                    }
                    _ => Switch::new("Reduce Transparency", Action::ReduceTransparency)
                        .checked(glass.reduce_transparency)
                        .show_row(ui, slot, "Opaque frosted fallback surfaces"),
                },
            );
        }

        // 2. Buttons (Action / Glass + Standard Variants)
        if let Some(mut y) = visible(buttons) {
            section_heading(ui, y, "BUTTONS & ACTION GROUPS");
            y += 24.0;
            let showcase = Rect::from_xywh(x0, y, content_width, showcase_h);
            if style == Style::Adwaita {
                ui.painter.rect_filled(showcase, ui.colors().list_radius, ui.colors().list_surface);
            } else {
                ui.painter.linear_gradient(
                    showcase,
                    false,
                    ika::draw::Corners::Round(ui.colors().list_radius),
                    [
                        (0.0, Color::from_rgb8(0xff, 0x5f, 0x6d)),
                        (0.35, Color::from_rgb8(0xff, 0xc3, 0x71)),
                        (0.68, Color::from_rgb8(0x36, 0xd1, 0xdc)),
                        (1.0, Color::from_rgb8(0x5b, 0x86, 0xe5)),
                    ],
                );
            }
            let by = y + 16.0;
            let group_box = Rect::from_min_size(vec2(x0 + 16.0, by), WindowHeader::action_group_size(3));
            ui.action_group(group_box, |ui, r| {
                for (i, (label, icon_name)) in [
                    ("Undo", "edit-undo-symbolic"),
                    ("Redo", "edit-redo-symbolic"),
                    ("Refresh", "view-refresh-symbolic"),
                ]
                .into_iter()
                .enumerate()
                {
                    ui.draw(
                        Button::new(label, Action::GroupTool(i as u8))
                            .tooltip(label)
                            .style(ButtonStyle::ACTION)
                            .radius(r)
                            .child(Icon::new(icon_name)),
                        Rect::from_xywh(group_box.left() + i as f32 * WindowHeader::ACTION_STRIDE, by, group_box.height(), group_box.height()),
                    );
                }
            });
            let left = if compact { group_box.left() } else { group_box.right()+14. };
            let button_y = if compact { by + 44. } else { by };
            let width = (showcase.right() - left - 16.).min(340.) / 3.;
            for (index,(label,action,style)) in [
                ("Primary",Action::StandalonePrimary,ButtonStyle::ACTION_PRIMARY),
                ("Neutral",Action::StandaloneNeutral,ButtonStyle::ACTION),
                ("Delete",Action::StandaloneError,ButtonStyle::ACTION_ERROR),
            ].into_iter().enumerate() {
                ui.draw(Button::new(label,action).style(style).radius(Radius::Full),
                    Rect::from_xywh(left+width*index as f32, button_y,width-4.,36.));
            }
            y += showcase_h + 12.;

            let std_specs = [
                ("Primary", Action::StdPrimary, ButtonStyle::PRIMARY, false),
                ("Surface", Action::StdSurface, ButtonStyle::SURFACE, false),
                ("Text", Action::StdText, ButtonStyle::TEXT, false),
                ("Error", Action::StdError, ButtonStyle::ERROR, false),
                ("Disabled", Action::StdDisabled, ButtonStyle::SURFACE, true),
            ];
            let gap = 10.0;
            let btn_w = (content_width + gap) / button_columns as f32 - gap;
            for (i, (label, action, btn_style, disabled)) in std_specs.into_iter().enumerate() {
                ui.draw(
                    Button::new(label, action)
                        .style(btn_style)
                        .disabled(disabled),
                    Rect::from_xywh(x0 + (i % button_columns) as f32 * (btn_w + gap), y + (i / button_columns) as f32 * 44., btn_w, 34.0),
                );
            }
        }

        // 3. Spinners & Loading States
        if let Some(mut y) = visible(loading) {
            section_heading(ui, y, "SPINNERS & LOADING STATES");
            y += 24.0;
            let rect = Rect::from_xywh(x0, y, content_width, controls_h);
            group.show(
                ui,
                rect,
                &[0u8, 1, 2],
                |_| row_h,
                |ui, item, slot| match item {
                    0 => {
                        let inner = inset_row(slot);
                        ui.draw(
                            Label::new("Activity Indicators (Spinner)").subtitle(match style {
                                Style::MaterialExpressive => "Morphing shapes · standalone and contained",
                                Style::LiquidGlass => "8-spoke radial · 16pt, 24pt and 32pt",
                                Style::Adwaita => "Circular · 16pt, 24pt and 32pt",
                            }),
                            Rect::from_min_max(inner.min, vec2(inner.right() - 106.0, inner.max.y)),
                        );
                        let cy = inner.center().y;
                        for (dx, sz) in [(88.0, 16.0), (56.0, 24.0), (18.0, 32.0)] {
                            let bounds = Rect::from_center_size(vec2(inner.right() - dx, cy), Vec2::splat(sz));
                            let spinner = Spinner::default();
                            if sz == 32. && style == Style::MaterialExpressive {
                                ui.draw(spinner.contained(), bounds);
                            } else {
                                ui.draw(spinner, bounds);
                            }
                        }
                    }
                    1 => {
                        let inner = inset_row(slot);
                        ui.draw(
                            Label::new("Progress & Async Buttons")
                                .subtitle("Indeterminate pulse & determinate progress bar synced to slider"),
                            Rect::from_min_max(inner.min, vec2(inner.right() - 252.0, inner.max.y)),
                        );
                        let by = inner.center().y - 16.0;
                        let mut fetch = Button::new(
                            if loading_active { "Loading…" } else { "Start Load" },
                            Action::LoadingToggle,
                        )
                        .style(ButtonStyle::SURFACE);
                        if loading_active {
                            fetch = fetch.progress(Progress::Indeterminate);
                        }
                        ui.draw(fetch, Rect::from_xywh(inner.right() - 244.0, by, 116.0, 32.0));

                        let export_label = format!("Export {:.0}%", slider_main * 100.0);
                        ui.draw(
                            Button::new(&export_label, Action::ExportProgress)
                                .style(ButtonStyle::SURFACE)
                                .progress(Progress::Fraction(slider_main)),
                            Rect::from_xywh(inner.right() - 120.0, by, 120.0, 32.0),
                        );
                    }
                    _ => Switch::new("Busy Switch (Syncing Library)", Action::SwitchBusy)
                        .checked(switches[2])
                        .busy(loading_active)
                        .show_row(
                            ui,
                            slot,
                            "Inline Spinner rendered via Switch::busy(true)",
                        ),
                },
            );
        }

        // 4. Switches, Sliders, Segmented Controls, Checkboxes & Radios
        if let Some(mut y) = visible(controls) {
            section_heading(ui, y, "SWITCHES, SLIDERS & SELECTION CONTROLS");
            y += 24.0;
            let switches_rect = Rect::from_xywh(x0, y, content_width, controls_h);
            group.show(
                ui,
                switches_rect,
                &[0u8, 1, 2],
                |_| row_h,
                |ui, idx, slot| match idx {
                    0 => Switch::new("Hardware Refraction", Action::SwitchOne)
                        .checked(switches[0])
                        .show_row(
                            ui,
                            slot,
                            "Hold or drag to inspect the expanding droplet lens",
                        ),
                    1 => Switch::new("Adaptive Rim Specular", Action::SwitchTwo)
                        .checked(switches[1])
                        .show_row(ui, slot, "Starts off — click or scrub across track"),
                    _ => Switch::new("Disabled Switch", Action::SwitchDisabled)
                        .checked(true)
                        .disabled(true)
                        .show_row(ui, slot, "Read-only disabled switch state"),
                },
            );
            y += controls_h + 14.0;

            let slider_card = Rect::from_xywh(x0, y, content_width, 146.0);
            ui.painter
                .rect_filled(slider_card, ui.colors().list_radius, ui.colors().list_surface);
            let left_col_w = content_width - 96.0;
            let main_pct = format!("{:.0}%", slider_main * 100.0);
            ui.draw(
                Label::new("Standard Slider (linked to Export progress)"),
                Rect::from_xywh(x0 + 16.0, y + 10.0, left_col_w - 64.0, 22.0),
            );
            ui.draw(
                Readout {
                    text: &main_pct,
                    trailing: true,
                },
                Rect::from_xywh(x0 + left_col_w - 56.0, y + 10.0, 56.0, 22.0),
            );
            ui.draw(
                Scale::new("Standard Slider", Action::SliderMain, slider_main),
                Rect::from_xywh(x0 + 16.0, y + 32.0, left_col_w - 16.0, 36.0),
            );
            let fine_pct = format!("{:.0}%", slider_fine * 100.0);
            ui.draw(
                Label::new("Secondary Slider"),
                Rect::from_xywh(x0 + 16.0, y + 76.0, left_col_w - 64.0, 22.0),
            );
            ui.draw(
                Readout {
                    text: &fine_pct,
                    trailing: true,
                },
                Rect::from_xywh(x0 + left_col_w - 56.0, y + 76.0, 56.0, 22.0),
            );
            ui.draw(
                Scale::new("Secondary Slider", Action::SliderFine, slider_fine),
                Rect::from_xywh(x0 + 16.0, y + 98.0, left_col_w - 16.0, 36.0),
            );
            ui.draw(
                Scale::new("Vertical Slider", Action::SliderVertical, slider_vertical)
                    .axis(Axis::Vertical),
                Rect::from_xywh(x0 + content_width - 56.0, y + 14.0, 40.0, 118.0),
            );
            y += 146.0 + 14.0;

            ui.draw(
                ToggleGroup::new(
                    [
                        (
                            Button::new("Timeline", Action::Segment(0)),
                            Icon::new("video-x-generic-symbolic"),
                        ),
                        (
                            Button::new("Inspector", Action::Segment(1)),
                            Icon::new("document-properties-symbolic"),
                        ),
                        (
                            Button::new("Scopes", Action::Segment(2)),
                            Icon::new("sliders-symbolic"),
                        ),
                        (
                            Button::new("Audio", Action::Segment(3)),
                            Icon::new("audio-x-generic-symbolic"),
                        ),
                    ]
                    .into_iter(),
                    segment,
                )
                .tabs(),
                Rect::from_xywh(x0, y, content_width.min(460.0), toggle_height),
            );
            y += toggle_height + 12.;

            let width = content_width / columns as f32;
            for (i, choice) in choices.into_iter().enumerate() {
                let x = x0 + (i % columns) as f32 * width;
                let top = y + (i / columns) as f32 * choice_height;
                ui.draw(choice.labeled(), Rect::from_xywh(x, top, width, choice_height));
            }
        }

        // 5. Form Rows, Inputs & Expander
        // Color Grading Component
        if let Some(y) = visible(grading_range) {
            grading.draw(ui, x0, y, content_width);
        }

        // Keep an active editor mounted when scrolling takes it off screen.
        let editing = show_forms && matches!(ui.controls.focused(), Some(Action::ProjectInput | Action::PropertyName));
        if let Some(mut y) = editing.then_some(origin + forms.start).or_else(|| visible(forms)) {
            section_heading(ui, y, "FORM ROWS, TEXT INPUTS & EXPANDER");
            y += 24.0;
            let spin_str = format!("{} pt", spin_value);
            let combo_val = COMBO_OPTIONS[combo_index];
            let preset_val = SEARCH_PRESETS[preset_index];
            let form_rect = Rect::from_xywh(x0, y, content_width, form_h);
            group.show(
                ui,
                form_rect,
                &[0u8, 1, 2, 3, 4],
                |&idx| if idx == 4 { prop_layout.height } else { row_h },
                |ui, item, slot| match item {
                    0 => ui.draw(
                        SpinRow {
                            title: "Stepper Control (SpinRow)",
                            subtitle: "Increment / decrement numeric value",
                            value: &spin_str,
                            draft: None,
                            edit: Action::SpinEdit,
                            steps: [
                                (Action::SpinDec, "Decrease", spin_value > 8),
                                (Action::SpinInc, "Increase", spin_value < 96),
                            ],
                            disabled: false,
                        },
                        slot,
                    ),
                    1 => ui.draw(ComboRow::new("Color Scheme (ComboRow)", combo_val, Action::Combo), slot),
                    2 => ui.draw(
                        ValueRow::new(
                            "Export Preset (ValueRow)",
                            preset_val,
                            Action::ValueRowClick,
                            Icon::new("pan-end-symbolic"),
                        )
                        .subtitle("Click to open searchable preset dropdown")
                        .prefix(Icon::new("video-x-generic-symbolic")),
                        slot,
                    ),
                    3 => {
                        let inner = inset_row(slot);
                        ui.draw(
                            Label::new("Project Title (TextField)"),
                            Rect::from_xywh(inner.left(), inner.top(), 200.0, inner.height()),
                        );
                        TextField::new(project_name)
                            .placeholder("Enter project title")
                            .show(
                                ui,
                                Rect::from_min_max(
                                    vec2(inner.left() + 210.0, inner.top() + 6.0),
                                    vec2(inner.right(), inner.bottom() - 6.0),
                                ),
                                Action::ProjectInput,
                                "Project Title",
                                Role::TextInput,
                            );
                    }
                    _ => ui.draw(
                        PropertyRow {
                            label: "Codec (PropertyRow)",
                            value: property_codec,
                            select: Action::PropertyName,
                            layout: prop_layout,
                        },
                        inset_row(slot),
                    ),
                },
            );
            y += form_h + 14.0;

            let exp_rect = Rect::from_xywh(x0, y, content_width, expander_h);
            expander.show(
                ui,
                exp_rect,
                Button::new("Advanced Optics (Expander)", Action::ExpanderToggle),
                expander_open,
                |ui, suffix| {
                    ui.draw(
                        Button::new("Reset", Action::ExpanderReset).style(ButtonStyle::TEXT),
                        suffix,
                    );
                },
                |ui, body| {
                    Switch::new("Enable Chromatic Dispersion", Action::ExpanderSwitch)
                        .checked(expander_switch)
                        .show_row(
                            ui,
                            Rect::from_xywh(body.left(), body.top(), body.width(), 42.0),
                            "Nested control inside collapsible Expander card",
                        );
                    ui.draw(
                        Scale::new("Dispersion Strength", Action::ExpanderSlider, expander_slider),
                        Rect::from_xywh(body.left() + 4.0, body.top() + 46.0, body.width() - 8.0, 38.0),
                    );
                },
            );
        }

        // 6. Overlays, Popups, Dropdowns & Modals
        if let Some(mut y) = visible(overlays) {
            section_heading(ui, y, "POPUPS, DROPDOWNS & MODALS");
            y += 24.0;
            let card = Rect::from_xywh(x0, y, content_width, overlay_h);
            ui.painter
                .rect_filled(card, ui.colors().list_radius, ui.colors().list_surface);
            Label::new("Click any button to launch live Nori overlays (Esc or click outside to dismiss; hover buttons for Tooltips)")
                .font(FontId::supporting())
                .paint_row(
                    &ui.painter,
                    Rect::from_xywh(x0 + 16.0, y + 10.0, content_width - 32.0, 22.0),
                    muted_fg,
                );
            let triggers = [
                ("Popup Menu", Action::OverlayPopupMenu, ButtonStyle::SURFACE, "open-menu-symbolic"),
                (
                    "Search Dropdown",
                    Action::OpenSearchDropdown,
                    ButtonStyle::SURFACE,
                    "system-search-symbolic",
                ),
                ("Alert Dialog", Action::OpenAlert, ButtonStyle::PRIMARY, "dialog-information-symbolic"),
                (
                    "Destructive",
                    Action::OpenDestructiveAlert,
                    ButtonStyle::ERROR,
                    "dialog-warning-symbolic",
                ),
                ("Modal Sheet", Action::OpenSheet, ButtonStyle::SURFACE, "layers-symbolic"),
            ];
            let gap = 8.0;
            let bw = (content_width - 32. + gap) / overlay_columns as f32 - gap;
            for (i, (label, action, btn_style, icon_name)) in triggers.into_iter().enumerate() {
                ui.draw(
                    Button::new(label, action)
                        .tooltip(label)
                        .style(btn_style)
                        .leading(Icon::new(icon_name)),
                    Rect::from_xywh(x0 + 16.0 + (i % overlay_columns) as f32 * (bw + gap), y + 44. * (1+i/overlay_columns) as f32, bw, 36.0),
                );
            }
        }

        // 7. Virtualized RecycledList Cards
        let y = origin + cards_top;
        if !card_indices.is_empty() && y < viewport.bottom() {
            section_heading(ui, y, "Virtualized Project Cards (RecycledList · click ⋮ for Context Menu · pull down at top to refresh)");
            let list_top = y + 28.0;
            let row_stride = 64.0;

            for (pos, &idx) in card_indices.iter().enumerate() {
                let cy = list_top + pos as f32 * row_stride;
                if cy + 56.0 <= viewport.top() || cy >= viewport.bottom() {
                    continue;
                }
                draw_project_card(ui, idx, Rect::from_xywh(x0, cy, content_width, 56.0));
            }
        } else if empty {
            Label::new("No matching components or cards")
                .paint_row(&ui.painter, Rect::from_xywh(x0, y + 12.0, content_width, 32.0), muted_fg);
        }
    });
}

pub(crate) enum HostEvent {
    #[cfg(target_os = "android")]
    Frame {
        insets: [i32; 4],
        ime_bottom: i32,
        scheduled: bool,
        keyboard_closed: bool,
    },
    #[cfg(target_os = "android")]
    Back,
    #[cfg(target_os = "android")]
    Preview(Option<nori_components::BackPreview>),
    #[cfg(target_os = "android")]
    ThemeChanged,
}

struct App {
    #[cfg(target_os = "android")]
    ime: bool,
    touch: touch::Input,
    #[cfg(target_os = "android")]
    bars_dark: Option<bool>,
    keyboard_bottom: i32,
    #[cfg(target_os = "android")]
    frame_pending: std::cell::Cell<bool>,
    host: Option<WindowHost>,
    gpu: Option<Gpu>,
    state: DemoState,
    last_cursor: CursorIcon,
    modifiers: ModifiersState,
    occluded: bool,
    redraw_deadline: Option<Instant>,
}

impl App {
    fn request_redraw(&self) {
        if let Some(host) = &self.host {
            #[cfg(target_os = "android")]
            if !self.occluded && !self.frame_pending.replace(true) {
                nori_sys::android::request_frame();
            }
            #[cfg(not(target_os = "android"))]
            host.native().request_redraw();
            #[cfg(target_os = "android")]
            let _ = host;
        }
    }

    fn update_cursor(&mut self) {
        let Some(host) = &self.host else { return };
        let cursor = if self.state.resize.is_some() {
            CursorIcon::ColResize
        } else if let Some(point) = self.state.pointer.position {
            if self.state.divider_at(point).is_some() {
                CursorIcon::ColResize
            } else if self
                .state
                .controls
                .targets()
                .iter()
                .rev()
                .find(|t| t.bounds.contains(point))
                .is_some_and(|t| {
                    #[cfg(feature = "lsp")]
                    if t.action == Action::Code {
                        return self.state.code.field.text_cursor(point);
                    }
                    matches!(
                        t.role,
                        Role::TextInput
                            | Role::SearchInput
                            | Role::MultilineTextInput
                            | Role::PasswordInput
                    )
                })
            {
                CursorIcon::Text
            } else {
                CursorIcon::Default
            }
        } else {
            CursorIcon::Default
        };
        if self.last_cursor != cursor {
            self.last_cursor = cursor;
            host.native().set_cursor(cursor);
        }
    }

    fn motion(&mut self, point: Vec2, touch: bool) {
        #[cfg(feature = "lsp")]
        if self
            .state
            .pointer
            .position
            .and_then(|p| self.state.controls.hit(p))
            == Some(Action::Code)
            && self.state.controls.hit(point) != Some(Action::Code)
            && self.state.controls.captured() != Some(Action::Code)
        {
            self.state
                .code
                .field
                .editor
                .pointer_event(nori_input::PointerEvent::Leave);
        }
        self.state.pointer.position = Some(point);
        if let Some(resize) = &self.state.resize {
            match resize {
                Resize::Example(drag) => self.state.settings.drag(drag, point),
                Resize::Sidebar(offset) => {
                    let width = point.x - offset;
                    if self.state.settings_visible() {
                        self.state.settings.sidebar_width = Some(width);
                    } else {
                        self.state.sidebar_width = width.clamp(SIDEBAR_MIN, SIDEBAR_MIN * 2.);
                    }
                }
            }
            self.request_redraw();
            return;
        }
        if let Some(list) = self.state.dragged_scrollbar() {
            list.drag(point);
            self.request_redraw();
            return;
        }
        self.state.controls.motion(point, touch);
        #[cfg(feature = "lsp")]
        if self.state.controls.captured() == Some(Action::Code)
            || (!self.state.pointer.pressed && self.state.controls.hit(point) == Some(Action::Code))
        {
            self.code_pointer(point, nori_input::TouchPhase::Move);
        }
        if let Some(dropdown) = &mut self.state.dropdown {
            let hovered = self.state.controls.hit(point).and_then(|a| match a {
                Action::DropdownPick(idx) => Some(idx),
                _ => None,
            });
            dropdown.state.pointer_moved(hovered);
        }
        if self.state.pointer.pressed
            && let Some(action) = self.state.controls.captured()
        {
            if let Some(entry) = self.state.text_entry_mut(action)
                && let Some(geom) = entry.geometry()
            {
                entry.drag(
                    geom.content,
                    geom.transform.inverse().transform_point2(point),
                );
            } else if let Action::Grading(inner) = action
                && self
                    .state
                    .grading
                    .drag(inner, point, self.modifiers.shift_key())
            {
            } else if let Some(value) =
                self.state
                    .controls
                    .drag_slider(point, self.modifiers.shift_key(), 0.1)
            {
                self.state.apply_slider(action, value);
            }
        }
        self.update_cursor();
        self.request_redraw();
    }

    fn button(&mut self, pressed: bool) {
        if !pressed && self.state.pointer.position.is_none() {
            self.state.cancel_pointer();
            self.request_redraw();
            return;
        }
        self.state.pointer.pressed = pressed;
        if !pressed && self.state.resize.take().is_some() {
            self.request_redraw();
            return;
        }
        if !pressed && let Some(list) = self.state.dragged_scrollbar() {
            list.end_drag();
            self.request_redraw();
            return;
        }
        if let Some(point) = self.state.pointer.position {
            if pressed
                && self.state.compact
                && self.state.dropdown.is_none()
                && !self.state.modal.is_active()
                && self
                    .state
                    .sidebar_bounds
                    .is_some_and(|bounds| !bounds.contains(point))
            {
                self.state.sidebar_open = false;
                self.request_redraw();
                return;
            }
            if pressed && let Some(resize) = self.state.divider_at(point) {
                self.state.resize = Some(resize);
                self.request_redraw();
                return;
            }
            // An attached sheet consumes clicks on its parent without dismissing.
            if pressed
                && let Some(dropdown) = &self.state.dropdown
                && dropdown.state.bounds.is_some_and(|b| !b.contains(point))
            {
                self.state.close_dropdown();
                self.request_redraw();
                return;
            }
            if pressed && !self.state.controls.sheet_visible && self.state.modal.dismiss_at(point) {
                self.request_redraw();
                return;
            }
            if pressed && self.state.begin_scrollbar_drag(point) {
                self.request_redraw();
                return;
            }
            let event = if pressed {
                ControlEvent::Press(point)
            } else {
                ControlEvent::Release(point)
            };
            #[cfg(feature = "lsp")]
            let end_code = !pressed && self.state.controls.captured() == Some(Action::Code);
            let dispatch = self.state.controls.dispatch(event);
            #[cfg(feature = "lsp")]
            if end_code || (pressed && self.state.controls.captured() == Some(Action::Code)) {
                self.state.controls.focus(Some(Action::Code));
                self.code_pointer(
                    point,
                    if pressed {
                        nori_input::TouchPhase::Begin
                    } else {
                        nori_input::TouchPhase::End
                    },
                );
            }
            if pressed && let Some(action) = self.state.controls.captured() {
                if let Some(entry) = self.state.text_entry_mut(action) {
                    if let Some(geom) = entry.geometry() {
                        let local = geom.transform.inverse().transform_point2(point);
                        entry.press(geom.content, local, 1, self.modifiers.shift_key());
                    }
                    self.state.controls.focus(Some(action));
                } else if let Action::Grading(inner) = action
                    && self
                        .state
                        .grading
                        .press(inner, point, self.modifiers.shift_key())
                {
                } else if let Some(value) =
                    self.state
                        .controls
                        .drag_slider(point, self.modifiers.shift_key(), 0.1)
                {
                    self.state.apply_slider(action, value);
                }
            } else if !pressed {
                self.state.grading.release();
                if let Some(entry) = self.state.active_text_entry() {
                    entry.release();
                }
            }
            self.handle_dispatch(dispatch);
        }
    }

    fn handle_dispatch(&mut self, dispatch: Dispatch<Action>) {
        match dispatch {
            Dispatch::Activate(action) => {
                self.state.activate(action);
                self.request_redraw();
            }
            Dispatch::Handled => self.request_redraw(),
            Dispatch::Ignored => {}
        }
    }
}

impl ApplicationHandler<HostEvent> for App {
    #[cfg(target_os = "android")]
    fn user_event(&mut self, _: &ActiveEventLoop, event: HostEvent) {
        match event {
            HostEvent::Frame {
                insets,
                ime_bottom,
                scheduled,
                keyboard_closed,
            } => {
                self.keyboard_bottom = ime_bottom;
                if scheduled {
                    self.frame_pending.set(false);
                    // Input cancellation may have armed a frame before the
                    // system took over. Back progress now owns the frame clock.
                    if self.state.navigation.previewing() {
                        return;
                    }
                }
                if keyboard_closed && self.ime {
                    self.ime = false;
                    self.state.controls.focus(None);
                }
                if let Some(host) = &self.host {
                    host.set_safe_insets(insets.map(|v| v as f32));
                }
            }
            HostEvent::ThemeChanged => {
                self.state.navigation = Default::default();
                self.state.reload_preferences();
            }
            HostEvent::Preview(Some(back)) => {
                if self.state.sheet_swipe().is_none() {
                    let state = &mut self.state;
                    if self.ime
                        || state.active_text_entry().is_some()
                        || state.modal.is_active()
                        || state.dropdown.is_some()
                        || (state.compact && state.sidebar_open)
                        || state.section == Section::All
                        || state.style != Style::MaterialExpressive
                    {
                        return;
                    }
                    let detail = state.settings_visible() && state.settings.page.is_some();
                    let motion = if detail {
                        MaterialNavigation::Backward
                    } else {
                        MaterialNavigation::FadeThrough
                    };
                    state.navigation.preview(back, motion, || {
                        let (page, offset) =
                            state.settings.history.last().copied().unwrap_or_default();
                        let mut scroll = VirtualList::default();
                        scroll.offset = offset;
                        PreviousPage {
                            section: if detail {
                                Section::Settings
                            } else {
                                Section::All
                            },
                            page,
                            scroll,
                            search: None,
                        }
                    });
                } else {
                    self.state.preview = nori::animation::Transition::new(back.progress.into());
                }
            }
            HostEvent::Preview(None) => {
                self.state.navigation.cancel_preview();
                self.state.preview.advance(
                    Instant::now(),
                    0.,
                    self.state.style.sheet_style().navigation,
                );
            }
            HostEvent::Back => {
                if self.state.active_text_entry().is_some() {
                    self.state.controls.focus(None);
                } else if !self.state.close_dropdown() && !self.state.modal.close() {
                    if self.state.compact && self.state.sidebar_open {
                        self.state.sidebar_open = false;
                    } else if self.state.settings_visible() {
                        let action = self.state.settings.back_action(
                            self.state.settings.page,
                            self.state.sidebar_bounds.is_some(),
                        );
                        self.state.activate(action);
                    } else if self.state.section != Section::All {
                        self.state.activate(Action::SelectSection(Section::All));
                    } else {
                        nori_sys::android::call("close", "").expect("close demo");
                        return;
                    }
                }
                self.state.navigation.cancel_preview();
            }
        }
        // BackProgressAnimator and WindowInsetsAnimation already run in
        // Choreographer. Reposting here defers every other gesture sample.
        if matches!(event, HostEvent::Preview(_) | HostEvent::Frame { .. }) {
            if !self.occluded
                && let Some(host) = &self.host
            {
                host.native().request_redraw();
            }
        } else {
            self.request_redraw();
        }
    }

    #[cfg(target_os = "android")]
    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        self.redraw_deadline = None;
        event_loop.set_control_flow(ControlFlow::Wait);
        self.occluded = true;
        self.gpu = None;
        self.frame_pending.set(false);
        self.state.navigation = Default::default();
        self.cancel_touch();
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.occluded = false;
        if let Some(host) = &self.host {
            if self.gpu.is_none() {
                self.gpu = Some(Gpu::new(host.surface_handle()).expect("resume demo surface"));
            }
            self.request_redraw();
            return;
        }
        let mut host = WindowBuilder::new("Nori Component & Layout Showcase")
            .size([980, 780])
            .minimum_size([360, 460])
            .client_decorations(ResizeBorder::new(12.0).corner_extent(24.0))
            .build(event_loop)
            .expect("create demo window");
        let gpu = Gpu::new(host.surface_handle()).expect("initialize wgpu surface");
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::spawn(gpu.renderer.prepare_layer_pipeline());
        host.show(false);
        self.host = Some(host);
        self.gpu = Some(gpu);
        self.request_redraw();
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        if let Some(host) = &self.host {
            host.process_event(&event);
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::Focused(focused) => {
                self.state.window_active = focused;
                if !focused {
                    self.cancel_touch();
                }
                self.request_redraw();
            }
            WindowEvent::Resized(_)
            | WindowEvent::ScaleFactorChanged { .. }
            | WindowEvent::ThemeChanged(_) => {
                self.state.navigation = Default::default();
                self.request_redraw();
            }
            WindowEvent::Touch(touch) => {
                let Some(host) = &self.host else { return };
                self.touch(host.touch_change(touch));
            }
            WindowEvent::CursorMoved { position, .. } => {
                let Some(host) = &self.host else { return };
                let point = host.content_position(position);
                self.motion(point, false);
            }
            WindowEvent::CursorLeft { .. } => {
                #[cfg(feature = "lsp")]
                if self.state.section == Section::Code {
                    self.state
                        .code
                        .field
                        .editor
                        .pointer_event(nori_input::PointerEvent::Leave);
                }
                self.state.pointer.position = None;
                self.update_cursor();
                self.request_redraw();
            }
            #[cfg(feature = "lsp")]
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button,
                ..
            } if (button == MouseButton::Right
                || (cfg!(target_os = "macos")
                    && button == MouseButton::Left
                    && self.modifiers.control_key()))
                && self
                    .state
                    .pointer
                    .position
                    .is_some_and(|point| self.state.code_context(Some(point), false)) =>
            {
                self.request_redraw();
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let pressed = state == ElementState::Pressed;
                self.button(pressed);
            }
            WindowEvent::MouseWheel { delta, phase, .. } => {
                let scale = self
                    .host
                    .as_ref()
                    .map_or(1.0, |h| h.native().scale_factor());
                match delta {
                    MouseScrollDelta::PixelDelta(pixels) => {
                        let logical = pixels.to_logical::<f32>(scale);
                        let delta = -vec2(logical.x, logical.y);
                        for event in nori_winit::scroll_events(
                            &mut self.state.scroll_session,
                            nori_winit::touch_phase(phase),
                        ) {
                            let motion =
                                if matches!(event, nori::input::scroll::ScrollEvent::Delta(_)) {
                                    delta
                                } else {
                                    Vec2::ZERO
                                };
                            self.state.scroll_event(event, motion);
                        }
                    }
                    MouseScrollDelta::LineDelta(x, y) => {
                        if let Some(end) = self.state.scroll_session.cancel() {
                            self.state.scroll_event(end, Vec2::ZERO);
                        }
                        self.state.scroll_event(
                            nori::input::scroll::ScrollEvent::Delta(ScrollInput::Wheel),
                            -vec2(x, y) * 40.,
                        );
                    }
                }
                self.request_redraw();
            }
            #[cfg(feature = "lsp")]
            WindowEvent::Ime(event)
                if self.state.dropdown.is_none()
                    && self.state.controls.focused() == Some(Action::Code) =>
            {
                self.code_ime(event)
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let focused = self.state.controls.focused();
                #[cfg(feature = "lsp")]
                if self.state.dropdown.is_none() && focused == Some(Action::Code) {
                    if (matches!(event.logical_key, Key::Named(NamedKey::ContextMenu))
                        || (self.modifiers.shift_key()
                            && matches!(event.logical_key, Key::Named(NamedKey::F10))))
                        && self.state.code_context(None, false)
                    {
                        self.request_redraw();
                        return;
                    }
                    if self.code_key(&event) {
                        return;
                    }
                }
                let glass_search =
                    focused == Some(Action::Search) && self.state.style == Style::LiquidGlass;
                if matches!(event.logical_key, Key::Named(NamedKey::Escape)) {
                    if self.state.close_dropdown() {
                        self.request_redraw();
                        return;
                    }
                    if self.state.modal.is_open() {
                        let dispatch = self
                            .state
                            .controls
                            .dispatch(ControlEvent::Activate(Action::CloseOverlay));
                        if matches!(dispatch, Dispatch::Ignored) {
                            self.state.modal.close();
                            self.request_redraw();
                        } else {
                            self.handle_dispatch(dispatch);
                        }
                        return;
                    }
                    if glass_search && !self.state.search.text().is_empty() {
                        self.state.activate(Action::ClearSearch);
                    }
                    self.state.controls.focus(None);
                    self.request_redraw();
                    return;
                }
                if let Some(dropdown) = &mut self.state.dropdown {
                    let nav_key = match &event.logical_key {
                        Key::Named(NamedKey::ArrowDown) => Some(DropdownKey::Next),
                        Key::Named(NamedKey::ArrowUp) => Some(DropdownKey::Previous),
                        Key::Named(NamedKey::PageDown) => Some(DropdownKey::PageDown),
                        Key::Named(NamedKey::PageUp) => Some(DropdownKey::PageUp),
                        #[cfg(feature = "lsp")]
                        Key::Character(text)
                            if matches!(dropdown.kind, DropdownKind::CodeMenu(_)) =>
                        {
                            Some(DropdownKey::Prefix(text.as_str()))
                        }
                        Key::Named(NamedKey::Home) => Some(DropdownKey::First),
                        Key::Named(NamedKey::End) => Some(DropdownKey::Last),
                        Key::Named(NamedKey::Enter)
                            if focused != Some(Action::DropdownClearSearch) =>
                        {
                            Some(DropdownKey::Activate)
                        }
                        _ => None,
                    };
                    if let Some(key) = nav_key {
                        let count = dropdown.filtered.len();
                        let picked = dropdown.state.navigate(key, count, None, |_i| {
                            #[cfg(feature = "lsp")]
                            if matches!(dropdown.kind, DropdownKind::CodeMenu(_)) {
                                let item = &self.state.code.menu[_i];
                                return item.enabled.then_some(item.label);
                            }
                            Some("item")
                        });
                        if let Some(idx) = picked {
                            self.state.activate(Action::DropdownPick(idx));
                        }
                        self.request_redraw();
                        return;
                    }
                    #[cfg(feature = "lsp")]
                    if matches!(dropdown.kind, DropdownKind::CodeMenu(_)) {
                        return;
                    }
                }
                let shift = self.modifiers.shift_key();
                let primary = if cfg!(target_os = "macos") {
                    self.modifiers.super_key()
                } else {
                    self.modifiers.control_key() && !self.modifiers.alt_key()
                };
                if primary
                    && matches!(&event.logical_key, Key::Character(k) if k.eq_ignore_ascii_case("f"))
                    && !self.state.modal.is_active()
                    && self.state.dropdown.is_none()
                    && self
                        .state
                        .controls
                        .targets()
                        .iter()
                        .any(|t| t.action == Action::Search)
                {
                    self.state.controls.focus(Some(Action::Search));
                    self.state.search.select_all();
                    self.request_redraw();
                    return;
                }
                if matches!(event.logical_key, Key::Named(NamedKey::Tab)) {
                    let controls = &mut self.state.controls;
                    controls.dispatch(ControlEvent::FocusNext { reverse: shift });
                    if let Some(target) = controls
                        .targets()
                        .iter()
                        .find(|t| Some(t.action) == controls.focused())
                        && target.reveal_y != 0.
                    {
                        let list = if let Some(dropdown) = &mut self.state.dropdown {
                            &mut dropdown.state.list
                        } else if self.state.modal.is_active() {
                            &mut self.state.sheet_scroll
                        } else if matches!(
                            target.action,
                            Action::SelectSection(_) | Action::Category(_)
                        ) {
                            &mut self.state.sidebar_scroll
                        } else {
                            &mut self.state.scroll
                        };
                        list.set_offset(list.offset() + target.reveal_y);
                    }
                    self.request_redraw();
                    return;
                }
                if let Some(action) = focused
                    && let Some(entry) = self.state.text_entry_mut(action)
                {
                    let mut edited = false;
                    match &event.logical_key {
                        Key::Character(key) if primary => match key.to_ascii_lowercase().as_str() {
                            "a" => entry.select_all(),
                            "z" | "y" => {
                                entry.undo(shift || key.eq_ignore_ascii_case("y"));
                                edited = true;
                            }
                            _ => {}
                        },
                        Key::Named(NamedKey::Backspace) => {
                            entry.delete(true, false);
                            edited = true;
                        }
                        Key::Named(NamedKey::Delete) => {
                            entry.delete(false, false);
                            edited = true;
                        }
                        Key::Named(NamedKey::ArrowLeft) => {
                            entry.move_cursor(Movement::Character(-1), shift);
                        }
                        Key::Named(NamedKey::ArrowRight) => {
                            entry.move_cursor(Movement::Character(1), shift);
                        }
                        Key::Named(NamedKey::Home) => {
                            entry.move_cursor(Movement::LineEnd(-1), shift);
                        }
                        Key::Named(NamedKey::End) => {
                            entry.move_cursor(Movement::LineEnd(1), shift);
                        }
                        Key::Named(NamedKey::Enter) => {
                            if glass_search {
                                entry.select_all();
                            } else if action == Action::AlertInput {
                                let dispatch = self
                                    .state
                                    .controls
                                    .dispatch(ControlEvent::Activate(Action::AlertConfirm));
                                self.handle_dispatch(dispatch);
                                return;
                            } else {
                                self.state.controls.focus(None);
                            }
                            self.request_redraw();
                            return;
                        }
                        _ => {
                            if let Some(text) = &event.text {
                                let printable: String =
                                    text.chars().filter(|c| !c.is_control()).collect();
                                if !printable.is_empty() {
                                    entry.insert(&printable);
                                    edited = true;
                                }
                            }
                        }
                    }
                    if edited {
                        self.state.text_changed(action);
                    }
                    self.request_redraw();
                } else if self.state.dropdown.is_none()
                    && let Some(Action::Grading(inner)) = focused
                    && matches!(
                        event.logical_key,
                        Key::Named(
                            NamedKey::ArrowLeft
                                | NamedKey::ArrowRight
                                | NamedKey::ArrowUp
                                | NamedKey::ArrowDown
                                | NamedKey::Backspace
                                | NamedKey::Delete
                        )
                    )
                {
                    let changed = match event.logical_key {
                        Key::Named(NamedKey::ArrowLeft) => {
                            self.state.grading.arrow_key(inner, -1.0, 0.0, shift)
                        }
                        Key::Named(NamedKey::ArrowRight) => {
                            self.state.grading.arrow_key(inner, 1.0, 0.0, shift)
                        }
                        Key::Named(NamedKey::ArrowUp) => {
                            self.state.grading.arrow_key(inner, 0.0, -1.0, shift)
                        }
                        Key::Named(NamedKey::ArrowDown) => {
                            self.state.grading.arrow_key(inner, 0.0, 1.0, shift)
                        }
                        Key::Named(NamedKey::Backspace | NamedKey::Delete) => {
                            self.state.grading.reset_focused(inner)
                        }
                        _ => false,
                    };
                    if changed {
                        self.request_redraw();
                        return;
                    }
                    if matches!(
                        event.logical_key,
                        Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight)
                    ) {
                        let reverse = matches!(event.logical_key, Key::Named(NamedKey::ArrowLeft));
                        let dispatch = self
                            .state
                            .controls
                            .dispatch(ControlEvent::GroupNext { reverse });
                        self.handle_dispatch(dispatch);
                    }
                } else if self.state.dropdown.is_none()
                    && matches!(
                        event.logical_key,
                        Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight)
                    )
                {
                    let reverse = matches!(event.logical_key, Key::Named(NamedKey::ArrowLeft));
                    let dispatch = self
                        .state
                        .controls
                        .dispatch(ControlEvent::GroupNext { reverse });
                    self.handle_dispatch(dispatch);
                } else if let Some(action) = focused
                    && matches!(
                        event.logical_key,
                        Key::Named(NamedKey::Space | NamedKey::Enter)
                    )
                    && !event.repeat
                {
                    let dispatch = self.state.controls.dispatch(ControlEvent::Activate(action));
                    self.handle_dispatch(dispatch);
                } else if focused.is_none()
                    && matches!(event.logical_key, Key::Named(NamedKey::Space))
                {
                    self.state.activate(Action::PlayPause);
                    self.request_redraw();
                }
            }
            WindowEvent::Occluded(occluded) => {
                self.occluded = occluded;
                if !occluded {
                    self.request_redraw();
                } else {
                    self.redraw_deadline = None;
                    event_loop.set_control_flow(ControlFlow::Wait);
                }
            }
            WindowEvent::RedrawRequested => {
                if self.occluded {
                    self.redraw_deadline = None;
                    event_loop.set_control_flow(ControlFlow::Wait);
                    return;
                }
                self.advance_touch();
                #[cfg(feature = "lsp")]
                self.code_frame();
                // Android batches moves in Choreographer's input phase. Keep the
                // animation callback armed for the first move after down, too.
                // Consume the flag once so a stationary finger can sleep.
                if std::mem::take(&mut self.touch.sampled) || self.touch.scroll.animating() {
                    self.request_redraw();
                }
                let Some(host) = &self.host else {
                    return;
                };
                let physical = host.native().inner_size();
                if physical.width == 0 || physical.height == 0 {
                    return;
                }
                let scale = host.native().scale_factor() as f32;
                let size =
                    host.content_size(vec2(physical.width as f32, physical.height as f32) / scale);
                let area = nori_components::SafeArea::new(size, host.safe_insets())
                    .with_keyboard(self.keyboard_bottom as f32 / scale);
                self.state.controls.safe_area = area;
                let logical = area.size();
                if logical.min_element() <= 0. {
                    return;
                }
                let caption_inset = host
                    .native_caption_insets()
                    .map_or(0.0, |(leading, _)| leading);
                self.state.window_active = host.active();
                if self.state.follow_system_glass {
                    self.state.glass = system_glass_settings();
                }

                let size = [physical.width, physical.height];
                let Some(gpu) = &mut self.gpu else { return };
                if self.state.controls.animating || self.state.controls.captured().is_some() {
                    gpu.presenter.begin_frame(size);
                }
                let canvas = Canvas::new(size);
                canvas.save();
                canvas.translate(host.content_origin() * scale);
                canvas.transform(Affine2::from_scale(Vec2::splat(scale)));
                let clear = self
                    .state
                    .draw(&canvas, logical, caption_inset, gpu.renderer.format());
                #[cfg(feature = "lsp")]
                self.state.code.position_ime(host);
                #[cfg(target_os = "macos")]
                host.set_sheet_visible(self.state.controls.sheet_visible);
                canvas.restore();

                // Arm the next vsync before GPU submission can block on the swapchain.
                let animate = self.state.controls.animating || self.touch.scroll.animating();
                if animate {
                    self.request_redraw();
                }
                let Some(gpu) = &mut self.gpu else { return };
                let presented = gpu
                    .presenter
                    .present_with(&mut gpu.renderer, &canvas, clear, || {})
                    .expect("present Nori demo");

                if !presented {
                    self.request_redraw();
                }
                if !presented || animate {
                    self.redraw_deadline = None;
                    event_loop.set_control_flow(ControlFlow::Wait);
                } else if let Some(deadline) = self
                    .state
                    .controls
                    .next_redraw()
                    .into_iter()
                    .chain(self.touch.scroll.tap_deadline())
                    .min()
                {
                    self.redraw_deadline = Some(deadline);
                    event_loop.set_control_flow(ControlFlow::WaitUntil(deadline));
                } else {
                    self.redraw_deadline = None;
                    event_loop.set_control_flow(ControlFlow::Wait);
                }
                #[cfg(target_os = "android")]
                {
                    if self.bars_dark != Some(self.state.dark) {
                        self.bars_dark = Some(self.state.dark);
                        nori_sys::android::call(
                            "systemBars",
                            if self.state.dark { "dark" } else { "light" },
                        )
                        .expect("system bar appearance");
                    }
                    let ime = self.state.active_text_entry().is_some();
                    if self.ime != ime {
                        self.ime = ime;
                        nori_sys::android::call("ime", if ime { "show" } else { "hide" })
                            .expect("update Android keyboard");
                    }
                }
                self.update_cursor();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if !self.occluded
            && let Some(deadline) = self.redraw_deadline
            && Instant::now() >= deadline
        {
            self.redraw_deadline = None;
            event_loop.set_control_flow(ControlFlow::Wait);
            self.request_redraw();
        }
    }
}

#[cfg(not(target_os = "android"))]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut state = DemoState {
        dark: args.iter().any(|a| a == "--dark"),
        simulate_unfocused: args.iter().any(|a| a == "--unfocused"),
        ..Default::default()
    };
    if let Some(i) = args.iter().position(|a| a == "--style")
        && let Some(name) = args.get(i + 1)
    {
        state.style = match name.as_str() {
            "adwaita" => Style::Adwaita,
            "material" => Style::MaterialExpressive,
            _ => Style::LiquidGlass,
        };
    }
    if let Some(i) = args.iter().position(|a| a == "--section")
        && let Some(name) = args.get(i + 1)
    {
        state.section = match name.as_str() {
            #[cfg(feature = "lsp")]
            "code" => Section::Code,
            "settings" => Section::Settings,
            "buttons" => Section::Buttons,
            "controls" => Section::Controls,
            "color-grading" | "grading" => Section::ColorGrading,
            "forms" => Section::Forms,
            "overlays" => Section::Overlays,
            "layouts" => Section::Layouts,
            _ => Section::All,
        };
    }
    if let Some(pos) = args.iter().position(|a| a == "--snapshot") {
        let path = args
            .get(pos + 1)
            .map(String::as_str)
            .unwrap_or("target/demo.png");
        let scroll: f32 = args
            .iter()
            .position(|a| a == "--scroll")
            .and_then(|i| args.get(i + 1))
            .and_then(|s| s.parse().ok())
            .unwrap_or(0.0);
        let scale = 2.0f32;
        let logical = vec2(980.0, 780.0);
        let physical = [(logical.x * scale) as u32, (logical.y * scale) as u32];
        let render = |state: &mut DemoState| {
            let canvas = Canvas::new(physical);
            canvas.save();
            canvas.transform(Affine2::from_scale(Vec2::splat(scale)));
            state.draw(&canvas, logical, 76.0, wgpu::TextureFormat::Rgba8Unorm);
            canvas.restore();
            canvas
        };
        let _ = render(&mut state);
        if scroll > 0.0 {
            state.scroll.set_offset(scroll);
            let _ = render(&mut state);
        }
        if args.iter().any(|a| a == "--open-alert") {
            state.modal.open_settled(ActiveModal::AlertInput);
        } else if args.iter().any(|a| a == "--open-sheet") {
            state.modal.open_settled(ActiveModal::Sheet);
        } else if args.iter().any(|a| a == "--open-dropdown") {
            state.open_dropdown(DropdownKind::CommandMenu, Action::TopPopupMenu);
            if let Some(d) = &mut state.dropdown {
                d.opened_at = Instant::now() - Duration::from_secs(2);
            }
        } else if args.iter().any(|a| a == "--open-search-dropdown") {
            state.open_dropdown(DropdownKind::Searchable, Action::OpenSearchDropdown);
            if let Some(d) = &mut state.dropdown {
                d.opened_at = Instant::now() - Duration::from_secs(2);
            }
        }
        if args.iter().any(|a| a == "--press-switch") {
            let target = state
                .controls
                .targets()
                .iter()
                .find(|t| t.action == Action::SwitchOne)
                .map(|t| t.bounds.center());
            if let Some(pt) = target {
                state.pointer.position = Some(pt);
                state.pointer.pressed = true;
                state.controls.dispatch(ControlEvent::Press(pt));
                for _ in 0..30 {
                    std::thread::sleep(Duration::from_millis(16));
                    let _ = render(&mut state);
                }
            }
        }
        let canvas = render(&mut state);
        let pixels = canvas
            .read_straight_rgba(state.theme().colors.window_bg)
            .expect("read snapshot");
        let png = ika::image::encode_png(physical[0], physical[1], &pixels).expect("encode png");
        std::fs::write(path, png).expect("write png");
        println!("{path}");
        return;
    }
    run(
        EventLoop::with_user_event()
            .build()
            .expect("create event loop"),
        state,
    );
}

fn run(event_loop: EventLoop<HostEvent>, state: DemoState) {
    let mut app = App {
        #[cfg(target_os = "android")]
        ime: false,
        touch: Default::default(),
        #[cfg(target_os = "android")]
        bars_dark: None,
        keyboard_bottom: 0,
        #[cfg(target_os = "android")]
        frame_pending: Default::default(),
        host: None,
        gpu: None,
        state,
        last_cursor: CursorIcon::Default,
        modifiers: ModifiersState::empty(),
        occluded: false,
        redraw_deadline: None,
    };
    event_loop.run_app(&mut app).expect("run Nori demo");
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub fn android_main(activity: winit::platform::android::activity::AndroidApp) {
    use winit::platform::android::EventLoopBuilderExtAndroid;
    nori_sys::android::attach(activity.clone());
    let get = |name| {
        nori_sys::android::call(name, "")
            .unwrap()
            .expect("Nori host value")
    };
    let fonts = serde_json::from_str(&get("fonts")).expect("Android font catalog");
    ika::fonts::initialize_host_fonts(&fonts).expect("Android fonts");
    let event_loop = EventLoop::with_user_event()
        .with_android_app(activity)
        .build()
        .expect("Android event loop");
    *crate::FRAMES.lock().unwrap() = Some(event_loop.create_proxy());
    let mut state = DemoState {
        style: Style::MaterialExpressive,
        sidebar_open: false,
        drawer: Default::default(),
        tool_rail_open: false,
        ..Default::default()
    };
    state.reload_preferences();
    run(event_loop, state);
    crate::FRAMES.lock().unwrap().take();
    nori_sys::android::detach();
}

fn theme_switch(ui: &mut Frame<'_, Action, ResolvedTheme>, bounds: Rect, style: Style) {
    let style_idx = match style {
        Style::LiquidGlass => 0,
        Style::Adwaita => 1,
        Style::MaterialExpressive => 2,
    };
    ui.draw(
        ToggleGroup::new(
            [
                (
                    Button::new("Liquid Glass", Action::StyleGlass),
                    Icon::new("applications-graphics-symbolic"),
                ),
                (
                    Button::new("Adwaita", Action::StyleAdwaita),
                    Icon::new("applications-system-symbolic"),
                ),
                (
                    Button::new("Material", Action::StyleMaterial),
                    Icon::new("preferences-color-symbolic"),
                ),
            ]
            .into_iter(),
            style_idx,
        )
        .tabs(),
        bounds,
    );
}
