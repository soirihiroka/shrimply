use super::*;

pub(super) async fn analyze_transparent_fill(
    context: &execute::Context<'_>,
    request: AnalyzeTransparentFillRequest,
    canceled: CancelToken,
) -> Result<Value, String> {
    let modifier_id = Uuid::parse_str(&request.modifier_id)
        .map_err(|e| format!("invalid modifier_id {:?}: {e}", request.modifier_id))?;
    let project_path = active_project_path();
    let mut project = context.project.borrow().clone();
    let original = content_revision(&project)?;
    let fill = project
        .video_item_mut(&request.address)
        .ok_or("Transparent Fill analysis requires a video clip address")?
        .modifiers
        .iter_mut()
        .find(|m| m.id == modifier_id)
        .ok_or_else(|| format!("modifier {modifier_id} does not exist on the addressed clip"))
        .and_then(|m| match &mut m.effect {
            ModifierEffect::Raster(e) => match &mut **e {
                RasterModifierEffect::TransparentFill(fill) => Ok(fill),
                _ => Err(format!("modifier {modifier_id} is not Transparent Fill")),
            },
            _ => Err(format!("modifier {modifier_id} is not Transparent Fill")),
        })?;
    if fill.points.is_empty() {
        return Err("add at least one transparent fill point before analyzing".into());
    }
    fill.analysis_generation = fill.analysis_generation.wrapping_add(1).max(1);
    let generation = fill.analysis_generation;
    let run_id = transparent_fill_analysis(project.clone(), &request.address, modifier_id)?;

    loop {
        if canceled.is_cancelled() {
            transparent_fill_jobs::cancel(run_id);
            return Err("editing API client canceled Transparent Fill analysis".into());
        }
        match transparent_fill_jobs::status_for_run(run_id) {
            TransparentFillStatus::Running { .. } => {
                glib::timeout_future(CANCELLATION_POLL_INTERVAL).await;
            }
            TransparentFillStatus::Complete => break,
            TransparentFillStatus::Failed(error) => {
                return Err(format!("Transparent Fill analysis failed: {error}"));
            }
            TransparentFillStatus::Cancelled => {
                return Err("Transparent Fill analysis was canceled".into());
            }
            TransparentFillStatus::Missing => {
                transparent_fill_jobs::cancel(run_id);
                return Err(
                    "Transparent Fill inputs changed while analysis was running; retry analysis"
                        .into(),
                );
            }
        }
    }

    ensure_project_unchanged(
        context.project,
        &project_path,
        &original,
        &canceled,
        "Transparent Fill analysis",
    )?;
    context
        .commit(
            project,
            &original,
            "API analyze Transparent Fill",
            Some(ProjectChange {
                video: true,
                inspector: true,
                ..Default::default()
            }),
            &canceled,
        )
        .await?;
    to_json(&AnalyzeTransparentFillResponse {
        address: request.address,
        modifier_id: request.modifier_id,
        analysis_generation: generation,
        revision: player_state::snapshot(context.player).revision,
    })
}

pub(super) async fn view_frame(
    live: &Rc<RefCell<Project>>,
    frame: u64,
    canceled: CancelToken,
) -> Result<Value, String> {
    let project = live.borrow().clone();
    let position =
        time_from_frame(frame, project.fps).ok_or("frame exceeds the supported exact range")?;
    let (fps, canvas, render_canceled) = (project.fps, project.canvas_size, canceled.clone());
    let pixels = run_cancellable("frame render", &canceled, move || {
        shrimply_preview_render_vulkan::Compositor::new()
            .and_then(|mut c| c.render_rgba(&project, position, None, render_canceled.flag()))
            .map(|frame| frame.pixels)
    })
    .await?;
    let pixels = ika::image::encode_png(canvas.width, canvas.height, &pixels)?;
    use base64::Engine as _;
    let png = base64::engine::general_purpose::STANDARD.encode(pixels);
    to_json(&ViewFrameResponse {
        frame: shrimply_editing_api::query::frame_time(frame, fps)?,
        png,
    })
}
