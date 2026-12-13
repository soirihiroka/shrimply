use super::*;

pub struct TimelineSoftwareCursor {
    pub position: Vec2,
    pub cursor: shrimply_components_nori::cursor::SoftwareCursor,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum TrackLabelAction {
    Select,
    Toggle,
    Add,
    AudioRecord,
    VideoRecord,
}

pub type TrackButtonId = (TrackKey, TrackLabelAction);

pub struct TrackControlDraw<'a> {
    pub animation_active: &'a mut bool,
    pub buttons: &'a mut HashMap<TrackButtonId, nori::button::Button>,
    pub touch: bool,
    pub touch_pressed: Option<TrackButtonId>,
    pub active_audio_recording_key: Option<TrackKey>,
    pub active_video_recording_key: Option<TrackKey>,
}

pub struct LiveRecordingDraw {
    pub key: TrackKey,
    pub item: AudioItem,
    pub waveform: waveform::Waveform,
}

#[derive(Clone, Copy)]
pub struct LiveVideoRecordingDraw {
    pub key: TrackKey,
    pub start: Time,
    pub end: Time,
}

#[derive(Clone, Copy)]
pub enum WaveformState<'a> {
    Loading,
    Loaded(Option<&'a waveform::Waveform>),
}

impl<'a> WaveformState<'a> {
    pub(crate) fn lookup(waves: &'a WaveformMap, id: uuid::Uuid) -> Self {
        match waves.get(&id) {
            Some(value) => Self::Loaded(value.as_ref()),
            None if cfg!(target_arch = "wasm32") => Self::Loaded(None),
            None => Self::Loading,
        }
    }
}

#[derive(Clone, Copy)]
pub struct NaturalEndMarker {
    pub start: Time,
    pub end: Time,
    pub position: Option<Time>,
    pub repeat_interval: Option<Time>,
    pub real_start: Option<Time>,
    pub real_end: Option<Time>,
}

impl NaturalEndMarker {
    pub const fn plain(start: Time, end: Time) -> Self {
        Self {
            start,
            end,
            position: None,
            repeat_interval: None,
            real_start: None,
            real_end: None,
        }
    }
}

#[derive(Clone, Copy)]
pub struct TimedItemBox {
    pub marker: NaturalEndMarker,
    pub bounds: Rect,
    pub fill: Color,
    pub timeline_x: f64,
    pub view: TimelineViewState,
    pub selected: bool,
    pub selected_border_color: Color,
}

#[derive(Clone, Copy)]
pub enum PreviewTimeMode {
    Move,
    Resize,
}

#[derive(Default)]
pub(crate) struct WaveformBatch<'a> {
    pub columns: &'a mut [f32],
    pub touched: std::ops::Range<usize>,
    pub animating: bool,
}

#[derive(Clone, Copy)]
pub struct TimelineDraw<'a> {
    pub scratch: nori_ui::frame::FrameScratch<'a>,
    pub(crate) batch: &'a std::cell::RefCell<WaveformBatch<'a>>,
    pub painter: &'a TimelinePainter<'a>,
    pub waveforms: &'a WaveformMap,
    pub waveform_demand: Option<&'a std::cell::RefCell<hashbrown::HashSet<uuid::Uuid>>>,
    pub timeline_x: f64,
    pub timeline_width: f64,
    pub waveform_chunks_per_second: u32,
    pub view: TimelineViewState,
    pub animation_seconds: f64,
}

#[derive(Clone)]
pub struct TimelineImportPreview {
    pub source: crate::project::Asset,
    pub duration: Time,
    pub visual_kind: Option<import::VisualMediaKind>,
    pub preview: import::ImportPreview,
    pub y: f64,
}

#[derive(Clone)]
pub struct TimelineCut {
    pub key: crate::project::ItemAddress,
    pub time: Time,
    pub keys: Vec<crate::project::ItemAddress>,
}
