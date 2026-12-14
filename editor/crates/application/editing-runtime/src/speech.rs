use std::sync::Mutex;

use shrimply_audio_engine::recording::GeneratedOpus;

use super::*;

fn select_model<'a, T>(
    models: &'a [T],
    id: impl Fn(&T) -> &str,
    requested: Option<&str>,
    preferred: &str,
    kind: &str,
) -> Result<&'a T, String> {
    let model = requested
        .and_then(|req| {
            models
                .iter()
                .find(|m| shrimply_compute_client::matches_model_id(id(m), req))
        })
        .or_else(|| {
            models
                .iter()
                .find(|m| shrimply_compute_client::matches_model_id(id(m), preferred))
        })
        .or_else(|| models.first())
        .ok_or_else(|| format!("no configured compute server provided {kind} models"))?;
    if let Some(req) = requested
        && !shrimply_compute_client::matches_model_id(id(model), req)
    {
        return Err(format!("{kind} model {req:?} is not available"));
    }
    Ok(model)
}

pub(super) async fn list_stt_models(
    preferences: &SharedPreferences,
    canceled: CancelToken,
) -> Result<Value, String> {
    let pref = preferences::snapshot(preferences);
    let server_urls = pref.compute_server_urls;
    let models = run_cancellable("STT model discovery", &canceled, move || {
        all_stt_models(&server_urls)
    })
    .await?;
    let default_model = select_model(&models, String::as_str, None, &pref.last_stt_model, "STT")
        .ok()
        .cloned();
    to_json(&ListSttModelsResponse {
        models,
        default_model,
    })
}

pub(super) async fn list_tts_models(
    preferences: &SharedPreferences,
    canceled: CancelToken,
) -> Result<Value, String> {
    let pref = preferences::snapshot(preferences);
    let server_urls = pref.compute_server_urls;
    let models = run_cancellable("TTS model discovery", &canceled, move || {
        all_tts_models(&server_urls)
    })
    .await?;
    let default_model = select_model(
        &models,
        |m| m.id.as_str(),
        None,
        &pref.last_tts_model,
        "TTS",
    )
    .ok()
    .map(|m| m.id.clone());
    to_json(&ListTtsModelsResponse {
        models: to_json_vec(models)?,
        default_model,
    })
}

fn all_stt_models(server_urls: &[String]) -> Result<Vec<String>, String> {
    if server_urls.is_empty() {
        return Err("Configure an Inference Server in Preferences".into());
    }
    let mut models = Vec::new();
    let mut last_error = None;
    for server_url in server_urls {
        match shrimply_rpc::block_on(shrimply_compute_client::server_status(server_url))
            .map_err(|e| e.to_string())
            .and_then(|r| r)
        {
            Ok(status) => {
                let mut found: Vec<_> = status
                    .capabilities
                    .into_iter()
                    .filter_map(|cap| cap.strip_prefix("stt:").map(str::to_string))
                    .filter(|m| !m.is_empty())
                    .collect();
                found.sort();
                found.dedup();
                for model in found {
                    models.push(shrimply_compute_client::qualified_compute_model(
                        server_url, &model,
                    ));
                }
            }
            Err(error) => last_error = Some(error),
        }
    }
    if models.is_empty()
        && let Some(error) = last_error
    {
        return Err(error);
    }
    Ok(models)
}

fn all_tts_models(server_urls: &[String]) -> Result<Vec<shrimply_tts::TtsModel>, String> {
    if server_urls.is_empty() {
        return Err("Configure an Inference Server in Preferences".into());
    }
    let mut models = Vec::new();
    let mut last_error = None;
    for server_url in server_urls {
        match shrimply_rpc::block_on(shrimply_tts::models(server_url))
            .map_err(|e| e.to_string())
            .and_then(|r| r)
        {
            Ok(list) => {
                let host = shrimply_compute_client::server_display_name(server_url);
                for mut model in list {
                    model.id =
                        shrimply_compute_client::qualified_compute_model(server_url, &model.id);
                    model.label = shrimply_compute_client::qualified_label(&model.label, host);
                    models.push(model);
                }
            }
            Err(error) => last_error = Some(error),
        }
    }
    if models.is_empty()
        && let Some(error) = last_error
    {
        return Err(error);
    }
    Ok(models)
}

pub(super) async fn transcribe_audio(
    context: &execute::Context<'_>,
    request: TranscribeAudioRequest,
    canceled: CancelToken,
) -> Result<Value, String> {
    if let Some(language) = &request.language
        && !caption_languages().contains(language)
    {
        return Err(format!("{language} is not a supported caption language"));
    }
    let project_path = active_project_path();
    let mut project = context.project.borrow().clone();
    let original = content_revision(&project)?;
    let (transcription_project, ranges) = transcription_source(&project, &request)?;
    let pref = preferences::snapshot(context.preferences);
    let active_job = Arc::new(Mutex::new(
        None::<shrimply_compute_client::CancellationToken>,
    ));
    let (worker_job, worker_canceled, requested_model) =
        (active_job.clone(), canceled.clone(), request.model.clone());
    let (model, mut segments) = run_with_cancel_hook(
        "transcription",
        &canceled,
        move || {
            if let Some(job) = active_job.lock().expect("transcription job lock").as_ref() {
                job.cancel();
            }
        },
        move || {
            run_transcription(
                transcription_project,
                ranges,
                pref.compute_server_urls,
                pref.last_stt_model,
                requested_model,
                worker_canceled,
                worker_job,
            )
        },
    )
    .await?;
    ensure_project_unchanged(
        context.project,
        &project_path,
        &original,
        &canceled,
        "transcription",
    )?;

    let overlap_count =
        shrimply_transcription::sanitize_transcribed_segments(&mut segments, project.frame_step());
    if overlap_count > 0 {
        tracing::warn!(
            overlap_count,
            segment_count = segments.len(),
            "resolved overlapping editing API transcription segments"
        );
    }
    if segments.is_empty() {
        return Err("the selected audio produced no transcript".into());
    }
    let captions = segments
        .into_iter()
        .map(|s| CaptionCueInput {
            start_frame: s.start.as_frame(project.fps),
            end_frame: s.end.as_frame(project.fps),
            text: s.text,
            copy_style_from: None,
        })
        .collect();
    let operation =
        shrimply_editing_api::protocol::EditOperation::InsertCaptions(InsertCaptionsRequest {
            track: None,
            captions,
            language: request.language,
            enabled: None,
            collision: CollisionBehavior::Reject,
        });
    let mutation = shrimply_editing_api::edit::apply_non_import(
        &mut project,
        &operation,
        0,
        &SequenceScopeId::root(),
    )?;
    project
        .validate()
        .map_err(|e| format!("transcription edit is invalid: {e}"))?;
    let change = ProjectChange {
        duration: Some(project.duration()),
        frame_rate: Some(project.fps),
        captions: true,
        inspector: true,
        ..Default::default()
    };
    context
        .commit(
            project,
            &original,
            "editing API transcribe audio",
            Some(change),
            &canceled,
        )
        .await?;
    preferences::set_last_stt_model(context.preferences, &model);
    single_op_edit_response(
        &context.project.borrow(),
        context.player,
        "transcribe_audio",
        mutation,
    )
}

fn run_transcription(
    project: Project,
    ranges: Vec<(Time, Time)>,
    server_urls: Vec<String>,
    preferred_model: String,
    requested_model: Option<String>,
    canceled: CancelToken,
    active_job: Arc<Mutex<Option<shrimply_compute_client::CancellationToken>>>,
) -> Result<(String, Vec<shrimply_transcription::TranscribedSegment>), String> {
    let models = all_stt_models(&server_urls)?;
    let qualified = select_model(
        &models,
        String::as_str,
        requested_model.as_deref(),
        &preferred_model,
        "STT",
    )?
    .clone();
    let (server_url, raw_model) = shrimply_compute_client::parse_compute_model(&qualified)
        .ok_or("Selected STT model has no compute server")?;
    let (server_url, raw_model) = (server_url.to_owned(), raw_model.to_owned());
    let chunks = shrimply_transcription::prepare_transcription_chunks(&project, &ranges)?;
    let sample_rate = i64::from(shrimply_transcription::SAMPLE_RATE);
    let mut output = Vec::new();
    for (index, chunk) in chunks.into_iter().enumerate() {
        if canceled.is_cancelled() {
            return Err("editing API client canceled transcription".into());
        }
        let cancellation = shrimply_compute_client::CancellationToken::new(&server_url)?;
        *active_job.lock().expect("transcription job lock") = Some(cancellation.clone());
        let result = shrimply_rpc::block_on(shrimply_compute_client::transcribe(
            &server_url,
            &cancellation,
            &raw_model,
            &shrimply_compute_client::AudioUpload::Pcm {
                data: chunk.samples.iter().flat_map(|s| s.to_le_bytes()).collect(),
                sample_rate: shrimply_transcription::SAMPLE_RATE,
                channels: 1,
            },
            |message| tracing::info!(chunk = index + 1, %message, "editing API transcription progress"),
        ))
        .map_err(|e| e.to_string())
        .and_then(|r| r);
        active_job.lock().expect("transcription job lock").take();
        let transcription = result?;
        if canceled.is_cancelled() {
            return Err("editing API client canceled transcription".into());
        }
        let duration = chunk.end.saturating_sub(chunk.start);
        let to_time =
            |f: u64| Time::from_fraction(f.min(i64::MAX as u64) as i64, sample_rate).min(duration);
        let mut segments: Vec<_> = transcription
            .segments
            .into_iter()
            .filter_map(|seg| {
                let text = seg.text.trim();
                if text.is_empty() {
                    return None;
                }
                let start = to_time(seg.start_frame);
                let end = to_time(seg.end_frame)
                    .max(start.saturating_add(Time::from_fraction(1, sample_rate)));
                Some(shrimply_transcription::TranscribedSegment {
                    start: chunk.start.saturating_add(start),
                    end: chunk.start.saturating_add(end).min(chunk.end),
                    text: text.to_owned(),
                })
            })
            .collect();
        if let Some(first) = segments.first_mut() {
            first.start = chunk.start;
        }
        if let Some(last) = segments.last_mut() {
            last.end = chunk.end;
        }
        output.extend(segments);
    }
    Ok((qualified, output))
}

fn transcription_source(
    project: &Project,
    request: &TranscribeAudioRequest,
) -> Result<(Project, Vec<(Time, Time)>), String> {
    let addresses: HashSet<_> = match (&request.track, request.clips.is_empty()) {
        (Some(_), false) => {
            return Err("transcribe_audio requires exactly one of track or clips".into());
        }
        (None, true) => {
            return Err(
                "transcribe_audio requires an audio track or at least one audio clip".into(),
            );
        }
        (Some(track), true) => {
            let TrackRef::Audio(source) = project
                .track(track)
                .ok_or("transcription track was not found")?
            else {
                return Err("transcription requires an audio track".into());
            };
            source.items.iter().map(|i| track.item(i.id)).collect()
        }
        (None, false) => request.clips.iter().cloned().collect(),
    };
    if addresses.is_empty() {
        return Err("the transcription source contains no audio clips".into());
    }

    let mut allowed = HashMap::<Option<Uuid>, HashSet<Uuid>>::new();
    let mut included_sequences = HashSet::new();
    let mut ranges = Vec::with_capacity(addresses.len());
    for address in &addresses {
        let ItemAddress::Audio {
            sequence_path,
            track_id,
            item_id,
        } = address
        else {
            return Err("transcription requires audio clips".into());
        };
        let mut tracks = project.audio_tracks.as_slice();
        let mut sequence_id = None;
        for host_id in sequence_path {
            let host = tracks
                .iter()
                .flat_map(|t| &t.items)
                .find(|i| i.id == *host_id)
                .ok_or("audio clip sequence path was not found")?;
            allowed.entry(sequence_id).or_default().insert(*host_id);
            let AudioSource::FoldedSequence(reference) = &host.source else {
                return Err("audio clip sequence path contains a non-sequence clip".into());
            };
            sequence_id = Some(reference.sequence_id);
            tracks = &project
                .folded_sequence(reference.sequence_id)
                .ok_or("audio clip sequence definition was not found")?
                .audio_tracks;
        }
        let item = tracks
            .iter()
            .find(|t| t.id == *track_id)
            .and_then(|t| t.items.iter().find(|i| i.id == *item_id))
            .ok_or_else(|| format!("audio clip {item_id} was not found"))?;
        allowed.entry(sequence_id).or_default().insert(*item_id);
        if let AudioSource::FoldedSequence(reference) = &item.source {
            include_sequence_audio(
                project,
                reference.sequence_id,
                &mut allowed,
                &mut included_sequences,
            )?;
        }
        ranges.push(
            project
                .projected_item_times(address)
                .ok_or("audio clip has no visible projected range")?,
        );
    }

    let mut selected = project.clone();
    selected.caption_tracks.clear();
    selected.video_tracks.clear();
    let retain_tracks = |tracks: &mut Vec<document::AudioTrack>, set: Option<&HashSet<Uuid>>| {
        for track in tracks {
            track
                .items
                .retain(|i| set.is_some_and(|s| s.contains(&i.id)));
        }
    };
    retain_tracks(&mut selected.audio_tracks, allowed.get(&None));
    for seq in &mut selected.folded_sequences {
        seq.video_tracks.clear();
        retain_tracks(&mut seq.audio_tracks, allowed.get(&Some(seq.id)));
    }

    ranges.sort_unstable();
    let mut chunks: Vec<(Time, Time)> = Vec::new();
    for (start, end) in ranges {
        if let Some((_, last_end)) = chunks.last_mut()
            && start < *last_end
        {
            *last_end = (*last_end).max(end);
        } else {
            chunks.push((start, end));
        }
    }
    Ok((selected, chunks))
}

fn include_sequence_audio(
    project: &Project,
    sequence_id: Uuid,
    allowed: &mut HashMap<Option<Uuid>, HashSet<Uuid>>,
    included: &mut HashSet<Uuid>,
) -> Result<(), String> {
    if !included.insert(sequence_id) {
        return Ok(());
    }
    let sequence = project
        .folded_sequence(sequence_id)
        .ok_or_else(|| format!("audio sequence {sequence_id} was not found"))?;
    for item in sequence.audio_tracks.iter().flat_map(|t| &t.items) {
        allowed
            .entry(Some(sequence_id))
            .or_default()
            .insert(item.id);
        if let AudioSource::FoldedSequence(reference) = &item.source {
            include_sequence_audio(project, reference.sequence_id, allowed, included)?;
        }
    }
    Ok(())
}

pub(super) async fn generate_tts(
    context: &execute::Context<'_>,
    request: GenerateTtsRequest,
    canceled: CancelToken,
) -> Result<Value, String> {
    if request.text.trim().is_empty() {
        return Err("text must not be empty".into());
    }
    let project_path = active_project_path();
    let mut project = context.project.borrow().clone();
    let original = content_revision(&project)?;
    let playhead_frame = player_state::current_time(context.player).as_frame(project.fps);
    let active_scope = selection_state::active_scope(context.selection);
    let pref = preferences::snapshot(context.preferences);
    let active_job = Arc::new(Mutex::new(
        None::<shrimply_compute_client::CancellationToken>,
    ));
    let (worker_job, worker_path, worker_request) =
        (active_job.clone(), project_path.clone(), request.clone());
    let (audio, settings) = run_with_cancel_hook(
        "TTS generation",
        &canceled,
        move || {
            if let Some(job) = active_job.lock().expect("TTS job lock").as_ref() {
                job.cancel();
            }
        },
        move || {
            prepare_generated_tts(
                worker_path,
                pref.compute_server_urls,
                pref.last_tts_model,
                worker_request,
                worker_job,
            )
        },
    )
    .await?;
    ensure_project_unchanged(
        context.project,
        &project_path,
        &original,
        &canceled,
        "TTS generation",
    )?;
    let mutation = imports::insert_generated_tts(
        &mut project,
        &request,
        playhead_frame,
        active_scope,
        audio.duration,
        settings,
        audio.path().to_path_buf(),
    )?;
    project
        .validate()
        .map_err(|e| format!("generated TTS edit is invalid: {e}"))?;
    let change = ProjectChange {
        duration: Some(project.duration()),
        frame_rate: Some(project.fps),
        audio: true,
        audio_beats: true,
        audio_waveforms: true,
        inspector: true,
        ..Default::default()
    };
    context
        .commit(
            project,
            &original,
            "editing API generate TTS",
            Some(change),
            &canceled,
        )
        .await?;
    if context.remote.is_none() {
        audio.keep();
    }
    single_op_edit_response(
        &context.project.borrow(),
        context.player,
        "generate_tts",
        mutation,
    )
}

fn prepare_generated_tts(
    project_path: PathBuf,
    server_urls: Vec<String>,
    preferred_model: String,
    request: GenerateTtsRequest,
    active_job: Arc<Mutex<Option<shrimply_compute_client::CancellationToken>>>,
) -> Result<(GeneratedOpus, shrimply_tts::TtsSettings), String> {
    use shrimply_tts::{InputDefinition, InputPurpose, TtsValue};

    let models = all_tts_models(&server_urls)?;
    let model = select_model(
        &models,
        |m| m.id.as_str(),
        request.model.as_deref(),
        &preferred_model,
        "TTS",
    )?
    .clone();
    let (server_url, _) = shrimply_compute_client::parse_compute_model(&model.id)
        .ok_or("Selected TTS model has no compute server")?;
    let server_url = server_url.to_owned();
    let cancellation = shrimply_compute_client::CancellationToken::new(&server_url)?;
    *active_job.lock().expect("TTS job lock") = Some(cancellation.clone());
    let mut settings = shrimply_tts::TtsSettings::default();
    shrimply_tts::sync_settings(&mut settings, &model);
    for (key, input) in request.inputs {
        let definition = model
            .inputs
            .iter()
            .find(|d| d.key() == key)
            .ok_or_else(|| format!("TTS model {} has no input {key:?}", model.id))?;
        if definition.purpose() == Some(InputPurpose::Text) {
            return Err(format!(
                "TTS input {key:?} is controlled by the top-level text field"
            ));
        }
        let value = match (definition, input) {
            (InputDefinition::Text { .. }, TtsInputValue::Text { value }) => {
                TtsValue::Text { value }
            }
            (InputDefinition::Select { .. }, TtsInputValue::Select { value }) => {
                TtsValue::Select { value }
            }
            (InputDefinition::Audio { .. }, TtsInputValue::Audio { path }) => {
                let path = PathBuf::from(&path)
                    .canonicalize()
                    .map_err(|e| format!("could not resolve TTS audio input {path:?}: {e}"))?;
                if !path.is_file() {
                    return Err(format!(
                        "TTS audio input is not a regular file: {}",
                        path.display()
                    ));
                }
                TtsValue::Audio {
                    value: Asset::new(path),
                }
            }
            (InputDefinition::Toggle { .. }, TtsInputValue::Toggle { value }) => {
                TtsValue::Toggle { value }
            }
            (InputDefinition::Number { .. }, TtsInputValue::Number { value }) => {
                if value.denominator <= 0 {
                    return Err(format!(
                        "TTS numeric input {key:?} requires a positive denominator"
                    ));
                }
                TtsValue::Number {
                    value: fraction_new(value.numerator, value.denominator),
                }
            }
            (InputDefinition::Table { .. }, TtsInputValue::Table { rows }) => {
                TtsValue::Table { rows }
            }
            _ => return Err(format!("TTS input {key:?} has the wrong value type")),
        };
        settings.inputs.insert(key, value);
    }
    shrimply_tts::set_text(&mut settings, &model, request.text);
    let speech_request = shrimply_tts::speech_request(&model, &settings)?;
    let speech = shrimply_rpc::block_on(shrimply_tts::synthesize(
        &server_url,
        &cancellation,
        &speech_request,
        |_| !cancellation.is_cancelled(),
    ))
    .map_err(|e| e.to_string())??;
    let audio = GeneratedOpus::save(
        &shrimply_path_core::project_directory_for(&project_path),
        &speech_request.filename,
        &speech.wav,
    )?;
    shrimply_tts::apply_speed_factor(&mut settings, &model, speech.speed_factor);
    Ok((audio, settings))
}
