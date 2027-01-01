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
    InsertClipHere,
    RecordAudio,
    RecordVideo,
    SelectRecordingSource(usize),
    InspectProperties,
    DeleteTrack,
    Copy,
    Cut,
    Paste,
    AdjustClipSpeed,
    FreezeFrame,
    ReplaceProperties,
    PasteModifiers,
    ShowInFolder,
    OpenSequence,
    FoldSequence,
    CopyFrame,
    SaveFrame,
    EnableBeatDetection,
    DisableBeatDetection,
    ExportSelected,
    ExportAudio,
    Transcribe,
    RemoveSilences,
    GenerateSpeech,
    ConvertCaptions,
    ConvertCaptionTrack,
    AddCommentTrack,
    AddCaptionTrack,
    AddVideoTrack,
    AddAudioTrack,
    Group,
    Ungroup,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExportSelection {
    Clips,
    Audio,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VideoFrameSelection {
    Items,
    Tracks,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContextMenuRequest {
    CreateSequence,
    SetTimelineClipboardMarker,
    PasteFromClipboard,
    AdjustClipSpeed,
    CopyFrame(VideoFrameSelection),
    SaveFrame(VideoFrameSelection),
    ShowInFolder,
    Export(ExportSelection),
    Transcribe,
    RemoveSilences,
    GenerateSpeech,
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

    const fn meta(self) -> (&'static str, &'static str) {
        match self {
            Self::ShowTools => ("show-tools", "Show tools"),
            Self::ShowTrackControls => ("show-track-controls", "Show track controls"),
            Self::ShowAudioMonitor => ("show-audio-monitor", "Show audio monitor"),
            Self::ShowBeats => ("show-beats", "Show beats"),
            Self::SplitSelected => ("split-selected", "Cut selected"),
            Self::SplitAll => ("split-all", "Cut all"),
            Self::InsertClipHere => ("insert-clip-here", "Insert clip here…"),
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
            Self::FreezeFrame => ("freeze-frame", "Insert Freeze Frame"),
            Self::ReplaceProperties => ("replace-properties", "Replace Properties"),
            Self::PasteModifiers => ("paste-modifiers", "Paste Modifiers"),
            Self::ShowInFolder => ("show-folder", "Show in Folder"),
            Self::OpenSequence => ("open-sequence", "Open Sequence"),
            Self::FoldSequence => ("fold-sequence", "Create Sequence…"),
            Self::CopyFrame => ("copy-frame", "Copy Frame"),
            Self::SaveFrame => ("save-frame", "Save Frame…"),
            Self::EnableBeatDetection => ("beat-detection", "Enable Beat Detection"),
            Self::DisableBeatDetection => ("beat-detection", "Disable Beat Detection"),
            Self::ExportSelected => ("export-selected", "Export Selected…"),
            Self::ExportAudio => ("export-audio", "Export Audio…"),
            Self::Transcribe => ("transcribe", "Transcribe"),
            Self::RemoveSilences => ("remove-silences", "Remove Silences"),
            Self::ConvertCaptions => ("convert-captions", "Convert to Text Clips"),
            Self::ConvertCaptionTrack => ("convert-caption-track", "Convert to Video Track"),
            Self::GenerateSpeech => ("generate-speech", "Generate Speech"),
            Self::AddCommentTrack => ("add-comment-track", "Add Comment Track"),
            Self::AddCaptionTrack => ("add-caption-track", "Add Caption Track"),
            Self::AddVideoTrack => ("add-video-track", "Add Video Track"),
            Self::AddAudioTrack => ("add-audio-track", "Add Audio Track"),
            Self::Group => ("group", "Group"),
            Self::Ungroup => ("ungroup", "Ungroup"),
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
        Self::enabled(action, true)
    }

    pub const fn enabled(action: ContextMenuAction, enabled: bool) -> Self {
        Self {
            action,
            enabled,
            checked: None,
        }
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
