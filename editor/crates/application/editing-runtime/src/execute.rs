use super::*;
use shrimply_editing_api::protocol::*;
use shrimply_editing_api::{commands, preview};

pub(super) struct Context<'a> {
    pub project: &'a Rc<RefCell<Project>>,
    pub player: &'a SharedPlaybackState,
    pub selection: &'a SharedSelectionState,
    pub app_settings: &'a SharedSettings,
    pub remote: Option<&'a Rc<RefCell<remote::Session>>>,
    pub peers: &'a RefCell<peers::Peers>,
}

impl Context<'_> {
    pub(super) async fn commit(
        &self,
        candidate: Project,
        original: &str,
        label: &str,
        change: Option<ProjectChange>,
        canceled: &CancelToken,
    ) -> Result<(), String> {
        let (candidate, _) = commit_candidate(
            self.project,
            self.remote,
            candidate,
            original,
            label,
            None,
            false,
            canceled,
        )
        .await?;
        replace_live_project(self.project, self.player, self.selection, candidate, change);
        Ok(())
    }
}

pub(super) async fn call(
    context: Context<'_>,
    mut call: ApiCall,
    canceled: CancelToken,
) -> Result<Value, String> {
    let definition = commands::get(&call.name)?;
    call.arguments = (definition.validate)(call.arguments)?;
    call.name = definition.name.into();
    if call.arguments.get("scope").is_some_and(Value::is_null) {
        call.arguments["scope"] = json!({"sequence_path":[]});
    }
    if call.if_revision.as_ref().is_some_and(|expected| {
        preview::revision(&context.project.borrow()).as_ref() != Ok(expected)
    }) {
        return Err("revision conflict: project changed; inspect it and retry".into());
    }
    if call.name == "export_snapshot" {
        let req = decode!(ExportSnapshotRequest, call.arguments);
        let destination = PathBuf::from(req.destination);
        if !destination.is_absolute()
            || !document::is_snapshot_path(&destination)
            || destination.try_exists().map_err(text)?
        {
            return Err("Choose a new .shrimp snapshot file".into());
        }
        if !call.dry_run {
            let snapshot = context.project.borrow().clone();
            attached::save_copy(&destination, snapshot, document::create_new_project_file).await?;
        }
        return Ok(json!({"destination":destination,"dry_run":call.dry_run}));
    }
    if project_history::handles(&call.name) {
        if context.remote.is_none() && call.name == "restore_project_version" {
            let req = decode!(RestoreVersionRequest, call.arguments);
            if req.operation_id.is_some() {
                return Err("--operation-id is only supported by the project server".into());
            }
            let original = content_revision(&context.project.borrow())?;
            let path = document::active_project_path();
            let head = context
                .project
                .borrow()
                .shared_revision
                .clone()
                .ok_or("Missing local revision")?;
            let current = head.load(Ordering::Acquire);
            if req.expected_head != current {
                return Err(format!(
                    "revision conflict: expected {}, found {current}",
                    req.expected_head
                ));
            }
            let mut candidate = run_blocking("Read local revision", move || {
                shrimply_project_service::HistoryWorkspace::open(&path)?
                    .ok_or("Missing project history")?
                    .checkout_revision(req.revision)
            })
            .await?;
            let revision = if call.dry_run {
                req.expected_head
            } else {
                candidate.copy_view_state_from(&context.project.borrow());
                context
                    .commit(
                        candidate,
                        &original,
                        &format!("Restore r{}", req.revision),
                        None,
                        &canceled,
                    )
                    .await?;
                head.load(Ordering::Acquire)
            };
            return Ok(
                json!({"revision":revision,"restored_from":req.revision,"dry_run":call.dry_run}),
            );
        }
        return project_history::execute(document::active_project_path(), call, canceled).await;
    }
    if context.remote.is_some()
        && matches!(
            call.name.as_str(),
            "get_manim_clip" | "set_manim_clip" | "reload_manim_source"
        )
    {
        return Err("Manim clips are only supported in local projects".into());
    }
    if call.dry_run {
        return preview::dry_run(
            &call,
            &snapshot(context.project, context.player, context.selection)?,
        );
    }
    if preview::is_snapshot_query(&call.name) {
        let snapshot = snapshot(context.project, context.player, context.selection)?;
        if call.name == "get_clip_info" {
            return run_blocking("clip metadata", move || {
                preview::query_call(&call.name, call.arguments, &snapshot)
                    .and_then(|value| preview::with_state(value, &snapshot.project, "saved"))
            })
            .await;
        }
        return preview::query_call(&call.name, call.arguments, &snapshot);
    }
    if let Some(request) = preview::edit_request(&call.name, call.arguments.clone())? {
        return apply_edit(&context, request, call.if_revision.is_none(), canceled).await;
    }
    if context.remote.is_some()
        && !definition.read_only
        && !matches!(
            call.name.as_str(),
            "seek_playhead"
                | "view_frame"
                | "project_save"
                | "project_close"
                | "transcribe_audio"
                | "generate_tts"
                | "history_undo"
                | "history_redo"
                | "set_ebi_clip"
        )
    {
        return Err("this operation requires a shared document edit".into());
    }
    let query_revision = definition
        .read_only
        .then(|| content_revision(&context.project.borrow()))
        .transpose()?;
    let mut result = match call.name.as_str() {
        "player_performance" => Ok(context.peers.borrow_mut().performance()),
        "get_ebi_clip" => {
            ebi::get_ebi_clip(
                context.project,
                decode!(GetEbiClipRequest, call.arguments),
                canceled,
            )
            .await
        }
        "set_ebi_clip" => {
            ebi::set_ebi_clip(
                &context,
                decode!(SetEbiClipRequest, call.arguments),
                canceled,
            )
            .await
        }
        "check_project_ebi" => {
            ebi::check_project_file(
                &context,
                decode!(ProjectFileRequest, call.arguments).path,
                canceled,
            )
            .await
        }
        "get_manim_clip" => {
            manim::get_manim_clip(
                context.project,
                decode!(GetManimClipRequest, call.arguments),
                canceled,
            )
            .await
        }
        "set_manim_clip" => {
            manim::set_manim_clip(
                &context,
                decode!(SetManimClipRequest, call.arguments),
                canceled,
            )
            .await
        }
        "reload_manim_source" => manim::reload_manim_source(
            context.project,
            decode!(ReloadManimSourceRequest, call.arguments),
        ),
        "list_tts_models" => speech::list_tts_models(context.app_settings, canceled).await,
        "list_stt_models" => speech::list_stt_models(context.app_settings, canceled).await,
        "transcribe_audio" => {
            speech::transcribe_audio(
                &context,
                decode!(TranscribeAudioRequest, call.arguments),
                canceled,
            )
            .await
        }
        "generate_tts" => {
            speech::generate_tts(
                &context,
                decode!(GenerateTtsRequest, call.arguments),
                canceled,
            )
            .await
        }
        "view_frame" => {
            frames::view_frame(
                context.project,
                decode!(ViewFrameRequest, call.arguments).frame,
                canceled,
            )
            .await
        }
        "analyze_transparent_fill" => {
            frames::analyze_transparent_fill(
                &context,
                decode!(AnalyzeTransparentFillRequest, call.arguments),
                canceled,
            )
            .await
        }
        "seek_playhead" => {
            let SeekPlayheadRequest { frame, editor_id } =
                decode!(SeekPlayheadRequest, call.arguments);
            let fps = context.project.borrow().fps;
            let position =
                time_from_frame(frame, fps).ok_or("frame exceeds the supported exact range")?;
            let editor = peers::seek(context.peers, editor_id, position).await?;
            playback_state::seek_time(context.player, position);
            context.project.borrow_mut().cursor_position = Some(position);
            let mut result = to_json(&shrimply_editing_api::query::frame_time_from_time(
                position, fps, false,
            ))?;
            if let Some(id) = editor {
                result["editor_id"] = json!(id);
            } else {
                document::save_view_state(&context.project.borrow());
                document::save()?;
            }
            Ok(result)
        }
        "project_save" | "project_close" => {
            if call.name == "project_close"
                && context.remote.is_none()
                && !context.peers.borrow_mut().active().is_empty()
            {
                return Err(
                    "Close all editor windows on this branch before stopping its session.".into(),
                );
            }
            document::save()?;
            if context.remote.is_none() {
                let path = active_project_path();
                run_blocking("Flush local project", move || {
                    shrimply_project_service::local::flush(&path)
                })
                .await?;
            }
            Ok(if call.name == "project_close" {
                json!({"saved":true,"closing":true})
            } else {
                json!({"saved":true})
            })
        }
        "history_undo" | "history_redo" => {
            if canceled.is_cancelled() {
                return Err("request was canceled before history commit".into());
            }
            let redo = call.name == "history_redo";
            let captured = EditorSelection::capture(context.selection, &context.project.borrow());
            let changed = if let Some(remote) = context.remote {
                if let Some(mut candidate) = document::history_destination(redo) {
                    let before = context.project.borrow().clone();
                    candidate.copy_view_state_from(&before);
                    let (candidate, _) = remote::Session::publish(
                        remote,
                        before,
                        candidate,
                        if redo { "Redo edit" } else { "Undo edit" },
                        Uuid::new_v4(),
                        false,
                        canceled,
                    )
                    .await?;
                    let mut current = context.project.borrow_mut();
                    let changed = if redo { document::redo } else { document::undo }(&mut current);
                    if changed {
                        if content_revision(&current)? != content_revision(&candidate)? {
                            document::commit_peer_snapshot(&candidate)?;
                        }
                        *current = candidate;
                    }
                    changed
                } else {
                    false
                }
            } else {
                document::change_history_saved(&mut context.project.borrow_mut(), redo)?
            };
            if changed {
                let current = context.project.borrow();
                captured
                    .reconcile(&current)
                    .restore(context.selection, &current);
                playback_state::refresh_project(context.player, full_project_change(&current));
            }
            Ok(json!({
                "changed": changed,
                "can_undo": document::can_undo(),
                "can_redo": document::can_redo(),
            }))
        }
        "get_version" => to_json(&BuildVersion::current()),
        _ => Err(format!("{} is a CLI lifecycle command", call.name)),
    }?;
    if let Some(revision) = query_revision
        && let Some(object) = result.as_object_mut()
    {
        object.insert("content_revision".into(), json!(revision));
    }
    Ok(result)
}
