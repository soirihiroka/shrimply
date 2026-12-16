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
    Rect, Resizable,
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

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Sam2Box {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    pub min: Vec2,
    pub max: Vec2,
}

impl Sam2Box {
    pub fn new(a: Vec2, b: Vec2) -> Self {
        Self {
            id: Uuid::new_v4(),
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
            let min = box_prompt
                .min
                .min(box_prompt.max)
                .clamp(Vec2::ZERO, Vec2::ONE);
            let max = box_prompt
                .min
                .max(box_prompt.max)
                .clamp(Vec2::ZERO, Vec2::ONE);
            box_prompt.min = min;
            box_prompt.max = max;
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
        let bounds = Rc::new(Cell::new(
            self.box_prompt.map(|b| Rect::from_min_max(b.min, b.max)),
        ));
        let creating = bounds.clone();
        let (mut overlay, map) = preview::canvas_overlay(target, builder, move |origin, input| {
            let bounds = creating.clone();
            let id = Uuid::new_v4();
            Gesture::drag(move |m: &mut Self, _, context, screen| {
                let viewport = context.viewport();
                let point = viewport.screen_point_to_canvas(screen) / viewport.canvas_size;
                if !point.is_finite() {
                    return false;
                }
                let point = point.clamp(Vec2::ZERO, Vec2::ONE);
                let rect = Rect::from_min_max(origin.min(point), origin.max(point));
                m.box_prompt = Some(Sam2Box {
                    id,
                    min: rect.min,
                    max: rect.max,
                });
                bounds.set(Some(rect));
                m.seed_position.get_or_insert(context.timeline_position());
                true
            })
            .on_click(move |m, time| {
                let label = if input.button == PointerButton::Secondary || input.modifiers.ctrl {
                    Sam2PointLabel::Background
                } else {
                    Sam2PointLabel::Foreground
                };
                m.points.push(Sam2Point::new(origin, label));
                m.seed_position.get_or_insert(time);
                true
            })
        })?;
        overlay.accept =
            |button| matches!(button, PointerButton::Primary | PointerButton::Secondary);
        let current = bounds.clone();
        overlay.resizable(
            move || Some(Resizable::new(map, current.get()?).corners()),
            preview::selection_color,
            move |view, handle| {
                let bounds = bounds.clone();
                Gesture::drag(move |m: &mut Self, _, _, screen| {
                    let Some(local) = preview::normalized_point(map, Vec2::ONE, screen) else {
                        return false;
                    };
                    let rect = view.resized(handle, local);
                    let rect = Rect::from_min_max(rect.min.min(rect.max), rect.min.max(rect.max));
                    if bounds.get() == Some(rect) {
                        return false;
                    }
                    let prompt = m.box_prompt.as_mut().expect("captured box");
                    prompt.min = rect.min;
                    prompt.max = rect.max;
                    bounds.set(Some(rect));
                    true
                })
            },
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
