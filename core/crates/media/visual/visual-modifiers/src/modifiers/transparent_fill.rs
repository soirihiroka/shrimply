use panko::Vec2;
use serde::{Deserialize, Serialize};
#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{
    Color, DragProvider, Gesture, PreviewBuilder, PreviewProvider, PreviewTarget,
};
use shrimply_property_model::timeline_value::{
    TimelineValue, TimelineVisitor, TimelineVisitorMut, VisitTimelines,
};
use uuid::Uuid;

use super::ModifierModel;
#[cfg(feature = "preview")]
use super::preview;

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
impl TransparentFillModifier {
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        let (mut overlay, map) = preview::canvas_overlay(target, builder, |position, _, _| {
            Gesture::press(move |m: &mut Self, _| {
                m.points.push(TransparentFillPoint {
                    id: Uuid::new_v4(),
                    position: TimelineValue::new_const(position),
                });
                true
            })
        })?;
        for point in &self.points {
            let id = point.id;
            preview::point_handle(
                &mut overlay,
                map,
                builder,
                &point.position,
                || Color::RED1,
                move |m| Some(&mut m.points.iter_mut().find(|p| p.id == id)?.position),
            );
        }
        Some(Box::new(DragProvider::new(target, overlay)))
    }
}
