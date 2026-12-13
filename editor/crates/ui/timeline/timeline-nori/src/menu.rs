pub type ContextItemKind = shrimply_timeline_edit::TrackKind;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContextMenuAction {
    ShowTools,
    ShowTrackControls,
    ShowAudioMonitor,
    ShowBeats,
    SplitSelected,
    SplitAll,
    AddToTrack,
    RecordAudio,
    RecordVideo,
    SelectRecordingSource(usize),
    InspectProperties,
    DeleteTrack,
    Copy,
    Cut,
    Paste,
    AdjustClipSpeed,
    ReplaceProperties,
    PasteModifiers,
    ShowInFolder,
    FoldSequence,
    UnlinkFolder,
    AddFolderTrackTop,
    AddFolderTrackBottom,
    CopyFrame,
    SaveFrame,
    EnableBeatDetection,
    DisableBeatDetection,
    ExportAudio,
    Transcribe,
    RemoveSilences,
    GenerateSpeech,
    AddCommentTrack,
    AddCaptionTrack,
    AddVideoTrack,
    AddAudioTrack,
    MoveOutOfSequence,
    Group,
    Ungroup,
    DeleteFoldedTrack,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VideoFrameSelection {
    Items,
    Tracks,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContextMenuRequest {
    SetTimelineClipboardMarker,
    PasteFromClipboard,
    AdjustClipSpeed,
    CopyFrame(VideoFrameSelection),
    SaveFrame(VideoFrameSelection),
    ShowInFolder,
    ExportAudio,
    Transcribe,
    RemoveSilences,
    GenerateSpeech,
    DeleteFoldedTrack { clip_count: usize },
    DeleteTracks { clip_count: usize },
}

pub const TIMELINE_CLIPBOARD_MARKER: &str = "shrimply timeline items";

impl ContextMenuAction {
    pub(crate) const VISIBILITY: [Self; 4] = [
        Self::ShowTools,
        Self::ShowTrackControls,
        Self::ShowAudioMonitor,
        Self::ShowBeats,
    ];

    pub fn text(self) -> std::borrow::Cow<'static, str> {
        shrimply_i18n::text(self.label())
    }

    pub const fn icon(self) -> Option<&'static str> {
        match self {
            Self::Copy => Some("edit-copy-symbolic"),
            Self::Cut => Some("edit-cut-symbolic"),
            Self::Paste => Some("edit-paste-symbolic"),
            Self::InspectProperties => Some("document-properties-symbolic"),
            _ => None,
        }
    }

    const fn meta(self) -> (&'static str, &'static str) {
        match self {
            Self::ShowTools => ("show-tools", "Show tools"),
            Self::ShowTrackControls => ("show-track-controls", "Show track controls"),
            Self::ShowAudioMonitor => ("show-audio-monitor", "Show audio monitor"),
            Self::ShowBeats => ("show-beats", "Show beats"),
            Self::SplitSelected => ("split-selected", "Cut selected"),
            Self::SplitAll => ("split-all", "Cut all"),
            Self::AddToTrack => ("add-to-track", "Add clip…"),
            Self::RecordAudio => ("record-audio", "Record audio"),
            Self::RecordVideo => ("record-video", "Record video"),
            Self::SelectRecordingSource(_) => ("recording-source", "Recording source"),
            Self::InspectProperties => ("inspect-properties", "Properties"),
            Self::DeleteTrack => ("delete-track", "Delete Track"),
            Self::Copy => ("copy", "Copy"),
            Self::Cut => ("cut", "Cut"),
            Self::Paste => ("paste", "Paste"),
            Self::AdjustClipSpeed => ("adjust-clip-speed", "Speed"),
            Self::ReplaceProperties => ("replace-properties", "Replace Properties"),
            Self::PasteModifiers => ("paste-modifiers", "Paste Modifiers"),
            Self::ShowInFolder => ("show-folder", "Show in Folder"),
            Self::FoldSequence => ("fold-sequence", "Fold Sequence"),
            Self::UnlinkFolder => ("unlink-folder", "Unlink Folder"),
            Self::AddFolderTrackTop => ("add-folder-track-top", "Add Track at Top"),
            Self::AddFolderTrackBottom => ("add-folder-track-bottom", "Add Track at Bottom"),
            Self::CopyFrame => ("copy-frame", "Copy Frame"),
            Self::SaveFrame => ("save-frame", "Save Frame…"),
            Self::EnableBeatDetection => ("beat-detection", "Enable Beat Detection"),
            Self::DisableBeatDetection => ("beat-detection", "Disable Beat Detection"),
            Self::ExportAudio => ("export-audio", "Export Audio…"),
            Self::Transcribe => ("transcribe", "Transcribe"),
            Self::RemoveSilences => ("remove-silences", "Remove Silences"),
            Self::GenerateSpeech => ("generate-speech", "Generate Speech"),
            Self::AddCommentTrack => ("add-comment-track", "Add Comment Track"),
            Self::AddCaptionTrack => ("add-caption-track", "Add Caption Track"),
            Self::AddVideoTrack => ("add-video-track", "Add Video Track"),
            Self::AddAudioTrack => ("add-audio-track", "Add Audio Track"),
            Self::MoveOutOfSequence => ("move-out-of-sequence", "Move Out"),
            Self::Group => ("group", "Group"),
            Self::Ungroup => ("ungroup", "Ungroup"),
            Self::DeleteFoldedTrack => ("delete-folded-track", "Delete Track"),
        }
    }

    pub const fn id(self) -> &'static str {
        self.meta().0
    }

    pub const fn label(self) -> &'static str {
        self.meta().1
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ContextMenuItem {
    pub action: ContextMenuAction,
    pub enabled: bool,
    pub checked: Option<bool>,
}

impl ContextMenuItem {
    pub const fn new(action: ContextMenuAction) -> Self {
        Self { action, enabled: true, checked: None }
    }

    pub const fn enabled(action: ContextMenuAction, enabled: bool) -> Self {
        Self { action, enabled, checked: None }
    }

    pub fn key(self) -> std::borrow::Cow<'static, str> {
        match self.action {
            ContextMenuAction::SelectRecordingSource(i) => format!("recording-source-{i}").into(),
            action => action.id().into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ContextMenuControl {
    AudioTrackGain { db: f32 },
}

impl ContextMenuControl {
    pub fn label(self) -> std::borrow::Cow<'static, str> {
        shrimply_i18n::text("Gain Offset")
    }
    pub fn value(self) -> f64 {
        let Self::AudioTrackGain { db } = self;
        f64::from(db)
    }
    pub const fn minimum(self) -> f64 {
        shrimply_project_document::AUDIO_TRACK_GAIN_MIN_DB as f64
    }
    pub const fn maximum(self) -> f64 {
        shrimply_project_document::AUDIO_TRACK_GAIN_MAX_DB as f64
    }
    pub const fn step(self) -> f64 {
        0.5
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ContextMenuEntry {
    Action(ContextMenuItem),
    Control(ContextMenuControl),
}

pub type ContextMenuSection = Vec<ContextMenuEntry>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContextMenu {
    pub sections: Vec<ContextMenuSection>,
    pub(crate) source_names: Vec<String>,
}

impl ContextMenu {
    pub fn label(&self, item: ContextMenuItem) -> std::borrow::Cow<'_, str> {
        match item.action {
            ContextMenuAction::SelectRecordingSource(i) => self.source_names[i].as_str().into(),
            action => action.text(),
        }
    }

    pub fn actions(&self) -> impl Iterator<Item = ContextMenuItem> + '_ {
        self.sections.iter().flatten().filter_map(|e| match e {
            ContextMenuEntry::Action(item) => Some(*item),
            ContextMenuEntry::Control(_) => None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemMenuContext {
    pub kind: ContextItemKind,
    pub can_replace_properties: bool,
    pub can_paste_modifiers: bool,
    pub has_file: bool,
    pub foldable: bool,
    pub unlinkable_folder: bool,
    pub folder: bool,
    pub can_adjust_speed: bool,
    pub enable_beat_detection: bool,
    pub can_remove_silences: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrackMenuContext {
    Comment,
    Caption,
    Video,
    Audio {
        can_remove_silences: bool,
        gain_db: f32,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FoldedItemMenuContext {
    pub groupable: bool,
    pub ungroupable: bool,
    pub folder: bool,
    pub can_replace_properties: bool,
    pub can_paste_modifiers: bool,
}

fn actions(items: &[ContextMenuItem]) -> ContextMenuSection {
    items.iter().copied().map(ContextMenuEntry::Action).collect()
}

fn property_transfer_section(replace: bool, modifiers: bool) -> ContextMenuSection {
    actions(&[
        ContextMenuItem::enabled(ContextMenuAction::ReplaceProperties, replace),
        ContextMenuItem::enabled(ContextMenuAction::PasteModifiers, modifiers),
    ])
}

fn kind_media_actions(
    kind: ContextItemKind,
    beat_action: Option<ContextMenuAction>,
    can_remove_silences: bool,
) -> ContextMenuSection {
    use ContextMenuAction as A;
    match kind {
        ContextItemKind::Comment => Vec::new(),
        ContextItemKind::Caption => actions(&[ContextMenuItem::new(A::GenerateSpeech)]),
        ContextItemKind::Video => actions(&[ContextMenuItem::new(A::CopyFrame), ContextMenuItem::new(A::SaveFrame)]),
        ContextItemKind::Audio => {
            let mut items = Vec::with_capacity(4);
            if let Some(beat) = beat_action {
                items.push(ContextMenuItem::new(beat));
            }
            items.push(ContextMenuItem::new(A::ExportAudio));
            items.push(ContextMenuItem::new(A::Transcribe));
            if can_remove_silences {
                items.push(ContextMenuItem::new(A::RemoveSilences));
            }
            actions(&items)
        }
    }
}

pub fn item_context_menu(ctx: ItemMenuContext) -> ContextMenu {
    use ContextMenuAction as A;
    let mut sections = vec![actions(&[
        ContextMenuItem::new(A::InspectProperties),
        ContextMenuItem::new(A::Copy),
        ContextMenuItem::new(A::Cut),
    ])];
    if matches!(ctx.kind, ContextItemKind::Video | ContextItemKind::Audio) {
        sections.push(property_transfer_section(ctx.can_replace_properties, ctx.can_paste_modifiers));
    }
    if ctx.has_file {
        sections.push(actions(&[ContextMenuItem::new(A::ShowInFolder)]));
    }
    let mut sequence = Vec::new();
    if ctx.foldable {
        sequence.push(ContextMenuItem::new(A::FoldSequence));
    }
    if ctx.unlinkable_folder {
        sequence.push(ContextMenuItem::new(A::UnlinkFolder));
    }
    if ctx.folder {
        sequence.extend([ContextMenuItem::new(A::AddFolderTrackTop), ContextMenuItem::new(A::AddFolderTrackBottom)]);
    }
    if !sequence.is_empty() {
        sections.push(actions(&sequence));
    }
    if ctx.can_adjust_speed {
        sections.push(actions(&[ContextMenuItem::new(A::AdjustClipSpeed)]));
    }
    let beat = if ctx.enable_beat_detection { A::EnableBeatDetection } else { A::DisableBeatDetection };
    let media = kind_media_actions(ctx.kind, Some(beat), ctx.can_remove_silences);
    if !media.is_empty() {
        sections.push(media);
    }
    ContextMenu { sections, ..Default::default() }
}

pub fn empty_track_context_menu() -> ContextMenu {
    use ContextMenuAction as A;
    ContextMenu {
        sections: vec![actions(&[
            ContextMenuItem::new(A::AddCommentTrack),
            ContextMenuItem::new(A::AddCaptionTrack),
            ContextMenuItem::new(A::AddVideoTrack),
            ContextMenuItem::new(A::AddAudioTrack),
        ])],
        ..Default::default()
    }
}

pub fn track_context_menu(ctx: TrackMenuContext) -> ContextMenu {
    use ContextMenuAction as A;
    let mut sections = vec![actions(&[ContextMenuItem::new(A::InspectProperties)])];
    let (kind, can_remove_silences, gain_db) = match ctx {
        TrackMenuContext::Comment => (ContextItemKind::Comment, false, None),
        TrackMenuContext::Caption => (ContextItemKind::Caption, false, None),
        TrackMenuContext::Video => (ContextItemKind::Video, false, None),
        TrackMenuContext::Audio { can_remove_silences, gain_db } => {
            (ContextItemKind::Audio, can_remove_silences, Some(gain_db))
        }
    };
    let media = kind_media_actions(kind, None, can_remove_silences);
    if !media.is_empty() {
        sections.push(media);
    }
    if let Some(db) = gain_db {
        sections.push(vec![ContextMenuEntry::Control(ContextMenuControl::AudioTrackGain { db })]);
    }
    sections.extend(empty_track_context_menu().sections);
    sections.push(actions(&[ContextMenuItem::new(A::DeleteTrack)]));
    ContextMenu { sections, ..Default::default() }
}

pub fn folded_item_context_menu(ctx: FoldedItemMenuContext) -> ContextMenu {
    use ContextMenuAction as A;
    let mut sections = vec![
        actions(&[ContextMenuItem::new(A::MoveOutOfSequence)]),
        actions(&[ContextMenuItem::new(A::InspectProperties)]),
    ];
    let mut grouping = Vec::new();
    if ctx.groupable {
        grouping.push(ContextMenuItem::new(A::Group));
    }
    if ctx.ungroupable {
        grouping.push(ContextMenuItem::new(A::Ungroup));
    }
    if !grouping.is_empty() {
        sections.push(actions(&grouping));
    }
    if ctx.folder {
        sections.push(actions(&[
            ContextMenuItem::new(A::AddFolderTrackTop),
            ContextMenuItem::new(A::AddFolderTrackBottom),
        ]));
    }
    sections.push(property_transfer_section(ctx.can_replace_properties, ctx.can_paste_modifiers));
    ContextMenu { sections, ..Default::default() }
}

pub fn folded_track_context_menu() -> ContextMenu {
    use ContextMenuAction as A;
    ContextMenu {
        sections: vec![
            actions(&[ContextMenuItem::new(A::InspectProperties)]),
            actions(&[ContextMenuItem::new(A::DeleteFoldedTrack)]),
        ],
        ..Default::default()
    }
}
