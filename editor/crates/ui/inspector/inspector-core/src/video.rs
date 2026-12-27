use serde_json::Value;
use shrimply_editor_state::player_state::ProjectChange;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_project_document::project::VideoStabilizationMethod;
use shrimply_project_document::project::{VideoItem, VideoItemContent, VisualCompositing};
use shrimply_property_model::timeline_value::{TimelineBool, TimelineValue};
use shrimply_visual_modifiers::VisualKind;
use std::borrow::Cow;

#[cfg(not(target_arch = "wasm32"))]
use crate::{BasicInspectorAction, ControlKind, InspectorControl, InspectorSection, NumberSpec};
use crate::{
    InspectorControlAction, InspectorController, InspectorItem, InspectorRuntime, InspectorTarget,
};

pub mod asciinema;
#[cfg(not(target_arch = "wasm32"))]
pub mod blender;
pub mod ebi_inspection;
#[cfg(not(target_arch = "wasm32"))]
pub mod pdf;
pub mod playback;
#[cfg(not(target_arch = "wasm32"))]
pub mod source_images;
#[cfg(not(target_arch = "wasm32"))]
pub mod web_animation;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReloadKind {
    Blender,
    Web,
    Manim,
}

#[cfg(not(target_arch = "wasm32"))]
pub fn reload_asset(asset: &str, kind: ReloadKind) -> Result<(), String> {
    let source = || shrimply_project_document::project::Asset::from(std::path::Path::new(asset));
    match kind {
        ReloadKind::Blender => {
            let source = source();
            shrimply_blender_core::invalidate_metadata(source.path());
            source
                .mark_dirty()
                .map_err(|e| format!("could not mark Blender source dirty: {e}"))
        }
        ReloadKind::Web => {
            shrimply_browser_core::reload(asset);
            Ok(())
        }
        ReloadKind::Manim => crate::manim_parameters::reload_source(&source()),
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoReset {
    pub values: Vec<(String, Value)>,
    pub fractions: Vec<(&'static str, panko_core::Fraction)>,
    pub commit_name: &'static str,
    pub cancel_stabilization: bool,
    pub paint_palette: bool,
}

impl InspectorController {
    pub fn reset_video(&self, target: &InspectorTarget, reset: &VideoReset) -> Result<(), String> {
        let address = crate::timeline::video_item_address(target)?;
        if reset.commit_name.is_empty() {
            return Err("video reset has no commit name".into());
        }
        if reset.paint_palette {
            return self.reset_paint_palette(target);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let [(path, mode)] = reset.values.as_slice()
            && path == source_images::KRITA_MODE
        {
            return self.set_krita_mode(
                target,
                serde_json::from_value(mode.clone()).map_err(|e| e.to_string())?,
                reset.commit_name,
            );
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let [(path, page)] = reset.values.as_slice()
            && path == pdf::PAGE_PATH
        {
            let page = page
                .as_u64()
                .and_then(|p| u32::try_from(p).ok())
                .ok_or("PDF reset page must be an unsigned integer")?;
            return self.set_pdf_page(target, page, reset.commit_name);
        }
        let mut project = self.project.borrow_mut();
        let item = project
            .video_item(address)
            .ok_or("video item is no longer available")?;
        let mut updated = Cow::Borrowed(item);
        let (mut fractions_changed, mut speed_changed) = (false, false);
        for &(path, value) in &reset.fractions {
            if playback::set_fraction(updated.to_mut(), path, value, None, true)? {
                fractions_changed = true;
                speed_changed |= path == "/playback_speed";
            }
        }
        let mut replacement = None;
        if !reset.values.is_empty() {
            let mut value = crate::present::json(updated.as_ref());
            let mut changed = false;
            for (path, next) in &reset.values {
                changed |=
                    shrimply_editing_api::inspector::replace_field(&mut value, path, next.clone())?;
            }
            if changed {
                if matches!(item.content, VideoItemContent::Paint(_)) {
                    crate::paint::bump_serialized_revision(&mut value)?;
                }
                replacement = Some(value);
            }
        }
        let live_preview = replacement.is_some();
        if let Some(value) = replacement {
            #[cfg(not(target_arch = "wasm32"))]
            if reset.cancel_stabilization {
                shrimply_visual_core::stabilization::cancel(item);
            }
            crate::model::replace_target(&mut project, target, value)?;
        } else if fractions_changed {
            *project
                .video_item_mut(address)
                .expect("validated video item") = updated.into_owned();
        } else {
            return Ok(());
        }
        let duration = speed_changed.then(|| project.duration());
        shrimply_project_document::project::commit_edit(&project, reset.commit_name);
        drop(project);
        self.refresh(ProjectChange {
            duration,
            video: true,
            inspector: true,
            live_preview,
            ..Default::default()
        });
        Ok(())
    }

    pub fn set_video_field(
        &self,
        target: &InspectorTarget,
        path: &str,
        text: &str,
        commit_name: &str,
        commit_immediately: bool,
    ) -> Result<(), String> {
        if let Some(r) = self.set_live_field(target, path, text) {
            return r;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(r) = self
            .set_video_generation_field(target, path, text)
            .or_else(|| self.relink_executable_source(target, path, text))
        {
            return r;
        }
        if let Some(r) = self
            .set_ebi_text(target, path, text, commit_name)
            .or_else(|| self.set_manim_text_field(target, path, text, commit_name))
            .or_else(|| self.set_camera_source_field(target, path, text))
        {
            return r;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if path == "/content/url" {
            let url = shrimply_project_document::BrowserUrl::try_from(text.to_owned())?;
            return self.edit_video_item(target, commit_name, true, |item| {
                match &mut item.content {
                    VideoItemContent::Browser { url: current } => {
                        if current == &url {
                            return Ok(false);
                        }
                        *current = url;
                    }
                    VideoItemContent::WebAnimation(web) => {
                        if web.url.as_ref() == Some(&url) {
                            return Ok(false);
                        }
                        web.url = Some(url);
                        web.scene.clear();
                        item.file = Default::default();
                        item.source_duration = shrimply_project_document::Time::ZERO;
                    }
                    _ => return Err("This clip has no webpage URL".into()),
                }
                Ok(true)
            });
        }
        #[cfg(not(target_arch = "wasm32"))]
        if path == source_images::KRITA_MODE {
            return self.set_krita_mode(
                target,
                crate::present::parse_enum(text, "Krita mode")?,
                commit_name,
            );
        }
        #[cfg(not(target_arch = "wasm32"))]
        if path == pdf::PAGE_PATH {
            let displayed = text
                .parse::<f64>()
                .map_err(|_| format!("invalid PDF page: {text}"))?;
            if !displayed.is_finite() || displayed < 1.0 {
                return Err("PDF page must be a positive integer".into());
            }
            return self.set_pdf_page(
                target,
                displayed.round().min(f64::from(u32::MAX)) as u32 - 1,
                commit_name,
            );
        }
        #[cfg(not(target_arch = "wasm32"))]
        if path == "/stabilization_method" {
            return self.set_video_stabilization_method(target, text);
        }
        if commit_name.is_empty() {
            return Err("video edit has no commit name".into());
        }
        let address = crate::timeline::video_item_address(target)?;
        let mut project = self.project.borrow_mut();
        let finish =
            |project: std::cell::RefMut<'_, shrimply_project_document::project::Project>,
             inspector: bool| {
                if commit_immediately {
                    shrimply_project_document::project::commit_edit(&project, commit_name);
                }
                drop(project);
                self.refresh(ProjectChange {
                    video: true,
                    inspector,
                    ..Default::default()
                });
            };
        if let Some((index, "pixel_aspect")) =
            crate::visual_modifiers::split_modifier_path(path, "")
        {
            let runtime = crate::model::target_runtime(&project, &self.player_state, target);
            let canvas = project.canvas_size;
            let item = project
                .video_item_mut(address)
                .ok_or("video item is no longer available")?;
            if crate::visual_modifiers::set_pixel_aspect(item, canvas, index, runtime, text)? {
                finish(project, true);
            }
            return Ok(());
        }
        let direct = {
            let item = project
                .video_item_mut(address)
                .ok_or("video item is no longer available")?;
            playback::set_field(item, path, text)
                .map(|r| (r, path == "/motion_blur/enabled"))
                .or_else(|| {
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        blender::set_field(item, path, text)
                            .map(|c| (Ok(c), path == blender::SCENE_PATH))
                            .or_else(|| {
                                web_animation::set_field(item, path, text).map(|c| (Ok(c), true))
                            })
                    }
                    #[cfg(target_arch = "wasm32")]
                    None
                })
                .or_else(|| crate::background::set_kind(item, path, text).map(|r| (r, true)))
                .or_else(|| {
                    crate::visual_modifiers::set_visual_modifier_field(item, path, text)
                        .map(|r| (r, commit_immediately))
                })
                .or_else(|| asciinema::set_field(item, path, text).map(|r| (r, true)))
                .or_else(|| crate::generated::set_field(item, path, text).map(|r| (r, true)))
        };
        if let Some((changed, inspector)) = direct {
            if changed? {
                finish(project, inspector);
            }
            return Ok(());
        }
        let mut value = crate::model::target_value(&project, target)
            .ok_or("video item is no longer available")?;
        let current = value
            .pointer_mut(path)
            .ok_or_else(|| format!("video field is no longer available: {path}"))?;
        let replacement = crate::model::parsed_value(current, text)?;
        if *current == replacement {
            return Ok(());
        }
        *current = replacement;
        if project
            .video_item(address)
            .is_some_and(|i| matches!(i.content, VideoItemContent::Paint(_)))
        {
            crate::paint::bump_serialized_revision(&mut value)?;
        }
        crate::model::replace_target(&mut project, target, value)?;
        #[cfg(not(target_arch = "wasm32"))]
        if (path.starts_with("/stabilization_") || path.starts_with("/mesh_flow_"))
            && let Some(item) = project.video_item(address)
            && item.stabilize_video
        {
            shrimply_visual_core::stabilization::request(item);
        }
        finish(project, commit_immediately);
        Ok(())
    }

    pub fn set_video_fraction(
        &self,
        target: &InspectorTarget,
        path: &str,
        value: panko_core::Fraction,
        commit_name: &str,
    ) -> Result<(), String> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(r) = self.set_video_generation_field(target, path, &value.to_string()) {
            return r;
        }
        if let Some(r) = self
            .set_ebi_fraction(target, path, value, commit_name)
            .or_else(|| self.set_manim_fraction(target, path, value, commit_name))
        {
            return r;
        }
        if commit_name.is_empty() {
            return Err("video edit has no commit name".into());
        }
        let address = crate::timeline::video_item_address(target)?;
        let playhead = shrimply_editor_state::player_state::current_time(&self.player_state);
        let mut project = self.project.borrow_mut();
        let keyframe_time = project.keyframe_time(address, playhead);
        let item = project
            .video_item_mut(address)
            .ok_or("video item is no longer available")?;
        if !playback::set_fraction(item, path, value, keyframe_time, false)? {
            return Ok(());
        }
        let duration = (path == "/playback_speed").then(|| project.duration());
        drop(project);
        self.refresh(ProjectChange {
            duration,
            video: true,
            ..Default::default()
        });
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn control_analysis_presentation(
        &self,
        target: &InspectorTarget,
        action: InspectorControlAction,
        servers: &[String],
    ) -> Result<Option<crate::AnalysisControlPresentation>, String> {
        match action {
            InspectorControlAction::ToggleCameraAnalysis => {
                self.camera_analysis_control(target, servers).map(Some)
            }
            InspectorControlAction::ToggleTransparentFillAnalysis { modifier_id } => self
                .transparent_fill_analysis_control(target, modifier_id)
                .map(Some),
            InspectorControlAction::ToggleSam2Analysis {
                modifier_id,
                generation,
                prompt_signature,
                can_analyze,
            } => Ok(Some(crate::visual_modifiers::sam2_analysis_control(
                &shrimply_visual_core::sam2::analysis::AnalysisTarget {
                    address: crate::timeline::video_item_address(target)?.clone(),
                    modifier_id,
                },
                generation,
                prompt_signature,
                can_analyze,
            ))),
            InspectorControlAction::GenerateVideo { .. } => self
                .video_generation_analysis_control(target, true)
                .map(Some),
            InspectorControlAction::CancelVideoGeneration => self
                .video_generation_analysis_control(target, false)
                .map(Some),
            _ => Ok(None),
        }
    }

    pub fn trigger_video_control_action(
        &self,
        target: &InspectorTarget,
        action: InspectorControlAction,
    ) -> Result<(), String> {
        use InspectorControlAction as A;
        #[cfg(not(target_arch = "wasm32"))]
        if matches!(
            action,
            A::GenerateVideo { .. }
                | A::CancelVideoGeneration
                | A::RetryVideoGenerationModels
                | A::SelectVideoGenerationMedia { .. }
                | A::RemoveVideoGenerationMedia { .. }
                | A::MoveVideoGenerationMedia { .. }
        ) {
            return self.video_generation_action(target, action);
        }
        let address = crate::timeline::video_item_address(target)?;
        match action {
            A::AddBinFile | A::CreateEbiBinFile => {
                return Err("Open the Media Bin to use this action".into());
            }
            A::MeasureLoudness { .. } | A::DeleteClipMarker { .. } => {
                unreachable!("handled in activate_control")
            }
            #[cfg(not(target_arch = "wasm32"))]
            A::GenerateVideo { .. }
            | A::CancelVideoGeneration
            | A::RetryVideoGenerationModels
            | A::SelectVideoGenerationMedia { .. }
            | A::RemoveVideoGenerationMedia { .. }
            | A::MoveVideoGenerationMedia { .. } => unreachable!("handled above"),
            #[cfg(target_arch = "wasm32")]
            A::GenerateVideo { .. }
            | A::CancelVideoGeneration
            | A::RetryVideoGenerationModels
            | A::SelectVideoGenerationMedia { .. }
            | A::RemoveVideoGenerationMedia { .. }
            | A::MoveVideoGenerationMedia { .. } => {
                return Err("Generation is unavailable on web".into());
            }
            #[cfg(not(target_arch = "wasm32"))]
            A::RebuildVideoStabilization => {
                let project = self.project.borrow();
                let item = project
                    .video_item(address)
                    .ok_or("video item is no longer available")?;
                if shrimply_visual_core::stabilization::is_generating(item) {
                    shrimply_visual_core::stabilization::cancel(item);
                } else {
                    let pos = shrimply_editor_state::player_state::current_time(&self.player_state);
                    let src = shrimply_project_document::project::video_source_time_at(item, pos)
                        .unwrap_or(item.time_offset);
                    shrimply_visual_core::stabilization::rebuild(item, src);
                }
            }
            A::ClearMaskSource { modifier_id } => self.clear_mask_source(target, modifier_id)?,
            A::ClearObject3dModel { modifier_id } => {
                self.clear_object_3d_model(target, modifier_id)?
            }
            A::ClearScene3dEnvironment => self.clear_scene_3d_environment(target)?,
            A::AddDitheringPaletteColor { modifier_id } => {
                self.add_dithering_palette_color(target, modifier_id)?
            }
            A::RemoveDitheringPaletteColor {
                modifier_id,
                color_id,
            } => self.remove_dithering_palette_color(target, modifier_id, color_id)?,
            A::AddPaintPaletteColor => self.add_paint_palette_color(target)?,
            A::RemovePaintPaletteColor { color_id } => {
                self.remove_paint_palette_color(target, color_id)?
            }
            A::ClearPaintTexture { color_id } => self.clear_paint_texture(target, color_id)?,
            A::RemoveSam2Point {
                modifier_id,
                point_id,
            } => self.remove_sam2_point(target, modifier_id, point_id)?,
            A::RemoveSam2Box {
                modifier_id,
                box_id,
            } => self.remove_sam2_box(target, modifier_id, box_id)?,
            A::RemoveTransparentFillPoint {
                modifier_id,
                point_id,
            } => self.remove_transparent_fill_point(target, modifier_id, point_id)?,
            #[cfg(not(target_arch = "wasm32"))]
            A::ToggleTransparentFillAnalysis { modifier_id } => {
                self.toggle_transparent_fill_analysis(target, modifier_id)?
            }
            A::ToggleLiveRecord { .. }
            | A::ClearLiveRecording
            | A::ResetLiveInput
            | A::PickLiveScreen => {
                self.activate_live_action(target, action)
                    .expect("live action must be handled")?;
            }
            A::SetPuppetServer { .. } => {
                return Err("Choose a capture server in the inspector".into());
            }
            A::SelectPuppet { .. }
            | A::SelectObject3dModel { .. }
            | A::SelectScene3dEnvironment
            | A::SelectPaintTexture { .. } => {
                return Err("File selection requires a native file picker".into());
            }
            A::SetSam2PointLabel { .. }
            | A::SetSam2Model { .. }
            | A::SetSam2Server { .. }
            | A::SetSam2PointPosition { .. } => {
                return Err("SAM2 value must be edited through its control".into());
            }
            A::ToggleSam2Analysis { .. } | A::ToggleCameraAnalysis => {
                return Err("Analysis requires the configured compute server".into());
            }
            #[cfg(target_arch = "wasm32")]
            _ => return Err("This operation requires native media processing".into()),
        }
        Ok(())
    }
}

pub(crate) fn visual_cards(
    project: &shrimply_project_document::project::Project,
    address: &shrimply_project_document::project::ItemAddress,
    item: &VideoItem,
    runtime: InspectorRuntime,
    camera_models: Option<&crate::camera_source::TrackingModels>,
    default_text_font: Option<&shrimply_property_model::FontFamily>,
) -> Vec<InspectorItem> {
    let mut items = Vec::new();
    items.extend(crate::live::video_card(address, item, runtime));
    #[cfg(not(target_arch = "wasm32"))]
    if matches!(item.content, VideoItemContent::Media) && !item.file.as_os_str().is_empty() {
        items.push(stabilization_item(item));
    }
    if let Some(cards) =
        crate::generated::cards(item, project.canvas_size, runtime, default_text_font)
    {
        items.extend(cards);
    }
    match &item.content {
        VideoItemContent::Paint(paint) => {
            items.extend(crate::paint::cards(paint, project.canvas_size, runtime))
        }
        #[cfg(not(target_arch = "wasm32"))]
        VideoItemContent::Pdf(_) => items.push(pdf::card(item)),
        VideoItemContent::Asciinema(ac) => items.push(asciinema::card(ac, runtime)),
        #[cfg(not(target_arch = "wasm32"))]
        VideoItemContent::Browser { url } => items.push(web_animation::page_card(
            "browser",
            "Browser",
            url.as_str(),
            InspectorSection::default(),
        )),
        VideoItemContent::Background(bg) => items.push(crate::background::card(bg, runtime)),
        VideoItemContent::Obj(scene) => items.extend(crate::scene_3d::cards(
            project,
            address,
            scene,
            runtime,
            camera_models,
        )),
        VideoItemContent::Gaussian(scene) => items.extend(crate::gaussian_3d::cards(
            project,
            address,
            scene,
            runtime,
            camera_models,
        )),
        _ => {}
    }
    items.push(compositing_item(
        item,
        runtime,
        item.source_visual_kind() == VisualKind::Raster,
    ));
    items.extend(crate::transform::card(project, address, item, runtime));
    if !matches!(
        item.content,
        VideoItemContent::Obj(_) | VideoItemContent::Gaussian(_)
    ) {
        items.push(playback::motion_blur(item));
    }
    items
}

fn compositing_item(
    item: &VideoItem,
    runtime: InspectorRuntime,
    show_upsampling: bool,
) -> InspectorItem {
    let mut b = crate::present::SectionBuilder::new("", runtime);
    b.add(
        crate::present::layered_bool(
            "/visibility",
            "Visible",
            &item.visibility,
            runtime,
            "visual-bool",
        )
        .timeline_commits("visual-bool-keyframes", "visual-bool-expression"),
    );
    if show_upsampling {
        b.step(
            "/sample_method",
            "Upsampling",
            &item.sample_method,
            "video-upsampling",
            false,
        );
    }
    b.add(
        crate::present::layered_scalar(
            "/compositing/opacity",
            "Opacity",
            &item.compositing.opacity,
            runtime,
            crate::present::int_range(0.0, 100.0, "%"),
            8,
            "visual-compositing-opacity",
        )
        .scale_number_display(100.0),
    )
    .step(
        "/compositing/blend_mode",
        "Blend mode",
        &item.compositing.blend_mode,
        "video-compositing-blend-mode",
        false,
    );
    let card = InspectorItem::new("compositing", "Compositing", b.finish(None)).reset_video_fields(
        [
            (
                "/compositing",
                crate::present::json(&VisualCompositing::default()),
            ),
            (
                "/visibility",
                crate::present::json(&TimelineValue::<TimelineBool>::default()),
            ),
            (
                "/sample_method",
                crate::present::json(&TimelineValue::<
                    shrimply_project_document::project::VideoSampleMethod,
                >::default()),
            ),
        ],
        "reset-video-compositing",
    );
    if item.modifier_output_kind().ok() == Some(VisualKind::Raster) {
        let target = shrimply_project_document::project::VisualAlphaMaskTarget::Compositing;
        crate::alpha_mask::attach(
            card,
            target,
            item.compositing.alpha_mask.as_ref(),
            "/compositing/alpha_mask",
            None,
            crate::alpha_mask::preview_focus(item.id, target, true),
            runtime,
        )
    } else {
        card
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn stabilization_item(item: &VideoItem) -> InspectorItem {
    use shrimply_project_document::project as p;
    use shrimply_visual_core::stabilization as stab;
    let unavailable = item.alpha_mask_video.is_some();
    let method = item.stabilization_method();
    let generating = stab::is_generating(item);
    let status = if unavailable {
        "Unavailable while an alpha-mask stream is selected"
    } else if !item.stabilize_video {
        ""
    } else if generating {
        "Analyzing source motion…"
    } else if stab::has_failed(item) {
        "Analysis failed; use Rebuild to retry"
    } else if stab::is_ready(item) {
        "Using the reusable chunked analysis cache"
    } else {
        "Analysis starts as source-time chunks are viewed"
    };
    let selected = if item.stabilize_video {
        crate::present::enum_text(method)
    } else {
        "off".into()
    };
    let mut section = InspectorSection::default();
    section.add(
        crate::present::choice(
            "/stabilization_method",
            "Method",
            selected,
            &[("off", "Off"), ("l1", "L1"), ("mesh_flow", "MeshFlow")],
            "video-stabilization-method",
        )
        .subtitle(status)
        .sensitive(!unavailable)
        .busy(generating),
    );
    if method != VideoStabilizationMethod::Off {
        section.add(
            InspectorControl::new(
                ControlKind::Number,
                "/stabilization_crop_ratio",
                "Crop ratio",
            )
            .value((f64::from(item.stabilization_crop_ratio) * 100.0).to_string())
            .subtitle("Visible source area after stabilization")
            .number(crate::present::int_range(10.0, 100.0, "%"))
            .store_multiplier(0.01)
            .sensitive(!unavailable)
            .immediate_commit("video-stabilization-crop-ratio"),
        );
    }
    let mut add_num = |path, label, sub, val: f64, spec: NumberSpec, integer: bool, commit| {
        let c = InspectorControl::new(ControlKind::Number, path, label)
            .value(val.to_string())
            .subtitle(sub)
            .number(spec)
            .sensitive(!unavailable)
            .immediate_commit(commit);
        section.add(if integer { c.integer() } else { c });
    };
    if method == VideoStabilizationMethod::L1 {
        let spec = crate::present::num(0.0, 1_000.0, 1.0, 1, "");
        for (path, label, sub, val, commit) in [
            (
                "/stabilization_first_derivative_weight",
                "Static-camera weight",
                "Preference for frames with no camera motion",
                item.stabilization_first_derivative_weight,
                "video-stabilization-first-derivative-weight",
            ),
            (
                "/stabilization_second_derivative_weight",
                "Constant-motion weight",
                "Preference for a steady camera velocity",
                item.stabilization_second_derivative_weight,
                "video-stabilization-second-derivative-weight",
            ),
            (
                "/stabilization_third_derivative_weight",
                "Constant-acceleration weight",
                "Preference for smoothly changing camera motion",
                item.stabilization_third_derivative_weight,
                "video-stabilization-third-derivative-weight",
            ),
        ] {
            add_num(path, label, sub, f64::from(val), spec, false, commit);
        }
    } else if method == VideoStabilizationMethod::MeshFlow {
        for (path, label, sub, val, min, max, commit) in [
            (
                "/mesh_flow_rows",
                "Mesh rows",
                "Number of independently moving cell rows",
                item.mesh_flow_rows,
                2.0,
                32.0,
                "mesh-flow-rows",
            ),
            (
                "/mesh_flow_columns",
                "Mesh columns",
                "Number of independently moving cell columns",
                item.mesh_flow_columns,
                2.0,
                32.0,
                "mesh-flow-columns",
            ),
            (
                "/mesh_flow_smoothing_radius",
                "Smoothing radius",
                "Neighboring frames considered on each side",
                item.mesh_flow_smoothing_radius,
                1.0,
                120.0,
                "mesh-flow-smoothing-radius",
            ),
            (
                "/mesh_flow_iterations",
                "Optimization iterations",
                "Jacobi passes used to minimize the MeshFlow energy",
                item.mesh_flow_iterations,
                1.0,
                500.0,
                "mesh-flow-iterations",
            ),
        ] {
            add_num(
                path,
                label,
                sub,
                f64::from(val),
                crate::present::int_range(min, max, ""),
                true,
                commit,
            );
        }
        section.add(
            crate::present::choice(
                "/mesh_flow_adaptive_weights",
                "Adaptive weights",
                crate::present::enum_text(item.mesh_flow_adaptive_weights),
                &[
                    ("original", "Original"),
                    ("flipped", "Flipped"),
                    ("constant_high", "Constant high"),
                    ("constant_low", "Constant low"),
                ],
                "mesh-flow-adaptive-weights",
            )
            .tooltip("Motion-dependent temporal smoothing model")
            .sensitive(!unavailable),
        );
    }
    if method != VideoStabilizationMethod::Off {
        section.add(
            InspectorControl::new(ControlKind::Action, "", "Stabilization cache")
                .subtitle("Discard and reanalyze the current source-time chunk")
                .value(if generating { "Cancel" } else { "Rebuild" })
                .sensitive(item.stabilize_video && !unavailable)
                .busy(generating)
                .action(InspectorControlAction::RebuildVideoStabilization),
        );
    }
    InspectorItem::new("stabilization", "Stabilization", section).reset(
        BasicInspectorAction::ResetVideo(VideoReset {
            values: vec![
                ("/stabilize_video".into(), Value::Bool(false)),
                (
                    "/stabilization_method".into(),
                    crate::present::json(&VideoStabilizationMethod::default()),
                ),
                (
                    "/stabilization_crop_ratio".into(),
                    Value::from(f64::from(p::default_video_stabilization_crop_ratio())),
                ),
                (
                    "/stabilization_first_derivative_weight".into(),
                    Value::from(f64::from(
                        p::default_video_stabilization_first_derivative_weight(),
                    )),
                ),
                (
                    "/stabilization_second_derivative_weight".into(),
                    Value::from(f64::from(
                        p::default_video_stabilization_second_derivative_weight(),
                    )),
                ),
                (
                    "/stabilization_third_derivative_weight".into(),
                    Value::from(f64::from(
                        p::default_video_stabilization_third_derivative_weight(),
                    )),
                ),
                (
                    "/mesh_flow_rows".into(),
                    Value::from(p::default_mesh_flow_rows()),
                ),
                (
                    "/mesh_flow_columns".into(),
                    Value::from(p::default_mesh_flow_columns()),
                ),
                (
                    "/mesh_flow_smoothing_radius".into(),
                    Value::from(p::default_mesh_flow_smoothing_radius()),
                ),
                (
                    "/mesh_flow_iterations".into(),
                    Value::from(p::default_mesh_flow_iterations()),
                ),
                (
                    "/mesh_flow_adaptive_weights".into(),
                    crate::present::json(&p::MeshFlowAdaptiveWeights::default()),
                ),
            ],
            commit_name: "reset-video-stabilization",
            cancel_stabilization: true,
            ..Default::default()
        }),
    )
}
