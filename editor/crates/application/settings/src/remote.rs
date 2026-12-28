//! Typed settings documents and commands shared by the settings store and Nori.

use panko::Color;
use panko_core::fraction_scaled_integer;
use shrimply_i18n::text;
use shrimply_project_document::project::FontFamily;

use super::{
    AUDIO_TRANSITION_DURATION_SCALE, GPU_MEMORY_SCALE, IntegerRange, SettingId as Id, SettingPage,
    SharedSettings, VISUAL_DURATION_SCALE, snapshot,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServerKind {
    Inference,
    Project,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TrustKind {
    File,
    Folder,
}

#[derive(Clone, Debug)]
pub enum ServerCommand {
    Add(String),
    Edit {
        previous: String,
        url: String,
    },
    Remove(String),
    Check(String),
    Device {
        url: String,
        device: String,
    },
    Config {
        kind: ServerKind,
        url: String,
    },
    CloseConfig,
    Discover(ServerKind),
    ProjectCheck(String),
    ProjectRemove(String),
    ProjectSignIn {
        previous: Option<String>,
        address: String,
        username: String,
        password: String,
    },
}

#[derive(Clone, Debug)]
pub enum ShortcutCommand {
    Set { key: String, chord: Option<String> },
    Clear(String),
    Reset(String),
    Presets,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug)]
pub enum TrustCommand {
    Pick(Option<TrustKind>),
    Cancel(String),
    Add {
        picker: String,
        retry_on_error: bool,
    },
    Remove {
        kind: TrustKind,
        path_bytes: Vec<u8>,
    },
    Info {
        kind: TrustKind,
        path_bytes: Vec<u8>,
    },
    Show {
        kind: TrustKind,
        path_bytes: Vec<u8>,
    },
}

#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
#[derive(Clone, Debug)]
pub enum CopilotCommand {
    Install,
    Login,
    Logout,
    Cancel(u64),
    BrowserOpened {
        login: u64,
        success: bool,
    },
    Message {
        login: u64,
        id: serde_json::Value,
        choice: Option<usize>,
    },
    SetInline(bool),
}

#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
#[derive(Clone, Debug)]
pub enum CodecCommand {
    Install(String),
    Cancel,
    Accept,
    Enable { codec: String, value: bool },
}

#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
#[derive(Clone, Debug)]
pub enum DesktopCommand {
    BlenderPick,
    BlenderCancel,
    BlenderClear,
    BlenderSet,
    ChromePick,
    ChromeCancel,
    ChromeClear,
    ChromeSet,
    CliInstall,
    Copilot(CopilotCommand),
    Codec(CodecCommand),
}

#[derive(Clone, Debug)]
pub enum SettingsCommand {
    SetBool {
        id: Id,
        value: bool,
    },
    SetChoice {
        id: Id,
        value: i64,
    },
    SetNumber {
        id: Id,
        value: String,
    },
    SetText {
        id: Id,
        value: String,
    },
    SetColor {
        id: Id,
        color: Color<u8>,
    },
    FontSelectNative {
        family: FontFamily,
    },
    GoogleAiApiKey(Option<String>),
    HttpCacheClear,
    CategorySearch(String),
    Close,
    CloseDialog,
    CopyCode(String),
    OpenBrowserLink(String),
    Server(ServerCommand),
    Shortcut(ShortcutCommand),
    #[cfg(not(target_arch = "wasm32"))]
    Trust(TrustCommand),
    #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
    Desktop(DesktopCommand),
}

#[derive(Clone, Debug, Default)]
pub struct SettingsDocument {
    pub pages: Vec<SettingsPage>,
    pub header_action: Option<HeaderAction>,
    pub server_config: Option<ServerConfigPanel>,
    pub copilot_login: Option<CopilotLogin>,
    pub source_picker: Option<SourcePicker>,
    pub dialog: Option<SettingsNotice>,
    pub async_dialog: Option<SettingsNotice>,
    pub server_discovery: Option<DiscoveryState>,
    pub project_server_sign_in: SignInState,
    pub search_results: Option<Vec<SearchResult>>,
}

impl SettingsDocument {
    pub fn new(pages: impl IntoIterator<Item = SettingsPage>) -> Self {
        Self {
            pages: pages.into_iter().collect(),
            ..Default::default()
        }
    }

    pub fn page_mut(&mut self, id: &str) -> Option<&mut SettingsPage> {
        self.pages.iter_mut().find(|page| page.id == id)
    }
}

#[derive(Clone, Debug)]
pub struct HeaderAction {
    pub category: Option<String>,
    pub action: SettingsAction,
}

#[derive(Clone, Debug)]
pub struct ServerConfigPanel {
    pub title: String,
    pub groups: Vec<SettingsGroup>,
}

#[derive(Clone, Debug)]
pub struct SettingsPage {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub color: Color,
    pub searchable: bool,
    pub groups: Vec<SettingsGroup>,
}

impl SettingsPage {
    pub fn new(
        id: impl Into<String>,
        label: &str,
        icon: impl Into<String>,
        color: Color,
        groups: Vec<SettingsGroup>,
    ) -> Self {
        Self {
            id: id.into(),
            label: text(label).into_owned(),
            icon: icon.into(),
            color,
            searchable: true,
            groups,
        }
    }

    pub fn for_setting(page: SettingPage, groups: Vec<SettingsGroup>) -> Self {
        Self::new(
            format!("preferences:{}", page.id()),
            page.title(),
            page.icon(),
            page.color(),
            groups,
        )
    }
}

#[derive(Clone, Debug)]
pub struct SettingsGroup {
    pub id: &'static str,
    pub label: String,
    pub header_action: Option<SettingsAction>,
    pub rows: Vec<SettingsRow>,
}

impl SettingsGroup {
    pub fn new(label: &str, rows: Vec<SettingsRow>) -> Self {
        Self {
            id: "",
            label: if label.is_empty() {
                String::new()
            } else {
                text(label).into_owned()
            },
            header_action: None,
            rows,
        }
    }

    pub fn with_header_action(mut self, action: SettingsAction) -> Self {
        self.header_action = Some(action);
        self
    }
}

#[derive(Clone, Debug, Default)]
pub struct SettingsListRow {
    pub label: String,
    pub subtitle: String,
    pub icon: String,
    pub suffix_icon: String,
    pub enabled: bool,
    pub selected: bool,
    pub select: Option<SettingsCommand>,
    pub actions: Vec<SettingsAction>,
}

#[derive(Clone, Debug)]
pub struct FormField {
    pub label: String,
    pub value: String,
    pub password: bool,
}

#[derive(Clone, Debug)]
pub enum FormSubmit {
    ComputeServerAdd,
    ComputeServerEdit(String),
    ProjectServerSignIn(Option<String>),
    SettingText(Id),
    GoogleAiApiKey,
}

#[derive(Clone, Debug)]
pub struct FormSpec {
    pub title: String,
    pub fields: Vec<FormField>,
    pub confirm_label: String,
    pub cancel_label: String,
    pub pending_label: Option<String>,
    pub probe_server: bool,
    pub discover_servers: Option<ServerKind>,
    pub submit: FormSubmit,
}

#[derive(Clone, Debug)]
pub struct ShortcutPrompt {
    pub title: String,
    pub instruction: String,
    pub confirm_label: String,
    pub command_key: String,
    pub clear: SettingsAction,
    pub reset: SettingsAction,
}

#[derive(Clone, Debug)]
pub enum FormTarget {
    Editor(FormSpec),
    Shortcut(Box<ShortcutPrompt>),
}

#[derive(Clone, Debug)]
pub enum ActionTarget {
    Command(SettingsCommand),
    Form(FormTarget),
}

#[derive(Clone, Debug)]
pub struct SettingsAction {
    pub label: String,
    pub icon: String,
    pub enabled: bool,
    pub target: ActionTarget,
}

impl SettingsAction {
    pub fn new(label: impl Into<String>, target: ActionTarget) -> Self {
        Self {
            label: label.into(),
            icon: String::new(),
            enabled: true,
            target,
        }
    }
    pub fn command(label: impl Into<String>, command: SettingsCommand) -> Self {
        Self::new(label, ActionTarget::Command(command))
    }
    pub fn form(label: impl Into<String>, form: FormTarget) -> Self {
        Self::new(label, ActionTarget::Form(form))
    }
    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = icon.into();
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

#[derive(Clone, Debug)]
pub enum ControlKind {
    Text(String),
    Loading,
    Toggle {
        selected: bool,
        command: SettingsCommand,
    },
    Choice {
        display: String,
        selected: Option<usize>,
        choices: Vec<SettingsAction>,
    },
    Number {
        id: Id,
        value: i64,
        range: IntegerRange,
    },
    Color {
        id: Id,
        color: Color<u8>,
    },
    Font {
        display: String,
        google: bool,
    },
    Actions(Vec<SettingsAction>),
    Shortcut {
        display: String,
        prompt: Box<ShortcutPrompt>,
    },
    List {
        kind: &'static str,
        radio: bool,
        actions_label: String,
        rows: Vec<SettingsListRow>,
        add: Option<SettingsAction>,
    },
}

#[derive(Clone, Debug)]
pub struct SettingsRow {
    pub label: String,
    pub subtitle: String,
    pub selector: Option<String>,
    pub enabled: bool,
    pub search_keywords: Vec<String>,
    pub kind: ControlKind,
}

impl SettingsRow {
    pub fn new(label: impl Into<String>, kind: ControlKind) -> Self {
        Self {
            label: label.into(),
            subtitle: String::new(),
            selector: None,
            enabled: true,
            search_keywords: Vec::new(),
            kind,
        }
    }
    pub fn text(label: impl Into<String>, display: impl Into<String>) -> Self {
        Self::new(label, ControlKind::Text(display.into()))
    }
    pub fn loading(label: &str) -> Self {
        Self::new(text(label), ControlKind::Loading)
    }
    pub fn actions(
        label: impl Into<String>,
        subtitle: impl Into<String>,
        actions: Vec<SettingsAction>,
    ) -> Self {
        Self::new(label, ControlKind::Actions(actions)).subtitle(subtitle)
    }
    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = subtitle.into();
        self
    }
    pub fn selector(mut self, selector: impl Into<String>) -> Self {
        self.selector = Some(selector.into());
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn keywords(mut self, keywords: Vec<String>) -> Self {
        self.search_keywords = keywords;
        self
    }
}

#[derive(Clone, Debug)]
pub struct CopilotNotice {
    pub body: String,
    pub close_label: String,
    pub choices: Vec<SettingsAction>,
    pub close_command: SettingsCommand,
}

#[derive(Clone, Debug)]
pub struct CopilotLogin {
    pub login: u64,
    pub browser: Option<String>,
    pub instruction: String,
    pub copy_label: String,
    pub browser_label: String,
    pub code: Option<String>,
    pub browser_link: Option<String>,
    pub notice: Option<CopilotNotice>,
}

#[derive(Clone, Debug)]
pub struct SourcePicker {
    pub title: String,
    pub accept_label: String,
    pub folder: bool,
    pub mixed: bool,
    pub complete: SettingsCommand,
    pub cancel: SettingsCommand,
}

#[derive(Clone, Debug)]
pub struct SettingsNotice {
    pub title: String,
    pub body: String,
    pub close_label: String,
    pub document_layout: bool,
    pub command: Option<SettingsCommand>,
    pub choices: Vec<SettingsAction>,
}

#[derive(Clone, Debug)]
pub struct DiscoveredServerInfo {
    pub label: String,
    pub url: String,
}

#[derive(Clone, Debug, Default)]
pub struct DiscoveryState {
    pub pending: bool,
    pub message: String,
    pub servers: Vec<DiscoveredServerInfo>,
}

#[derive(Clone, Debug, Default)]
pub struct SignInState {
    pub pending: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SearchResult {
    pub category: String,
    pub label: String,
    pub context: String,
    pub icon: String,
    pub section: usize,
    pub row: Option<usize>,
}

pub fn server_info_row(label: &str, display: &str) -> SettingsRow {
    SettingsRow::text(text(label), display)
}

pub fn server_url_row(url: &str, action: SettingsAction) -> SettingsRow {
    SettingsRow::actions(text("Server URL"), url, vec![action])
}

pub fn server_connection(
    rows: Vec<SettingsRow>,
    enabled: bool,
    command: SettingsCommand,
) -> SettingsGroup {
    SettingsGroup::new("Connection", rows).with_header_action(
        SettingsAction::command(text("Check Connection"), command).enabled(enabled),
    )
}

fn choice_control(
    id: Id,
    current: usize,
    labels: impl Iterator<Item = &'static str>,
) -> ControlKind {
    let choices: Vec<_> = labels
        .enumerate()
        .map(|(i, label)| {
            SettingsAction::command(
                text(label),
                SettingsCommand::SetChoice {
                    id,
                    value: i as i64,
                },
            )
        })
        .collect();
    ControlKind::Choice {
        display: choices[current].label.clone(),
        selected: Some(current),
        choices,
    }
}

fn setting_row(s: &super::SettingsSnapshot, id: Id) -> SettingsRow {
    let p = id.presentation();
    let aliases: &[&str] = match id {
        Id::CaptionFontSize | Id::CaptionBackgroundColor => &["Subtitles", "Closed Captions"],
        Id::DefaultTextFontFamily => &["Typeface", "Typography"],
        Id::GpuHostMemory => &["RAM", "Memory"],
        Id::TimelineSnapRadius => &["Magnet", "Snapping"],
        Id::TimelineWheelDirection
        | Id::TimelineWheelAxis
        | Id::TimelineTrackpadDirection
        | Id::TimelineTrackpadAxes => &["Scroll", "Trackpad", "Touchpad"],
        Id::YtDlpBinary => &["YouTube", "Twitter", "Paste Media"],
        _ => &[],
    };
    let keywords: Vec<_> = aliases
        .iter()
        .chain(p.choices)
        .map(|w| text(w).into_owned())
        .chain(std::iter::once(id.key().replace('-', " ")))
        .collect();
    if !p.available {
        return SettingsRow::text(text(p.label), text("Unavailable on this platform"))
            .keywords(keywords);
    }
    let label = text(p.label).into_owned();
    let toggle = |selected| ControlKind::Toggle {
        selected,
        command: SettingsCommand::SetBool {
            id,
            value: !selected,
        },
    };
    let choice = |current| choice_control(id, current, p.choices.iter().copied());
    let number = |value| ControlKind::Number {
        id,
        value,
        range: id.integer_range().expect("numeric settings have ranges"),
    };
    let kind = match id {
        Id::Language => choice_control(
            id,
            shrimply_i18n::language_index(s.language).expect("validated language"),
            shrimply_i18n::LANGUAGES.iter().map(|&(_, name)| name),
        ),
        Id::PreviewZoomPan => toggle(s.preview_zoom_pan_enabled),
        Id::PreviewControlsVisible => toggle(s.preview_controls_visible),
        Id::PreviewVideoRecording => toggle(s.preview_video_recording),
        Id::PreviewUpsampleMethod => choice(s.preview_upsample_method as usize),
        Id::PreviewDownsampleMethod => choice(s.preview_downsample_method as usize),
        Id::CaptionFontSize => number(s.caption_font_size.round() as i64),
        Id::DefaultVisualDuration => number(fraction_scaled_integer(
            s.default_visual_duration.seconds,
            VISUAL_DURATION_SCALE,
        )),
        Id::TimelineSnapRadius => number(i64::from(s.timeline_snap_radius_px)),
        Id::TimelineSelectionFollowsPlayhead => toggle(s.timeline_selection_follows_playhead),
        Id::TimelineScrubStopsPlayback => toggle(s.timeline_scrub_stops_playback),
        Id::TimelinePlayheadFollow => choice(s.timeline_playhead_follow as usize),
        Id::TimelineWheelDirection => choice(s.timeline_wheel_direction as usize),
        Id::TimelineWheelAxis => choice(s.timeline_wheel_axis as usize),
        Id::TimelineTrackpadDirection => choice(s.timeline_trackpad_direction as usize),
        Id::TimelineTrackpadAxes => choice(s.timeline_trackpad_axes as usize),
        Id::TimelineScrollSpeed => number(i64::from(s.timeline_scroll_speed_pct)),
        Id::DefaultAudioTransitionDuration => number(fraction_scaled_integer(
            s.default_audio_transition_duration.seconds,
            AUDIO_TRANSITION_DURATION_SCALE,
        )),
        Id::PreviewPadding => number(i64::from(s.preview_padding_px)),
        Id::PreviewShadowSize => number(i64::from(s.preview_shadow_size_px)),
        Id::WebGpuPower => choice(s.webgpu_power as usize),
        Id::TemporalDecoderPoolSize => number(i64::from(s.temporal_decoder_pool_size)),
        Id::GpuHostMemory => number(fraction_scaled_integer(
            s.gpu_host_memory_gib,
            GPU_MEMORY_SCALE,
        )),
        Id::CaptionBackgroundColor => ControlKind::Color {
            id,
            color: s.caption_background_color,
        },
        Id::TextSelectionColor => ControlKind::Color {
            id,
            color: s.text_selection_color,
        },
        Id::DefaultTextFontFamily => ControlKind::Font {
            display: s.default_text_font_family.name().to_owned(),
            google: matches!(s.default_text_font_family, FontFamily::GoogleFonts { .. }),
        },
        Id::BlenderBinary | Id::ChromeBinary | Id::YtDlpBinary => {
            let binary = match id {
                Id::BlenderBinary => s.blender_binary.as_deref(),
                Id::ChromeBinary => s.chrome_binary.as_deref(),
                _ => Some(std::path::Path::new(&s.yt_dlp_binary)),
            };
            ControlKind::Actions(vec![SettingsAction::form(
                label.clone(),
                FormTarget::Editor(FormSpec {
                    title: label.clone(),
                    fields: vec![FormField {
                        label: String::new(),
                        value: binary
                            .map_or_else(String::new, |p| p.to_string_lossy().into_owned()),
                        password: false,
                    }],
                    confirm_label: text("Apply").into_owned(),
                    cancel_label: text("Cancel").into_owned(),
                    pending_label: None,
                    probe_server: false,
                    discover_servers: None,
                    submit: FormSubmit::SettingText(id),
                }),
            )])
        }
    };
    SettingsRow::new(label, kind)
        .subtitle(text(p.subtitle))
        .selector(id.key())
        .keywords(keywords)
}

pub(crate) fn setting_pages<const N: usize>(
    store: &SharedSettings,
    pages: [SettingPage; N],
    active: Option<SettingPage>,
    mut servers: Option<SettingsGroup>,
) -> [SettingsPage; N] {
    let snap = snapshot(store);
    pages.map(|page| {
        if active.is_some_and(|only| only != page) {
            return SettingsPage::for_setting(page, Vec::new());
        }
        let mut page_groups = Vec::new();
        for &group_label in page.groups() {
            if page == SettingPage::Servers && group_label == "Inference Servers" {
                if let Some(group) = servers.take() {
                    page_groups.push(group);
                }
                continue;
            }
            let rows: Vec<_> = Id::ALL
                .iter()
                .copied()
                .filter(|&id| {
                    let p = id.presentation();
                    p.in_settings && p.category == page && p.group == group_label
                })
                .map(|id| setting_row(&snap, id))
                .collect();
            #[cfg(target_os = "android")]
            let mut rows = rows;
            #[cfg(target_os = "android")]
            match (page, group_label) {
                (SettingPage::Integrations, "Command Line") => {
                    rows.push(SettingsRow::text(
                        text("CLI"),
                        text("Unavailable on this platform"),
                    ));
                }
                (SettingPage::Performance, "Acceleration Device") => {
                    rows.push(server_info_row("Acceleration Device", "Vulkan"));
                }
                _ => {}
            }
            if !rows.is_empty() {
                page_groups.push(SettingsGroup::new(group_label, rows));
            }
        }
        SettingsPage::for_setting(page, page_groups)
    })
}
