//! Web Audio playback, waveform peaks and the offline mix use the same clip timing.
use super::*;
use shrimply_timeline_nori::audio::{self as engine, beat, spectrogram};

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
    pub fn analysis_pending(&self) -> bool {
        self.decoding.is_some()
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
    fn new(context: &web_sys::AudioContext) -> Result<Self, JsValue> {
        let mix = context.create_gain()?;
        // Upmix mono speech before splitting into discrete left/right meters.
        js_sys::Reflect::set(&mix, &"channelCountMode".into(), &"explicit".into())?;
        let splitter = context.create_channel_splitter_with_number_of_outputs(2)?;
        let meters = [context.create_analyser()?, context.create_analyser()?];
        for (index, meter) in meters.iter().enumerate() {
            splitter.connect_with_audio_node_and_output(meter, index as u32)?;
        }
        mix.connect_with_audio_node(&splitter)?;
        mix.connect_with_audio_node(&context.destination())?;
        let samples = vec![0.; meters[0].fft_size() as usize];
        Ok(Self {
            mix,
            meters,
            samples,
        })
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

impl Editor {
    pub(crate) fn sync_browser_waveforms(&mut self, attached: bool) -> Result<bool, String> {
        let decoded = self
            .media
            .decoding
            .as_ref()
            .and_then(|job| job.result.take());
        let Some((waves, beats)) = self.timeline.refresh_waveforms(attached, decoded.is_some())
        else {
            return Ok(false);
        };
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
        self.media.video.invalidate();
        if let Some(video) = self.inspection.as_mut().and_then(|i| i.video.as_mut()) {
            video.invalidate();
        }
        let project = self.session.project.borrow();
        self.media.request_soundtrack(&project);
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
                let stride = panko_core::fraction_as_f64(source_speed(item))
                    .abs()
                    .max(1.);
                let peaks = (0..length)
                    .map(|bin| {
                        let time = item
                            .start
                            .saturating_add(Time::from_fraction(bin as i64, i64::from(density)));
                        let Some(offset) = source_time(item, time) else {
                            return 0;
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
        item.playback_speed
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
                for item in track.items.iter().filter(|item| item.enabled) {
                    if position.is_some_and(|t| !(item.start..item.end).contains(&t)) {
                        continue;
                    }
                    let address = || project::ItemAddress::Audio {
                        sequence_path: parents.iter().map(|(_, host)| host.id).collect(),
                        track_id: track.id,
                        item_id: item.id,
                    };
                    if position.is_none() {
                        if !parents.is_empty() && project.projected_item_times(&address()).is_none()
                        {
                            continue;
                        }
                        if item.transitions.to_next.is_some()
                            || item.track_id != 0
                            || item.modifiers.iter().any(|m| m.enabled)
                        {
                            return Err("Audio crossfades, alternate streams and modifiers are unavailable for export".into());
                        }
                        if !matches!(item.source, project::AudioSource::Generator(_))
                            && (item.repeat_strategy == project::RepeatStrategy::PingPong
                                || project::playback_speed_is_negative(item.playback_speed))
                        {
                            return Err("Reverse audio export is unavailable".into());
                        }
                    }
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
                            None => {
                                if item.repeat_strategy == project::RepeatStrategy::Repeat
                                    && item.time_offset.saturating_add(project::scaled_time_delta(
                                        item.end.saturating_sub(item.start),
                                        item.playback_speed,
                                    )) > item.source_duration
                                {
                                    return Err(
                                        "Looping folded audio is unavailable for export".into()
                                    );
                                }
                                None
                            }
                        };
                        parents.push((track, item));
                        walk(project, &sequence.audio_tracks, time, parents, clips)?;
                        parents.pop();
                    } else {
                        clips.push(AudioClip {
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

    fn speed(&self) -> panko_core::Fraction {
        source_speed(self.item) * self.parent_speed()
    }

    fn parent_speed(&self) -> panko_core::Fraction {
        self.parents
            .iter()
            .fold(panko_core::Fraction::from(1), |speed, (_, parent)| {
                speed * parent.playback_speed
            })
    }

    // The same source can appear at different offsets and rates in folded
    // sequences. Only adjusted PCM needs a per-instance export cache key.
    fn tempo_key(&self) -> Option<JsValue> {
        (self.item.speed_method == project::AudioSpeedMethod::PreservePitch
            && source_speed(self.item) != panko_core::Fraction::from(1))
        .then(|| {
            JsValue::from_str(&serde_json::to_string(&self.address).expect("audio item address"))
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

    pub fn audio_peaks(&mut self) -> [f32; 2] {
        let Some(output) = self.output.as_mut().filter(|_| !self.playing.is_empty()) else {
            return [0.; 2];
        };
        output.meters.each_ref().map(|meter| {
            meter.get_float_time_domain_data(&mut output.samples);
            output
                .samples
                .iter()
                .fold(0.0_f32, |peak, s| peak.max(s.abs()))
        })
    }

    pub fn stop_audio(&mut self) {
        self.playing.clear();
        self.primed.clear();
        self.audio_state = None;
    }

    pub fn export_audio(&self, project: &Project) -> Result<js_sys::Array, String> {
        use js_sys::Array;
        let sources = self.sources.borrow();
        let tracks = Array::new();
        for audio in AudioClip::collect(project, None)? {
            let item = audio.item;
            let Some((start, end)) = project.projected_item_times(&audio.address) else {
                continue;
            };
            let data = sources
                .sound(item)
                .and_then(|source| {
                    source
                        .audio
                        .clone()
                        .map(JsValue::from)
                        .or_else(|| source.stream.as_deref().map(JsValue::from_str))
                })
                .ok_or_else(|| {
                    if matches!(item.source, project::AudioSource::Generator(_)) {
                        format!(
                            "Generated audio at {:.2}s is unavailable. Check the browser audio memory budget.",
                            start.as_secs_f64()
                        )
                    } else {
                        format!("Audio is offline or requires rendering: {}", item.file.display())
                    }
                })?;
            let (offset, _) = audio.sample(start).ok_or("Audio has no source time")?;
            let rate = audio.speed();
            let speed = panko_core::fraction_as_f64(rate);
            if speed <= 0. {
                return Err("Audio export requires positive speed".into());
            }
            let levels = Array::new();
            let mut time = start;
            let mut previous = None;
            while time < end {
                let volume = audio.sample(time).map_or(0., |(_, gain)| gain);
                if previous != Some(volume) {
                    levels.push(&Array::of2(&time.as_secs_f64().into(), &volume.into()));
                    previous = Some(volume);
                }
                time = time.saturating_add(project.frame_step());
            }
            let clip = Array::of5(
                &data,
                &start.as_secs_f64().into(),
                &end.as_secs_f64().into(),
                &offset.as_secs_f64().into(),
                &speed.into(),
            );
            clip.push(&levels);
            if !matches!(item.source, project::AudioSource::Generator(_))
                && item.repeat_strategy == project::RepeatStrategy::Repeat
            {
                clip.push(&item.source_duration.as_secs_f64().into());
            }
            if let Some(key) = audio.tempo_key() {
                // Native resamples folded parents after the leaf's tempo filter.
                let parent_rate = panko_core::fraction_as_f64(audio.parent_speed());
                let spec = shrimply_timeline_nori::audio::atempo_spec(item.playback_speed);
                clip.set(
                    7,
                    Array::of3(&spec.into(), &parent_rate.into(), &key).into(),
                );
            }
            tracks.push(&clip);
        }
        Ok(tracks)
    }

    pub fn audio(
        &mut self,
        project: &Project,
        state: player_state::Snapshot,
    ) -> Result<(), String> {
        // Pointer events also poll the session. Only synchronize Web Audio
        // when the project clock or revision has actually changed.
        if self.audio_state == Some(state) {
            return Ok(());
        }
        if !state.playing {
            self.playing.clear();
        }
        let mut primed = std::mem::take(&mut self.primed);
        let time = state.position;
        let sources = self.sources.borrow();
        let mut active = Vec::new();
        for audio in AudioClip::collect(project, Some(time))? {
            let item = audio.item;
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
                    && (item.playback_speed != panko_core::Fraction::from(1)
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
            if self.output.is_none() {
                self.output = Some(Output::new(&context).map_err(error)?);
            }
            gain.connect_with_audio_node(&self.output.as_ref().unwrap().mix)
                .map_err(error)?;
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

fn audio_volume(track: &project::AudioTrack, item: &project::AudioItem, time: Time) -> f32 {
    panko_media::math::audio::decibels_to_amplitude(track.gain_db) * item_gain(item, time)
}

fn item_gain(item: &project::AudioItem, time: Time) -> f32 {
    panko_media::math::audio::decibels_to_amplitude(
        item.gain.decibels.value_at(time.saturating_sub(item.start)),
    ) * item.transition_gain(time)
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
    let frames = panko_media::timeline_sample_frame_spans(
        position,
        project.fps,
        spectrogram::SAMPLE_RATE,
        1,
    )
    .map_or(0, |spans| (spans[0].1 - spans[0].0) as usize);
    let mut inputs = Vec::new();
    for clip in AudioClip::collect(project, Some(position))? {
        let adjusted = decoded
            .and_then(|map| clip.tempo_key().map(|key| map.get(&key)))
            .filter(|value| !value.is_undefined());
        let (buffer, spans) = if let Some(buffer) = adjusted {
            let Some((start, _)) = project.projected_item_times(&clip.address) else {
                continue;
            };
            let rate = clip.parent_speed();
            let spans = math::spans(position, frames, rate, |time| {
                let (_, gain) = clip.sample(time)?;
                Some((
                    project::scaled_time_delta(time.saturating_sub(start), rate),
                    gain,
                ))
            });
            (buffer.unchecked_into(), spans)
        } else {
            let Some(buffer) = sources.sound(clip.item).and_then(|source| {
                if let (Some(map), Some(url)) = (decoded, &source.stream) {
                    let value = map.get(&JsValue::from_str(url));
                    if !value.is_undefined() {
                        return Some(value.unchecked_into());
                    }
                }
                source.audio.clone()
            }) else {
                continue;
            };
            (
                buffer,
                math::spans(position, frames, clip.speed(), |time| clip.sample(time)),
            )
        };
        let root = clip.parents.first().map_or(clip.track, |(track, _)| *track);
        let index = project
            .audio_tracks
            .iter()
            .position(|t| t.id == root.id)
            .expect("audio root track");
        inputs.push((index, buffer, spans));
    }
    let volume = panko_media::FrameVolumeMixer::resolving(count, move |indices| {
        let mut mix = vec![[0.; 2]; frames];
        let mut channel = Vec::new();
        for (index, buffer, spans) in &inputs {
            if indices.contains(index) {
                math::mix_window(&mut mix, &mut channel, buffer, spans);
            }
        }
        panko_media::peak_amplitude(mix.as_flattened())
    });
    Ok(shrimply_project_evaluation::FrameAudioAnalysis {
        volume,
        mouth: shrimply_project_evaluation::FrameMouthMixer::silent(count),
    })
}

impl Media {
    pub(in crate::editor) fn scope_samples(
        &self,
        item: &project::AudioItem,
        window: spectrogram::Window,
    ) -> spectrogram::Samples {
        let sources = self.sources.borrow();
        let Some(source) = sources.sound(item) else {
            return Ok(None);
        };
        let Some(buffer) = &source.audio else {
            return Ok(None);
        };
        let start = item.start.saturating_add(window.start);
        let rate = spectrogram::SAMPLE_RATE;
        let frames = item
            .start
            .saturating_add(window.end)
            .as_sample_frame(rate)
            .saturating_sub(start.as_sample_frame(rate)) as usize;
        if frames == 0 {
            return Ok(None);
        }
        let spans = math::spans(start, frames, source_speed(item), |time| {
            Some((source_time(item, time)?, item_gain(item, time)))
        });
        let mut samples = vec![[0.; 2]; frames];
        let mut channel = Vec::new();
        math::mix_window(&mut samples, &mut channel, buffer, &spans);
        Ok(Some(samples.into()))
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
        speed: panko_core::Fraction,
        sample: impl Fn(Time) -> Option<(Time, f32)>,
    ) -> Vec<Span> {
        let rate = spectrogram::SAMPLE_RATE;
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
                } else if len == 1 || begin.is_none() && last.is_none() {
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
    ) {
        let rate = buffer.sample_rate();
        for span in spans {
            let mix = &mut output[span.range.clone()];
            let start = span.offset.as_secs_f64() * f64::from(rate);
            let step = span.speed * f64::from(rate) / f64::from(spectrogram::SAMPLE_RATE);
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
