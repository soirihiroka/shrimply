use std::any::Any;
pub mod accuracy;
pub mod canvas;
pub mod controls;
pub mod math;
pub mod performance;
pub mod playback;

pub use controls::{
    BOUNDS_HANDLES, BoundsHandle, CONTROL_LINE_WIDTH, KEYPOINT_HIT_RADIUS, KEYPOINT_RADIUS,
    ROTATION_HANDLE_OFFSET, bounds_handle_cursor, bounds_handle_position, draw_anchor,
    draw_bounds_handles, draw_control_line, draw_control_polyline, draw_control_rect,
    draw_keypoint, draw_keypoints, draw_rotation_handle, hit_bounds_handle, hit_keypoint,
    rotation_handle_segment, selection_color, with_control_outline,
};
pub use ika::gpu::canvas::Canvas as PreviewCanvas;
pub use ika::overlay::drawing::{self, Paint, Stroke};
pub use panko::{Color, LayerBlendMode};
use panko::{Mat3, Vec2};
use panko_geometry::snap::{AxisFeature, AxisTarget};
pub use panko_geometry::snap::{AxisFeatures, AxisGap, AxisSnap, AxisSnapKind, SnapAxis};
pub use panko_geometry::{Rect, ResolvedTransform2D};
use shrimply_timeline_value::{Time, TimelineExpressionValue, TimelineValue};
use uuid::Uuid;

const GUIDE_SNAP_PRIORITY: u8 = 0;
const CANVAS_SNAP_PRIORITY: u8 = 1;
const RECT_SNAP_PRIORITY: u8 = 2;

macro_rules! bitflags_u8 {
    ($name:ident { $($flag:ident = $value:expr),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
        pub struct $name(u8);
        impl $name {
            $(pub const $flag: Self = Self($value);)+
            pub const fn contains(self, other: Self) -> bool { self.0 & other.0 == other.0 }
        }
        impl std::ops::BitOr for $name {
            type Output = Self;
            fn bitor(self, rhs: Self) -> Self { Self(self.0 | rhs.0) }
        }
        impl std::ops::BitOrAssign for $name {
            fn bitor_assign(&mut self, rhs: Self) { self.0 |= rhs.0; }
        }
    };
}

macro_rules! str_key {
    ($name:ident, $label:literal) => {
        #[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
        pub struct $name(&'static str);
        impl $name {
            pub const fn new(key: &'static str) -> Self {
                assert!(!key.is_empty(), concat!($label, " cannot be empty"));
                Self(key)
            }
            pub const fn as_str(self) -> &'static str {
                self.0
            }
        }
    };
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PointerTool {
    #[default]
    Mouse,
    Pen,
    Eraser,
    Touch,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PointerButton {
    #[default]
    Primary,
    Middle,
    Secondary,
    Other(u32),
}

bitflags_u8!(Modifiers {
    NONE = 0,
    SHIFT = 1 << 0,
    CONTROL = 1 << 1,
    ALT = 1 << 2,
    META = 1 << 3,
});

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointerSample {
    pub position: Vec2,
    pub pressure: Option<f32>,
    pub tilt: Option<Vec2>,
    pub time_millis: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointerInput {
    pub sample: PointerSample,
    pub tool: PointerTool,
    pub button: PointerButton,
    pub modifiers: Modifiers,
    pub click_count: u32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Cursor {
    #[default]
    Default,
    Pointer,
    Crosshair,
    Move,
    Grab,
    Grabbing,
    Text,
    ResizeHorizontal,
    ResizeVertical,
    ResizeDiagonalDown,
    ResizeDiagonalUp,
    Hidden,
}

str_key!(PreviewFacetKey, "preview facet key");
str_key!(PreviewExtensionKey, "preview extension key");

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct PreviewTarget {
    owner_id: Uuid,
    facet: PreviewFacetKey,
}

impl PreviewTarget {
    pub const fn new(owner_id: Uuid, facet: PreviewFacetKey) -> Self {
        Self { owner_id, facet }
    }

    pub const fn owner_id(self) -> Uuid {
        self.owner_id
    }

    pub const fn facet(self) -> PreviewFacetKey {
        self.facet
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreviewViewport {
    pub canvas_size: Vec2,
    pub content_rect: Rect,
    pub surface_rect: Rect,
    pub canvas_to_screen: Mat3,
}

impl PreviewViewport {
    pub fn new(canvas_size: Vec2, content_rect: Rect) -> Self {
        assert!(canvas_size.min_element() > 0.0, "preview canvas is empty");
        assert!(
            content_rect.size().min_element() > 0.0,
            "preview viewport is empty"
        );
        Self {
            canvas_size,
            content_rect,
            surface_rect: content_rect,
            canvas_to_screen: Mat3::from_scale_angle_translation(
                content_rect.size() / canvas_size,
                0.0,
                content_rect.min,
            ),
        }
    }

    pub const fn with_surface_rect(mut self, surface_rect: Rect) -> Self {
        self.surface_rect = surface_rect;
        self
    }

    pub fn canvas_point_to_screen(self, point: Vec2) -> Vec2 {
        self.content_rect.min + point * (self.content_rect.size() / self.canvas_size)
    }

    pub fn screen_point_to_canvas(self, point: Vec2) -> Vec2 {
        (point - self.content_rect.min) * (self.canvas_size / self.content_rect.size())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreviewItemGeometry {
    pub source_size: Vec2,
    pub bounds: Rect,
    pub decoration_size: Vec2,
    pub anchor_offset: Vec2,
    pub transform: ResolvedTransform2D,
    pub local_to_canvas: Mat3,
}

#[derive(Clone)]
pub struct SnapScene {
    radius_px: f32,
    radius_canvas: f32,
    canvas_size: Vec2,
    points: Vec<Vec2>,
    x_targets: Vec<AxisTarget>,
    y_targets: Vec<AxisTarget>,
    rects: Vec<Rect>,
}

#[derive(Clone, Copy)]
pub enum SnapTarget2d {
    Point(Vec2),
    VerticalLine(f32),
    HorizontalLine(f32),
    Rect(Rect),
}

pub trait SnapProvider2d {
    fn provide_snap_targets(&self, builder: &impl PreviewBuilder, targets: &mut Vec<SnapTarget2d>);
}

#[derive(Clone, Copy, Default)]
pub struct SnapResult {
    pub delta: Vec2,
    pub x: Option<AxisSnap>,
    pub y: Option<AxisSnap>,
}

impl SnapResult {
    fn from_axes(x: Option<AxisSnap>, y: Option<AxisSnap>) -> Self {
        Self {
            delta: Vec2::new(x.map_or(0.0, |s| s.delta), y.map_or(0.0, |s| s.delta)),
            x,
            y,
        }
    }

    fn priority(self) -> u8 {
        self.x
            .into_iter()
            .chain(self.y)
            .map(|a| a.priority)
            .min()
            .unwrap_or(u8::MAX)
    }
}

impl SnapScene {
    pub fn new(viewport: PreviewViewport, radius_px: f32) -> Self {
        let ppu = (viewport.content_rect.width() / viewport.canvas_size.x)
            .abs()
            .max(f32::EPSILON);
        let radius_px = radius_px.max(0.0);
        let canvas = |extent: f32| {
            [0.0, extent * 0.5, extent]
                .map(|value| AxisTarget {
                    value,
                    priority: CANVAS_SNAP_PRIORITY,
                })
                .to_vec()
        };
        Self {
            radius_px,
            radius_canvas: radius_px / ppu,
            canvas_size: viewport.canvas_size,
            points: Vec::new(),
            x_targets: canvas(viewport.canvas_size.x),
            y_targets: canvas(viewport.canvas_size.y),
            rects: Vec::new(),
        }
    }

    pub fn add_guides(&mut self, vertical: &[f32], horizontal: &[f32]) {
        for (targets, guides) in [
            (&mut self.x_targets, vertical),
            (&mut self.y_targets, horizontal),
        ] {
            targets.extend(
                guides
                    .iter()
                    .copied()
                    .filter(|v| v.is_finite())
                    .map(|value| AxisTarget {
                        value,
                        priority: GUIDE_SNAP_PRIORITY,
                    }),
            );
            targets.sort_by_key(|t| t.priority);
        }
    }

    pub fn add_provider_with(
        &mut self,
        provider: &impl SnapProvider2d,
        builder: &impl PreviewBuilder,
        targets: &mut Vec<SnapTarget2d>,
    ) {
        targets.clear();
        provider.provide_snap_targets(builder, targets);
        for &target in targets.iter() {
            match target {
                SnapTarget2d::Point(p) if p.is_finite() => self.points.push(p),
                SnapTarget2d::VerticalLine(value) if value.is_finite() => {
                    self.x_targets.push(AxisTarget {
                        value,
                        priority: RECT_SNAP_PRIORITY,
                    });
                }
                SnapTarget2d::HorizontalLine(value) if value.is_finite() => {
                    self.y_targets.push(AxisTarget {
                        value,
                        priority: RECT_SNAP_PRIORITY,
                    });
                }
                SnapTarget2d::Rect(r)
                    if r.min.is_finite() && r.max.is_finite() && r.min.cmple(r.max).all() =>
                {
                    self.rects.push(r);
                }
                _ => {}
            }
        }
    }

    pub fn snap_point_to_geometry(&self, point: Vec2, geometry: PreviewItemGeometry) -> SnapResult {
        let (ex, ey) =
            panko_geometry::snap::transformed_rect_lines(geometry.local_to_canvas, geometry.bounds);
        let x = nearest_axis(
            point.x,
            &self.x_targets,
            &self.rects,
            SnapAxis::X,
            ex,
            self.radius_canvas,
        );
        let y = nearest_axis(
            point.y,
            &self.y_targets,
            &self.rects,
            SnapAxis::Y,
            ey,
            self.radius_canvas,
        );
        let mut nearest = (x.is_some() || y.is_some()).then(|| SnapResult::from_axes(x, y));
        for &target in &self.points {
            let delta = target - point;
            let dist = delta.length();
            if dist > self.radius_canvas {
                continue;
            }
            let cand = SnapResult {
                delta,
                x: Some(axis_snap(
                    point.x,
                    AxisTarget {
                        value: target.x,
                        priority: RECT_SNAP_PRIORITY,
                    },
                )),
                y: Some(axis_snap(
                    point.y,
                    AxisTarget {
                        value: target.y,
                        priority: RECT_SNAP_PRIORITY,
                    },
                )),
            };
            if nearest.is_none_or(|cur| {
                let cd = cur.delta.length();
                dist < cd || (dist == cd && cand.priority() < cur.priority())
            }) {
                nearest = Some(cand);
            }
        }
        nearest.unwrap_or_default()
    }

    pub fn snap_geometry(&self, transform: Mat3, bounds: Rect) -> SnapResult {
        self.snap_rect_with_features(
            panko_geometry::snap::transformed_rect(transform, bounds),
            AxisFeatures::ALL,
            AxisFeatures::ALL,
        )
    }

    pub fn snap_rect_with_features(
        &self,
        rect: Rect,
        x_f: AxisFeatures,
        y_f: AxisFeatures,
    ) -> SnapResult {
        let axis = |targets, a, features| {
            panko_geometry::snap::nearest_rect_axis_snap(
                rect,
                &self.rects,
                targets,
                self.canvas_size,
                a,
                features,
                self.radius_canvas,
            )
        };
        SnapResult::from_axes(
            axis(&self.x_targets, SnapAxis::X, x_f),
            axis(&self.y_targets, SnapAxis::Y, y_f),
        )
    }

    pub fn snap_angle(&self, angle_degrees: f32, radius_px: f32, step_degrees: f32) -> Option<f32> {
        (radius_px > f32::EPSILON).then(|| {
            panko_geometry::snap::nearest_angle_degrees(
                angle_degrees,
                step_degrees,
                (self.radius_px / radius_px).to_degrees(),
            )
        })?
    }
}

fn nearest_axis(
    source: f32,
    targets: &[AxisTarget],
    rects: &[Rect],
    axis: SnapAxis,
    extra: [f32; 3],
    radius: f32,
) -> Option<AxisSnap> {
    let mut best: Option<AxisSnap> = None;
    let mut check = |target: AxisTarget| {
        let d = (target.value - source).abs();
        if d <= radius
            && best.is_none_or(|cur| {
                let cd = cur.delta.abs();
                d < cd || (d == cd && target.priority < cur.priority)
            })
        {
            best = Some(axis_snap(source, target));
        }
    };
    for &t in targets {
        check(t);
    }
    for r in rects {
        let (min, max) = match axis {
            SnapAxis::X => (r.min.x, r.max.x),
            SnapAxis::Y => (r.min.y, r.max.y),
        };
        for value in [min, (min + max) * 0.5, max] {
            check(AxisTarget {
                value,
                priority: RECT_SNAP_PRIORITY,
            });
        }
    }
    for value in extra {
        check(AxisTarget {
            value,
            priority: RECT_SNAP_PRIORITY,
        });
    }
    best
}

fn axis_snap(source: f32, target: AxisTarget) -> AxisSnap {
    AxisSnap {
        delta: target.value - source,
        source,
        target: target.value,
        feature: AxisFeature::Center,
        kind: AxisSnapKind::Align,
        priority: target.priority,
    }
}

impl SnapProvider2d for PreviewItemGeometry {
    fn provide_snap_targets(
        &self,
        _builder: &impl PreviewBuilder,
        targets: &mut Vec<SnapTarget2d>,
    ) {
        targets.push(SnapTarget2d::Rect(panko_geometry::snap::transformed_rect(
            self.local_to_canvas,
            self.bounds,
        )));
    }
}

pub trait PreviewContext {
    fn timeline_position(&self) -> Time;
    fn local_time(&self) -> Time;
    fn viewport(&self) -> PreviewViewport;
    fn target_geometry(&self, target: PreviewTarget) -> Option<PreviewItemGeometry>;
    fn source_bounds(&self, item_id: Uuid) -> Option<Rect>;
    fn item_geometry(&self, item_id: Uuid) -> Option<PreviewItemGeometry>;
    fn snapping(&self) -> Option<&SnapScene> {
        None
    }
    fn extension(&self, _target: PreviewTarget, _key: PreviewExtensionKey) -> Option<&dyn Any> {
        None
    }
}

pub trait PreviewBuilder: PreviewContext {
    fn resolve<T: TimelineExpressionValue>(&self, value: &TimelineValue<T>) -> T;
    fn resolve_at<T: TimelineExpressionValue>(&self, value: &TimelineValue<T>, time: Time) -> T;
}

pub trait PreviewEditSink {
    fn keyframe_time(&self) -> Time;
    fn target_mut(&mut self, target: PreviewTarget) -> &mut dyn Any;
    fn updated_geometry(&self, _target: PreviewTarget) -> Option<PreviewItemGeometry> {
        None
    }
    fn extension_mut(
        &mut self,
        _target: PreviewTarget,
        _key: PreviewExtensionKey,
    ) -> Option<&mut dyn Any> {
        None
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Key {
    Character(char),
    Backspace,
    Delete,
    Escape,
    Enter,
    Space,
    Tab,
    Control,
    Shift,
    Alt,
    #[default]
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum KeyState {
    #[default]
    Pressed,
    Released,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct KeyboardEvent {
    pub key: Key,
    pub state: KeyState,
    pub repeat: bool,
    pub modifiers: Modifiers,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PointerEvent<'a> {
    Hover(PointerInput),
    Leave,
    Scroll {
        input: PointerInput,
        delta: Vec2,
    },
    Begin(PointerInput),
    Samples {
        input: PointerInput,
        samples: &'a [PointerSample],
    },
    End(PointerInput),
    Cancel,
}

bitflags_u8!(PreviewRefresh {
    NONE = 0,
    PREVIEW = 1 << 0,
    INSPECTOR = 1 << 1,
    TIMELINE = 1 << 2,
    ALL = (1 << 0) | (1 << 1) | (1 << 2),
});

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PreviewEditOutcome {
    kind: PreviewEditKind,
    pub refresh: PreviewRefresh,
}

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
enum PreviewEditKind {
    #[default]
    None,
    Live,
    Cancel,
    Commit,
}

impl PreviewEditOutcome {
    pub const UNCHANGED: Self = Self {
        kind: PreviewEditKind::None,
        refresh: PreviewRefresh::NONE,
    };

    pub const fn live(refresh: PreviewRefresh) -> Self {
        Self {
            kind: PreviewEditKind::Live,
            refresh,
        }
    }

    pub const fn committed(refresh: PreviewRefresh) -> Self {
        Self {
            kind: PreviewEditKind::Commit,
            refresh,
        }
    }

    pub const fn changed(self) -> bool {
        !matches!(self.kind, PreviewEditKind::None)
    }
    pub const fn commits(self) -> bool {
        matches!(self.kind, PreviewEditKind::Commit)
    }
    pub const fn is_live(self) -> bool {
        matches!(self.kind, PreviewEditKind::Live)
    }

    pub const fn canceled(mut self) -> Self {
        if self.changed() {
            self.kind = PreviewEditKind::Cancel;
        }
        self
    }

    pub fn merge(&mut self, other: Self) {
        self.kind = self.kind.max(other.kind);
        self.refresh |= other.refresh;
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CursorUpdate {
    #[default]
    Keep,
    Set(Cursor),
    Clear,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PreviewResponse {
    pub handled: bool,
    pub redraw: bool,
    pub cursor: CursorUpdate,
    pub edit: PreviewEditOutcome,
}

impl PreviewResponse {
    pub const IGNORED: Self = Self {
        handled: false,
        redraw: false,
        cursor: CursorUpdate::Keep,
        edit: PreviewEditOutcome::UNCHANGED,
    };

    pub fn merge(&mut self, other: Self) {
        self.handled |= other.handled;
        self.redraw |= other.redraw;
        self.edit.merge(other.edit);
        if other.cursor != CursorUpdate::Keep {
            self.cursor = other.cursor;
        }
    }

    pub const fn handled() -> Self {
        Self {
            handled: true,
            ..Self::IGNORED
        }
    }

    pub const fn edited(edit: PreviewEditOutcome) -> Self {
        Self {
            handled: true,
            redraw: true,
            edit,
            ..Self::IGNORED
        }
    }

    pub const fn redraw(mut self) -> Self {
        self.redraw = true;
        self
    }
}

pub trait PreviewProvider {
    fn on_pointer(
        &mut self,
        event: PointerEvent<'_>,
        context: &dyn PreviewContext,
        edits: &mut dyn PreviewEditSink,
    ) -> PreviewResponse;

    fn on_keyboard(
        &mut self,
        _event: KeyboardEvent,
        _context: &dyn PreviewContext,
        _edits: &mut dyn PreviewEditSink,
    ) -> PreviewResponse {
        PreviewResponse::IGNORED
    }

    fn on_cancel(
        &mut self,
        context: &dyn PreviewContext,
        edits: &mut dyn PreviewEditSink,
    ) -> PreviewResponse {
        self.on_pointer(PointerEvent::Cancel, context, edits)
    }

    fn on_draw(&mut self, canvas: &PreviewCanvas, context: &dyn PreviewContext);
    fn on_project_committed(&mut self, _revision: u64) {}
    fn on_base_frame_presented(&mut self, _revision: u64) {}
    fn keeps_frame_until_base(&self) -> bool {
        false
    }
    fn base_frame_exclusion(&self) -> Option<Uuid> {
        None
    }
}
