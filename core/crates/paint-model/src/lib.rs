use shrimply_asset::Asset;

use panko::Color;
use panko::Vec2;
use panko_geometry::{Size2D, Transform2D};
use serde::{Deserialize, Serialize};
use shrimply_timeline_value::{
    TimelineBase, TimelineBool, TimelineStepVariant, TimelineValue, TimelineVisitor,
    TimelineVisitorMut, VisitTimelines, impl_visit_timelines, timeline_struct,
};

pub const DEFAULT_STROKE_WIDTH: f32 = 16.0;
pub const DEFAULT_STROKE_WIDTH_SCALE: f32 = 1.0;
pub const DEFAULT_THINNING: f32 = 0.5;
pub const DEFAULT_SMOOTHING: f32 = 0.5;
pub const DEFAULT_STREAMLINE: f32 = 0.5;
pub const DEFAULT_FILL_CLOSURE_TOLERANCE: f32 = 32.0;
pub const DEFAULT_TEXTURE_REPEAT_SCALE: f32 = 1.0;

pub type PaintTransform = Transform2D<TimelineValue<Vec2>, TimelineValue<f32>>;

pub use shrimply_paint_interpolation::{
    PaintDrawing, PaintDrawingKeyframe, PaintFill, PaintPoint, PaintStroke,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PaintItem {
    pub revision: u64,
    pub drawing: TimelineValue<PaintDrawing>,
    #[serde(default = "default_palette")]
    pub palette: Vec<PaintPaletteEntry>,
    pub stroke: PaintStrokeOptions,
    pub fill: PaintFillOptions,
    pub stroke_transform: PaintTransform,
}

impl PaintItem {
    pub fn new(canvas: impl Size2D) -> Self {
        Self {
            revision: 0,
            drawing: TimelineValue::new_const(PaintDrawing::default()),
            palette: default_palette(),
            stroke: PaintStrokeOptions::default(),
            fill: PaintFillOptions::default(),
            stroke_transform: PaintTransform::fill(canvas),
        }
    }
}

impl Default for PaintItem {
    fn default() -> Self {
        Self::new(Vec2::ZERO)
    }
}

impl VisitTimelines for PaintItem {
    fn visit_timelines<'a, V: TimelineVisitor<'a>>(&'a self, v: &mut V) {
        self.drawing.visit_timelines(v);
        self.palette.visit_timelines(v);
        self.stroke.visit_timelines(v);
        self.fill.visit_timelines(v);
        self.stroke_transform.visit_timelines(v);
    }
    fn visit_timelines_mut<'a, V: TimelineVisitorMut<'a>>(&'a mut self, v: &mut V) {
        self.drawing.visit_timelines_mut(v);
        let visit_drawing = |drawing: &'a mut PaintDrawing, v: &mut V| {
            for stroke in &mut drawing.strokes {
                v.visit_id(&mut stroke.id);
            }
            for fill in &mut drawing.fills {
                v.visit_id(&mut fill.id);
            }
        };
        match &mut self.drawing.base {
            TimelineBase::Const(drawing) => visit_drawing(drawing, v),
            TimelineBase::Keyframes(keyframes) => {
                for kf in keyframes {
                    visit_drawing(&mut kf.value, v);
                }
            }
        }
        self.palette.visit_timelines_mut(v);
        self.stroke.visit_timelines_mut(v);
        self.fill.visit_timelines_mut(v);
        self.stroke_transform.visit_timelines_mut(v);
    }
}

impl_visit_timelines!(PaintPaletteEntry, fields: [color, texture]);
impl_visit_timelines!(PaintTextureOptions, fields: [repeat_scale, rotation_degrees]);

timeline_struct! {
    pub struct PaintStrokeOptions => #[derive(Clone, Copy, Debug, PartialEq)] pub struct ResolvedPaintStrokeOptions {
        tl width: f32 = DEFAULT_STROKE_WIDTH,
        tl thinning: f32 = DEFAULT_THINNING,
        tl smoothing: f32 = DEFAULT_SMOOTHING,
        tl streamline: f32 = DEFAULT_STREAMLINE,
        /// A value of zero disables centerline simplification.
        tl simplification_tolerance: f32 = 0.0,
        /// A value of zero disables centerline subdivision.
        tl maximum_subdivision_spacing: f32 = 0.0,
        sub start: PaintStrokeEndOptions => ResolvedPaintStrokeEndOptions = PaintStrokeEndOptions::default(),
        sub end: PaintStrokeEndOptions => ResolvedPaintStrokeEndOptions = PaintStrokeEndOptions::default(),
    }
}

timeline_struct! {
    pub struct PaintFillOptions => #[derive(Clone, Copy, Debug, PartialEq)] pub struct ResolvedPaintFillOptions {
        tl closure_tolerance: f32 = DEFAULT_FILL_CLOSURE_TOLERANCE,
    }
}

fn default_palette() -> Vec<PaintPaletteEntry> {
    [Color::<u8>::BLACK, Color::<u8>::WHITE]
        .into_iter()
        .map(|color| PaintPaletteEntry {
            color: TimelineValue::new_const(color),
            texture: None,
        })
        .collect()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PaintPaletteEntry {
    pub color: TimelineValue<Color<u8>>,
    #[serde(default)]
    pub texture: Option<PaintTextureOptions>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PaintTextureOptions {
    pub image_path: Asset,
    pub repeat_scale: TimelineValue<f32>,
    pub rotation_degrees: TimelineValue<f32>,
}

impl PaintTextureOptions {
    pub fn new(image_path: impl Into<Asset>) -> Self {
        Self {
            image_path: image_path.into(),
            repeat_scale: TimelineValue::new_const(DEFAULT_TEXTURE_REPEAT_SCALE),
            rotation_degrees: TimelineValue::new_const(0.0),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaintTaper {
    #[default]
    None,
    Full,
    Distance,
}

shrimply_timeline_value::timeline_step_type!(
    PaintTaper,
    PaintTaper::None,
    &[
        TimelineStepVariant {
            value: PaintTaper::None,
            key: "none",
            label: "None",
            icon: None,
        },
        TimelineStepVariant {
            value: PaintTaper::Full,
            key: "full",
            label: "Full",
            icon: None,
        },
        TimelineStepVariant {
            value: PaintTaper::Distance,
            key: "distance",
            label: "Distance",
            icon: None,
        },
    ]
);

timeline_struct! {
    pub struct PaintStrokeEndOptions => #[derive(Clone, Copy, Debug, PartialEq)] pub struct ResolvedPaintStrokeEndOptions {
        tl cap: TimelineBool => bool = TimelineBool::True,
        tl taper: PaintTaper = PaintTaper::None,
        tl taper_distance: f32 = DEFAULT_STROKE_WIDTH,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResolvedPaintTextureOptions {
    pub repeat_scale: f32,
    pub rotation_degrees: f32,
}
