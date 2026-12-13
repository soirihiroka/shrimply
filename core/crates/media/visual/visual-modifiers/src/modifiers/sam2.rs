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
use shrimply_preview_provider_nori::{
    Color, Cursor, Modifiers, PointerButton, PointerEvent, PreviewBuilder, PreviewCanvas,
    PreviewContext, PreviewEditSink, PreviewProvider, PreviewResponse, PreviewTarget, Rect,
};

#[cfg(feature = "preview")]
use super::preview::{self, CanvasPromptSurface};

#[cfg(feature = "preview")]
const BOX_DRAG_THRESHOLD_SQ: f32 = 16.0;

#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, strum::Display, strum::EnumIter,
)]
#[serde(rename_all = "snake_case")]
pub enum Sam2PointLabel {
    #[default]
    Foreground,
    Background,
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    Eq,
    Hash,
    PartialEq,
    Serialize,
    Deserialize,
    strum::Display,
    strum::EnumIter,
)]
#[serde(rename_all = "snake_case")]
pub enum Sam2Model {
    #[default]
    Tiny,
    Small,
    #[strum(to_string = "Base+")]
    BasePlus,
    Large,
}

impl Sam2Model {
    pub const fn directory_name(self) -> &'static str {
        match self {
            Self::Tiny => "tiny",
            Self::Small => "small",
            Self::BasePlus => "base_plus",
            Self::Large => "large",
        }
    }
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
            let min = box_prompt.min.min(box_prompt.max).clamp(Vec2::ZERO, Vec2::ONE);
            let max = box_prompt.min.max(box_prompt.max).clamp(Vec2::ZERO, Vec2::ONE);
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
struct Sam2Preview {
    target: PreviewTarget,
    snapshot: Sam2Modifier,
    surface: CanvasPromptSurface,
    points: Vec<(Uuid, Vec2, Sam2PointLabel, bool)>,
    box_prompt: Option<Sam2Box>,
    pending: Option<Sam2Pending>,
    active: Option<Sam2Drag>,
    changed: bool,
}

#[derive(Clone, Copy)]
#[cfg(feature = "preview")]
struct Sam2Pending {
    screen: Vec2,
    position: Vec2,
    label: Sam2PointLabel,
}

#[derive(Clone, Copy)]
#[cfg(feature = "preview")]
enum Sam2Drag {
    Point(Uuid),
    BoxCorner { corner: usize, box_prompt: Sam2Box },
}

#[cfg(feature = "preview")]
impl Sam2Modifier {
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        let surface = CanvasPromptSurface::from_builder(target, builder)?;
        Some(Box::new(Sam2Preview {
            target,
            snapshot: self.clone(),
            surface,
            points: self
                .points
                .iter()
                .map(|p| {
                    (
                        p.id,
                        builder.resolve(&p.position),
                        p.label,
                        preview::editable(&p.position),
                    )
                })
                .collect(),
            box_prompt: self.box_prompt,
            pending: None,
            active: None,
            changed: false,
        }))
    }
}

#[cfg(feature = "preview")]
impl Sam2Preview {
    fn box_corners(b: Sam2Box) -> [Vec2; 4] {
        [b.min, Vec2::new(b.max.x, b.min.y), b.max, Vec2::new(b.min.x, b.max.y)]
    }

    fn hit(&self, screen: Vec2) -> Option<Sam2Drag> {
        if let Some((id, ..)) = self
            .points
            .iter()
            .find(|(_, pos, _, editable)| *editable && self.surface.hit_point(screen, *pos))
        {
            return Some(Sam2Drag::Point(*id));
        }
        let box_prompt = self.box_prompt?;
        Self::box_corners(box_prompt)
            .into_iter()
            .enumerate()
            .find(|&(_, pos)| self.surface.hit_point(screen, pos))
            .map(|(corner, _)| Sam2Drag::BoxCorner { corner, box_prompt })
    }

    fn set_box(
        &mut self,
        edits: &mut dyn PreviewEditSink,
        context: &dyn PreviewContext,
        a: Vec2,
        b: Vec2,
    ) -> Sam2Box {
        let box_prompt = Sam2Box::new(a, b);
        let modifier = preview::target_mut::<Sam2Modifier>(edits, self.target);
        modifier.box_prompt = Some(box_prompt);
        modifier
            .seed_position
            .get_or_insert(context.timeline_position());
        self.box_prompt = Some(box_prompt);
        box_prompt
    }
}

#[cfg(feature = "preview")]
impl PreviewProvider for Sam2Preview {
    fn on_draw(&mut self, painter: &PreviewCanvas, _context: &dyn PreviewContext) {
        self.surface.draw_bounds(painter);
        if let Some(box_prompt) = self.box_prompt {
            let color = preview::selection_color();
            let rect = Rect {
                min: box_prompt.min * self.surface.canvas_size,
                max: box_prompt.max * self.surface.canvas_size,
            };
            preview::draw_rect(painter, self.surface.canvas_map, rect, color);
            for point in Self::box_corners(box_prompt) {
                preview::draw_handle(painter, self.surface.to_screen(point), color);
            }
        }
        for (_, point, label, _) in &self.points {
            let color = if *label == Sam2PointLabel::Foreground {
                Color::new(0.21, 0.83, 0.34, 1.0)
            } else {
                Color::new(0.94, 0.27, 0.27, 1.0)
            };
            preview::draw_handle(painter, self.surface.to_screen(*point), color);
        }
    }

    fn on_pointer(
        &mut self,
        event: PointerEvent<'_>,
        context: &dyn PreviewContext,
        edits: &mut dyn PreviewEditSink,
    ) -> PreviewResponse {
        let time = edits.keyframe_time();
        match event {
            PointerEvent::Hover(input) if self.hit(input.sample.position).is_some() => {
                preview::hover_cursor(Cursor::Move)
            }
            PointerEvent::Hover(input)
                if self.surface.prompt_point(input.sample.position).is_some() =>
            {
                preview::hover_cursor(Cursor::Crosshair)
            }
            PointerEvent::Begin(input) => {
                self.active = self.hit(input.sample.position);
                if self.active.is_some() {
                    return PreviewResponse::handled();
                }
                if !matches!(
                    input.button,
                    PointerButton::Primary | PointerButton::Secondary
                ) {
                    return PreviewResponse::IGNORED;
                }
                let Some(position) = self.surface.prompt_point(input.sample.position) else {
                    return PreviewResponse::IGNORED;
                };
                let label = if input.button == PointerButton::Secondary
                    || input.modifiers.contains(Modifiers::CONTROL)
                {
                    Sam2PointLabel::Background
                } else {
                    Sam2PointLabel::Foreground
                };
                self.pending = Some(Sam2Pending {
                    screen: input.sample.position,
                    position,
                    label,
                });
                PreviewResponse::handled()
            }
            PointerEvent::Samples { input, .. } => {
                if let Some(pending) = self.pending {
                    if input.sample.position.distance_squared(pending.screen)
                        < BOX_DRAG_THRESHOLD_SQ
                    {
                        return PreviewResponse::handled();
                    }
                    let Some(position) = self.surface.clamped_point(input.sample.position) else {
                        return PreviewResponse::IGNORED;
                    };
                    self.pending = None;
                    let box_prompt = self.set_box(edits, context, pending.position, position);
                    self.active = Some(Sam2Drag::BoxCorner {
                        corner: 2,
                        box_prompt: Sam2Box {
                            id: box_prompt.id,
                            min: pending.position,
                            max: pending.position,
                        },
                    });
                    self.changed = true;
                    return preview::edit_response(true, false);
                }
                let Some(drag) = self.active else {
                    return PreviewResponse::IGNORED;
                };
                let Some(position) = self.surface.clamped_point(input.sample.position) else {
                    return PreviewResponse::IGNORED;
                };
                let modifier = preview::target_mut::<Sam2Modifier>(edits, self.target);
                let changed = update_sam2(modifier, drag, position, time);
                if changed {
                    match drag {
                        Sam2Drag::Point(id) => {
                            let resolved = modifier
                                .points
                                .iter()
                                .find(|p| p.id == id)
                                .expect("dragged SAM2 point is missing")
                                .position
                                .value_at(context.local_time());
                            self.points
                                .iter_mut()
                                .find(|(stored_id, ..)| *stored_id == id)
                                .expect("dragged SAM2 preview point is missing")
                                .1 = resolved;
                        }
                        Sam2Drag::BoxCorner { .. } => self.box_prompt = modifier.box_prompt,
                    }
                }
                self.changed |= changed;
                preview::edit_response(changed, false)
            }
            PointerEvent::End(input) if self.pending.is_some() => {
                let pending = self.pending.take().expect("checked pending SAM2 prompt");
                if input.sample.position.distance_squared(pending.screen) >= BOX_DRAG_THRESHOLD_SQ {
                    let Some(position) = self.surface.clamped_point(input.sample.position) else {
                        return PreviewResponse::IGNORED;
                    };
                    self.set_box(edits, context, pending.position, position);
                } else {
                    let point = Sam2Point::new(pending.position, pending.label);
                    let id = point.id;
                    let modifier = preview::target_mut::<Sam2Modifier>(edits, self.target);
                    modifier.points.push(point);
                    modifier
                        .seed_position
                        .get_or_insert(context.timeline_position());
                    self.points
                        .push((id, pending.position, pending.label, true));
                }
                preview::edit_response(true, true)
            }
            PointerEvent::End(_) if self.active.take().is_some() => {
                preview::edit_response(std::mem::take(&mut self.changed), true)
            }
            PointerEvent::Cancel => {
                if self.changed {
                    self.points = self
                        .snapshot
                        .points
                        .iter()
                        .map(|p| {
                            (
                                p.id,
                                p.position.value_at(context.local_time()),
                                p.label,
                                preview::editable(&p.position),
                            )
                        })
                        .collect();
                    self.box_prompt = self.snapshot.box_prompt;
                }
                self.pending = None;
                self.active = None;
                preview::cancel(edits, self.target, &self.snapshot, &mut self.changed)
            }
            _ => PreviewResponse::IGNORED,
        }
    }
}

#[cfg(feature = "preview")]
fn update_sam2(modifier: &mut Sam2Modifier, drag: Sam2Drag, position: Vec2, time: Time) -> bool {
    match drag {
        Sam2Drag::Point(id) => modifier
            .points
            .iter_mut()
            .find(|point| point.id == id)
            .is_some_and(|point| preview::set_vec2(&mut point.position, time, position)),
        Sam2Drag::BoxCorner { corner, box_prompt } => {
            let opposite = Sam2Preview::box_corners(box_prompt)[(corner + 2) % 4];
            let next = Sam2Box {
                id: box_prompt.id,
                min: opposite.min(position),
                max: opposite.max(position),
            };
            let changed = modifier
                .box_prompt
                .is_none_or(|current| current.min != next.min || current.max != next.max);
            modifier.box_prompt = Some(next);
            changed
        }
    }
}
