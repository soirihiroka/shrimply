use super::*;

pub struct TimelineSoftwareCursor {
    pub position: Vec2,
    pub cursor: shrimply_nori_components::cursor::SoftwareCursor,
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

    pub(crate) fn for_audio(
        item: &AudioItem,
        start: Time,
        end: Time,
        time_offset: Time,
        keyframe_origin: Time,
    ) -> Self {
        if matches!(
            &item.source,
            project::AudioSource::Generator(_)
                | project::AudioSource::Keyboard(_)
                | project::AudioSource::Ebi(_)
        ) {
            return Self::plain(start, end);
        }
        let (real_start, real_end) = project::media_real_span(
            start,
            time_offset,
            keyframe_origin,
            item.source_duration,
            &item.playback_speed,
            item.repeat_strategy,
        )
        .unzip();
        Self {
            start,
            end,
            position: project::media_item_natural_end_position(
                start,
                time_offset,
                keyframe_origin,
                item.source_duration,
                &item.playback_speed,
                item.repeat_strategy,
            ),
            repeat_interval: project::media_natural_end_interval(
                item.source_duration,
                &item.playback_speed,
                item.repeat_strategy,
            ),
            real_start,
            real_end,
        }
    }
}

#[derive(Clone, Copy)]
pub enum PreviewTimeMode {
    Move,
    Resize,
}

pub(crate) enum WaveformDraw {
    Flat {
        x: f64,
        width: f64,
    },
    Gpu {
        top: f32,
        x: f64,
        width: f64,
        values: ika::gpu::scene::LayerValues,
        bin_count: u32,
        bin_range: [f32; 2],
        fades: [f32; 4],
        fade_curves: [f32; 2],
    },
}

#[derive(Default)]
pub(crate) struct WaveformBatch {
    pub draws: Vec<WaveformDraw>,
    pub animating: bool,
}

#[derive(Clone, Copy)]
pub struct TimelineDraw<'a> {
    pub(crate) cue: Option<(uuid::Uuid, usize, Time)>,
    pub scratch: nori_ui::frame::FrameScratch<'a>,
    pub(crate) batch: &'a std::cell::RefCell<WaveformBatch>,
    pub painter: &'a Painter<'a>,
    pub project: &'a Project,
    pub(crate) layout: &'a crate::rows::TrackLayout,
    pub waveforms: &'a WaveformMap,
    pub waveform_demand: Option<&'a std::cell::RefCell<hashbrown::HashSet<uuid::Uuid>>>,
    pub performance: &'a playback_performance::Snapshot,
    pub timeline_x: f64,
    pub timeline_width: f64,
    pub waveform_chunks_per_second: u32,
    pub view: TimelineViewState,
    pub track_bounds: Rect,
    pub spinner_style: nori_theme::SpinnerStyle,
    pub theme: nori_theme::Colors,
}

#[derive(Clone)]
pub struct TimelineCut {
    pub key: crate::project::ItemAddress,
    pub time: Time,
    pub keys: Vec<crate::project::ItemAddress>,
}
