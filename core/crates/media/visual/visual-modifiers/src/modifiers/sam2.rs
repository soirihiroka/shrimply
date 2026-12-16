use panko::Vec2;
use serde::{Deserialize, Serialize};
use shrimply_property_model::{
    Time,
    timeline_value::{
        TimelineValue, TimelineVisitor, TimelineVisitorMut, VisitTimelines,
        deserialize_timeline_value,
    },
};
use uuid::Uuid;

use super::ModifierModel;
#[cfg(feature = "preview")]
use super::preview;
#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{
    Color, DragProvider, Gesture, PointerButton, PreviewBuilder, PreviewProvider, PreviewTarget,
    Rect, Resizable, math::inverse_point,
};

#[shrimply_property_model::model_enum(display)]
pub enum Sam2PointLabel {
    #[default]
    Foreground,
    Background,
}

#[shrimply_property_model::model_enum(hash, display)]
pub enum Sam2Model {
    #[default]
    Tiny,
    Small,
    #[strum(to_string = "Base+")]
    BasePlus,
    Large,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sam2Point {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    #[serde(deserialize_with = "deserialize_timeline_value")]
    pub position: TimelineValue<Vec2>,
    #[serde(default)]
    pub label: Sam2PointLabel,
}

impl Sam2Point {
    pub fn new(position: Vec2, label: Sam2PointLabel) -> Self {
        Self {
            id: Uuid::new_v4(),
            position: TimelineValue::new_const(position.clamp(Vec2::ZERO, Vec2::ONE)),
            label,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sam2Box {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    pub min: Vec2,
    pub max: Vec2,
}

impl Sam2Box {
    fn from_corners(id: Uuid, a: Vec2, b: Vec2) -> Self {
        Self {
            id,
            min: a.min(b).clamp(Vec2::ZERO, Vec2::ONE),
            max: a.max(b).clamp(Vec2::ZERO, Vec2::ONE),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Sam2Modifier {
    pub model: Sam2Model,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    pub seed_position: Option<Time>,
    pub points: Vec<Sam2Point>,
    pub box_prompt: Option<Sam2Box>,
    pub analysis_generation: u64,
    pub threshold: TimelineValue<f32>,
    pub softness: TimelineValue<f32>,
    pub invert: bool,
}

impl Default for Sam2Modifier {
    fn default() -> Self {
        Self {
            model: Sam2Model::default(),
            server: None,
            seed_position: None,
            points: Vec::new(),
            box_prompt: None,
            analysis_generation: 0,
            threshold: TimelineValue::new_const(0.0),
            softness: TimelineValue::new_const(0.0),
            invert: false,
        }
    }
}

impl Sam2Modifier {
    pub fn prompt_signature(&self) -> u64 {
        super::prompt_hash(&(
            self.model,
            self.seed_position,
            &self.points,
            self.box_prompt,
        ))
    }
}

impl VisitTimelines for Sam2Modifier {
    fn visit_timelines<'a, V: TimelineVisitor<'a>>(&'a self, v: &mut V) {
        for point in &self.points {
            point.position.visit_timelines(v);
        }
        self.threshold.visit_timelines(v);
        self.softness.visit_timelines(v);
    }

    fn visit_timelines_mut<'a, V: TimelineVisitorMut<'a>>(&'a mut self, v: &mut V) {
        for point in &mut self.points {
            v.visit_id(&mut point.id);
            point.position.visit_timelines_mut(v);
        }
        self.threshold.visit_timelines_mut(v);
        self.softness.visit_timelines_mut(v);
        if let Some(box_prompt) = &mut self.box_prompt {
            v.visit_id(&mut box_prompt.id);
            *box_prompt = Sam2Box::from_corners(box_prompt.id, box_prompt.min, box_prompt.max);
        }
    }
}

impl ModifierModel for Sam2Modifier {
    fn display_name(&self) -> &'static str {
        "Segment Anything 2"
    }

    fn keywords(&self) -> &'static [&'static str] {
        &[
            "SAM2",
            "SAM 2",
            "AI mask",
            "segmentation",
            "object selection",
        ]
    }
}

#[cfg(feature = "preview")]
impl Sam2Modifier {
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        use std::{cell::Cell, rc::Rc};
        let current = Rc::new(Cell::new(self.box_prompt));
        let prompt = current.clone();
        let resize = move |view: Resizable, handle, id: Uuid| {
            let prompt = prompt.clone();
            Gesture::drag(move |m: &mut Self, _, context, screen| {
                let Some(local) = inverse_point(view.map, screen) else {
                    return false;
                };
                let rect = view.resized(handle, local);
                let next = Sam2Box::from_corners(id, rect.min, rect.max);
                if m.box_prompt == Some(next) {
                    return false;
                }
                if m.box_prompt.is_none_or(|b| b.id != id) {
                    m.seed_position.get_or_insert(context.timeline_position());
                }
                m.box_prompt = Some(next);
                prompt.set(m.box_prompt);
                true
            })
        };
        let create = resize.clone();
        let (mut overlay, map) =
            preview::canvas_overlay(target, builder, move |origin, input, map| {
                let view = Resizable::new(map, Rect::from_min_max(origin, origin));
                create(view, preview::Handle::BottomRight, Uuid::new_v4()).on_click(
                    move |m, time| {
                        let label =
                            if input.button == PointerButton::Secondary || input.modifiers.ctrl {
                                Sam2PointLabel::Background
                            } else {
                                Sam2PointLabel::Foreground
                            };
                        m.points.push(Sam2Point::new(origin, label));
                        m.seed_position.get_or_insert(time);
                        true
                    },
                )
            })?;
        overlay.accept =
            |button| matches!(button, PointerButton::Primary | PointerButton::Secondary);
        let draw = current.clone();
        overlay.resizable(
            move || {
                let b = draw.get()?;
                Some(Resizable::new(map, Rect::from_min_max(b.min, b.max)).corners())
            },
            preview::selection_color,
            move |view, handle| resize(view, handle, current.get().expect("hit box").id),
        );
        for point in &self.points {
            let id = point.id;
            let color = match point.label {
                Sam2PointLabel::Foreground => Color::GREEN3,
                Sam2PointLabel::Background => Color::RED1,
            };
            preview::point_handle(
                &mut overlay,
                map,
                builder,
                &point.position,
                move || color,
                move |m| Some(&mut m.points.iter_mut().find(|p| p.id == id)?.position),
            );
        }
        Some(Box::new(DragProvider::new(target, overlay)))
    }
}
