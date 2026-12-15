//! Interactive Nori component & layout showcase (no FFmpeg required).
//! Build with `make nori-demo` and run `./target/debug/examples/demo`.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use ika::gpu::{
    canvas::Canvas,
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
    ResolvedTheme, Role, RowGroup, ScrollView, ScrollViewEffects, Sheet, SheetResponse,
    SidebarItem, SpinRow, Spinner, SplitView, Style, Switch, TextField, Theme, ToggleGroup,
    ToolRail, ValueRow,
    button::Radius,
    canvas::{FontId, Rect, Vec2, vec2, with_typography},
    dropdown::DropdownKey,
    frame::FrameArena,
    layout::Revealer,
    scale::Scale,
    text_entry::{Movement, TextEntry},
    theme::{GlassSettings, ScrollEffect},
};
use nori_winit::{ResizeBorder, WindowBuilder, WindowHost};
use panko::{Affine2, Color};
use winit::{
    application::ApplicationHandler,
    event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, NamedKey},
    window::{CursorIcon, Window, WindowId},
};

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
    Buttons,
    Controls,
    Forms,
    Overlays,
    Layouts,
}

impl Section {
    const ALL: [Self; 6] = [
        Self::All,
        Self::Buttons,
        Self::Controls,
        Self::Forms,
        Self::Overlays,
        Self::Layouts,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::All => "All Components",
            Self::Buttons => "Buttons & Loading",
            Self::Controls => "Controls & Sliders",
            Self::Forms => "Forms & Inputs",
            Self::Overlays => "Overlays & Popups",
            Self::Layouts => "Layouts & Lists",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::All => "view-grid-symbolic",
            Self::Buttons => "applications-graphics-symbolic",
            Self::Controls => "sliders-symbolic",
            Self::Forms => "document-edit-symbolic",
            Self::Overlays => "layers-symbolic",
            Self::Layouts => "view-list-symbolic",
        }
    }

    fn includes(self, target: Self) -> bool {
        self == Self::All || self == target
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Action {
    ToggleSidebar,
    ToggleToolRail,
    SelectSection(Section),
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
    GroupAction(u8),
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
}

struct ActiveDropdown {
    kind: DropdownKind,
    anchor: Rect,
    arrow: Option<Rect>,
    opened_at: Instant,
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
        )?;
        let renderer = GpuRenderer::new(device, queue, presenter.format());
        Ok(Self {
            presenter,
            renderer,
        })
    }
}

struct DemoState {
    style: Style,
    dark: bool,
    window_active: bool,
    simulate_unfocused: bool,
    follow_system_glass: bool,
    glass: GlassSettings,
    section: Section,
    sidebar_open: bool,
    sidebar_width: f32,
    sidebar_bounds: Option<Rect>,
    sidebar_scroll: VirtualList,
    dragging_split: bool,
    split_hit: Option<Rect>,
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
    dropdown: Option<ActiveDropdown>,
    modal: ModalState<ActiveModal>,
    refresh_until: Option<Instant>,
    refresh_count: u32,
    trackpad_active: bool,
    trackpad_momentum: bool,
    last_trackpad_end: Option<Instant>,
    controls: Controls<Action>,
    arena: FrameArena,
    pointer: Pointer,
    status: String,
}

impl Default for DemoState {
    fn default() -> Self {
        let glass = system_glass_settings();
        Self {
            style: Style::LiquidGlass,
            dark: false,
            window_active: true,
            simulate_unfocused: false,
            follow_system_glass: true,
            glass,
            section: Section::All,
            sidebar_open: true,
            sidebar_width: 204.0,
            sidebar_bounds: None,
            sidebar_scroll: VirtualList::default(),
            dragging_split: false,
            split_hit: None,
            tool_rail_open: true,
            active_tool: 0,
            search: TextEntry::new(String::new()),
            project_name: TextEntry::new("Shrimply Reel 01".into()),
            property_codec: TextEntry::new("Apple ProRes 422 HQ · 24 fps".into()),
            alert_password: TextEntry::new("••••••••".into()),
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
            sheet_switches: [true, false, true, true, false, true],
            dropdown: None,
            modal: ModalState::default(),
            refresh_until: None,
            refresh_count: 0,
            trackpad_active: false,
            trackpad_momentum: false,
            last_trackpad_end: None,
            controls: Controls::default(),
            arena: FrameArena::default(),
            pointer: Pointer::default(),
            status: format!(
                "Froster {:.0}% · Reduce Transparency: {}",
                glass.tint * 100.0,
                if glass.reduce_transparency {
                    "On"
                } else {
                    "Off"
                }
            ),
        }
    }
}

impl DemoState {
    fn effective_active(&self) -> bool {
        self.window_active && !self.simulate_unfocused
    }

    fn theme(&self) -> ResolvedTheme {
        ResolvedTheme::new(self.style, self.dark)
            .with_glass_settings(self.glass)
            .window_active(self.effective_active())
    }

    fn refreshing(&self) -> bool {
        self.refresh_until
            .is_some_and(|until| Instant::now() < until)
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
            state,
            filtered,
        });
    }

    fn refilter_dropdown(&mut self) {
        let Some(dropdown) = &mut self.dropdown else {
            return;
        };
        if dropdown.kind != DropdownKind::Searchable {
            return;
        }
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

    fn activate(&mut self, action: Action) {
        match action {
            Action::ToggleSidebar => self.sidebar_open = !self.sidebar_open,
            Action::ToggleToolRail => self.tool_rail_open = !self.tool_rail_open,
            Action::SelectSection(section) => {
                self.section = section;
                self.scroll.set_offset(0.0);
                self.status = format!("Viewing {}", section.title());
            }
            Action::Tool(index) => {
                self.active_tool = index;
                self.status = format!("Active tool: {}", TOOL_ITEMS[index].0);
            }
            Action::ClearSearch => {
                self.search = TextEntry::new(String::new());
                self.scroll.set_offset(0.0);
                self.status = "Cleared search".into();
            }
            Action::TopPopupMenu | Action::OverlayPopupMenu => {
                self.open_dropdown(DropdownKind::CommandMenu, action)
            }
            Action::OpenSearchDropdown => self.open_dropdown(DropdownKind::Searchable, action),
            Action::OpenSheet => {
                self.dropdown = None;
                self.modal.open(ActiveModal::Sheet);
            }
            Action::OpenAlert => {
                self.dropdown = None;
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
            Action::FollowSystemGlass => {
                self.follow_system_glass = !self.follow_system_glass;
                if self.follow_system_glass {
                    self.glass = system_glass_settings();
                }
            }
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
            Action::GroupAction(i) => self.status = format!("Clicked grouped tool #{}", i + 1),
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
            Action::DropdownClearSearch => {
                if let Some(dropdown) = &mut self.dropdown
                    && let Some(search) = dropdown.state.search.as_deref_mut()
                {
                    *search = TextEntry::new(String::new());
                }
                self.refilter_dropdown();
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
                        0 => self.modal.open(ActiveModal::Sheet),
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
                        _ => self.modal.open(ActiveModal::AlertInput),
                    },
                    DropdownKind::Searchable => {
                        if let Some(&preset) = dropdown.filtered.get(idx) {
                            self.preset_index = preset;
                            self.status = format!("Preset: {}", SEARCH_PRESETS[preset]);
                        }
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
            Action::SheetSwitch(i) => self.sheet_switches[i] = !self.sheet_switches[i],
            Action::SheetApply => {
                self.modal.close();
                self.status = "Applied sheet settings".into();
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
            Action::SliderMain => self.slider_main = value,
            Action::SliderFine => self.slider_fine = value,
            Action::SliderVertical => self.slider_vertical = value,
            Action::ExpanderSlider => self.expander_slider = value,
            Action::BottomScrub => self.scrub = value,
            _ => {}
        }
    }

    fn draw(&mut self, canvas: &Canvas, size: Vec2, caption_inset: f32) {
        let theme = self.theme();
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
        self.scroll.set_refresh_rest(
            if behavior.displace_content && refreshing && self.scroll.offset() <= 1.0 {
                44.0
            } else {
                0.0
            },
        );
        let window_active = self.effective_active();
        self.controls.window_active = window_active;
        self.controls.begin();

        let mut arena = std::mem::take(&mut self.arena);
        let pointer = self.pointer;
        arena.frame(|scratch| {
            with_typography(theme.typography(), || {
                let mut ui = Frame::new(canvas, scratch, theme, pointer, &mut self.controls);
                let bounds = Rect::from_min_size(Vec2::ZERO, size);
                ui.painter.rect_filled(bounds, 0., theme.colors.window_bg);

                let panes = SplitView::new(180.0, 420.0)
                    .width(self.sidebar_width)
                    .reveal(if self.sidebar_open { 1.0 } else { 0.0 })
                    .resolve(bounds);
                self.split_hit = panes
                    .handle()
                    .map(|split| ui.resize_handle(split, self.dragging_split));

                let top_bar_h = theme.header_style().height;
                let bottom_bar_h = 56.0;
                let detail_bounds = if self.tool_rail_open && panes.split.trailing.width() > 480.0 {
                    Rect::from_min_max(
                        panes.split.trailing.min,
                        vec2(
                            panes.split.trailing.right() - ToolRail::WIDTH,
                            panes.split.trailing.bottom(),
                        ),
                    )
                } else {
                    panes.split.trailing
                };
                let rail_bounds = if detail_bounds.right() < panes.split.trailing.right() {
                    Some(Rect::from_min_max(
                        vec2(detail_bounds.right(), panes.split.trailing.top()),
                        vec2(
                            panes.split.trailing.right(),
                            panes.split.trailing.bottom(),
                        ),
                    ))
                } else {
                    None
                };

                let sidebar_visible = !panes.overlay && panes.split.leading.width() > 1.0;
                let detail_caption_inset = if sidebar_visible { 0.0 } else { caption_inset };

                // Main detail pane with unified ScrollView::with_chrome
                let playing = self.playing;
                let scrub = self.scrub;
                let sidebar_open = self.sidebar_open;
                let tool_rail_open = self.tool_rail_open;
                let style = self.style;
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
                let section = self.section;
                let status = self.status.clone();
                let search_query = self.search.text().to_owned();

                ScrollView::new(detail_bounds).padding(vec2(20., 16.)).with_chrome(
                    &mut ui,
                    &mut self.scroll,
                    (top_bar_h, |ui, bar| {
                        draw_top_bar(
                            ui,
                            bar,
                            detail_caption_inset,
                            playing,
                            sidebar_open,
                            tool_rail_open,
                            &mut self.search,
                        );
                    }),
                    (bottom_bar_h, |ui, bar| {
                        draw_bottom_bar(ui, bar, playing, scrub);
                    }),
                    |ui, view, scroll| {
                        draw_scroll_content(
                            ui,
                            view,
                            refreshing,
                            scroll,
                            &mut self.card_list,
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
                            &status,
                        );
                    },
                );

                // Trailing ToolRail
                if let Some(rail_rect) = rail_bounds {
                    ui.painter
                        .rect_filled(rail_rect, 0., ui.colors().sidebar);
                    ui.divider(
                        Rect::from_xywh(rail_rect.left(), rail_rect.top(), 1.0, rail_rect.height()),
                        false,
                    );
                    let content_rect = Rect::from_min_max(
                        vec2(rail_rect.left(), rail_rect.top() + top_bar_h),
                        rail_rect.max,
                    );
                    let mut rail = ToolRail::new(content_rect);
                    for (i, (label, icon_name)) in TOOL_ITEMS.iter().enumerate() {
                        if i == 5 {
                            rail.divider(&ui);
                        }
                        let slot = rail.slot();
                        ui.draw(
                            ToolRail::button(label, Action::Tool(i))
                                .selected(self.active_tool == i)
                                .child(Icon::new(icon_name)),
                            slot,
                        );
                    }
                }

                // SplitView Sidebar (painted last if overlay, or beside detail)
                self.sidebar_bounds = if panes.split.leading.width() > 1.0 {
                    let sidebar_bg = ui.colors().sidebar;
                    panes.paint(&mut ui, sidebar_bg);
                    draw_sidebar(
                        &mut ui,
                        panes.split.leading,
                        caption_inset,
                        top_bar_h,
                        self.section,
                        &mut self.sidebar_scroll,
                    );
                    if let Some(split) = panes.handle() {
                        ui.resize_handle(split, self.dragging_split);
                    }
                    Some(panes.split.leading)
                } else {
                    None
                };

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
                            .extra(36.0);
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
                                    .show(ui, extra, Action::AlertInput, "Passphrase", Role::TextInput);
                                ui.draw(
                                    Button::new("Cancel", Action::CloseOverlay)
                                        .style(ButtonStyle::SURFACE)
                                        .radius(alert.style.response_radius),
                                    alert.response(panel, 0),
                                );
                                ui.draw(
                                    Button::new("OK", Action::AlertConfirm)
                                        .style(ButtonStyle::PRIMARY)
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
                                        .style(ButtonStyle::SURFACE)
                                        .radius(alert.style.response_radius),
                                    alert.response(panel, 0),
                                );
                                ui.draw(
                                    Button::new("Delete", Action::AlertConfirm)
                                        .style(ButtonStyle::ERROR)
                                        .radius(alert.style.response_radius),
                                    alert.response(panel, 1),
                                );
                            });
                        }
                        ActiveModal::Sheet => {
                            let modal = Modal::new(vec2(520.0, 420.0)).margin(16.0).opaque();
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
                                            .padding(vec2(18.0, 14.0));
                                        let row_h = 48.0;
                                        let labels = [
                                            ("Hardware Decode", "Use Metal video acceleration"),
                                            ("Live Previews", "Render thumbnails while scrubbing"),
                                            ("Auto-Backup", "Snapshot project every 5 minutes"),
                                            ("Color Managed", "Display P3 wide gamut output"),
                                            ("Optical Flow", "Smooth retiming for slow motion"),
                                            ("Reduce Motion", "Prefer fades over springs"),
                                        ];
                                        let total_h = labels.len() as f32 * row_h + 16.0;
                                        view.show(ui, &mut self.sheet_scroll, total_h, |ui, area, offset| {
                                            let rect = Rect::from_xywh(
                                                area.left(),
                                                area.top() - offset,
                                                area.width(),
                                                labels.len() as f32 * row_h,
                                            );
                                            RowGroup::new(&ui.theme).show(
                                                ui,
                                                rect,
                                                &[0usize, 1, 2, 3, 4, 5],
                                                |_| row_h,
                                                |ui, &idx, slot| {
                                                    let (title, sub) = labels[idx];
                                                    Switch::new(title, Action::SheetSwitch(idx))
                                                        .checked(self.sheet_switches[idx])
                                                        .show_row(ui, slot, sub);
                                                },
                                            );
                                        });
                                    },
                                );
                                Sheet::title(ui, sheet.header, "Modal Sheet Settings", ui.colors().dialog);
                            });
                        }
                    }
                }

                // Active Dropdown Popup
                if let Some(dropdown) = &mut self.dropdown {
                    let elapsed = dropdown.opened_at.elapsed();
                    let kind = dropdown.kind;
                    let anchor = dropdown.anchor;
                    let arrow = dropdown.arrow;
                    let filtered = dropdown.filtered.clone();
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
                        .opening_elapsed(elapsed);
                    if let Some(ar) = arrow {
                        widget = widget.arrow_anchor(ar);
                    }
                    match kind {
                        DropdownKind::Combo => widget = widget.stable_labels(),
                        DropdownKind::CommandMenu | DropdownKind::CardMenu(_) => {
                            widget = widget.context_menu().stable_labels();
                        }
                        DropdownKind::Searchable => {
                            widget = widget.searchable(
                                "Filter presets…",
                                Action::DropdownSearch,
                                Action::DropdownClearSearch,
                            );
                        }
                    }
                    widget.show(&mut ui, bounds, &mut dropdown.state);
                }

                // Renders pending hover tooltips cleanly outside scrolled/modal layers.
                ui.finish(bounds);
            });
        });
        self.arena = arena;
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
    let badge_colors = [
        Color::from_rgb8(0x00, 0x7a, 0xff),
        Color::from_rgb8(0x34, 0xc7, 0x59),
        Color::from_rgb8(0xff, 0x95, 0x00),
        Color::from_rgb8(0xff, 0x3b, 0x30),
        Color::from_rgb8(0xaf, 0x52, 0xde),
        Color::from_rgb8(0xff, 0x2d, 0x55),
    ];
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
    Label::new("NORI SHOWCASE")
        .font(FontId::supporting().semibold())
        .paint_row(
            &ui.painter,
            Rect::from_xywh(bounds.left() + 14.0, header_y, bounds.width() - 28.0, 22.0),
            ui.colors().on_sidebar.alpha_multiply(0.55),
        );
    let list_top = header_y + 28.0;
    let footer_h = 48.0;
    let nav_rect = Rect::from_min_max(
        vec2(bounds.left(), list_top),
        vec2(bounds.right(), (bounds.bottom() - footer_h).max(list_top)),
    );
    let content_h = Section::ALL.len() as f32 * 38.0 + 8.0;
    ScrollView::new(nav_rect).show(ui, scroll, content_h, |ui, area, offset| {
        let mut y = area.top() - offset;
        for section in Section::ALL {
            let slot = Rect::from_xywh(area.left() + 8.0, y, area.width() - 16.0, 34.0);
            ui.draw(
                SidebarItem::new(
                    section.title(),
                    Action::SelectSection(section),
                    section.icon(),
                )
                .selected(section == active),
                slot,
            );
            y += 38.0;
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
            ui.colors().on_sidebar.alpha_multiply(0.50),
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
                bounds.left() + i as f32 * (item_h + 1.0),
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

fn draw_top_bar(
    ui: &mut Frame<'_, Action, ResolvedTheme>,
    bar: Rect,
    caption_inset: f32,
    playing: bool,
    sidebar_open: bool,
    tool_rail_open: bool,
    search: &mut TextEntry,
) {
    let item_h = 36.0;
    let y = (bar.top() + (bar.height() - item_h) * 0.5).round();
    let left_x = bar.left()
        + if caption_inset > 0.0 {
            caption_inset + 16.0
        } else {
            12.0
        };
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

    let play_group = Rect::from_xywh(sidebar_btn.right() + 8.0, y, item_h * 3.0 + 2.0, item_h);
    draw_transport_group(
        ui,
        play_group,
        playing,
        [Action::StepBack, Action::PlayPause, Action::StepForward],
    );

    let rail_rect = Rect::from_xywh(bar.right() - 12.0 - item_h, y, item_h, item_h);
    let menu_rect = Rect::from_xywh(rail_rect.left() - 8.0 - item_h, y, item_h, item_h);
    let sheet_rect = Rect::from_xywh(menu_rect.left() - 8.0 - item_h, y, item_h, item_h);
    let search_left = (play_group.right() + 12.0).min(sheet_rect.left() - 110.0);
    let search_w = (sheet_rect.left() - 8.0 - search_left).clamp(110.0, 240.0);
    let search_rect = Rect::from_xywh(sheet_rect.left() - 8.0 - search_w, y, search_w, item_h);

    TextField::new(search).placeholder("Search").show_search(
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
    let pill_h = 36.0;
    let y = (bar.top() + (bar.height() - pill_h) * 0.5).round();
    let total_w = (bar.width() - 32.0).min(540.0);
    let x0 = (bar.left() + (bar.width() - total_w) * 0.5).round();
    let group_w = pill_h * 3.0 + 2.0;
    let group_rect = Rect::from_xywh(x0, y, group_w, pill_h);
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
    let tc_w = 128.0;
    let slider_rect = Rect::from_min_max(
        vec2(scrub_pill.left() + 14.0, scrub_pill.top()),
        vec2(
            (scrub_pill.right() - tc_w - 10.0).max(scrub_pill.left() + 40.0),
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
    refreshing: bool,
    scroll: &mut VirtualList,
    card_list: &mut RecycledList<Action, (usize, bool)>,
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
    let matches = |keywords: &str| query.is_empty() || keywords.contains(&query);

    let show_appearance = section == Section::All
        && matches("appearance theme dark light froster glass transparency unfocused system");
    let show_buttons = section.includes(Section::Buttons)
        && matches("button action group primary neutral delete glass standard disabled");
    let show_loading = section.includes(Section::Buttons)
        && matches("spinner loading progress activity indicator busy fetch export");
    let show_controls = section.includes(Section::Controls)
        && matches("switch toggle slider scale vertical checkbox radio segment tabs");
    let show_forms = section.includes(Section::Forms)
        && matches("form stepper spin combo value property text input expander disclosure");
    let show_overlays = section.includes(Section::Overlays)
        && matches("popup dropdown menu alert dialog modal sheet tooltip context");
    let show_cards = section.includes(Section::Layouts);

    let card_indices: Vec<usize> = if show_cards {
        (0..24)
            .filter(|i| {
                query.is_empty()
                    || format!("project card {}", i + 1).contains(&query)
                    || (i % 3 == 0 && "cinema 4k".contains(&query))
                    || (i % 3 == 1 && "motion layout".contains(&query))
                    || (i % 3 == 2 && "audio refresh".contains(&query))
            })
            .collect()
    } else {
        Vec::new()
    };

    let content_width = view.content.width().min(680.0);
    let x0 = view.content.center().x - content_width * 0.5;
    let row_h = 46.0;
    let section_gap = 18.0;
    let prop_layout = PropertyLayout::measure(
        "Codec (PropertyRow)",
        property_codec.text(),
        content_width - 32.0,
        32,
    );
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
        ui.controls.animating |= scroll.advance_overscroll();
        draw_scroll_effects(ui, view, scroll, refreshing);
        return;
    }

    let mut total_height = 24.0 + 10.0 + 28.0 + section_gap;
    if show_appearance {
        total_height += row_h * 5.0 + section_gap;
    }
    if show_buttons {
        total_height += 24.0 + 68.0 + 12.0 + 44.0 + section_gap;
    }
    if show_loading {
        total_height += 24.0 + row_h * 3.0 + section_gap;
    }
    if show_controls {
        total_height += 24.0 + row_h * 3.0 + 14.0 + 146.0 + 14.0 + 28.0 + 12.0 + 36.0 + section_gap;
    }
    if show_forms {
        total_height += 24.0 + row_h * 4.0 + prop_layout.height + 14.0 + expander_h + section_gap;
    }
    if show_overlays {
        total_height += 24.0 + 96.0 + section_gap;
    }
    if !card_indices.is_empty() {
        total_height += 28.0 + card_indices.len() as f32 * 64.0 + 20.0;
    } else if !show_appearance
        && !show_buttons
        && !show_loading
        && !show_controls
        && !show_forms
        && !show_overlays
    {
        total_height += 64.0;
    }

    let behavior = ui.theme.scroll_behavior();
    scroll.set_extent(total_height, view.content.height());
    ui.controls.animating |= scroll.advance_overscroll();
    let offset = scroll.displaced_offset(behavior);
    let muted_fg = ui.colors().foreground.alpha_multiply(0.62);

    let section_heading = |ui: &Frame<'_, Action, ResolvedTheme>, y: f32, text: &str| {
        Label::new(text)
            .font(FontId::supporting().semibold())
            .paint_row(
                &ui.painter,
                Rect::from_xywh(x0, y, content_width, 20.0),
                muted_fg,
            );
    };

    view.clip(ui, |ui, content| {
        let mut y = content.top() - offset;

        let glass = ui.theme.glass_settings();
        let header_text = format!(
            "{}  ·  Window: {}  ·  Froster: {:.0}%",
            status,
            if window_active { "Focused" } else { "Unfocused" },
            glass.tint * 100.0
        );
        Label::new(&header_text)
            .font(FontId::supporting())
            .paint_row(&ui.painter, Rect::from_xywh(x0, y, content_width, 24.0), muted_fg);
        y += 34.0;

        // Theme switcher (always visible at top)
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
            Rect::from_xywh(x0, y, content_width.min(440.0), 28.0),
        );
        y += 28.0 + section_gap;

        // 1. Appearance & Platform Settings
        if show_appearance {
            let rect = Rect::from_xywh(x0, y, content_width, row_h * 5.0);
            RowGroup::new(&ui.theme).show(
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
            y += row_h * 5.0 + section_gap;
        }

        // 2. Buttons (Action / Glass + Standard Variants)
        if show_buttons {
            section_heading(ui, y, "BUTTONS & ACTION GROUPS");
            y += 24.0;
            let showcase = Rect::from_xywh(x0, y, content_width, 68.0);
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
            let by = y + 16.0;
            let group_box = Rect::from_xywh(x0 + 16.0, by, 110.0, 36.0);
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
                        Button::new(label, Action::GroupAction(i as u8))
                            .tooltip(label)
                            .style(ButtonStyle::ACTION)
                            .radius(r)
                            .child(Icon::new(icon_name)),
                        Rect::from_xywh(group_box.left() + i as f32 * 37.0, by, 36.0, 36.0),
                    );
                }
            });
            ui.draw(
                Button::new("Primary", Action::StandalonePrimary)
                    .style(ButtonStyle::ACTION_PRIMARY)
                    .radius(Radius::Full),
                Rect::from_xywh(group_box.right() + 14.0, by, 108.0, 36.0),
            );
            ui.draw(
                Button::new("Neutral", Action::StandaloneNeutral)
                    .style(ButtonStyle::ACTION)
                    .radius(Radius::Full),
                Rect::from_xywh(group_box.right() + 132.0, by, 108.0, 36.0),
            );
            ui.draw(
                Button::new("Delete", Action::StandaloneError)
                    .style(ButtonStyle::ACTION_ERROR)
                    .radius(Radius::Full),
                Rect::from_xywh(group_box.right() + 250.0, by, 104.0, 36.0),
            );
            y += 80.0;

            let std_specs = [
                ("Primary", Action::StdPrimary, ButtonStyle::PRIMARY, false),
                ("Surface", Action::StdSurface, ButtonStyle::SURFACE, false),
                ("Text", Action::StdText, ButtonStyle::TEXT, false),
                ("Error", Action::StdError, ButtonStyle::ERROR, false),
                ("Disabled", Action::StdDisabled, ButtonStyle::SURFACE, true),
            ];
            let gap = 10.0;
            let btn_w = ((content_width - gap * 4.0) / 5.0).max(70.0);
            for (i, (label, action, btn_style, disabled)) in std_specs.into_iter().enumerate() {
                ui.draw(
                    Button::new(label, action)
                        .style(btn_style)
                        .disabled(disabled),
                    Rect::from_xywh(x0 + i as f32 * (btn_w + gap), y, btn_w, 34.0),
                );
            }
            y += 44.0 + section_gap;
        }

        // 3. Spinners & Loading States
        if show_loading {
            section_heading(ui, y, "SPINNERS & LOADING STATES");
            y += 24.0;
            let rect = Rect::from_xywh(x0, y, content_width, row_h * 3.0);
            RowGroup::new(&ui.theme).show(
                ui,
                rect,
                &[0u8, 1, 2],
                |_| row_h,
                |ui, item, slot| match item {
                    0 => {
                        let inner = inset_row(slot);
                        Label::new("Activity Indicators (Spinner)")
                            .subtitle("16pt, 24pt & 32pt · 8-spoke radial on macOS, circular on Adwaita/Material")
                            .paint(
                                &ui.painter,
                                Rect::from_min_max(inner.min, vec2(inner.right() - 106.0, inner.max.y)),
                                ui.colors().foreground,
                            );
                        let cy = inner.center().y;
                        for (dx, sz) in [(88.0, 16.0), (56.0, 24.0), (18.0, 32.0)] {
                            ui.draw(
                                Spinner::default(),
                                Rect::from_center_size(vec2(inner.right() - dx, cy), Vec2::splat(sz)),
                            );
                        }
                    }
                    1 => {
                        let inner = inset_row(slot);
                        Label::new("Progress & Async Buttons")
                            .subtitle("Indeterminate pulse & determinate progress bar synced to slider")
                            .paint(
                                &ui.painter,
                                Rect::from_min_max(inner.min, vec2(inner.right() - 252.0, inner.max.y)),
                                ui.colors().foreground,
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
            y += row_h * 3.0 + section_gap;
        }

        // 4. Switches, Sliders, Segmented Controls, Checkboxes & Radios
        if show_controls {
            section_heading(ui, y, "SWITCHES, SLIDERS & SELECTION CONTROLS");
            y += 24.0;
            let switches_rect = Rect::from_xywh(x0, y, content_width, row_h * 3.0);
            RowGroup::new(&ui.theme).show(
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
            y += row_h * 3.0 + 14.0;

            let slider_card = Rect::from_xywh(x0, y, content_width, 146.0);
            ui.painter
                .rect_filled(slider_card, ui.colors().list_radius, ui.colors().list_surface);
            let left_col_w = content_width - 96.0;
            let main_pct = format!("{:.0}%", slider_main * 100.0);
            Label::new("Standard Slider (linked to Export progress)").paint_row(
                &ui.painter,
                Rect::from_xywh(x0 + 16.0, y + 10.0, left_col_w - 64.0, 22.0),
                ui.colors().foreground,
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
            Label::new("Secondary Slider").paint_row(
                &ui.painter,
                Rect::from_xywh(x0 + 16.0, y + 76.0, left_col_w - 64.0, 22.0),
                ui.colors().foreground,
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
                Rect::from_xywh(x0, y, content_width.min(460.0), 28.0),
            );
            y += 40.0;

            for (i, (label, action, checked, disabled)) in [
                ("Snap", Action::CheckOne, checks[0], false),
                ("Loop", Action::CheckTwo, checks[1], false),
                ("Lock", Action::CheckDisabled, true, true),
            ]
            .into_iter()
            .enumerate()
            {
                let cx = x0 + i as f32 * 90.0;
                ui.draw(
                    CheckButton::new(label, action)
                        .checked(checked)
                        .disabled(disabled),
                    Rect::from_xywh(cx, y, 28.0, 28.0),
                );
                Label::new(label).paint_row(
                    &ui.painter,
                    Rect::from_xywh(cx + 30.0, y, 56.0, 28.0),
                    ui.colors()
                        .foreground
                        .alpha_multiply(if disabled { 0.45 } else { 1.0 }),
                );
            }
            for i in 0..3u8 {
                let label = ["Clear", "Balanced", "Tinted"][usize::from(i)];
                let rx = x0 + 286.0 + f32::from(i) * 100.0;
                ui.draw(
                    CheckButton::new(label, Action::Radio(i))
                        .radio(true)
                        .checked(radio == i),
                    Rect::from_xywh(rx, y, 28.0, 28.0),
                );
                Label::new(label).paint_row(
                    &ui.painter,
                    Rect::from_xywh(rx + 30.0, y, 66.0, 28.0),
                    ui.colors().foreground,
                );
            }
            y += 36.0 + section_gap;
        }

        // 5. Form Rows, Inputs & Expander
        if show_forms {
            section_heading(ui, y, "FORM ROWS, TEXT INPUTS & EXPANDER");
            y += 24.0;
            let spin_str = format!("{} pt", spin_value);
            let combo_val = COMBO_OPTIONS[combo_index];
            let preset_val = SEARCH_PRESETS[preset_index];
            let form_h = row_h * 4.0 + prop_layout.height;
            let form_rect = Rect::from_xywh(x0, y, content_width, form_h);
            RowGroup::new(&ui.theme).show(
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
                        Label::new("Project Title (TextField)").paint_row(
                            &ui.painter,
                            Rect::from_xywh(inner.left(), inner.top(), 200.0, inner.height()),
                            ui.colors().foreground,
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
            y += expander_h + section_gap;
        }

        // 6. Overlays, Popups, Dropdowns & Modals
        if show_overlays {
            section_heading(ui, y, "POPUPS, DROPDOWNS & MODALS");
            y += 24.0;
            let card = Rect::from_xywh(x0, y, content_width, 96.0);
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
            let bw = ((content_width - 32.0 - gap * 4.0) / 5.0).max(88.0);
            for (i, (label, action, btn_style, icon_name)) in triggers.into_iter().enumerate() {
                ui.draw(
                    Button::new(label, action)
                        .tooltip(label)
                        .style(btn_style)
                        .leading(Icon::new(icon_name)),
                    Rect::from_xywh(x0 + 16.0 + i as f32 * (bw + gap), y + 44.0, bw, 36.0),
                );
            }
            y += 96.0 + section_gap;
        }

        // 7. Virtualized RecycledList Cards
        if !card_indices.is_empty() {
            Label::new("Virtualized Project Cards (RecycledList · click ⋮ for Context Menu · pull down at top to refresh)")
                .font(FontId::supporting().semibold())
                .paint_row(&ui.painter, Rect::from_xywh(x0, y, content_width, 22.0), muted_fg);
            let list_top = y + 28.0;
            let row_stride = 64.0;
            let safe = view.safe_viewport();
            let vis_top = safe.top() - 128.0;
            let vis_bot = safe.bottom() + 128.0;
            for (pos, &idx) in card_indices.iter().enumerate() {
                let cy = list_top + pos as f32 * row_stride;
                if cy + 56.0 < vis_top || cy > vis_bot {
                    continue;
                }
                draw_project_card(ui, idx, Rect::from_xywh(x0, cy, content_width, 56.0));
            }
        } else if !show_appearance
            && !show_buttons
            && !show_loading
            && !show_controls
            && !show_forms
            && !show_overlays
        {
            Label::new("No matching components or cards")
                .paint_row(&ui.painter, Rect::from_xywh(x0, y + 12.0, content_width, 32.0), muted_fg);
        }
    });

    draw_scroll_effects(ui, view, scroll, refreshing);
}

fn draw_scroll_effects(
    ui: &mut Frame<'_, Action, ResolvedTheme>,
    view: ScrollView,
    scroll: &VirtualList,
    refreshing: bool,
) {
    let overscroll = scroll.overscroll();
    let show_refresh = refreshing && scroll.offset() <= 1.0;
    if overscroll != 0.0 || show_refresh {
        ui.draw(
            ScrollViewEffects::new(ScrollEffect {
                overscroll,
                pull_progress: scroll.pull_progress(),
                refreshing: show_refresh,
            }),
            view.safe_viewport(),
        );
    }
}

struct App {
    host: Option<WindowHost>,
    gpu: Option<Gpu>,
    state: DemoState,
    last_cursor: CursorIcon,
    occluded: bool,
    redraw_deadline: Option<Instant>,
}

impl App {
    fn request_redraw(&self) {
        if let Some(host) = &self.host {
            host.native().request_redraw();
        }
    }

    fn update_cursor(&mut self) {
        let Some(host) = &self.host else { return };
        let cursor = if self.state.dragging_split {
            CursorIcon::ColResize
        } else if let Some(point) = self.state.pointer.position {
            if self.state.dropdown.is_none()
                && !self.state.modal.is_active()
                && self.state.split_hit.is_some_and(|r| r.contains(point))
            {
                CursorIcon::ColResize
            } else if self
                .state
                .controls
                .targets()
                .iter()
                .rev()
                .find(|t| t.bounds.contains(point))
                .is_some_and(|t| {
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

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.host.is_some() {
            return;
        }
        let mut host = WindowBuilder::new("Nori Component & Layout Showcase")
            .size([980, 780])
            .minimum_size([580, 460])
            .client_decorations(ResizeBorder::new(12.0).corner_extent(24.0))
            .build(event_loop)
            .expect("create demo window");
        let gpu = Gpu::new(host.surface_handle()).expect("initialize wgpu surface");
        host.show(false);
        host.native().request_redraw();
        self.host = Some(host);
        self.gpu = Some(gpu);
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
            WindowEvent::Focused(focused) => {
                self.state.window_active = focused;
                if focused && self.state.follow_system_glass {
                    self.state.glass = system_glass_settings();
                }
                self.request_redraw();
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                self.request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                let Some(host) = &self.host else { return };
                let point = host.content_position(position);
                self.state.pointer.position = Some(point);
                if self.state.dragging_split {
                    self.state.sidebar_width = point.x.clamp(180.0, 360.0);
                    self.request_redraw();
                    return;
                }
                if let Some(dropdown) = &mut self.state.dropdown
                    && dropdown.state.list.dragging()
                {
                    dropdown.state.list.drag(point);
                    self.request_redraw();
                    return;
                }
                if self.state.modal.current() == Some(&ActiveModal::Sheet)
                    && self.state.sheet_scroll.dragging()
                {
                    self.state.sheet_scroll.drag(point);
                    self.request_redraw();
                    return;
                }
                if self.state.sidebar_scroll.dragging() {
                    self.state.sidebar_scroll.drag(point);
                    self.request_redraw();
                    return;
                }
                if self.state.scroll.dragging() {
                    self.state.scroll.drag(point);
                    self.request_redraw();
                    return;
                }
                self.state.controls.motion(point, false);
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
                        entry.drag(geom.content, point);
                    } else if let Some(value) = self.state.controls.drag_slider(point, false, 0.1) {
                        self.state.apply_slider(action, value);
                    }
                }
                self.update_cursor();
                self.request_redraw();
            }
            WindowEvent::CursorLeft { .. } => {
                self.state.pointer.position = None;
                self.update_cursor();
                self.request_redraw();
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let pressed = state == ElementState::Pressed;
                self.state.pointer.pressed = pressed;
                if !pressed && self.state.dragging_split {
                    self.state.dragging_split = false;
                    self.request_redraw();
                    return;
                }
                if let Some(point) = self.state.pointer.position {
                    if pressed
                        && self.state.dropdown.is_none()
                        && !self.state.modal.is_active()
                        && self.state.split_hit.is_some_and(|r| r.contains(point))
                    {
                        self.state.dragging_split = true;
                        self.request_redraw();
                        return;
                    }
                    // Click outside open dropdown or modal dismisses it cleanly.
                    if pressed
                        && let Some(dropdown) = &self.state.dropdown
                        && dropdown.state.bounds.is_some_and(|b| !b.contains(point))
                    {
                        self.state.dropdown = None;
                        self.request_redraw();
                        return;
                    }
                    if pressed && self.state.modal.dismiss_at(point) {
                        self.request_redraw();
                        return;
                    }
                    if let Some(dropdown) = &mut self.state.dropdown {
                        if pressed && dropdown.state.list.begin_drag(point) {
                            self.request_redraw();
                            return;
                        }
                        if !pressed && dropdown.state.list.end_drag() {
                            self.request_redraw();
                            return;
                        }
                    } else if self.state.modal.current() == Some(&ActiveModal::Sheet) {
                        if pressed && self.state.sheet_scroll.begin_drag(point) {
                            self.request_redraw();
                            return;
                        }
                        if !pressed && self.state.sheet_scroll.end_drag() {
                            self.request_redraw();
                            return;
                        }
                    } else if !self.state.modal.is_active() {
                        if pressed && self.state.sidebar_scroll.begin_drag(point) {
                            self.request_redraw();
                            return;
                        }
                        if !pressed && self.state.sidebar_scroll.end_drag() {
                            self.request_redraw();
                            return;
                        }
                        if pressed && self.state.scroll.begin_drag(point) {
                            self.request_redraw();
                            return;
                        }
                        if !pressed && self.state.scroll.end_drag() {
                            self.request_redraw();
                            return;
                        }
                    }
                    let event = if pressed {
                        ControlEvent::Press(point)
                    } else {
                        ControlEvent::Release(point)
                    };
                    let dispatch = self.state.controls.dispatch(event);
                    if pressed && let Some(action) = self.state.controls.captured() {
                        if let Some(entry) = self.state.text_entry_mut(action) {
                            let content = entry.geometry().map(|g| g.content);
                            if let Some(rect) = content {
                                entry.press(rect, point, 1, false);
                            }
                            self.state.controls.focus(Some(action));
                        } else if let Some(value) =
                            self.state.controls.drag_slider(point, false, 0.1)
                        {
                            self.state.apply_slider(action, value);
                        }
                    } else if !pressed && let Some(entry) = self.state.active_text_entry() {
                        entry.release();
                    }
                    self.handle_dispatch(dispatch);
                }
            }
            WindowEvent::MouseWheel { delta, phase, .. } => {
                let scale = self
                    .host
                    .as_ref()
                    .map_or(1.0, |h| h.native().scale_factor());
                let behavior = self.state.theme().scroll_behavior();
                let dy = match delta {
                    MouseScrollDelta::PixelDelta(pixels) => -pixels.to_logical::<f32>(scale).y,
                    MouseScrollDelta::LineDelta(_, y) => -y * 40.0,
                };
                if let Some(dropdown) = &mut self.state.dropdown {
                    dropdown.state.list.set_scroll_behavior(behavior);
                    dropdown
                        .state
                        .list
                        .scroll_view(dy, behavior, ScrollInput::Wheel, false);
                    self.request_redraw();
                    return;
                }
                if self.state.modal.current() == Some(&ActiveModal::Sheet) {
                    self.state.sheet_scroll.set_scroll_behavior(behavior);
                    self.state
                        .sheet_scroll
                        .scroll_view(dy, behavior, ScrollInput::Wheel, false);
                    self.request_redraw();
                    return;
                }
                if self.state.modal.is_active() {
                    return;
                }
                let over_sidebar = self
                    .state
                    .pointer
                    .position
                    .zip(self.state.sidebar_bounds)
                    .is_some_and(|(pt, r)| r.contains(pt));
                if over_sidebar {
                    self.state.sidebar_scroll.set_scroll_behavior(behavior);
                    let input = match delta {
                        MouseScrollDelta::PixelDelta(_) => ScrollInput::Gesture,
                        MouseScrollDelta::LineDelta(_, _) => ScrollInput::Wheel,
                    };
                    if input == ScrollInput::Gesture && phase != TouchPhase::Cancelled {
                        self.state.sidebar_scroll.scroll(dy, false);
                    } else if input == ScrollInput::Wheel {
                        self.state.sidebar_scroll.scroll_view(
                            dy,
                            behavior,
                            ScrollInput::Wheel,
                            false,
                        );
                    }
                    if matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled) {
                        let _ = self
                            .state
                            .sidebar_scroll
                            .end_gesture(phase == TouchPhase::Cancelled);
                    }
                    self.request_redraw();
                    return;
                }
                self.state.scroll.set_scroll_behavior(behavior);
                match delta {
                    MouseScrollDelta::PixelDelta(pixels) => {
                        let logical = pixels.to_logical::<f32>(scale);
                        #[cfg(target_os = "macos")]
                        match nori_winit::macos_scroll_phase() {
                            Some(nori_winit::MacScrollPhase::Momentum) => {
                                self.state.trackpad_momentum = true;
                                if self.state.trackpad_active {
                                    self.state.trackpad_active = false;
                                    if self.state.scroll.end_gesture(false) {
                                        self.state.refresh_until =
                                            Some(Instant::now() + Duration::from_millis(1200));
                                    }
                                }
                            }
                            Some(nori_winit::MacScrollPhase::Touch) => {
                                self.state.scroll.catch_scroll();
                                self.state.trackpad_momentum = false;
                                if !matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled) {
                                    self.state.trackpad_active = true;
                                }
                            }
                            Some(nori_winit::MacScrollPhase::Wheel) => {
                                self.state.trackpad_momentum = false;
                                self.state.trackpad_active = false;
                            }
                            None if phase == TouchPhase::Started => {
                                let is_momentum = self
                                    .state
                                    .last_trackpad_end
                                    .is_some_and(|t| t.elapsed() <= Duration::from_millis(80));
                                self.state.trackpad_momentum = is_momentum;
                                self.state.trackpad_active = !is_momentum;
                                if !is_momentum {
                                    self.state.scroll.catch_scroll();
                                }
                            }
                            None => {}
                        }
                        #[cfg(not(target_os = "macos"))]
                        if phase == TouchPhase::Started {
                            let is_momentum = self
                                .state
                                .last_trackpad_end
                                .is_some_and(|t| t.elapsed() <= Duration::from_millis(40));
                            self.state.trackpad_momentum = is_momentum;
                            self.state.trackpad_active = !is_momentum;
                            if !is_momentum {
                                self.state.scroll.catch_scroll();
                            }
                        }
                        if phase != TouchPhase::Cancelled && logical.y != 0.0 {
                            let input = if self.state.trackpad_active {
                                ScrollInput::Gesture
                            } else if self.state.trackpad_momentum {
                                ScrollInput::Momentum
                            } else {
                                ScrollInput::Wheel
                            };
                            if input == ScrollInput::Gesture {
                                self.state
                                    .scroll
                                    .scroll(-logical.y, !self.state.refreshing());
                            } else {
                                self.state
                                    .scroll
                                    .scroll_view(-logical.y, behavior, input, false);
                            }
                        }
                        if matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled) {
                            let was_momentum = self.state.trackpad_momentum;
                            self.state.last_trackpad_end =
                                (!was_momentum && phase == TouchPhase::Ended).then(Instant::now);
                            self.state.trackpad_active = false;
                            if was_momentum {
                                self.state.trackpad_momentum = false;
                                self.state.scroll.end_momentum();
                            } else if self
                                .state
                                .scroll
                                .end_gesture(phase == TouchPhase::Cancelled)
                            {
                                self.state.refresh_until =
                                    Some(Instant::now() + Duration::from_millis(1200));
                            }
                        }
                    }
                    MouseScrollDelta::LineDelta(_, y) => {
                        self.state.scroll.scroll_view(
                            -y * 40.0,
                            behavior,
                            ScrollInput::Wheel,
                            false,
                        );
                    }
                }
                self.request_redraw();
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if matches!(event.logical_key, Key::Named(NamedKey::Escape)) {
                    if self.state.dropdown.take().is_some() || self.state.modal.close() {
                        self.request_redraw();
                        return;
                    }
                    self.state.controls.focus(None);
                    self.request_redraw();
                    return;
                }
                if let Some(dropdown) = &mut self.state.dropdown {
                    let nav_key = match &event.logical_key {
                        Key::Named(NamedKey::ArrowDown) => Some(DropdownKey::Next),
                        Key::Named(NamedKey::ArrowUp) => Some(DropdownKey::Previous),
                        Key::Named(NamedKey::Home) => Some(DropdownKey::First),
                        Key::Named(NamedKey::End) => Some(DropdownKey::Last),
                        Key::Named(NamedKey::Enter) => Some(DropdownKey::Activate),
                        _ => None,
                    };
                    if let Some(key) = nav_key {
                        let count = dropdown.filtered.len();
                        let picked = dropdown.state.navigate(key, count, None, |_| Some("item"));
                        if let Some(idx) = picked {
                            self.state.activate(Action::DropdownPick(idx));
                        }
                        self.request_redraw();
                        return;
                    }
                }
                let focused = self.state.controls.focused();
                if let Some(entry) = self.state.active_text_entry() {
                    let mut edited = false;
                    match &event.logical_key {
                        Key::Named(NamedKey::Backspace) => {
                            entry.delete(true, false);
                            edited = true;
                        }
                        Key::Named(NamedKey::Delete) => {
                            entry.delete(false, false);
                            edited = true;
                        }
                        Key::Named(NamedKey::ArrowLeft) => {
                            entry.move_cursor(Movement::Character(-1), false);
                        }
                        Key::Named(NamedKey::ArrowRight) => {
                            entry.move_cursor(Movement::Character(1), false);
                        }
                        Key::Named(NamedKey::Home) => {
                            entry.move_cursor(Movement::LineEnd(-1), false);
                        }
                        Key::Named(NamedKey::End) => {
                            entry.move_cursor(Movement::LineEnd(1), false);
                        }
                        Key::Named(NamedKey::Enter) => {
                            if focused == Some(Action::AlertInput) {
                                self.state.activate(Action::AlertConfirm);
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
                        if focused == Some(Action::Search) {
                            self.state.scroll.set_offset(0.0);
                        } else if focused == Some(Action::DropdownSearch) {
                            self.state.refilter_dropdown();
                        }
                    }
                    self.request_redraw();
                } else if matches!(event.logical_key, Key::Named(NamedKey::Space)) {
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
                let (Some(host), Some(gpu)) = (&self.host, &mut self.gpu) else {
                    return;
                };
                let physical = host.native().inner_size();
                if physical.width == 0 || physical.height == 0 {
                    return;
                }
                let scale = host.native().scale_factor() as f32;
                let logical = vec2(
                    physical.width as f32 / scale,
                    physical.height as f32 / scale,
                );
                let caption_inset = host
                    .native_caption_insets()
                    .map_or(0.0, |(leading, _)| leading);
                self.state.window_active = host.active();

                let canvas = Canvas::new([physical.width, physical.height]);
                canvas.save();
                canvas.transform(Affine2::from_scale(Vec2::splat(scale)));
                self.state.draw(&canvas, logical, caption_inset);
                canvas.restore();

                let clear = self.state.theme().colors.window_bg;
                let _ = gpu
                    .presenter
                    .present_with(&mut gpu.renderer, &canvas, clear, || {});

                if self.state.controls.animating || self.state.refreshing() {
                    self.redraw_deadline = None;
                    host.native().request_redraw();
                } else if let Some(deadline) = self.state.controls.next_redraw() {
                    self.redraw_deadline = Some(deadline);
                    event_loop.set_control_flow(ControlFlow::WaitUntil(deadline));
                } else {
                    self.redraw_deadline = None;
                    event_loop.set_control_flow(ControlFlow::Wait);
                }
                self.update_cursor();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if !self.occluded
            && let Some(deadline) = self.redraw_deadline
            && Instant::now() >= deadline
        {
            self.redraw_deadline = None;
            self.request_redraw();
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--snapshot") {
        let path = args
            .get(pos + 1)
            .map(String::as_str)
            .unwrap_or("target/demo.png");
        let mut state = DemoState::default();
        state.dark = args.iter().any(|a| a == "--dark");
        state.simulate_unfocused = args.iter().any(|a| a == "--unfocused");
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
                "buttons" => Section::Buttons,
                "controls" => Section::Controls,
                "forms" => Section::Forms,
                "overlays" => Section::Overlays,
                "layouts" => Section::Layouts,
                _ => Section::All,
            };
        }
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
            state.draw(&canvas, logical, 76.0);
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
    let event_loop = EventLoop::new().expect("create event loop");
    let mut app = App {
        host: None,
        gpu: None,
        state: DemoState::default(),
        last_cursor: CursorIcon::Default,
        occluded: false,
        redraw_deadline: None,
    };
    event_loop.run_app(&mut app).expect("run Nori demo");
}
