use std::path::Path;

use shrimply_project_document::project::{
    CanvasSize, PaintDrawing, PaintItem, PaintPaletteEntry, PaintStrokeOptions, PaintTaper,
    PaintTextureOptions, PaintTransform, Time, VideoItem, VideoItemContent,
};
use shrimply_property_model::{
    Color,
    timeline_value::{TimelineBase, TimelineValue},
};

use crate::present::{
    PX_INT, UNIT, action_button, json, layered_bool, layered_color, layered_scalar, layered_vec2,
    num,
};
use crate::{
    ControlKind, InspectorControl, InspectorControlAction, InspectorController, InspectorRuntime,
    InspectorSection, InspectorTarget, LayeredState, NumberSpec, VideoCard,
};

pub const DRAWING_PATH: &str = "/content/drawing";
pub const DRAWING_KEYFRAME_COMMIT: &str = "paint-drawing-keyframes";
const PALETTE_PATH: &str = "/content/palette";
const STROKE_PATH: &str = "/content/stroke";
const STROKE_TRANSFORM_PATH: &str = "/content/stroke_transform";

const PX_1: NumberSpec = num(0.0, 1_000_000.0, 1.0, 1, "px");

pub fn cards(
    paint: &PaintItem,
    canvas_size: CanvasSize,
    runtime: InspectorRuntime,
) -> Vec<VideoCard> {
    [
        palette_card(paint, runtime),
        stroke_card(paint, runtime),
        stroke_transform_card(paint, canvas_size, runtime),
    ]
    .into_iter()
    .map(|card| card.preview_facet(shrimply_project_document::project::PAINT_PREVIEW_FACET))
    .collect()
}

fn palette_card(paint: &PaintItem, rt: InspectorRuntime) -> VideoCard {
    let mut section = InspectorSection::default();
    for (index, entry) in paint.palette.iter().enumerate() {
        let mut color_ctrl = layered_color(
            format!("{PALETTE_PATH}/{index}/color"),
            format!("Color {}", index + 1),
            &entry.color,
            rt,
            "paint-palette-color",
        )
        .action(InspectorControlAction::RemovePaintPaletteColor {
            color_id: entry.color.id,
        })
        .action_sensitive(paint.palette.len() > 1)
        .tooltip("Remove color");
        color_ctrl.prefix_icon = "user-trash-symbolic".to_string();
        section.add(color_ctrl);

        let base = format!("{PALETTE_PATH}/{index}/texture");
        let filename = entry
            .texture
            .as_ref()
            .and_then(|t| t.image_path.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("None");
        let choose = if entry.texture.is_some() {
            "Replace"
        } else {
            "Select"
        };
        let select = action_button(
            format!("{base}/select"),
            "Texture",
            if entry.texture.is_some() {
                filename
            } else {
                choose
            },
            "folder-open-symbolic",
            InspectorControlAction::SelectPaintTexture {
                color_id: entry.color.id,
            },
        )
        .components(vec![filename.to_string(), choose.to_string()])
        .tooltip(
            entry
                .texture
                .as_ref()
                .and_then(|t| t.image_path.to_str())
                .unwrap_or_default(),
        );
        section.add(select);

        if let Some(tex) = &entry.texture {
            section.add(layered_scalar(
                format!("{base}/repeat_scale"),
                "Texture scale",
                &tex.repeat_scale,
                rt,
                num(0.01, 1_000_000.0, 0.01, 2, ""),
                9,
                "paint-texture-scale",
            ));
            section.add(layered_scalar(
                format!("{base}/rotation_degrees"),
                "Texture rotation",
                &tex.rotation_degrees,
                rt,
                num(-1_000_000.0, 1_000_000.0, 0.1, 1, "°"),
                9,
                "paint-texture-rotation",
            ));
        }
    }
    section.add(action_button(
        "/content/palette/add",
        "",
        "Add",
        "list-add-symbolic",
        InspectorControlAction::AddPaintPaletteColor,
    ));
    VideoCard::new("paint-palette", "Textures", section)
        .reset(
            PALETTE_PATH,
            json(&PaintItem::default().palette),
            "reset-paint-palette",
        )
        .paint_palette_reset()
}

pub(crate) fn drawing_summary(drawing: &PaintDrawing) -> String {
    shrimply_i18n::text_args(
        "%{strokes} strokes, %{fills} fills",
        &[
            ("strokes", drawing.strokes.len().to_string()),
            ("fills", drawing.fills.len().to_string()),
        ],
    )
}

fn stroke_card(paint: &PaintItem, rt: InspectorRuntime) -> VideoCard {
    let v = &paint.stroke;
    let mut section = InspectorSection::default();
    let drawing = paint.drawing.value_at(rt.local_time.unwrap_or(Time::ZERO));
    section.add(
        InspectorControl::new(ControlKind::LayeredDrawing, DRAWING_PATH, "Drawing")
            .value(drawing_summary(&drawing))
            .layered(DRAWING_PATH, LayeredState::from(&paint.drawing))
            .timeline(
                paint.drawing.id,
                crate::keyframe_graph::speed_graph(&paint.drawing, rt, |_, _| 1.0),
            )
            .live_commit("paint-drawing")
            .timeline_commits(DRAWING_KEYFRAME_COMMIT, "paint-drawing-expression"),
    );
    for (field, label, tl, spec, commit) in [
        ("width", "Width", &v.width, PX_1, "paint-stroke-width"),
        (
            "thinning",
            "Thinning",
            &v.thinning,
            UNIT,
            "paint-stroke-thinning",
        ),
        (
            "smoothing",
            "Smoothing",
            &v.smoothing,
            UNIT,
            "paint-stroke-smoothing",
        ),
        (
            "streamline",
            "Streamline",
            &v.streamline,
            UNIT,
            "paint-stroke-streamline",
        ),
        (
            "simplification_tolerance",
            "Simplify tolerance",
            &v.simplification_tolerance,
            PX_1,
            "paint-stroke-simplification",
        ),
        (
            "maximum_subdivision_spacing",
            "Subdivision spacing",
            &v.maximum_subdivision_spacing,
            PX_1,
            "paint-stroke-subdivision",
        ),
    ] {
        section.add(layered_scalar(
            format!("{STROKE_PATH}/{field}"),
            label,
            tl,
            rt,
            spec,
            9,
            commit,
        ));
    }
    for (field, label, end, cap_c, taper_c, dist_c) in [
        (
            "start",
            "Start",
            &v.start,
            "paint-stroke-start-cap",
            "paint-stroke-start-taper",
            "paint-stroke-start-taper-distance",
        ),
        (
            "end",
            "End",
            &v.end,
            "paint-stroke-end-cap",
            "paint-stroke-end-taper",
            "paint-stroke-end-taper-distance",
        ),
    ] {
        let base = format!("{STROKE_PATH}/{field}");
        section.add(layered_bool(
            format!("{base}/cap"),
            format!("{label} cap"),
            &end.cap,
            rt,
            cap_c,
        ));
        section.add(
            crate::selector::layered_step_selector(
                format!("{base}/taper"),
                format!("{label} taper"),
                &end.taper,
                rt,
            )
            .live_commit(taper_c),
        );
        if end.taper.value_at(rt.local_time.unwrap_or(Time::ZERO)) == PaintTaper::Distance {
            section.add(layered_scalar(
                format!("{base}/taper_distance"),
                format!("{label} taper distance"),
                &end.taper_distance,
                rt,
                PX_1,
                9,
                dist_c,
            ));
        }
    }
    VideoCard::new("paint-strokes", "Strokes", section).reset(
        STROKE_PATH,
        json(&PaintStrokeOptions::default()),
        "reset-paint-strokes",
    )
}

fn stroke_transform_card(
    paint: &PaintItem,
    canvas_size: CanvasSize,
    rt: InspectorRuntime,
) -> VideoCard {
    let v = &paint.stroke_transform;
    let scale_spec = num(0.0, 1_000_000.0, 0.01, 2, "x");
    let mut section = InspectorSection::default();
    for (field, label, tl, spec, lock) in [
        ("position", "Position", &v.position, PX_INT, false),
        ("anchor", "Anchor", &v.anchor, PX_INT, false),
        ("scale", "Scale", &v.scale, scale_spec, true),
    ] {
        section.add(layered_vec2(
            format!("{STROKE_TRANSFORM_PATH}/{field}"),
            label,
            tl,
            rt,
            spec,
            (["X", "Y"], lock),
            "paint-stroke-transform",
        ));
    }
    section.add(layered_scalar(
        format!("{STROKE_TRANSFORM_PATH}/rotation_degrees"),
        "Rotation",
        &v.rotation_degrees,
        rt,
        num(-1_000_000.0, 1_000_000.0, 0.1, 1, "°"),
        9,
        "paint-stroke-transform",
    ));
    VideoCard::new("paint-stroke-transform", "Stroke Transform", section).reset(
        STROKE_TRANSFORM_PATH,
        json(&PaintTransform::fill(canvas_size)),
        "reset-paint-stroke-transform",
    )
}

pub fn is_timeline_path(path: &str) -> bool {
    path == DRAWING_PATH
        || path.starts_with(STROKE_PATH)
        || path.starts_with(STROKE_TRANSFORM_PATH)
        || path.starts_with(PALETTE_PATH)
}

pub(crate) fn color_value<'a>(
    item: &'a VideoItem,
    path: &str,
    timeline_id: uuid::Uuid,
) -> Option<&'a TimelineValue<Color<u8>>> {
    let VideoItemContent::Paint(paint) = &item.content else {
        return None;
    };
    let index = path
        .strip_prefix(PALETTE_PATH)?
        .strip_prefix('/')?
        .strip_suffix("/color")?
        .parse::<usize>()
        .ok()?;
    paint
        .palette
        .get(index)
        .map(|entry| &entry.color)
        .filter(|value| value.id == timeline_id)
}

pub(crate) fn paint_taper_path(path: &str) -> bool {
    matches!(
        path,
        "/content/stroke/start/taper" | "/content/stroke/end/taper"
    )
}

impl InspectorController {
    pub fn reset_paint_palette(&self, target: &InspectorTarget) -> Result<(), String> {
        self.update_paint(target, "reset-paint-palette", |paint| {
            paint.palette = PaintItem::default().palette;
            let last = paint.palette.len() - 1;
            visit_drawings_mut(&mut paint.drawing, |d| {
                for s in &mut d.strokes {
                    s.color_index = s.color_index.min(last);
                }
                for f in &mut d.fills {
                    f.color_index = f.color_index.min(last);
                }
            });
            true
        })
    }

    pub fn add_paint_palette_color(&self, target: &InspectorTarget) -> Result<(), String> {
        self.update_paint(target, "add-paint-palette-color", |paint| {
            paint.palette.push(PaintPaletteEntry {
                color: TimelineValue::new_const(Color::<u8>::WHITE),
                texture: None,
            });
            true
        })
    }

    pub fn remove_paint_palette_color(
        &self,
        target: &InspectorTarget,
        color_id: uuid::Uuid,
    ) -> Result<(), String> {
        self.update_paint(target, "remove-paint-palette-color", move |paint| {
            let Some(index) = paint
                .palette
                .iter()
                .position(|e| e.color.id == color_id)
                .filter(|_| paint.palette.len() > 1)
            else {
                return false;
            };
            paint.palette.remove(index);
            let repl = index.min(paint.palette.len() - 1);
            let remap = |ci: &mut usize| {
                *ci = match (*ci).cmp(&index) {
                    std::cmp::Ordering::Less => *ci,
                    std::cmp::Ordering::Equal => repl,
                    std::cmp::Ordering::Greater => *ci - 1,
                };
            };
            visit_drawings_mut(&mut paint.drawing, |d| {
                for s in &mut d.strokes {
                    remap(&mut s.color_index);
                }
                for f in &mut d.fills {
                    remap(&mut f.color_index);
                }
            });
            true
        })
    }

    pub fn set_paint_texture(
        &self,
        target: &InspectorTarget,
        color_id: uuid::Uuid,
        path: &Path,
    ) -> Result<(), String> {
        let path = path.to_owned();
        self.update_paint(target, "paint-texture-path", move |paint| {
            let Some(tex) = paint
                .palette
                .iter_mut()
                .find(|e| e.color.id == color_id)
                .map(|e| &mut e.texture)
            else {
                return false;
            };
            match tex {
                Some(t) if t.image_path.path() == path => false,
                Some(t) => {
                    t.image_path = path.into();
                    true
                }
                t @ None => {
                    *t = Some(PaintTextureOptions::new(path));
                    true
                }
            }
        })
    }

    pub fn clear_paint_texture(
        &self,
        target: &InspectorTarget,
        color_id: uuid::Uuid,
    ) -> Result<(), String> {
        self.update_paint(target, "paint-texture-clear", move |paint| {
            paint
                .palette
                .iter_mut()
                .find(|e| e.color.id == color_id)
                .is_some_and(|e| e.texture.take().is_some())
        })
    }

    fn update_paint(
        &self,
        target: &InspectorTarget,
        commit: &'static str,
        update: impl FnOnce(&mut PaintItem) -> bool,
    ) -> Result<(), String> {
        let address = crate::timeline::video_item_address(target)?;
        if self.target() != *target {
            return Err("paint inspector target is no longer active".to_string());
        }
        let mut project = self.project.borrow_mut();
        let item = project
            .video_item_mut(address)
            .ok_or_else(|| "paint item is no longer available".to_string())?;
        let VideoItemContent::Paint(paint) = &mut item.content else {
            return Err("video item is not paint".to_string());
        };
        if !update(paint) {
            return Ok(());
        }
        paint.revision = paint
            .revision
            .checked_add(1)
            .ok_or("paint revision overflow")?;
        shrimply_project_document::project::commit_edit(&project, commit);
        drop(project);
        self.refresh_analysis_output();
        Ok(())
    }
}

pub(crate) fn regenerate_drawing_edit_ids(drawing: &mut PaintDrawing) {
    for s in &mut drawing.strokes {
        s.id = uuid::Uuid::new_v4();
    }
    for f in &mut drawing.fills {
        f.id = uuid::Uuid::new_v4();
    }
}

pub(crate) fn bump_serialized_revision(value: &mut serde_json::Value) -> Result<(), String> {
    let Some(rev) = value.pointer_mut("/content/revision") else {
        return Ok(());
    };
    let current = rev.as_u64().ok_or("paint revision is invalid")?;
    *rev = serde_json::Value::from(current.checked_add(1).ok_or("paint revision overflow")?);
    Ok(())
}

fn visit_drawings_mut(
    value: &mut TimelineValue<PaintDrawing>,
    mut visit: impl FnMut(&mut PaintDrawing),
) {
    match &mut value.base {
        TimelineBase::Const(d) => visit(d),
        TimelineBase::Keyframes(ks) => {
            for k in ks {
                visit(&mut k.value);
            }
        }
    }
}
