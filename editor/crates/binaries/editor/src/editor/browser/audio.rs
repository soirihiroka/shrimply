//! Web Audio playback, waveform peaks and the offline mix use the same clip timing.
use super::*;
use futures_util::{
    FutureExt,
    future::{LocalBoxFuture, Shared},
};
use project::AudioRole;
use shrimply_timeline::audio::{self as engine, beat, spectrogram};

#[wasm_bindgen::prelude::wasm_bindgen(raw_module = "./media.js")]
extern "C" {
    #[wasm_bindgen(catch, js_name = decodeTracks)]
    fn decode_tracks(
        tracks: &js_sys::Array,
        decoded: &js_sys::Map,
        hz: u32,
        signal: &web_sys::AbortSignal,
    ) -> Result<js_sys::Promise, JsValue>;
    #[wasm_bindgen(catch, js_name = denoiseWeights)]
    async fn denoise_weights() -> Result<js_sys::Uint8Array, JsValue>;
}

type AudioLoad = Shared<LocalBoxFuture<'static, Result<(), String>>>;
thread_local! {
    static MODEL: std::cell::RefCell<Option<AudioLoad>> = const {std::cell::RefCell::new(None)};
}

// Playback and export may overlap while the model is first requested.
pub(crate) fn prepare_model(project: &Project) -> Option<AudioLoad> {
    if !engine::needs_model(project) {
        return None;
    }
    Some(MODEL.with_borrow_mut(|slot| {
        slot.get_or_insert_with(|| {
            let loading = async {
                let bytes = denoise_weights().await.map_err(error)?;
                engine::load_model(&bytes.to_vec())
            }
            .boxed_local()
            .shared();
            let task = loading.clone();
            wasm_bindgen_futures::spawn_local(async move {
                if let Err(e) = task.await {
                    MODEL.with_borrow_mut(Option::take);
                    tracing::warn!(%e,"Loading DeepFilterNet");
                }
            });
            loading
        })
        .clone()
    }))
}

pub(super) async fn decode(data: JsValue) -> Result<web_sys::AudioBuffer, String> {
    let context = AUDIO.with(Clone::clone)?;
    let promise = context
        .decode_audio_data(&data.unchecked_into())
        .map_err(error)?;
    Ok(JsFuture::from(promise)
        .await
        .map_err(error)?
        .unchecked_into())
}

pub(super) struct Soundtrack {
    path: PathBuf,
    url: String,
    available: u64,
    result: Rc<std::cell::Cell<Option<Result<web_sys::AudioBuffer, String>>>>,
}

const PCM_BUDGET: u64 = 128 * 1024 * 1024;

fn pcm_bytes(buffer: &web_sys::AudioBuffer) -> u64 {
    u64::from(buffer.length()) * u64::from(buffer.number_of_channels()) * 4
}

impl Media {
    pub fn analysis_ready(
        &mut self,
        project: &Project,
        mut state: playback_state::Snapshot,
    ) -> Result<bool, String> {
        if self.decoding.is_some() {
            return Ok(false);
        }
        // A soundtrack may have just finished decoding while playback was
        // paused for export. Rebuild the same mix a preview would use.
        state.playing = false;
        state.playback_speed = project::default_playback_speed();
        self.audio(project, state)?;
        self.mix_ready()
    }

    // decodeAudioData needs the entire container. Never block video import on
    // analysis, or buffer a large movie just to paint its waveform.
    fn request_soundtrack(&mut self, project: &Project) {
        if self.decoding.is_some() {
            return;
        }
        const MAX_CONTAINER: u64 = 64 * 1024 * 1024;
        let sources = &mut self.sources.borrow_mut().files;
        let used: u64 = sources
            .values()
            .filter(|s| s.video.is_some())
            .filter_map(|s| s.sound.audio.as_ref())
            .map(pcm_bytes)
            .sum();
        let Ok(context) = AUDIO.with(Clone::clone) else {
            return;
        };
        for item in project.audio_items().filter(|i| i.uses_file_asset()) {
            let path = item.file.path();
            let Some(source) = sources.get_mut(path) else {
                continue;
            };
            if !source.sound.soundtrack_pending {
                continue;
            }
            let duration = source
                .video
                .as_ref()
                .expect("video soundtrack")
                .metadata()
                .duration;
            let frames = duration.as_sample_frame(context.sample_rate() as u32);
            source.sound.soundtrack_pending = false;
            if source.file.size() > MAX_CONTAINER as f64
                || frames > PCM_BUDGET.saturating_sub(used) / 8
            {
                continue;
            }
            let file = source.file.clone();
            let result = Rc::new(std::cell::Cell::new(None));
            self.decoding = Some(Soundtrack {
                path: path.into(),
                available: PCM_BUDGET.saturating_sub(used),
                url: source.sound.stream.clone().expect("soundtrack URL"),
                result: result.clone(),
            });
            wasm_bindgen_futures::spawn_local(async move {
                let buffer = match JsFuture::from(file.array_buffer()).await {
                    Ok(data) => decode(data).await,
                    Err(e) => Err(error(e)),
                };
                result.set(Some(buffer));
            });
            break;
        }
    }
}

fn generated_span(item: &project::AudioItem, rate: u32) -> (u64, u64) {
    let start = item.start.as_sample_frame(rate);
    (
        start,
        item.end.as_sample_frame(rate).saturating_sub(start).max(1),
    )
}

impl SourceMap {
    fn sound(&self, item: &project::AudioItem) -> Option<&Sound> {
        if matches!(item.source, project::AudioSource::Generator(_)) {
            self.generated.get(&item.id).map(|(_, sound)| sound)
        } else {
            self.files.get(item.file.path()).map(|source| &source.sound)
        }
    }

    fn prepare_sound(
        &mut self,
        item: &project::AudioItem,
        available: &mut u64,
    ) -> Result<Option<&mut Sound>, String> {
        let project::AudioSource::Generator(generator) = &item.source else {
            return Ok(self
                .files
                .get_mut(item.file.path())
                .map(|source| &mut source.sound));
        };
        use std::collections::hash_map::Entry;
        let (_, sound) = match self.generated.entry(item.id) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let context = AUDIO.with(Clone::clone)?;
                let rate = context.sample_rate() as u32;
                let (start, frames) = generated_span(item, rate);
                if frames > *available / size_of::<f32>() as u64 {
                    return Err("Generated audio exceeds the browser PCM budget".into());
                }
                let frames = frames as u32;
                let buffer = context
                    .create_buffer(1, frames, context.sample_rate())
                    .map_err(error)?;
                let mut state = engine::Generator::default();
                let mut samples = Vec::new();
                for offset in (0..frames).step_by(rate as usize) {
                    let count = (frames - offset).min(rate) as usize;
                    state.render::<1>(
                        generator,
                        item,
                        rate,
                        start + u64::from(offset),
                        count,
                        &mut samples,
                    );
                    buffer
                        .copy_to_channel_with_start_in_channel(&samples, 0, offset)
                        .map_err(error)?;
                }
                *available -= pcm_bytes(&buffer);
                entry.insert((
                    generator.clone(),
                    Sound {
                        audio: Some(buffer),
                        ..Sound::default()
                    },
                ))
            }
        };
        Ok(Some(sound))
    }
}

impl Sound {
    fn beats(&mut self) -> Option<&beat::BeatState> {
        let buffer = self.audio.as_ref()?;
        Some(self.beats.get_or_insert_with(|| {
            let mut mono = vec![0.; buffer.length() as usize];
            if let Err(e) = buffer.copy_from_channel(&mut mono, 0) {
                return beat::BeatState::Failed(error(e));
            }
            if buffer.number_of_channels() > 1 {
                let mut right = vec![0.; buffer.sample_rate() as usize];
                for (i, chunk) in mono.chunks_mut(right.len()).enumerate() {
                    let start = (i * right.len()) as u32;
                    if let Err(e) = buffer.copy_from_channel_with_start_in_channel(
                        &mut right[..chunk.len()],
                        1,
                        start,
                    ) {
                        return beat::BeatState::Failed(error(e));
                    }
                    for (sample, r) in chunk.iter_mut().zip(&right) {
                        *sample = (*sample + r) * 0.5;
                    }
                }
            }
            beat::analyze_pcm(&mono, buffer.sample_rate() as u32)
        }))
    }

    fn waveform(&mut self, density: u32) -> Result<Option<&waveform::Waveform>, String> {
        let Some(buffer) = &self.audio else {
            return Ok(None);
        };
        if self
            .peaks
            .as_ref()
            .is_none_or(|(cached, _)| *cached != density)
        {
            // Keep only peak bins. Limit scratch space to one second even for long files.
            let rate = buffer.sample_rate() as u32;
            let mut channel = vec![0.; rate as usize];
            let bins = waveform::peak_count(u64::from(buffer.length()), rate, density);
            let mut peaks = vec![0; bins];
            for start in (0..buffer.length()).step_by(rate as usize) {
                let frames = (buffer.length() - start).min(rate) as usize;
                let samples = &mut channel[..frames];
                for index in 0..buffer.number_of_channels().min(2) {
                    buffer
                        .copy_from_channel_with_start_in_channel(samples, index as i32, start)
                        .map_err(error)?;
                    waveform::accumulate_peaks(
                        &mut peaks,
                        samples.iter().map(|s| s.abs()),
                        u64::from(start),
                        rate,
                        density,
                    );
                }
            }
            self.peaks = Some((density, waveform::Waveform::new(peaks)));
        }
        Ok(self.peaks.as_ref().map(|(_, wave)| wave))
    }
}

// Split the final Web Audio mix once. The browser retains the analysis
// nodes even with their outputs unconnected, so this adds no audible path.
pub(super) struct Output {
    mix: web_sys::GainNode,
    meters: [web_sys::AnalyserNode; 2],
    samples: Vec<f32>,
}

impl Output {
    fn new(
        context: &web_sys::AudioContext,
        destination: &web_sys::AudioNode,
    ) -> Result<Self, JsValue> {
        let mix = context.create_gain()?;
        // Upmix mono speech before splitting into discrete left/right meters.
        js_sys::Reflect::set(&mix, &"channelCountMode".into(), &"explicit".into())?;
        let splitter = context.create_channel_splitter_with_number_of_outputs(2)?;
        let meters = [context.create_analyser()?, context.create_analyser()?];
        for (index, meter) in meters.iter().enumerate() {
            splitter.connect_with_audio_node_and_output(meter, index as u32)?;
        }
        mix.connect_with_audio_node(&splitter)?;
        mix.connect_with_audio_node(destination)?;
        let samples = vec![0.; meters[0].fft_size() as usize];
        Ok(Self {
            mix,
            meters,
            samples,
        })
    }

    fn peaks(&mut self) -> [f32; 2] {
        self.meters.each_ref().map(|meter| {
            meter.get_float_time_domain_data(&mut self.samples);
            self.samples
                .iter()
                .fold(0.0_f32, |peak, s| peak.max(s.abs()))
        })
    }
}

/// A streaming media element has no decoded samples in Rust. Tap the combined
/// Primary signal before the output meter, including any scheduled PCM.
struct StreamDucking {
    primary: Output,
    background: web_sys::GainNode,
    envelope: panko_media::audio::Ducking,
    last_frame: Option<u64>,
}

impl StreamDucking {
    fn update(&mut self, context: &web_sys::AudioContext) -> Result<(), String> {
        let now = context.current_time();
        let frame = (now * f64::from(context.sample_rate())).round() as u64;
        let frames = match self.last_frame.replace(frame) {
            Some(last) => frame.saturating_sub(last),
            None => 0,
        };
        let [left, right] = self.primary.peaks();
        let gain = self.envelope.advance(left.max(right), frames);
        let param = self.background.gain();
        // Smooth meter updates on the audio clock, independently of UI frame rate.
        let current = param.value();
        param.cancel_scheduled_values(now).map_err(error)?;
        param.set_value_at_time(current, now).map_err(error)?;
        param
            .linear_ramp_to_value_at_time(gain, now + 0.01)
            .map_err(error)?;
        Ok(())
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        let _ = self.mix.disconnect();
    }
}

type PlaybackError = Rc<std::cell::RefCell<Option<String>>>;

// Web IDL can throw NotSupportedError for compounded sequence speeds.
fn set_stream_rate(el: &web_sys::HtmlAudioElement, speed: f64) -> Result<(), String> {
    if !js_sys::Reflect::set(el, &"playbackRate".into(), &speed.into()).map_err(error)? {
        return Err(format!("Unsupported audio playback speed {speed}"));
    }
    Ok(())
}

fn watch_playback(promise: js_sys::Promise, failure: &PlaybackError) {
    // pause() cancels a pending play(). Only report failures for a live voice.
    let failure = Rc::downgrade(failure);
    wasm_bindgen_futures::spawn_local(async move {
        if let Err(reason) = JsFuture::from(promise).await
            && let Some(failure) = failure.upgrade()
        {
            *failure.borrow_mut() = Some(error(reason));
        }
    });
}

pub(super) struct Voice {
    failure: PlaybackError,
    gain: web_sys::GainNode,
    input: Input,
    speed: f64,
    preserve: bool,
    started: f64,
    offset: f64,
}

enum Input {
    Buffer(web_sys::AudioBufferSourceNode),
    Stream(
        web_sys::HtmlAudioElement,
        web_sys::MediaElementAudioSourceNode,
    ),
}

impl Drop for Voice {
    fn drop(&mut self) {
        let _ = self.gain.disconnect();
        match &self.input {
            Input::Stream(el, node) => {
                let _ = el.pause();
                let _ = node.disconnect();
            }
            Input::Buffer(node) => {
                let _ = web_sys::AudioScheduledSourceNode::stop(node);
            }
        }
    }
}

// Browser waveform analysis shares the playback buffers. Advance one block
// per poll so a long sequence never needs a full PCM copy on the UI thread.
pub(super) struct SequenceWave {
    id: uuid::Uuid,
    playback: Playback,
    peaks: Vec<u8>,
    end: u64,
}

impl Media {
    fn sequence_waveform(
        &mut self,
        project: &Project,
        item: &project::AudioItem,
    ) -> Result<Option<waveform::Waveform>, String> {
        let density = waveform::chunks_per_second(project.fps);
        let rate = spectrogram::SAMPLE_RATE;
        let mut job = match self.sequence_wave.take().filter(|job| job.id == item.id) {
            Some(job) => job,
            None => {
                let snapshot = waveform::sequence_project(project, item);
                let playback = Playback::prepare(
                    AudioMix::from_snapshot(snapshot, rate),
                    &self.sources.borrow(),
                    false,
                )?;
                if !playback.streamed.is_empty() {
                    return Err("No decoded sequence audio available".into());
                }
                Box::new(SequenceWave {
                    id: item.id,
                    end: playback.mix.project.duration().as_sample_frame(rate),
                    playback,
                    peaks: vec![0; waveform::bin_count(item, density)?],
                })
            }
        };
        let playback = &mut job.playback;
        let count = (job.end - playback.next_frame).min(u64::from(rate) / 4) as usize;
        if count > 0 && playback.ready()? {
            let samples = playback
                .mix
                .render(&playback.decoded, playback.next_frame, count)?;
            waveform::accumulate_peaks(
                &mut job.peaks,
                waveform::stereo_peaks(&samples),
                playback.next_frame,
                rate,
                density,
            );
            playback.next_frame += count as u64;
        }
        if playback.next_frame == job.end {
            Ok(Some(waveform::Waveform::new(job.peaks)))
        } else {
            self.sequence_wave = Some(job);
            Ok(None)
        }
    }
}

impl Editor {
    pub(crate) fn sync_browser_waveforms(&mut self, attached: bool) -> Result<bool, String> {
        let decoded = self
            .media
            .decoding
            .as_ref()
            .and_then(|job| job.result.take());
        let Some((waves, beats)) = self.timeline.refresh_waveforms(attached, decoded.is_some())
        else {
            let current = self.media.sequence_wave.as_ref().map(|job| job.id);
            let Some(id) = self.timeline.pending_sequence_waveform(current) else {
                self.media.sequence_wave = None;
                return Ok(false);
            };
            if self.media.decoding.is_some() {
                return Ok(false);
            }
            let project = self.session.project.borrow();
            let Some(item) = project.audio_items().find(|item| item.id == id) else {
                return Ok(false);
            };
            let wave = match self.media.sequence_waveform(&project, item) {
                Ok(None) => return Ok(true),
                Ok(wave) => wave,
                Err(error) => {
                    tracing::debug!(%error, "Could not mix sequence waveform");
                    None
                }
            };
            self.timeline.finish_sequence_waveform(id, wave);
            return Ok(true);
        };
        self.media.sequence_wave = None;
        if let Some(result) = decoded {
            let job = self.media.decoding.take().unwrap();
            if let Some(source) = self
                .media
                .sources
                .borrow_mut()
                .files
                .get_mut(&job.path)
                .map(|s| &mut s.sound)
                && source.stream.as_ref() == Some(&job.url)
            {
                match result {
                    Ok(buffer) if pcm_bytes(&buffer) <= job.available => {
                        source.audio = Some(buffer)
                    }
                    Ok(_) => tracing::warn!("Soundtrack exceeds the analysis memory budget"),
                    Err(e) => tracing::warn!(%e, "Could not decode soundtrack for analysis"),
                }
            }
        }
        self.scope.suspend();
        self.media.audio_state = None;
        self.media.video.invalidate();
        if let Some(video) = self.inspection.as_mut().and_then(|i| i.video.as_mut()) {
            video.invalidate();
        }
        let project = self.session.project.borrow();
        self.media.request_soundtrack(&project);
        drop(prepare_model(&project));
        let density = waveform::chunks_per_second(project.fps);
        let mut sources = self.media.sources.borrow_mut();
        // Keep playback buffers independent of the optional soundtrack analysis cache.
        // Drop all obsolete entries before budgeting replacements, in any track order.
        let mut available = PCM_BUDGET;
        if !sources.generated.is_empty() {
            let rate = AUDIO.with(Clone::clone)?.sample_rate() as u32;
            let active: HashMap<_, _> = project
                .all_audio_tracks()
                .filter(|track| track.enabled)
                .flat_map(|track| &track.items)
                .filter_map(|item| match &item.source {
                    project::AudioSource::Generator(g) if item.enabled => {
                        Some((item.id, (g, generated_span(item, rate).1)))
                    }
                    _ => None,
                })
                .collect();
            sources.generated.retain(|id, (cached, sound)| {
                let Some((generator, frames)) = active.get(id) else {
                    return false;
                };
                let Some(buffer) = &sound.audio else {
                    return false;
                };
                if *generator != cached
                    || buffer.sample_rate() as u32 != rate
                    || u64::from(buffer.length()) != *frames
                {
                    return false;
                }
                available -= pcm_bytes(buffer);
                true
            });
        }
        let mut failure = None;
        for track in project.all_audio_tracks() {
            for item in &track.items {
                if item.needs_project_mix() {
                    continue;
                }
                if (!track.enabled || !item.enabled)
                    && matches!(item.source, project::AudioSource::Generator(_))
                {
                    continue;
                }
                let source = match sources.prepare_sound(item, &mut available) {
                    Ok(Some(source)) => source,
                    Ok(None) => continue,
                    Err(e) => {
                        waves.remove(&item.id);
                        if item.beat_detection {
                            beats.insert(item.id, beat::BeatState::Failed(e.clone()));
                        }
                        failure.get_or_insert(e);
                        continue;
                    }
                };
                if item.beat_detection
                    && matches!(beats.get(&item.id), None | Some(beat::BeatState::Loading))
                {
                    let state = source.beats().cloned().unwrap_or_else(|| {
                        if source.soundtrack_pending
                            || self
                                .media
                                .decoding
                                .as_ref()
                                .is_some_and(|job| job.path == item.file.path())
                        {
                            beat::BeatState::Loading
                        } else {
                            beat::BeatState::Failed("No decoded audio available".into())
                        }
                    });
                    beats.insert(item.id, state);
                }
                if waves.contains_key(&item.id) {
                    continue;
                }
                let Some(wave) = source.waveform(density)? else {
                    continue;
                };
                let length = waveform::bin_count(item, density)?;
                if wave.unmodified(item, track.gain_db, length) {
                    waves.insert(item.id, Some(wave.clone()));
                    continue;
                }
                let curve = project::SpeedCurve::new(&item.playback_speed);
                let is_generator = matches!(item.source, project::AudioSource::Generator(_));
                let peaks = (0..length)
                    .map(|bin| {
                        let local = Time::from_fraction(bin as i64, i64::from(density));
                        let time = item.start.saturating_add(local);
                        let Some(offset) = source_time(item, time) else {
                            return 0;
                        };
                        let stride = if is_generator {
                            1.0
                        } else {
                            curve.speed_at_secs(local.as_secs_f64()).abs().max(1.0)
                        };
                        let start = offset.as_secs_f64() * f64::from(density);
                        let peak = wave.range(start, start + stride);
                        (peak as f32 * audio_volume(track, item, time)).round() as u8
                    })
                    .collect();
                waves.insert(item.id, Some(waveform::Waveform::new(peaks)));
            }
        }
        failure.map_or(Ok(true), Err)
    }
}

fn source_speed(item: &project::AudioItem) -> panko_core::Fraction {
    if matches!(item.source, project::AudioSource::Generator(_)) {
        1_u64.into()
    } else {
        project::playback_speed_const(&item.playback_speed)
            .unwrap_or_else(|| project::playback_speed_at(&item.playback_speed, Time::ZERO))
    }
}

fn source_time(item: &project::AudioItem, time: Time) -> Option<Time> {
    if matches!(item.source, project::AudioSource::Generator(_)) {
        Some(time.saturating_sub(item.start))
    } else {
        project::audio_source_time_at(item, time)
    }
}

struct AudioClip<'a> {
    index: usize,
    track: &'a project::AudioTrack,
    item: &'a project::AudioItem,
    parents: Vec<(&'a project::AudioTrack, &'a project::AudioItem)>,
    address: project::ItemAddress,
}

impl<'a> AudioClip<'a> {
    // A timeline can place the same folded source at several different times.
    // Key voices by their instance path, and use the document clock at each level.
    fn collect(project: &'a Project, position: Option<Time>) -> Result<Vec<Self>, String> {
        fn walk<'a>(
            project: &'a Project,
            tracks: &'a [project::AudioTrack],
            position: Option<Time>,
            parents: &mut Vec<(&'a project::AudioTrack, &'a project::AudioItem)>,
            clips: &mut Vec<AudioClip<'a>>,
        ) -> Result<(), String> {
            for track in tracks.iter().filter(|t| t.enabled) {
                for (index, item) in track
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, item)| item.enabled)
                {
                    if position.is_some_and(|t| !(item.start..item.end).contains(&t)) {
                        continue;
                    }
                    let address = || project::ItemAddress::Audio {
                        sequence_path: parents.iter().map(|(_, host)| host.id).collect(),
                        track_id: track.id,
                        item_id: item.id,
                    };
                    if let project::AudioSource::FoldedSequence(reference) = &item.source {
                        if parents.iter().any(|(_, parent)| parent.id == item.id) {
                            return Err("Cyclic folded audio sequence".into());
                        }
                        let sequence = project
                            .folded_sequence(reference.sequence_id)
                            .ok_or("Missing folded audio sequence")?;
                        let time = match position {
                            Some(time) => {
                                let Some(offset) = source_time(item, time) else {
                                    continue;
                                };
                                Some(offset)
                            }
                            None => None,
                        };
                        parents.push((track, item));
                        walk(project, &sequence.audio_tracks, time, parents, clips)?;
                        parents.pop();
                    } else {
                        clips.push(AudioClip {
                            index,
                            track,
                            item,
                            parents: parents.clone(),
                            address: address(),
                        });
                    }
                }
            }
            Ok(())
        }
        let mut clips = Vec::new();
        walk(
            project,
            &project.audio_tracks,
            position,
            &mut Vec::new(),
            &mut clips,
        )?;
        Ok(clips)
    }

    fn inputs(project: &'a Project) -> Result<impl Iterator<Item = Self>, String> {
        let mut seen = std::collections::HashSet::new();
        Ok(Self::collect(project, None)?
            .into_iter()
            .filter(move |c| seen.insert(c.item.id)))
    }

    fn prepare(&self, data: &JsValue, tempo: &mut Vec<(uuid::Uuid, Time)>) -> js_sys::Array {
        use js_sys::Array;
        let item = self.item;
        let clip = Array::of2(&item.id.to_string().into(), data);
        if let Some(key) = tempo_key(item) {
            let speed = source_speed(item).abs();
            let timing = engine::mixer::clip_timing(&self.track.items, self.index);
            let mut input = item.clone();
            if timing.start != item.start || timing.end != item.end {
                input.repeat_strategy = project::RepeatStrategy::Empty;
            }
            let read = wasm_bindgen::closure::Closure::<
                dyn Fn(web_sys::AudioBuffer, u64, usize) -> Vec<f32>,
            >::new(move |source, first, frames| {
                tempo_input(&input, timing.start, &source, first, frames)
            });
            let spec = Array::of5(
                &engine::atempo_spec(speed).into(),
                &panko_core::fraction_as_f64(speed).into(),
                &timing.end.saturating_sub(timing.start).as_secs_f64().into(),
                &key,
                &read.into_js_value(),
            );
            tempo.push((item.id, timing.start));
            clip.push(&spec);
        }
        clip
    }

    fn speed(&self) -> panko_core::Fraction {
        self.parents
            .iter()
            .fold(source_speed(self.item), |speed, (_, parent)| {
                speed * source_speed(parent)
            })
    }

    fn sample(&self, mut time: Time) -> Option<(Time, f32)> {
        let mut volume = 1.;
        for &(track, parent) in &self.parents {
            if !(parent.start..parent.end).contains(&time) {
                return None;
            }
            volume *= audio_volume(track, parent, time);
            time = project::audio_source_time_at(parent, time)?;
        }
        if !(self.item.start..self.item.end).contains(&time) {
            return None;
        }
        Some((
            source_time(self.item, time)?,
            volume * audio_volume(self.track, self.item, time),
        ))
    }
}

impl Media {
    pub fn inspector_sampler(
        &self,
    ) -> impl Fn(&Project, Time) -> shrimply_project_evaluation::FrameAudioAnalysis + use<> {
        let sources = self.sources.clone();
        move |project, time| {
            analysis(project, &sources.borrow(), time, None).expect("validated audio timeline")
        }
    }

    pub fn source_waveform(
        &self,
        project: &Project,
        inspection: &mut Media,
    ) -> Result<Option<waveform::Waveform>, String> {
        let item = &project.audio_tracks[0].items[0];
        if item.needs_project_mix() {
            if self.decoding.is_some() {
                return Ok(None);
            }
            return inspection.sequence_waveform(project, item);
        }
        let mut sources = self.sources.borrow_mut();
        let used = sources
            .generated
            .values()
            .filter_map(|(_, sound)| sound.audio.as_ref())
            .map(pcm_bytes)
            .sum();
        let mut available = PCM_BUDGET.saturating_sub(used);
        let Some(sound) = sources.prepare_sound(item, &mut available)? else {
            return Err("Audio source unavailable".into());
        };
        if sound.audio.is_none()
            && !sound.soundtrack_pending
            && !self
                .decoding
                .as_ref()
                .is_some_and(|job| job.path == item.file.path())
        {
            return Err("No decoded audio available".into());
        }
        Ok(sound
            .waveform(waveform::chunks_per_second(project.fps))?
            .cloned())
    }

    pub fn audio_peaks(&mut self) -> [f32; 2] {
        let Some(output) = self
            .output
            .as_mut()
            .filter(|_| self.mixed.is_some() || !self.playing.is_empty())
        else {
            return [0.; 2];
        };
        output.peaks()
    }

    pub fn pause_audio(&mut self) {
        self.playing.clear();
        if let Some(mixed) = &mut self.mixed {
            mixed.stop();
        }
    }

    fn mix_ready(&mut self) -> Result<bool, String> {
        let Some(mixed) = &mut self.mixed else {
            return Ok(true);
        };
        let ready = mixed.ready();
        if ready.is_err() {
            self.stop_audio();
        }
        ready
    }

    pub fn stop_audio(&mut self) {
        self.playing.clear();
        self.primed.clear();
        self.mixed = None;
        self.audio_state = None;
    }

    pub fn export_audio(&self, mix: &mut AudioMix) -> Result<js_sys::Array, String> {
        use js_sys::Array;
        let sources = self.sources.borrow();
        let tracks = Array::new();
        for audio in AudioClip::inputs(&mix.project)? {
            let item = audio.item;
            if item.needs_project_mix() {
                continue;
            }
            if item.track_id != 0 {
                return Err(format!(
                    "Cannot select audio stream {} in {}",
                    item.track_id,
                    item.file.display()
                ));
            }
            let data = if matches!(item.source, project::AudioSource::Generator(_)) {
                JsValue::NULL
            } else {
                sources
                    .sound(item)
                    .and_then(|source| {
                        source
                            .audio
                            .clone()
                            .map(JsValue::from)
                            .or_else(|| source.stream.as_deref().map(JsValue::from_str))
                    })
                    .ok_or_else(|| format!("Audio is offline: {}", item.file.display()))?
            };
            let clip = audio.prepare(&data, &mut mix.tempo);
            tracks.push(&clip);
        }
        Ok(tracks)
    }

    pub fn measure_loudness(
        &self,
        snapshot: Project,
    ) -> Result<LocalBoxFuture<'static, Result<f32, String>>, String> {
        const SAMPLE_RATE: u32 = 48_000;
        let total_frames = snapshot.duration().as_sample_frame(SAMPLE_RATE);
        if total_frames == 0 {
            return Err("Cannot measure loudness of an empty clip".into());
        }
        let mut mix = AudioMix::new(&snapshot, SAMPLE_RATE);
        let tracks = self.export_audio(&mut mix)?;
        let model = prepare_model(&mix.project);
        let controller = web_sys::AbortController::new().map_err(error)?;
        let decoded = js_sys::Map::new();
        let ready = if tracks.length() > 0 {
            Some(JsFuture::from(
                decode_tracks(&tracks, &decoded, SAMPLE_RATE, &controller.signal())
                    .map_err(error)?,
            ))
        } else {
            None
        };
        Ok(async move {
            let _keep_controller = controller;
            if let Some(model) = model {
                model.await?;
            }
            if let Some(ready) = ready {
                ready.await.map_err(error)?;
            }
            let total_samples = usize::try_from(total_frames)
                .ok()
                .and_then(|f| f.checked_mul(2))
                .ok_or("Audio clip is too long to measure loudness")?;
            let mut all_samples = Vec::with_capacity(total_samples);
            let mut pos = 0_u64;
            const CHUNK: u64 = 48_000;
            while pos < total_frames {
                let count = CHUNK.min(total_frames - pos) as usize;
                let block = mix.render(&decoded, pos, count)?;
                all_samples.extend_from_slice(&block);
                pos += count as u64;
            }
            panko_media::audio::integrated_loudness_lufs(&all_samples, SAMPLE_RATE)
                .ok_or_else(|| "Clip is silent (below -70 LUFS)".into())
        }
        .boxed_local())
    }

    pub fn audio(
        &mut self,
        project: &Project,
        state: playback_state::Snapshot,
    ) -> Result<(), String> {
        self.sync_audio(project, state, true)
    }

    pub(in crate::editor) fn sync_audio(
        &mut self,
        project: &Project,
        state: playback_state::Snapshot,
        publish_analysis: bool,
    ) -> Result<(), String> {
        // Pointer events also poll the session. Only synchronize Web Audio
        // when the project clock or revision has actually changed.
        if self.audio_state == Some(state) {
            return Ok(());
        }
        let changed = self.audio_state.is_none_or(|old| {
            old.revision != state.revision || old.playback_speed != state.playback_speed
        });
        if changed {
            self.playing.clear();
            self.mixed = None;
            let mut sources = self.sources.borrow_mut();
            self.mixed = Playback::new(project, &sources, state.playback_speed, &mut self.output)?;
            if publish_analysis {
                sources.prepared = self
                    .mixed
                    .as_ref()
                    .filter(|m| !m.mix.tempo.is_empty())
                    .map(|m| m.decoded.clone());
            }
        }
        if !state.playing {
            self.pause_audio();
        } else if !self.mix_ready()? {
            self.playing.clear();
            self.audio_state = Some(state);
            return Ok(());
        } else if let Some(mixed) = &mut self.mixed {
            if self.audio_state.is_none_or(|old| !old.playing) {
                self.playing.clear();
            }
            self.audio_state = Some(state);
            let context = AUDIO.with(Clone::clone)?;
            mixed.schedule(&context, &mut self.output, state)?;
            if mixed.streamed.is_empty() {
                return Ok(());
            }
        }
        let mut primed = std::mem::take(&mut self.primed);
        let time = state.position;
        let sources = self.sources.borrow();
        let mut active = Vec::new();
        for audio in AudioClip::collect(project, Some(time))? {
            let item = audio.item;
            if self
                .mixed
                .as_ref()
                .is_some_and(|m| !m.streamed.contains(&item.id))
            {
                continue;
            }
            let Some(source) = sources.sound(item) else {
                continue;
            };
            let Some((offset, volume)) = audio.sample(time) else {
                continue;
            };
            let offset = offset.as_secs_f64();
            let speed = panko_core::fraction_as_f64(audio.speed() * state.playback_speed);
            if speed <= 0. {
                continue;
            }
            let preserve = speed == 1.
                || (item.speed_method == project::AudioSpeedMethod::PreservePitch
                    && (!project::playback_speed_is_default(&item.playback_speed)
                        || state.playback_speed != panko_core::Fraction::from(1)));
            let buffer = source
                .audio
                .as_ref()
                .filter(|_| speed == 1. || !preserve || source.stream.is_none());
            // Stream startup can cost several hundred milliseconds. While
            // paused, prime only streams under the playhead, without playing
            // them or attaching them to the Web Audio graph.
            let mut stream = |url: &str| -> Result<web_sys::HtmlAudioElement, String> {
                let el = match primed.remove(&audio.address) {
                    Some(el) if el.src() == url => el,
                    _ => web_sys::HtmlAudioElement::new_with_src(url).map_err(error)?,
                };
                if (el.current_time() - offset).abs() > 0.02 {
                    el.set_current_time(offset);
                }
                Ok(el)
            };
            if !state.playing {
                if buffer.is_none()
                    && let Some(url) = &source.stream
                {
                    let el = stream(url)?;
                    self.primed.insert(audio.address, el);
                }
                continue;
            }
            let context = AUDIO.with(Clone::clone)?;
            let now = context.current_time();
            active.push(audio.address.clone());
            if let Some(voice) = self.playing.get_mut(&audio.address) {
                if let Some(failure) = voice.failure.borrow_mut().take() {
                    return Err(failure);
                }
                voice.gain.gain().set_value(volume);
                match &voice.input {
                    Input::Stream(el, _)
                        if source.stream.as_ref() == Some(&el.src())
                            && voice.preserve == preserve =>
                    {
                        // Seeking stalls this decoder, often longer than the original
                        // drift. Follow the project clock with pitch-preserving rate
                        // correction and reserve seeks for jumps or large stalls.
                        let expected = voice.offset + (now - voice.started) * voice.speed;
                        let jump = (offset - expected).abs() >= 0.1;
                        voice.offset = offset;
                        voice.started = now;
                        voice.speed = speed;
                        let drift = (offset - el.current_time()) / speed;
                        let mut rate = speed;
                        if jump || (!el.seeking() && el.ready_state() >= 2 && drift.abs() >= 0.5) {
                            let ended = el.ended();
                            el.set_current_time(offset);
                            if ended {
                                watch_playback(el.play().map_err(error)?, &voice.failure);
                            }
                        } else if preserve && !el.seeking() && el.ready_state() >= 3 {
                            let correcting = el.playback_rate() != speed;
                            if drift.abs() > if correcting { 0.02 } else { 0.06 } {
                                rate *= 1. + drift.signum() * 0.05;
                            }
                        }
                        if el.playback_rate() != rate {
                            // Correction may exceed a browser's supported transport range.
                            set_stream_rate(el, rate).or_else(|err| {
                                if rate == speed {
                                    Err(err)
                                } else {
                                    set_stream_rate(el, speed)
                                }
                            })?;
                        }
                        continue;
                    }
                    Input::Buffer(node)
                        if voice.speed == speed && node.buffer().as_ref() == buffer =>
                    {
                        let expected = voice.offset + (now - voice.started) * speed;
                        if (offset - expected).abs() < 0.1 {
                            continue;
                        }
                    }
                    _ => {}
                }
            }
            let failure = PlaybackError::default();
            if context.state() == web_sys::AudioContextState::Suspended {
                watch_playback(context.resume().map_err(error)?, &failure);
            }
            let gain = context.create_gain().map_err(error)?;
            gain.gain().set_value(volume);
            let role = audio
                .parents
                .first()
                .map_or(item.role, |(_, parent)| parent.role);
            connect(
                &context,
                &mut self.output,
                &gain,
                self.mixed.as_ref().and_then(|m| m.ducking.as_ref()),
                role,
            )?;
            let input = if let Some(buffer) = buffer {
                let node = context.create_buffer_source().map_err(error)?;
                node.set_buffer(Some(buffer));
                node.playback_rate().set_value(speed as f32);
                node.connect_with_audio_node(&gain).map_err(error)?;
                node.start_with_when_and_grain_offset(0., offset)
                    .map_err(error)?;
                Input::Buffer(node)
            } else if let Some(url) = &source.stream {
                let el = stream(url)?;
                let node = context.create_media_element_source(&el).map_err(error)?;
                node.connect_with_audio_node(&gain).map_err(error)?;
                js_sys::Reflect::set(&el, &"preservesPitch".into(), &preserve.into())
                    .map_err(error)?;
                set_stream_rate(&el, speed)?;
                watch_playback(el.play().map_err(error)?, &failure);
                Input::Stream(el, node)
            } else {
                continue;
            };
            self.playing.insert(
                audio.address,
                Voice {
                    failure,
                    gain,
                    input,
                    speed,
                    preserve,
                    started: now,
                    offset,
                },
            );
        }
        self.playing.retain(|id, _| active.contains(id));
        self.audio_state = Some(state);
        Ok(())
    }
}

fn master<'a>(
    context: &web_sys::AudioContext,
    output: &'a mut Option<Output>,
) -> Result<&'a web_sys::GainNode, String> {
    if output.is_none() {
        *output = Some(Output::new(context, &context.destination()).map_err(error)?);
    }
    Ok(&output.as_ref().unwrap().mix)
}

fn connect(
    context: &web_sys::AudioContext,
    output: &mut Option<Output>,
    node: &web_sys::AudioNode,
    ducking: Option<&StreamDucking>,
    role: AudioRole,
) -> Result<(), String> {
    let destination = match (ducking, role) {
        (Some(d), AudioRole::Primary) => &d.primary.mix,
        (Some(d), AudioRole::Background) => &d.background,
        (None, _) => master(context, output)?,
    };
    node.connect_with_audio_node(destination).map_err(error)?;
    Ok(())
}

// Streaming elements and browser pitch preservation remain useful for long
// files. When PCM is resident, schedule only short blocks of the desktop mix.
pub(super) struct Playback {
    streamed: std::collections::HashSet<uuid::Uuid>,
    ducking: Option<StreamDucking>,
    loading: Option<AudioLoad>,
    cancel: Option<web_sys::AbortController>,
    mix: AudioMix,
    decoded: js_sys::Map,
    queued: Vec<(f64, web_sys::AudioBufferSourceNode)>,
    next_frame: u64,
    until: f64,
    failure: PlaybackError,
}

impl Drop for Playback {
    fn drop(&mut self) {
        if let Some(cancel) = &self.cancel {
            cancel.abort();
        }
        self.stop();
    }
}

impl Playback {
    fn new(
        project: &Project,
        sources: &SourceMap,
        speed: panko_core::Fraction,
        output: &mut Option<Output>,
    ) -> Result<Option<Self>, String> {
        let reverse = project::playback_speed_is_negative(speed);
        let scores_only = !reverse && speed != project::default_playback_speed();
        if !project.audio_items().any(|item| {
            if !item.enabled {
                return false;
            }
            if item.role == AudioRole::Background {
                return true;
            }
            if scores_only {
                return matches!(
                    item.source,
                    project::AudioSource::Keyboard(_) | project::AudioSource::Ebi(_)
                );
            }
            reverse
                || item.needs_project_mix()
                || item.transitions.to_next.is_some()
                || item.modifiers.iter().any(|m| m.affects_audio())
                || project::playback_speed_const(&item.playback_speed)
                    .is_none_or(project::playback_speed_is_negative)
                || item.repeat_strategy == project::RepeatStrategy::PingPong
        }) {
            return Ok(None);
        }
        let mut playback = Self::prepare(
            AudioMix::new(project, spectrogram::SAMPLE_RATE),
            sources,
            scores_only,
        )?;
        if !playback.streamed.is_empty()
            && engine::mixer::needs_ducking(project.audio_tracks.iter())
        {
            let context = AUDIO.with(Clone::clone)?;
            let destination = master(&context, output)?;
            let background = context.create_gain().map_err(error)?;
            background
                .connect_with_audio_node(destination)
                .map_err(error)?;
            playback.ducking = Some(StreamDucking {
                primary: Output::new(&context, destination).map_err(error)?,
                background,
                envelope: panko_media::audio::Ducking::new(context.sample_rate() as u32),
                last_frame: None,
            });
        }
        Ok(Some(playback))
    }

    fn prepare(mut mix: AudioMix, sources: &SourceMap, scores_only: bool) -> Result<Self, String> {
        let decoded = js_sys::Map::new();
        let mut streamed = std::collections::HashSet::new();
        let mut available = PCM_BUDGET;
        let tracks = js_sys::Array::new();
        for clip in AudioClip::inputs(&mix.project)? {
            let item = clip.item;
            // Scores have no decoded buffer. At variable forward speeds leave
            // other sources on the browser's pitch-preserving playback path.
            if item.needs_project_mix() {
                continue;
            }
            // A folded mix must duck its own children before its outer role applies.
            let nested_ducking = clip.parents.iter().any(|(_, parent)| {
                let project::AudioSource::FoldedSequence(reference) = &parent.source else {
                    return false;
                };
                mix.project
                    .folded_sequence(reference.sequence_id)
                    .is_some_and(|seq| engine::mixer::needs_ducking(seq.audio_tracks.iter()))
            });
            if scores_only && !nested_ducking {
                streamed.insert(item.id);
                continue;
            }
            if !item.uses_file_asset() || item.file.as_os_str().is_empty() {
                continue;
            }
            let sound = sources.sound(item);
            let Some(buffer) = sound
                .and_then(|s| s.audio.as_ref())
                .filter(|b| b.number_of_channels() <= 2 && item.track_id == 0)
            else {
                let bytes = item
                    .source_duration
                    .as_sample_frame(mix.rate)
                    .saturating_mul(8);
                if nested_ducking
                    && item.track_id == 0
                    && bytes <= available
                    && let Some(url) = sound.and_then(|s| s.stream.as_deref())
                {
                    available -= bytes;
                    tracks.push(&clip.prepare(&JsValue::from_str(url), &mut mix.tempo));
                } else {
                    streamed.insert(item.id);
                }
                continue;
            };
            if tempo_key(item).is_some() {
                let timing = engine::mixer::clip_timing(&clip.track.items, clip.index);
                let bytes = timing
                    .end
                    .saturating_sub(timing.start)
                    .as_sample_frame(buffer.sample_rate() as u32)
                    .saturating_mul(8);
                if bytes > available {
                    streamed.insert(item.id);
                    continue;
                }
                available -= bytes;
                tracks.push(&clip.prepare(buffer, &mut mix.tempo));
            } else {
                decoded.set(&item.id.to_string().into(), buffer);
            }
        }
        if !streamed.is_empty() {
            for item in mix
                .project
                .audio_items_mut()
                .filter(|i| streamed.contains(&i.id))
            {
                item.enabled = false;
            }
        }
        let mut loading = prepare_model(&mix.project);
        let mut cancel = None;
        if tracks.length() != 0 {
            let controller = web_sys::AbortController::new().map_err(error)?;
            let ready = JsFuture::from(
                decode_tracks(&tracks, &decoded, mix.rate, &controller.signal()).map_err(error)?,
            );
            cancel = Some(controller);
            loading = Some(
                async move {
                    if let Some(model) = loading {
                        model.await?;
                    }
                    ready.await.map_err(error)?;
                    Ok(())
                }
                .boxed_local()
                .shared(),
            );
        }
        Ok(Self {
            loading,
            cancel,
            mix,
            streamed,
            ducking: None,
            decoded,
            queued: Vec::new(),
            next_frame: 0,
            until: 0.,
            failure: Default::default(),
        })
    }

    fn ready(&mut self) -> Result<bool, String> {
        let Some(loading) = &self.loading else {
            return Ok(true);
        };
        let Some(result) = loading.clone().now_or_never() else {
            return Ok(false);
        };
        result?;
        self.loading = None;
        Ok(true)
    }

    fn stop(&mut self) {
        for (_, node) in self.queued.drain(..) {
            let _ = web_sys::AudioScheduledSourceNode::stop(&node);
        }
    }

    fn schedule(
        &mut self,
        context: &web_sys::AudioContext,
        output: &mut Option<Output>,
        state: playback_state::Snapshot,
    ) -> Result<(), String> {
        if let Some(failure) = self.failure.borrow_mut().take() {
            return Err(failure);
        }
        let now = context.current_time();
        let rate = self.mix.rate;
        let current = state.position.as_sample_frame(rate);
        let end = state.duration.as_sample_frame(rate);
        let reverse = project::playback_speed_is_negative(state.playback_speed);
        let speed_abs = panko_core::fraction_as_f64(state.playback_speed.abs()).max(f64::EPSILON);
        let block = ((f64::from(rate) / 20.0) * speed_abs).round().max(1.0) as u64;
        self.queued.retain(|(until, _)| *until > now);
        let ahead = ((self.until - now).max(0.) * f64::from(rate) * speed_abs).round() as u64;
        let expected = if reverse {
            current.saturating_sub(ahead)
        } else {
            current.saturating_add(ahead)
        };
        if self.queued.is_empty() || self.next_frame.abs_diff(expected) > 2 * block {
            self.stop();
            if let Some(d) = &mut self.ducking
                && d.last_frame.take().is_some()
            {
                d.envelope = panko_media::audio::Ducking::new(context.sample_rate() as u32);
            }
            self.next_frame = current;
            self.until = now;
            if context.state() == web_sys::AudioContextState::Suspended {
                watch_playback(context.resume().map_err(error)?, &self.failure);
            }
        }
        if let Some(ducking) = &mut self.ducking {
            ducking.update(context)?;
        }
        while (if reverse {
            self.next_frame > 0
        } else {
            self.next_frame < end
        }) && self.until - now < 0.1
        {
            let count = if reverse {
                block.min(self.next_frame) as usize
            } else {
                block.min(end - self.next_frame) as usize
            };
            let render_start = if reverse {
                self.next_frame - count as u64
            } else {
                self.next_frame
            };
            let mut background = self.ducking.as_ref().map(|_| vec![0.; count * 2]);
            let primary = self.mix.render_block(
                &self.decoded,
                render_start,
                count,
                background.as_deref_mut(),
            )?;
            let scheduled = self.until;
            self.next_frame = if reverse {
                render_start
            } else {
                self.next_frame + count as u64
            };
            self.until += count as f64 / f64::from(rate) / speed_abs;
            for (role, mut samples) in std::iter::once((AudioRole::Primary, primary))
                .chain(background.map(|samples| (AudioRole::Background, samples)))
            {
                if role == AudioRole::Background && samples.iter().all(|s| *s == 0.) {
                    continue;
                }
                if reverse {
                    samples.as_chunks_mut::<2>().0.reverse();
                }
                let buffer = context
                    .create_buffer(2, count as u32, rate as f32)
                    .map_err(error)?;
                let mut channel = vec![0.; count];
                for side in 0..2 {
                    for (dst, src) in channel.iter_mut().zip(samples.as_chunks::<2>().0) {
                        *dst = src[side];
                    }
                    buffer
                        .copy_to_channel(&channel, side as i32)
                        .map_err(error)?;
                }
                let node = context.create_buffer_source().map_err(error)?;
                node.set_buffer(Some(&buffer));
                if (speed_abs - 1.0).abs() > f64::EPSILON {
                    node.playback_rate().set_value(speed_abs as f32);
                }
                connect(context, output, &node, self.ducking.as_ref(), role)?;
                // A slow effect can miss the start of its block. Never replay
                // expired samples on top of the following scheduled block.
                let when = context.current_time().max(scheduled);
                if when >= self.until {
                    continue;
                }
                node.start_with_when_and_grain_offset(when, (when - scheduled) * speed_abs)
                    .map_err(error)?;
                self.queued.push((self.until, node));
            }
        }
        Ok(())
    }
}

fn tempo_key(item: &project::AudioItem) -> Option<JsValue> {
    let speed = project::playback_speed_const(&item.playback_speed)?;
    (item.speed_method == project::AudioSpeedMethod::PreservePitch
        && !project::playback_speed_is_zero(speed)
        && speed.abs() != project::default_playback_speed())
    .then(|| format!("tempo:{}", item.id).into())
}

// Keep only per-clip decoder state. The same track mixer used by desktop
// renders the next encoder block, even for hour-long timelines.
pub(crate) struct AudioMix {
    project: Project,
    rate: u32,
    scratch: engine::mixer::MixScratch,
    tracks: Vec<Inputs>,
    tempo: Vec<(uuid::Uuid, Time)>,
}

#[derive(Default)]
struct Inputs {
    clips: HashMap<uuid::Uuid, (engine::mixer::ItemProcessor, InputBuffer)>,
    channel: Vec<f32>,
}

enum InputBuffer {
    Generator(engine::Generator),
    Pcm {
        buffer: web_sys::AudioBuffer,
        adjusted: Option<Time>,
    },
}

// Feed FFmpeg at source speed, following the same timeline mapping as the
// native decoder for reverse, ping-pong and the handles around a cut.
fn tempo_input(
    item: &project::AudioItem,
    start: Time,
    buffer: &web_sys::AudioBuffer,
    first: u64,
    frames: usize,
) -> Vec<f32> {
    let hz = buffer.sample_rate() as u32;
    let speed = source_speed(item).abs();
    let spans = math::spans(
        panko_core::time_from_sample_frame(first, hz),
        frames,
        hz,
        project::default_playback_speed(),
        |delta| {
            let time = start.saturating_add(project::unscaled_time_delta(delta, speed));
            Some((source_time(item, time)?, 1.))
        },
    );
    let mut samples = vec![0.; frames * 2];
    math::mix_window(
        samples.as_chunks_mut::<2>().0,
        &mut Vec::new(),
        buffer,
        &spans,
        hz,
    );
    samples
}

impl AudioMix {
    pub(crate) fn new(project: &Project, rate: u32) -> Self {
        Self::from_snapshot(engine::mixer::audio_snapshot(project), rate)
    }

    fn from_snapshot(project: Project, rate: u32) -> Self {
        Self {
            rate,
            scratch: Default::default(),
            tempo: Vec::new(),
            tracks: project
                .audio_tracks
                .iter()
                .map(|_| Inputs::default())
                .collect(),
            project,
        }
    }

    pub(crate) fn render(
        &mut self,
        decoded: &js_sys::Map,
        start: u64,
        frames: usize,
    ) -> Result<Vec<f32>, String> {
        self.render_block(decoded, start, frames, None)
    }

    fn render_block(
        &mut self,
        decoded: &js_sys::Map,
        start: u64,
        frames: usize,
        background: Option<&mut [f32]>,
    ) -> Result<Vec<f32>, String> {
        let mut mixed = vec![0.; frames * 2];
        use engine::mixer::MixOutput;
        let output = match background {
            Some(bg) => MixOutput::Separate(&mut mixed, bg),
            None => MixOutput::Combined(&mut mixed),
        };
        engine::mixer::mix_tracks_with(
            &self.project,
            self.project.audio_tracks.iter(),
            output,
            start,
            self.rate,
            &mut self.scratch,
            |block, index, track| {
                block.add_track(
                    track,
                    &mut Decoder(
                        &mut self.tracks[index],
                        Buffers::Decoded(decoded, &self.tempo),
                    ),
                )
            },
        )?;
        Ok(mixed)
    }
}

enum Buffers<'a> {
    Decoded(&'a js_sys::Map, &'a [(uuid::Uuid, Time)]),
    Resident(&'a [(uuid::Uuid, web_sys::AudioBuffer, Option<Time>)]),
}

struct Decoder<'a>(&'a mut Inputs, Buffers<'a>);

impl engine::mixer::Sources for Decoder<'_> {
    fn render(
        &mut self,
        item: &project::AudioItem,
        start: u64,
        frames: usize,
        rate: u32,
        samples: &mut Vec<f32>,
    ) -> Result<std::ops::Range<usize>, String> {
        use std::collections::hash_map::Entry;
        let Decoder(inputs, buffers) = self;
        let (processor, input) = match inputs.clips.entry(item.id) {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(e) => {
                let input = if matches!(item.source, project::AudioSource::Generator(_)) {
                    InputBuffer::Generator(engine::Generator::default())
                } else {
                    let (buffer, adjusted) = match buffers {
                        Buffers::Resident(audio) => {
                            let Some((_, buffer, origin)) =
                                audio.iter().find(|(id, ..)| *id == item.id)
                            else {
                                // A streamed element has no PCM for volume analysis.
                                return Ok(0..0);
                            };
                            (buffer.clone(), *origin)
                        }
                        Buffers::Decoded(decoded, tempo) => {
                            let adjusted = tempo_key(item).filter(|key| decoded.has(key));
                            let origin = adjusted.as_ref().and_then(|_| {
                                tempo.iter().find(|(id, _)| *id == item.id).map(|(_, t)| *t)
                            });
                            let key = adjusted.unwrap_or_else(|| item.id.to_string().into());
                            let buffer = decoded
                                .get(&key)
                                .dyn_into::<web_sys::AudioBuffer>()
                                .map_err(|_| {
                                    format!("No decoded audio for {}", item.file.display())
                                })?;
                            (buffer, origin)
                        }
                    };
                    InputBuffer::Pcm { buffer, adjusted }
                };
                e.insert((engine::mixer::ItemProcessor::new(item, rate)?, input))
            }
        };
        processor.render(
            item,
            start,
            frames,
            samples,
            false,
            |first, len, samples, reset| {
                match input {
                    InputBuffer::Generator(state) => {
                        if reset {
                            *state = Default::default();
                        }
                        let project::AudioSource::Generator(generator) = &item.source else {
                            return Err("Audio generator was replaced".into());
                        };
                        state.render::<2>(generator, item, rate, first, len, samples);
                    }
                    InputBuffer::Pcm { buffer, adjusted } => {
                        samples.resize(len * 2, 0.);
                        samples.fill(0.);
                        let start = panko_core::time_from_sample_frame(first, rate);
                        let speed = if adjusted.is_some() {
                            project::default_playback_speed()
                        } else {
                            source_speed(item)
                        };
                        let spans = math::spans(start, len, rate, speed, |time| {
                            if time >= item.end {
                                return None;
                            }
                            let offset = if let Some(origin) = *adjusted {
                                (time >= origin).then(|| time.saturating_sub(origin))?
                            } else {
                                source_time(item, time)?
                            };
                            Some((offset, 1.))
                        });
                        math::mix_window(
                            samples.as_chunks_mut::<2>().0,
                            &mut inputs.channel,
                            buffer,
                            &spans,
                            rate,
                        );
                    }
                }
                Ok(())
            },
        )
    }
}

fn audio_volume(track: &project::AudioTrack, item: &project::AudioItem, time: Time) -> f32 {
    panko_media::math::audio::decibels_to_amplitude(track.gain_db) * item_gain(item, time)
}

fn item_gain(item: &project::AudioItem, time: Time) -> f32 {
    let local = time.saturating_sub(item.start);
    item.gains()
        .fold(item.transition_gain(time), |level, gain| {
            level * engine::mixer::db_gain(gain.decibels.value_at(local).clamp(-60., 36.))
        })
}

// Keep the browser's native PCM buffers in the lazy volume resolver. Normal
// frames with no volume expressions never copy PCM across the Wasm boundary.
pub(super) fn analysis(
    project: &Project,
    sources: &SourceMap,
    position: Time,
    decoded: Option<&js_sys::Map>,
) -> Result<shrimply_project_evaluation::FrameAudioAnalysis, String> {
    let count = project.audio_tracks.len();
    use panko_media::VolumeValue;
    let rate = spectrogram::SAMPLE_RATE;
    let Some(spans) = panko_media::timeline_sample_frame_spans(position, project.fps, rate, 1)
        .filter(|_| {
            project
                .audio_tracks
                .iter()
                .any(|track| track.enabled && !track.items.is_empty())
        })
    else {
        return Ok(shrimply_project_evaluation::FrameAudioAnalysis::silent(
            count,
        ));
    };
    let (start, end) = spans[0];
    // TrackItems is shared. Keep the snapshot read-only so normal playback
    // never deep-copies clips just to create the lazy expression resolver.
    let snapshot = engine::mixer::audio_snapshot(project);
    let resident = resident_buffers(&snapshot, sources, decoded);
    let volume = panko_media::FrameVolumeMixer::resolving_values(count, move |indices| {
        let buffers = Buffers::Resident(&resident);
        let mut mixed = vec![0.; 2 * (end - start) as usize];
        let mut inputs = Inputs::default();
        match engine::mixer::mix_tracks_into(
            &snapshot,
            indices.iter().map(|&i| &snapshot.audio_tracks[i]),
            &mut Decoder(&mut inputs, buffers),
            &mut mixed,
            start,
            rate,
            &mut Default::default(),
        ) {
            Ok(()) => VolumeValue::Ready(panko_media::peak_amplitude(&mixed)),
            Err(e) => VolumeValue::Failed(e),
        }
    });
    Ok(shrimply_project_evaluation::FrameAudioAnalysis {
        volume,
        mouth: shrimply_project_evaluation::FrameMouthMixer::silent(count),
    })
}

fn resident_buffers(
    snapshot: &Project,
    sources: &SourceMap,
    decoded: Option<&js_sys::Map>,
) -> Vec<(uuid::Uuid, web_sys::AudioBuffer, Option<Time>)> {
    let mut resident = Vec::new();
    let decoded = decoded.filter(|map| map.size() != 0);
    let prepared = decoded.or(sources.prepared.as_ref());
    for track in snapshot.all_audio_tracks().filter(|track| track.enabled) {
        for (index, item) in track
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.enabled && item.uses_file_asset())
        {
            if let Some(buffer) = prepared.and_then(|map| {
                let key = tempo_key(item)?;
                map.get(&key).dyn_into::<web_sys::AudioBuffer>().ok()
            }) {
                let start = engine::mixer::clip_timing(&track.items, index).start;
                resident.push((item.id, buffer, Some(start)));
            } else if let Some(buffer) = decoded
                .and_then(|map| {
                    map.get(&item.id.to_string().into())
                        .dyn_into::<web_sys::AudioBuffer>()
                        .ok()
                })
                .or_else(|| sources.sound(item)?.audio.clone())
            {
                resident.push((item.id, buffer, None));
            }
        }
    }
    resident
}

impl Media {
    pub(in crate::editor) fn scope_samples(
        &self,
        project: &Project,
        item: Option<&project::AudioItem>,
        window: spectrogram::Window,
    ) -> spectrogram::Samples {
        let sources = self.sources.borrow();
        let rate = spectrogram::SAMPLE_RATE;
        if let Some(item) = item
            && !item.needs_project_mix()
        {
            let Some(source) = sources.sound(item) else {
                return Ok(None);
            };
            let Some(buffer) = &source.audio else {
                return Ok(None);
            };
            let start = item.start.saturating_add(window.start);
            let frames = item
                .start
                .saturating_add(window.end)
                .as_sample_frame(rate)
                .saturating_sub(start.as_sample_frame(rate)) as usize;
            if frames == 0 {
                return Ok(None);
            }
            let spans = math::spans(start, frames, rate, source_speed(item), |time| {
                Some((source_time(item, time)?, item_gain(item, time)))
            });
            let mut samples = vec![[0.; 2]; frames];
            let mut channel = Vec::new();
            math::mix_window(&mut samples, &mut channel, buffer, &spans, rate);
            return Ok(Some(samples.into()));
        }
        let start = window.start.as_sample_frame(rate);
        let frames = window.end.as_sample_frame(rate).saturating_sub(start) as usize;
        if frames == 0 {
            return Ok(None);
        }
        let mut snapshot = engine::mixer::audio_snapshot(project);
        if let Some(item) = item {
            snapshot.audio_tracks = vec![project::AudioTrack {
                items: vec![item.clone()].into(),
                ..Default::default()
            }];
        } else if !snapshot
            .audio_tracks
            .iter()
            .any(|track| track.enabled && track.items.iter().any(|item| item.enabled))
        {
            return Ok(None);
        }
        let resident = resident_buffers(&snapshot, &sources, None);
        let missing_file = snapshot
            .audio_tracks
            .iter()
            .filter(|track| track.enabled)
            .flat_map(|track| track.items.iter())
            .any(|clip| {
                clip.enabled
                    && clip.end > window.start
                    && clip.start < window.end
                    && clip.uses_file_asset()
                    && !resident.iter().any(|(id, _, _)| *id == clip.id)
            });
        if missing_file {
            return Ok(None);
        }
        let mut mixed = vec![0.; frames * 2];
        let mut inputs = Inputs::default();
        engine::mixer::mix_tracks_into(
            &snapshot,
            snapshot.audio_tracks.iter(),
            &mut Decoder(&mut inputs, Buffers::Resident(&resident)),
            &mut mixed,
            start,
            rate,
            &mut Default::default(),
        )?;
        Ok(Some(mixed.as_chunks::<2>().0.into()))
    }
}

mod math {
    use super::*;
    use std::ops::Range;

    pub(super) struct Span {
        range: Range<usize>,
        offset: Time,
        speed: f64,
        gain: f32,
        delta: f32,
    }

    // Split on loop boundaries, direction changes and fades. Straight runs
    // need only two source-time queries and one contiguous read per channel.
    pub(super) fn spans(
        start: Time,
        frames: usize,
        rate: u32,
        speed: panko_core::Fraction,
        sample: impl Fn(Time) -> Option<(Time, f32)>,
    ) -> Vec<Span> {
        let at =
            |i: usize| sample(start.saturating_add(Time::from_fraction(i as i64, i64::from(rate))));
        let mut result = Vec::new();
        let mut first = 0;
        while first < frames {
            let mut len = frames - first;
            let begin = at(first);
            loop {
                let last = at(first + len - 1);
                if let (Some((offset, gain)), Some((end, final_gain))) = (begin, last) {
                    let steps = len - 1;
                    let elapsed = end.signed_sub(offset);
                    let expected = project::scaled_time_delta(
                        Time::from_fraction(steps as i64, i64::from(rate)),
                        speed,
                    );
                    // Keep each scratch buffer within a second of source audio.
                    let continuous = (elapsed == expected || elapsed.seconds == -expected.seconds)
                        && elapsed.as_secs_f64().abs() <= 1.;
                    if len == 1 || continuous && (gain == final_gain || len <= 128) {
                        result.push(Span {
                            range: first..first + len,
                            offset,
                            speed: if elapsed < Time::ZERO {
                                -panko_core::fraction_as_f64(speed).abs()
                            } else {
                                panko_core::fraction_as_f64(speed).abs()
                            },
                            gain,
                            delta: (final_gain - gain) / steps.max(1) as f32,
                        });
                        break;
                    }
                } else if len == 1 {
                    break;
                }
                len /= 2;
            }
            first += len;
        }
        result
    }

    pub(super) fn mix_window(
        output: &mut [[f32; 2]],
        channel: &mut Vec<f32>,
        buffer: &web_sys::AudioBuffer,
        spans: &[Span],
        output_rate: u32,
    ) {
        let rate = buffer.sample_rate();
        for span in spans {
            let mix = &mut output[span.range.clone()];
            let start = span.offset.as_secs_f64() * f64::from(rate);
            let step = span.speed * f64::from(rate) / f64::from(output_rate);
            let last = start + (mix.len() - 1) as f64 * step;
            let first = start.min(last).floor() as u64;
            let end = (start.max(last).ceil() as u64)
                .saturating_add(1)
                .min(u64::from(buffer.length()));
            if end <= first {
                continue;
            }
            channel.resize((end - first) as usize, 0.);
            for side in 0..2 {
                if side == 0 || buffer.number_of_channels() > 1 {
                    buffer
                        .copy_from_channel_with_start_in_channel(channel, side as i32, first as u32)
                        .expect("valid Web Audio channel and sample range");
                }
                for (frame, stereo) in mix.iter_mut().enumerate() {
                    let index = (start - first as f64) + frame as f64 * step;
                    if !(0. ..channel.len() as f64).contains(&index) {
                        continue;
                    }
                    let i = index as usize;
                    let a = channel[i];
                    let b = channel.get(i + 1).copied().unwrap_or(a);
                    stereo[side] += (a + (b - a) * index.fract() as f32)
                        * (span.gain + frame as f32 * span.delta);
                }
            }
        }
    }
}
