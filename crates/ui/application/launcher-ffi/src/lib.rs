//! Project filters, creation data, and validation shared by native launchers.
use serde::Serialize;
use serde_json::{Value, json};
use shrimply_components_core::project_settings::ProjectSettings;
use shrimply_i18n::text;
use shrimply_math_core::Fraction;
use shrimply_project_document::{Project, project::frame_rate_choices};
use shrimply_project_service::catalog::ProjectSource;
use shrimply_project_types::{
    COMMON_FRAME_RATES, CanvasSize, MAX_CANVAS_DIMENSION, MIN_CANVAS_DIMENSION, PROJECT_PRESETS,
};
use std::borrow::Cow;

pub const LOCAL_SOURCE: &str = "local";

#[derive(Serialize)]
pub struct ProjectFilter<'a> {
    pub url: &'a str,
    pub name: Cow<'a, str>,
    pub icon: &'static str,
}

pub fn project_filters(servers: &[ProjectSource]) -> impl Iterator<Item = ProjectFilter<'_>> {
    [
        ("", "All", "folder-projects-symbolic"),
        (LOCAL_SOURCE, "Local", "computer-symbolic"),
    ]
    .into_iter()
    .map(|(url, name, icon)| ProjectFilter {
        url,
        name: text(name),
        icon,
    })
    .chain(servers.iter().map(|server| ProjectFilter {
        url: &server.url,
        name: Cow::Borrowed(&server.name),
        icon: "network-server-symbolic",
    }))
}

pub fn settings_options() -> Value {
    let defaults = Project::default();
    let initial = ProjectSettings::default();
    let presets = PROJECT_PRESETS
        .iter()
        .enumerate()
        .map(|(index, preset)| {
            let mut settings = initial;
            settings.select_preset(index);
            json!({"label":text(preset.label),"canvas_width":preset.canvas_size.width,
            "canvas_height":preset.canvas_size.height,"fps":preset.fps.to_string(),
            "frame_rate_index":settings.frame_rate})
        })
        .collect::<Vec<_>>();
    let frame_rates = frame_rate_choices(defaults.fps)
        .into_iter()
        .map(|(value, label)| json!({"label":label,"value":value.to_string()}))
        .collect::<Vec<_>>();
    json!({
        "defaults":{"name":text(&defaults.name),"canvas_width":defaults.canvas_size.width,
            "canvas_height":defaults.canvas_size.height,"fps":defaults.fps.to_string(),"tags":defaults.tags,
            "preset_index":initial.preset,"frame_rate_index":initial.frame_rate},
        "min_canvas_dimension":MIN_CANVAS_DIMENSION,"max_canvas_dimension":MAX_CANVAS_DIMENSION,
        "presets":presets,"frame_rates":frame_rates,
    })
}

pub fn project_settings_from_values(
    width: i32,
    height: i32,
    frame_rate_index: i32,
) -> Result<(CanvasSize, Fraction), String> {
    let width = u32::try_from(width).map_err(|_| "Invalid canvas width.")?;
    let height = u32::try_from(height).map_err(|_| "Invalid canvas height.")?;
    let frame_rate_index = usize::try_from(frame_rate_index).map_err(|_| "Invalid frame rate.")?;
    let fps = COMMON_FRAME_RATES
        .get(frame_rate_index)
        .ok_or("Invalid frame rate.")?
        .value;
    Ok((CanvasSize { width, height }, fps))
}

pub fn creation_document(servers: &[String]) -> Value {
    let mut document = settings_options();
    document["locations"] = json!(
        std::iter::once(text("Local").into_owned())
            .chain(servers.iter().cloned())
            .collect::<Vec<_>>()
    );
    document["labels"] = json!({
        "title":text("Create Project"), "location":text("Location"), "name":text("Project Name"),
        "settings":text("Project Settings"), "preset":text("Preset"), "custom":text("Custom"),
        "width":text("Width"), "height":text("Height"), "frame_rate":text("Frame Rate"),
        "create":text("Create"),"cancel":text("Cancel"),
    });
    document
}

#[cfg(target_os = "macos")]
pub mod macos;
