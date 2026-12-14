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

struct ManimSnapshot {
    source: Asset,
    source_revision: u64,
    scene: String,
    input_parameters: std::collections::BTreeMap<String, ManimParameterValue>,
    parameters: Option<Vec<ManimParameter>>,
    error: Option<String>,
}

fn snapshot_manim(
    project: &Project,
    address: &shrimply_editing_api::protocol::ClipAddress,
    action: &str,
) -> Result<ManimSnapshot, String> {
    let (item, manim) = manim_item(project, address, action)?;
    let rev = item.file.snapshot()?.revision();
    Ok(ManimSnapshot {
        source: item.file.clone(),
        source_revision: rev,
        scene: manim.scene.clone(),
        input_parameters: manim.parameters.clone(),
        parameters: shrimply_editor_state::manim_status::parameters(
            item.id,
            rev,
            &manim.scene,
            &manim.parameters,
        ),
        error: shrimply_editor_state::manim_status::error(
            item.id,
            rev,
            &manim.scene,
            &manim.parameters,
        ),
    })
}

pub(super) async fn get_manim_clip(
    live: &Rc<RefCell<Project>>,
    request: GetManimClipRequest,
    canceled: CancelToken,
) -> Result<Value, String> {
    let address = &request.address;
    let snap = snapshot_manim(&live.borrow(), address, "get_manim_clip")?;
    let source = snap.source.clone();
    let scenes = run_cancellable("Manim scene discovery", &canceled, move || {
        shrimply_manim_bridge::discover_scenes(&source)
    })
    .await?;
    {
        let project = live.borrow();
        let (item, manim) = manim_item(&project, address, "Manim inspection")?;
        if item.file.snapshot()?.revision() != snap.source_revision
            || manim.scene != snap.scene
            || manim.parameters != snap.input_parameters
        {
            return Err("Manim clip changed while it was being inspected; retry".into());
        }
    }
    let parameters_ready = snap.parameters.is_some();
    let parameters = to_json_vec(snap.parameters.unwrap_or_default())?;
    to_json(&ManimClipResponse {
        address: request.address,
        source: snap.source.path().to_string_lossy().into_owned(),
        source_revision: snap.source_revision,
        scene: snap.scene,
        scenes,
        parameters_ready,
        parameters,
        error: snap.error,
    })
}

pub(super) async fn set_manim_clip(
    context: &execute::Context<'_>,
    request: SetManimClipRequest,
    canceled: CancelToken,
) -> Result<Value, String> {
    if request.scene.is_none() && request.parameters.is_empty() {
        return Err("set_manim_clip requires a scene or parameter change".into());
    }
    let project_path = active_project_path();
    let address = &request.address;
    let (original, snap) = {
        let project = context.project.borrow();
        (
            content_revision(&project)?,
            snapshot_manim(&project, address, "set_manim_clip")?,
        )
    };
    if let Some(scene) = &request.scene {
        let source = snap.source.clone();
        let scenes = run_cancellable("Manim scene discovery", &canceled, move || {
            shrimply_manim_bridge::discover_scenes(&source)
        })
        .await?;
        if !scenes.contains(scene) {
            return Err(format!("Manim scene {scene:?} was not found in the source"));
        }
        if scene != &snap.scene && !request.parameters.is_empty() {
            return Err(
                "set the Manim scene first, render it, then set its reflected parameters".into(),
            );
        }
    }
    ensure_project_unchanged(
        context.project,
        &project_path,
        &original,
        &canceled,
        "Manim edit",
    )?;
    let parameter_values = if request.parameters.is_empty() {
        Vec::new()
    } else {
        let definitions = snap.parameters.ok_or(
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

    let mut project = context.project.borrow().clone();
    let item = project
        .video_item_mut(address)
        .expect("validated Manim clip must still exist in an unchanged project");
    if item.file.snapshot()?.revision() != snap.source_revision {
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
    context
        .commit(
            project,
            &original,
            "editing API set Manim clip",
            Some(ProjectChange {
                video: true,
                inspector: true,
                ..Default::default()
            }),
            &canceled,
        )
        .await?;
    single_item_edit_response(
        &context.project.borrow(),
        context.player,
        "set_manim_clip",
        address.item_id(),
    )
}

pub(super) fn reload_manim_source(
    live: &Rc<RefCell<Project>>,
    request: ReloadManimSourceRequest,
) -> Result<Value, String> {
    let source = manim_item(&live.borrow(), &request.address, "reload_manim_source")?
        .0
        .file
        .clone();
    shrimply_manim_bridge::invalidate_ir_cache(&source)?;
    source.mark_dirty()?;
    to_json(&ReloadManimSourceResponse {
        address: request.address,
        source_revision: source.snapshot()?.revision(),
    })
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
