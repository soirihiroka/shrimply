use super::*;
use shrimply_project_document::project::{ManimClipSettings, VideoItem};

fn manim_item<'a>(
    project: &'a Project,
    address: &shrimply_editing_api::protocol::ClipAddress,
    action: &str,
) -> Result<(&'a VideoItem, &'a ManimClipSettings), String> {
    let item = project
        .video_item(address)
        .ok_or_else(|| format!("{action} requires a video clip address"))?;
    let VideoItemContent::Manim(manim) = &item.content else {
        return Err("addressed clip is not a Manim clip".into());
    };
    Ok((item, manim))
}

pub(super) async fn get_manim_clip(
    live: &Rc<RefCell<Project>>,
    request: GetManimClipRequest,
    canceled: Arc<AtomicBool>,
) -> Result<Value, String> {
    let address = &request.address;
    let (source, source_revision, scene, input_parameters, parameters, error) = {
        let project = live.borrow();
        let (item, manim) = manim_item(&project, address, "get_manim_clip")?;
        let rev = item.file.snapshot()?.revision();
        (
            item.file.clone(),
            rev,
            manim.scene.clone(),
            manim.parameters.clone(),
            shrimply_editor_state::manim_status::parameters(
                item.id,
                rev,
                &manim.scene,
                &manim.parameters,
            ),
            shrimply_editor_state::manim_status::error(
                item.id,
                rev,
                &manim.scene,
                &manim.parameters,
            ),
        )
    };
    let scenes = discover_manim_scenes(source.clone(), canceled.clone()).await?;
    if canceled.load(Ordering::Acquire) {
        return Err("editing API client canceled Manim inspection".into());
    }
    {
        let project = live.borrow();
        let (item, manim) = manim_item(&project, address, "Manim inspection")?;
        if item.file.snapshot()?.revision() != source_revision
            || manim.scene != scene
            || manim.parameters != input_parameters
        {
            return Err("Manim clip changed while it was being inspected; retry".into());
        }
    }
    let parameters_ready = parameters.is_some();
    let parameters = parameters
        .unwrap_or_default()
        .into_iter()
        .map(serde_json::to_value)
        .collect::<Result<Vec<_>, _>>()
        .map_err(text)?;
    to_json(&ManimClipResponse {
        address: request.address,
        source: source.path().to_string_lossy().into_owned(),
        source_revision,
        scene,
        scenes,
        parameters_ready,
        parameters,
        error,
    })
}

pub(super) async fn set_manim_clip(
    live: &Rc<RefCell<Project>>,
    player: &SharedPlayerState,
    request: SetManimClipRequest,
    canceled: Arc<AtomicBool>,
) -> Result<Value, String> {
    if request.scene.is_none() && request.parameters.is_empty() {
        return Err("set_manim_clip requires a scene or parameter change".into());
    }
    let address = &request.address;
    let (original, source, source_revision, current_scene, definitions) = {
        let project = live.borrow();
        let (item, manim) = manim_item(&project, address, "set_manim_clip")?;
        let rev = item.file.snapshot()?.revision();
        (
            content_revision(&project)?,
            item.file.clone(),
            rev,
            manim.scene.clone(),
            shrimply_editor_state::manim_status::parameters(
                item.id,
                rev,
                &manim.scene,
                &manim.parameters,
            ),
        )
    };
    if let Some(scene) = &request.scene {
        let scenes = discover_manim_scenes(source, canceled.clone()).await?;
        if !scenes.contains(scene) {
            return Err(format!("Manim scene {scene:?} was not found in the source"));
        }
        if scene != &current_scene && !request.parameters.is_empty() {
            return Err(
                "set the Manim scene first, render it, then set its reflected parameters".into(),
            );
        }
    }
    if canceled.load(Ordering::Acquire) {
        return Err("editing API client canceled the Manim edit".into());
    }

    let parameter_values = if request.parameters.is_empty() {
        Vec::new()
    } else {
        let definitions = definitions.ok_or(
            "Manim parameters are not ready; render the current scene with view_frame, then retry",
        )?;
        request
            .parameters
            .iter()
            .map(|(key, value)| {
                let def = definitions
                    .iter()
                    .find(|p| &p.key == key)
                    .ok_or_else(|| format!("Manim parameter {key:?} was not reflected"))?;
                value
                    .as_ref()
                    .map(|v| manim_parameter_value(def, v))
                    .transpose()
                    .map(|v| (key.clone(), v))
            })
            .collect::<Result<Vec<_>, String>>()?
    };

    let mut project = live.borrow().clone();
    if content_revision(&project)? != original {
        return Err("project changed while the Manim edit was being prepared; retry".into());
    }
    let item = project
        .video_item_mut(address)
        .expect("validated Manim clip must still exist in an unchanged project");
    if item.file.snapshot()?.revision() != source_revision {
        return Err("Manim source changed while the edit was being prepared; retry".into());
    }
    let VideoItemContent::Manim(manim) = &mut item.content else {
        unreachable!("validated Manim clip must keep its content kind");
    };
    let mut changed = false;
    if let Some(scene) = request.scene
        && manim.scene != scene
    {
        manim.scene = scene;
        manim.parameters.clear();
        changed = true;
    }
    for (key, value) in parameter_values {
        match value {
            Some(value) if manim.parameters.get(&key) != Some(&value) => {
                manim.parameters.insert(key, value);
                changed = true;
            }
            None if manim.parameters.remove(&key).is_some() => changed = true,
            _ => {}
        }
    }
    if !changed {
        return Err("requested Manim values are already set".into());
    }

    document::commit_edit_saved(&project, "editing API set Manim clip")?;
    *live.borrow_mut() = project;
    player_state::refresh_project(
        player,
        ProjectChange {
            video: true,
            inspector: true,
            ..Default::default()
        },
    );
    single_op_edit_response(
        &live.borrow(),
        player,
        "set_manim_clip",
        shrimply_editing_api::edit::MutationResult {
            changed_item_ids: vec![address.item_id()],
            ..Default::default()
        },
    )
}

pub(super) fn reload_manim_source(
    live: &Rc<RefCell<Project>>,
    request: ReloadManimSourceRequest,
) -> Result<Value, String> {
    let source = {
        let project = live.borrow();
        let (item, _) = manim_item(&project, &request.address, "reload_manim_source")?;
        item.file.clone()
    };
    shrimply_manim_bridge::invalidate_ir_cache(&source)?;
    source.mark_dirty()?;
    to_json(&ReloadManimSourceResponse {
        address: request.address,
        source_revision: source.snapshot()?.revision(),
    })
}

async fn discover_manim_scenes(
    source: Asset,
    canceled: Arc<AtomicBool>,
) -> Result<Vec<String>, String> {
    run_blocking("Manim scene discovery", move || {
        if canceled.load(Ordering::Acquire) {
            Err("editing API client canceled Manim scene discovery".into())
        } else {
            shrimply_manim_bridge::discover_scenes(&source)
        }
    })
    .await
}

fn manim_parameter_value(
    parameter: &ManimParameter,
    value: &ProtocolManimParameterValue,
) -> Result<ManimParameterValue, String> {
    let converted = match value {
        ProtocolManimParameterValue::Integer(v) => ManimParameterValue::Integer(*v),
        ProtocolManimParameterValue::Float(v) => ManimParameterValue::Float(*v),
        ProtocolManimParameterValue::Fraction(v) => ManimParameterValue::Fraction {
            numerator: v.numerator,
            denominator: v.denominator,
        },
        ProtocolManimParameterValue::Color(v) => {
            ManimParameterValue::Color(document::Color::new(v.r, v.g, v.b, u8::MAX))
        }
        ProtocolManimParameterValue::Option(v) => ManimParameterValue::Option(v.clone()),
        ProtocolManimParameterValue::Boolean(v) => ManimParameterValue::Boolean(*v),
        ProtocolManimParameterValue::String(v) => ManimParameterValue::String(v.clone()),
    };
    parameter.validate(converted)
}
