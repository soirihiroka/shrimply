//! Web Audio playback, waveform peaks and the offline mix use the same clip timing.
use super::*;
use shrimply_timeline_nori::audio::spectrogram;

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
    result: Rc<std::cell::Cell<Option<Result<web_sys::AudioBuffer, String>>>>,
}

impl Media {
    // decodeAudioData needs the entire container. Never block video import on
    // analysis, or buffer a large movie just to paint its waveform.
    fn request_soundtrack(&mut self, project: &Project) {
        if self.decoding.is_some() {
            return;
        }
        const MAX_CONTAINER: u64 = 64 * 1024 * 1024;
        const PCM_BUDGET: u64 = 128 * 1024 * 1024;
        let used: u64 = self
            .sources
            .values()
            .filter(|s| s.video.is_some())
            .filter_map(|s| s.audio.as_ref())
            .map(|buffer| u64::from(buffer.length()) * u64::from(buffer.number_of_channels()) * 4)
            .sum();
        let Ok(context) = AUDIO.with(Clone::clone) else {
            return;
        };
        for item in project.audio_items().filter(|i| i.uses_file_asset()) {
            let path = item.file.path();
            let Some(source) = self.sources.get_mut(path) else {
                continue;
            };
            let Some(file) = source.soundtrack.take() else {
                continue;
            };
            let duration = source
                .video
                .as_ref()
                .expect("video soundtrack")
                .metadata()
                .duration;
            let frames = duration.as_sample_frame(context.sample_rate() as u32);
            if file.size() > MAX_CONTAINER as f64 || frames > PCM_BUDGET.saturating_sub(used) / 8 {
                continue;
            }
            let result = Rc::new(std::cell::Cell::new(None));
            self.decoding = Some(Soundtrack {
                path: path.into(),
                url: source.stream.clone().expect("soundtrack URL"),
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

impl Source {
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
        let Some(waves) = self
            .timeline
            .refresh_waveforms(attached || decoded.is_some())
        else {
            return Ok(false);
        };
        if let Some(result) = decoded {
            let job = self.media.decoding.take().unwrap();
            if let Some(source) = self.media.sources.get_mut(&job.path)
                && source.stream.as_ref() == Some(&job.url)
            {
                match result {
                    Ok(buffer) => source.audio = Some(buffer),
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
        waves.clear();
        for track in project.all_audio_tracks() {
            for item in track.items.iter().filter(|i| i.uses_file_asset()) {
                let Some(source) = self.media.sources.get_mut(item.file.path()) else {
                    continue;
                };
                let Some(wave) = source.waveform(density)? else {
                    continue;
                };
                let length = waveform::bin_count(item, density)?;
                if wave.unmodified(item, track.gain_db, length) {
                    waves.insert(item.id, Some(wave.clone()));
                    continue;
                }
                let stride = panko_core::fraction_as_f64(item.playback_speed)
                    .abs()
                    .max(1.);
                let peaks = (0..length)
                    .map(|bin| {
                        let time = item
                            .start
                            .saturating_add(Time::from_fraction(bin as i64, i64::from(density)));
                        let Some(offset) = project::audio_source_time_at(item, time) else {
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
        self.layers.inspector.invalidate();
        Ok(true)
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
                        if item.repeat_strategy == project::RepeatStrategy::PingPong
                            || project::playback_speed_is_negative(item.playback_speed)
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
                                let Some(offset) = project::audio_source_time_at(item, time) else {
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
        self.parents
            .iter()
            .fold(self.item.playback_speed, |speed, (_, parent)| {
                speed * parent.playback_speed
            })
    }

    fn sample(&self, mut time: Time) -> Option<(Time, f32)> {
        let mut volume = 1.;
        for &(track, parent) in &self.parents {
            volume *= audio_volume(track, parent, time);
            time = project::audio_source_time_at(parent, time)?;
        }
        Some((
            project::audio_source_time_at(self.item, time)?,
            volume * audio_volume(self.track, self.item, time),
        ))
    }
}

impl Media {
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
        self.audio_state = None;
    }

    pub fn export_audio(&self, project: &Project) -> Result<js_sys::Array, String> {
        use js_sys::Array;
        let tracks = Array::new();
        for audio in AudioClip::collect(project, None)? {
            let item = audio.item;
            let Some((start, end)) = project.projected_item_times(&audio.address) else {
                continue;
            };
            let data = self
                .sources
                .get(item.file.path())
                .and_then(|source| {
                    source
                        .audio
                        .clone()
                        .map(JsValue::from)
                        .or_else(|| source.stream.as_deref().map(JsValue::from_str))
                })
                .ok_or_else(|| {
                    format!(
                        "Audio is offline or requires rendering: {}",
                        item.file.display()
                    )
                })?;
            let (offset, _) = audio.sample(start).ok_or("Audio has no source time")?;
            let speed = panko_core::fraction_as_f64(audio.speed());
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
            if item.repeat_strategy == project::RepeatStrategy::Repeat {
                clip.push(&item.source_duration.as_secs_f64().into());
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
            if !self.playing.is_empty() || self.audio_state.is_some() {
                self.stop_audio();
            }
            return Ok(());
        }
        let time = state.position;
        let mut active = Vec::new();
        for audio in AudioClip::collect(project, Some(time))? {
            let item = audio.item;
            let Some(source) = self.sources.get(item.file.path()) else {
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
            let preserve = item.speed_method == project::AudioSpeedMethod::PreservePitch;
            let buffer = source.audio.as_ref().filter(|_| speed == 1. || !preserve);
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
                        if voice.speed != speed {
                            set_stream_rate(el, speed)?;
                            voice.speed = speed;
                        }
                        if !el.seeking()
                            && el.ready_state() >= 2
                            && (offset - el.current_time()).abs() >= 0.1
                        {
                            let ended = el.ended();
                            el.set_current_time(offset);
                            if ended {
                                watch_playback(el.play().map_err(error)?, &voice.failure);
                            }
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
                let el = web_sys::HtmlAudioElement::new_with_src(url).map_err(error)?;
                let node = context.create_media_element_source(&el).map_err(error)?;
                node.connect_with_audio_node(&gain).map_err(error)?;
                js_sys::Reflect::set(&el, &"preservesPitch".into(), &preserve.into())
                    .map_err(error)?;
                el.set_current_time(offset);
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
    sources: &HashMap<PathBuf, Source>,
    position: Time,
) -> Result<shrimply_project_evaluation::FrameAudioAnalysis, String> {
    let count = project.audio_tracks.len();
    let mut inputs = Vec::new();
    for clip in AudioClip::collect(project, Some(position))? {
        let Some(buffer) = sources
            .get(clip.item.file.path())
            .and_then(|source| source.audio.as_ref())
        else {
            continue;
        };
        let Some((offset, gain)) = clip.sample(position) else {
            continue;
        };
        let root = clip.parents.first().map_or(clip.track, |(track, _)| *track);
        let index = project
            .audio_tracks
            .iter()
            .position(|t| t.id == root.id)
            .expect("audio root track");
        inputs.push((index, buffer.clone(), offset, gain, clip.speed()));
    }
    let fps = project.fps;
    let volume = panko_media::FrameVolumeMixer::resolving(count, move |indices| {
        let Some(spans) =
            panko_media::timeline_sample_frame_spans(position, fps, spectrogram::SAMPLE_RATE, 1)
        else {
            return 0.;
        };
        let (start, end) = spans[0];
        let mut mix = vec![[0.; 2]; (end - start) as usize];
        for (index, buffer, offset, gain, speed) in &inputs {
            if indices.contains(index) {
                math::mix_window(&mut mix, buffer, *offset, *speed, *gain);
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
        let Some(source) = self.sources.get(item.file.path()) else {
            return Ok(None);
        };
        let Some(buffer) = &source.audio else {
            return Ok(None);
        };
        let start = item.start.saturating_add(window.start);
        let Some(offset) = project::audio_source_time_at(item, start) else {
            return Ok(None);
        };
        let frames = window
            .end
            .saturating_sub(window.start)
            .as_sample_frame(spectrogram::SAMPLE_RATE);
        if frames == 0 {
            return Ok(None);
        }
        let mut samples = vec![[0.; 2]; frames as usize];
        math::mix_window(
            &mut samples,
            buffer,
            offset,
            item.playback_speed,
            item_gain(item, start),
        );
        Ok(Some(samples.into()))
    }
}

mod math {
    use super::*;

    pub(super) fn mix_window(
        mix: &mut [[f32; 2]],
        buffer: &web_sys::AudioBuffer,
        offset: Time,
        speed: panko_core::Fraction,
        gain: f32,
    ) {
        if mix.is_empty() || buffer.length() == 0 {
            return;
        }
        let start = offset.as_sample_frame(buffer.sample_rate() as u32);
        let step = panko_core::fraction_as_f64(speed) * f64::from(buffer.sample_rate())
            / f64::from(spectrogram::SAMPLE_RATE);
        // A short plot at a high playback rate can span minutes of input.
        // Subdivide before allocating scratch space, retaining the original phase.
        let chunk = ((f64::from(buffer.sample_rate()) / step.abs()) as usize).max(1);

        for (i, part) in mix.chunks_mut(chunk).enumerate() {
            mix_range(
                part,
                buffer,
                start as f64 + (i * chunk) as f64 * step,
                step,
                gain,
            );
        }
    }

    fn mix_range(
        mix: &mut [[f32; 2]],
        buffer: &web_sys::AudioBuffer,
        start: f64,
        step: f64,
        gain: f32,
    ) {
        let last = start + (mix.len() - 1) as f64 * step;
        let first = start.min(last).floor() as u64;
        let end = (start.max(last).ceil() as u64)
            .saturating_add(1)
            .min(u64::from(buffer.length()));
        if end <= first {
            return;
        }
        let mut channel = vec![0.; (end - first) as usize];
        for side in 0..2 {
            if side == 0 || buffer.number_of_channels() > 1 {
                buffer
                    .copy_from_channel_with_start_in_channel(
                        &mut channel,
                        side as i32,
                        first as u32,
                    )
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
                stereo[side] += (a + (b - a) * index.fract() as f32) * gain;
            }
        }
    }
}
