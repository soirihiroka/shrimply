use panko::Vec2;
use serde::{Deserialize, Serialize};
#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{
    Color, PointerButton, PointerEvent, PreviewBuilder, PreviewCanvas, PreviewContext,
    PreviewEditSink, PreviewProvider, PreviewResponse, PreviewTarget,
};
use shrimply_property_model::timeline_value::{
    TimelineValue, TimelineVisitor, TimelineVisitorMut, VisitTimelines,
};
use uuid::Uuid;

use super::ModifierModel;
#[cfg(feature = "preview")]
use super::preview::{self, CanvasPromptSurface, PromptPoint};

pub const DEFAULT_MAXIMUM_GAP: u32 = 100;
pub const MAXIMUM_GAP: u32 = 1_000;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TransparentFillPoint {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    pub position: TimelineValue<Vec2>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct TransparentFillModifier {
    pub points: Vec<TransparentFillPoint>,
    pub tolerance: TimelineValue<f32>,
    pub maximum_gap: u32,
    pub analysis_generation: u64,
}

impl Default for TransparentFillModifier {
    fn default() -> Self {
        Self {
            points: Vec::new(),
            tolerance: TimelineValue::new_const(0.1),
            maximum_gap: DEFAULT_MAXIMUM_GAP,
            analysis_generation: 0,
        }
    }
}

impl TransparentFillModifier {
    pub fn prompt_signature(&self) -> u64 {
        super::prompt_hash(&(&self.points, &self.tolerance, self.maximum_gap))
    }
}

impl VisitTimelines for TransparentFillModifier {
    fn visit_timelines<'a, V: TimelineVisitor<'a>>(&'a self, v: &mut V) {
        for point in &self.points {
            point.position.visit_timelines(v);
        }
        self.tolerance.visit_timelines(v);
    }

    fn visit_timelines_mut<'a, V: TimelineVisitorMut<'a>>(&'a mut self, v: &mut V) {
        for point in &mut self.points {
            v.visit_id(&mut point.id);
            point.position.visit_timelines_mut(v);
        }
        self.tolerance.visit_timelines_mut(v);
        self.maximum_gap = self.maximum_gap.min(MAXIMUM_GAP);
    }
}

impl ModifierModel for TransparentFillModifier {
    fn display_name(&self) -> &'static str {
        "Transparent Fill"
    }

    fn keywords(&self) -> &'static [&'static str] {
        &["bucket fill", "flood fill", "transparency", "remove color"]
    }
}

#[cfg(feature = "preview")]
struct TransparentFillPreview {
    target: PreviewTarget,
    snapshot: TransparentFillModifier,
    surface: CanvasPromptSurface,
    points: Vec<PromptPoint<()>>,
    active: Option<Uuid>,
    changed: bool,
}

#[cfg(feature = "preview")]
impl TransparentFillModifier {
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        let surface = CanvasPromptSurface::from_builder(target, builder)?;
        Some(Box::new(TransparentFillPreview {
            target,
            snapshot: self.clone(),
            surface,
            points: PromptPoint::from_items(
                &self.points,
                |p| (p.id, &p.position, ()),
                |pos| builder.resolve(pos),
            ),
            active: None,
            changed: false,
        }))
    }
}

#[cfg(feature = "preview")]
impl PreviewProvider for TransparentFillPreview {
    fn on_draw(&mut self, painter: &PreviewCanvas, _context: &dyn PreviewContext) {
        self.surface.draw_bounds(painter);
        self.surface.draw_points(painter, &self.points, |()| {
            Color::new(0.94, 0.27, 0.27, 1.0)
        });
    }

    fn on_pointer(
        &mut self,
        event: PointerEvent<'_>,
        context: &dyn PreviewContext,
        edits: &mut dyn PreviewEditSink,
    ) -> PreviewResponse {
        let time = edits.keyframe_time();
        match event {
            PointerEvent::Hover(input) => self.surface.hover(
                input.sample.position,
                self.surface
                    .hit_points(input.sample.position, &self.points)
                    .is_some(),
            ),
            PointerEvent::Begin(input) if input.button == PointerButton::Primary => {
                if let Some(id) = self.surface.hit_points(input.sample.position, &self.points) {
                    self.active = Some(id);
                    return PreviewResponse::handled();
                }
                let Some(position) = self.surface.prompt_point(input.sample.position) else {
                    return PreviewResponse::IGNORED;
                };
                let id = Uuid::new_v4();
                preview::target_mut::<TransparentFillModifier>(edits, self.target)
                    .points
                    .push(TransparentFillPoint {
                        id,
                        position: TimelineValue::new_const(position.clamp(Vec2::ZERO, Vec2::ONE)),
                    });
                self.points.push(PromptPoint {
                    id,
                    pos: position,
                    meta: (),
                    editable: true,
                });
                self.changed = true;
                preview::edit_response(true, true)
            }
            PointerEvent::Samples { input, .. } => {
                let Some(id) = self.active else {
                    return PreviewResponse::IGNORED;
                };
                let Some(position) = self.surface.clamped_point(input.sample.position) else {
                    return PreviewResponse::IGNORED;
                };
                let modifier = preview::target_mut::<TransparentFillModifier>(edits, self.target);
                let Some(point) = modifier.points.iter_mut().find(|point| point.id == id) else {
                    return PreviewResponse::IGNORED;
                };
                let changed = preview::set_vec2(&mut point.position, time, position);
                if changed {
                    self.points
                        .iter_mut()
                        .find(|p| p.id == id)
                        .expect("transparent fill preview point is missing")
                        .pos = position;
                    self.changed = true;
                }
                preview::edit_response(changed, false)
            }
            PointerEvent::End(_) if self.active.take().is_some() => {
                preview::edit_response(std::mem::take(&mut self.changed), true)
            }
            PointerEvent::Cancel => {
                if self.changed {
                    let local_time = context.local_time();
                    self.points = PromptPoint::from_items(
                        &self.snapshot.points,
                        |p| (p.id, &p.position, ()),
                        |pos| pos.value_at(local_time),
                    );
                }
                self.active = None;
                preview::cancel(edits, self.target, &self.snapshot, &mut self.changed)
            }
            _ => PreviewResponse::IGNORED,
        }
    }
}
