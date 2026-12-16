use panko::{Quat, Vec2, Vec3};
use shrimply_3d_control_core::{
    Axis, CameraDrag, Control, ControlInput, DragOptions, Edit, Handle, Plane, ResolvedTransform3D,
};
use shrimply_preview_provider_nori::drawing;
use shrimply_preview_provider_nori::{
    Color, Cursor, CursorUpdate, Modifiers, Paint, PointerButton, PointerDrag, PointerInput,
    PreviewBuilder, PreviewCanvas, PreviewContext, PreviewEditSink, PreviewProvider, PreviewTarget,
    PreviewViewport, Stroke, selection_color,
};
use shrimply_visual_modifiers::{
    MODIFIER_PREVIEW_FACET, ModifierEffect,
    scene_3d::{Scene3dModifierEffect, Spatial},
};

use super::super::{VisualItem, VisualSource};
use super::{DragPreview, DragProvider, set_value, target_mut};

const POSITION_RADIUS: f32 = 7.0;
const ARROW_LENGTH: f32 = 48.0;
const ROTATION_RADIUS: f32 = 55.0;
const SCALE_RADIUS: f32 = 68.0;
const HIT_WIDTH: f32 = 8.0;
const LINE_WIDTH: f32 = 2.5;
const SHADOW_WIDTH: f32 = 5.0;
const WORLD_MARGIN: f32 = 48.0;
const WORLD_AXIS_LENGTH: f32 = 28.0;
const WORLD_RADIUS: f32 = 40.0;

#[derive(Clone, Copy, Debug)]
pub struct TrackedCameraPreview {
    pub position: Vec3,
    pub rotation: Quat,
    pub projection: shrimply_3d_control_core::Projection,
    pub vertical_fov_degrees: f32,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Handles {
    Transform,
    Pose,
    Position,
    Rotation,
}

#[derive(Clone, Copy)]
struct Entry {
    target: PreviewTarget,
    handles: Handles,
    control: Control,
    model: ResolvedTransform3D,
    square_size: Option<f32>,
}

#[derive(Clone, Copy)]
enum DragKind {
    Gizmo { entry: usize, handle: Handle },
    Camera(CameraDrag),
}

#[derive(Clone, Copy)]
struct Drag {
    kind: DragKind,
    control: Control,
}

struct SceneHandler {
    navigation: Control,
    navigation_model: ResolvedTransform3D,
    camera: Camera,
    tracked_camera: Option<TrackedCameraPreview>,
    canvas: Vec2,
    entries: Vec<Entry>,
    hovered: Option<(usize, Handle)>,
}

fn resolve_model(
    channels: &Spatial<'_, &shrimply_scene_3d::AnimatedVec3>,
    origin: Vec3,
    builder: &impl PreviewBuilder,
) -> ResolvedTransform3D {
    let vector = |value| builder.resolve(value);
    ResolvedTransform3D {
        position: channels.position.map_or(origin, vector),
        rotation_degrees: channels.rotation_degrees.map(vector).unwrap_or_default(),
        scale: channels.scale.map(vector).unwrap_or_default(),
        anchor: channels.anchor.map(vector).unwrap_or_default(),
        rotation_order: channels
            .rotation_order
            .map(|v| builder.resolve(v))
            .unwrap_or_default(),
    }
}

macro_rules! resolve_camera_and_model {
    ($scene:expr, $builder:expr) => {
        (
            Camera {
                projection: $scene.camera.projection,
                position: $builder.resolve(&$scene.camera.position),
                rotation: $builder.resolve(&$scene.camera.rotation_degrees),
                vertical_fov: $builder.resolve(&$scene.camera.vertical_fov_degrees),
                orthographic_height: $builder.resolve(&$scene.camera.orthographic_height),
            },
            resolve_model(&Spatial::from(&$scene.model), Vec3::ZERO, $builder),
        )
    };
}

fn viewport_scale(viewport: PreviewViewport) -> f32 {
    viewport.content_rect.width() / viewport.canvas_size.x.max(1.0)
}

pub(super) fn provider(
    item: &VisualItem,
    target: PreviewTarget,
    builder: &impl PreviewBuilder,
    tracked_camera: Option<TrackedCameraPreview>,
) -> Option<Box<dyn PreviewProvider>> {
    let canvas = builder.viewport().canvas_size;
    let ((mut camera, navigation_model), gaussian) = match &item.content {
        VisualSource::Obj(scene) => (resolve_camera_and_model!(scene, builder), false),
        VisualSource::Gaussian(scene) => (resolve_camera_and_model!(scene, builder), true),
        _ => return None,
    };
    if let Some(tracked) = tracked_camera {
        camera = camera.with_tracking(tracked);
    }
    let mut navigation = control(navigation_model, camera, canvas)?;
    let item_target = PreviewTarget::new(item.id, super::ITEM_PREVIEW_FACET);
    let mut entries = Vec::new();
    if gaussian {
        navigation = navigation.keep_camera_outside(navigation_model.scale.abs().max_element());
        entries.push(Entry {
            target: item_target,
            handles: Handles::Transform,
            control: navigation,
            model: navigation_model,
            square_size: None,
        });
    } else {
        for modifier in &item.modifiers {
            if !modifier.enabled
                || (target.owner_id() != item.id && target.owner_id() != modifier.id)
            {
                continue;
            }
            let ModifierEffect::Scene3d(effect) = &modifier.effect else {
                continue;
            };
            let Some(channels) = effect.spatial() else {
                continue;
            };
            let model = resolve_model(&channels, navigation_model.position, builder);
            let mut gizmo = control(model, camera, canvas)?;
            let handles = if channels.scale.is_some() {
                Handles::Transform
            } else if channels.position.is_none() {
                let margin =
                    (SCALE_RADIUS + 20.0) / viewport_scale(builder.viewport()).max(f32::EPSILON);
                gizmo = gizmo.with_canvas_anchor(Vec2::new(canvas.x - margin, margin));
                Handles::Rotation
            } else if channels.rotation_degrees.is_none() {
                Handles::Position
            } else {
                Handles::Pose
            };
            entries.push(Entry {
                target: PreviewTarget::new(modifier.id, MODIFIER_PREVIEW_FACET),
                handles,
                control: gizmo,
                model,
                square_size: channels
                    .square_size
                    .map(|v| builder.resolve(v).max(f32::EPSILON)),
            });
        }
    }
    Some(Box::new(DragProvider::new(
        item_target,
        SceneHandler {
            navigation,
            navigation_model,
            camera,
            tracked_camera,
            canvas,
            entries,
            hovered: None,
        },
    )))
}

#[derive(Clone, Copy)]
struct Camera {
    projection: shrimply_3d_control_core::Projection,
    position: Vec3,
    rotation: Vec3,
    vertical_fov: f32,
    orthographic_height: f32,
}

impl Camera {
    fn with_tracking(self, tracked: TrackedCameraPreview) -> Self {
        let custom_rotation = shrimply_transform_3d::rotation(
            self.rotation,
            shrimply_transform_3d::RotationOrder::Xyz,
        );
        Self {
            projection: tracked.projection,
            position: self.position + custom_rotation * tracked.position,
            rotation: shrimply_transform_3d::rotation_degrees(
                custom_rotation * tracked.rotation,
                shrimply_transform_3d::RotationOrder::Xyz,
            ),
            vertical_fov: tracked.vertical_fov_degrees,
            ..self
        }
    }
}

fn control(model: ResolvedTransform3D, camera: Camera, canvas: Vec2) -> Option<Control> {
    Control::new(ControlInput {
        model,
        camera_position: camera.position,
        camera_rotation_degrees: camera.rotation,
        projection: camera.projection,
        vertical_fov_degrees: camera.vertical_fov,
        orthographic_height: camera.orthographic_height,
        canvas_size: canvas,
    })
}

fn square_border(
    transform: ResolvedTransform3D,
    size: f32,
    camera: Camera,
    canvas: Vec2,
) -> Option<[Vec2; 4]> {
    let rotation =
        shrimply_transform_3d::rotation(transform.rotation_degrees, transform.rotation_order);
    let half = size * 0.5;
    let corners = [
        Vec3::new(-half, 0.0, -half),
        Vec3::new(half, 0.0, -half),
        Vec3::new(half, 0.0, half),
        Vec3::new(-half, 0.0, half),
    ];
    let mut result = [Vec2::ZERO; 4];
    for (result, corner) in result.iter_mut().zip(corners) {
        *result = control(
            ResolvedTransform3D {
                position: transform.position + rotation * corner,
                ..Default::default()
            },
            camera,
            canvas,
        )?
        .anchor();
    }
    Some(result)
}

impl SceneHandler {
    fn hit_gizmo(&self, point: Vec2, context: &dyn PreviewContext) -> Option<(usize, Handle)> {
        let scale = viewport_scale(context.viewport());
        self.entries
            .iter()
            .enumerate()
            .rev()
            .find_map(|(index, entry)| {
                let anchor = context
                    .viewport()
                    .canvas_point_to_screen(entry.control.anchor());
                let gizmo = entry
                    .control
                    .gizmo(scale, ARROW_LENGTH, ROTATION_RADIUS, SCALE_RADIUS);
                let offset = point - anchor;
                let handle = match entry.handles {
                    Handles::Transform => gizmo.hit(offset, POSITION_RADIUS, HIT_WIDTH),
                    Handles::Pose => gizmo
                        .hit_position(offset, POSITION_RADIUS, HIT_WIDTH)
                        .or_else(|| gizmo.hit_rotation(offset, HIT_WIDTH)),
                    Handles::Position => gizmo.hit_position(offset, POSITION_RADIUS, HIT_WIDTH),
                    Handles::Rotation => gizmo.hit_rotation(offset, HIT_WIDTH),
                }?;
                Some((index, handle))
            })
    }

    fn rebuild_entry_control(entry: &mut Entry, camera: Camera, canvas: Vec2) {
        let anchor = entry.control.anchor();
        if let Some(next) = control(entry.model, camera, canvas) {
            entry.control = if entry.handles == Handles::Rotation {
                next.with_canvas_anchor(anchor)
            } else {
                next
            };
        }
    }

    fn apply_gizmo(
        &mut self,
        entry_index: usize,
        edit: Edit,
        item_target: PreviewTarget,
        edits: &mut dyn PreviewEditSink,
    ) -> bool {
        let entry = &mut self.entries[entry_index];
        let time = edits.keyframe_time();
        let channels = if entry.target == item_target {
            let item = target_mut::<VisualItem>(edits, entry.target);
            let VisualSource::Gaussian(scene) = &mut item.content else {
                panic!("Gaussian preview target is not Gaussian");
            };
            Spatial::from(&mut scene.model)
        } else {
            let effect = target_mut::<Scene3dModifierEffect>(edits, entry.target);
            let Some(channels) = effect.spatial_mut() else {
                return false;
            };
            channels
        };
        let model = &mut entry.model;
        let (channel, current, next) = match edit {
            Edit::Position(value) => (channels.position, &mut model.position, value),
            Edit::Rotation(value) => (
                channels.rotation_degrees,
                &mut model.rotation_degrees,
                value,
            ),
            Edit::Scale(value) => (channels.scale, &mut model.scale, value),
        };
        let changed = channel.is_some_and(|channel| set_value(channel, time, next));
        if changed {
            *current = next;
            Self::rebuild_entry_control(entry, self.camera, self.canvas);
        }
        changed
    }

    fn apply_camera(
        &mut self,
        edit: shrimply_3d_control_core::CameraEdit,
        item_target: PreviewTarget,
        edits: &mut dyn PreviewEditSink,
    ) -> bool {
        let time = edits.keyframe_time();
        let item = target_mut::<VisualItem>(edits, item_target);
        let (position, rotation) = if let Some(tracked) = self.tracked_camera {
            let desired_rotation = shrimply_transform_3d::rotation(
                edit.rotation_degrees,
                shrimply_transform_3d::RotationOrder::Xyz,
            );
            let custom_rotation = desired_rotation * tracked.rotation.inverse();
            (
                edit.position - custom_rotation * tracked.position,
                shrimply_transform_3d::rotation_degrees(
                    custom_rotation,
                    shrimply_transform_3d::RotationOrder::Xyz,
                ),
            )
        } else {
            (edit.position, edit.rotation_degrees)
        };
        let (cam_pos, cam_rot) = match &mut item.content {
            VisualSource::Obj(scene) => (
                &mut scene.camera.position,
                &mut scene.camera.rotation_degrees,
            ),
            VisualSource::Gaussian(scene) => (
                &mut scene.camera.position,
                &mut scene.camera.rotation_degrees,
            ),
            _ => panic!("3D camera preview target is not a 3D scene"),
        };
        let changed = set_value(cam_pos, time, position) | set_value(cam_rot, time, rotation);
        if changed {
            self.camera.position = edit.position;
            self.camera.rotation = edit.rotation_degrees;
            if let Some(navigation) = control(self.navigation_model, self.camera, self.canvas) {
                self.navigation = navigation;
            }
            for entry in &mut self.entries {
                Self::rebuild_entry_control(entry, self.camera, self.canvas);
            }
        }
        changed
    }
}

impl DragPreview for SceneHandler {
    type Target = VisualItem;
    type Drag = Drag;
    fn draw(&mut self, painter: &PreviewCanvas, context: &dyn PreviewContext, drag: Option<&Drag>) {
        draw_world(painter, self.navigation, context);
        let active = drag.and_then(|drag| match drag.kind {
            DragKind::Gizmo { entry, handle } => Some((entry, handle)),
            DragKind::Camera(_) => None,
        });
        for (index, entry) in self.entries.iter().enumerate() {
            if let Some(border) = entry
                .square_size
                .and_then(|size| square_border(entry.model, size, self.camera, self.canvas))
            {
                let points = border.map(|point| context.viewport().canvas_point_to_screen(point));
                drawing::polyline(
                    painter,
                    &points,
                    true,
                    Paint::stroke(Stroke::new(selection_color(), LINE_WIDTH)),
                );
            }
            if active.is_none_or(|(active_entry, _)| active_entry == index) {
                let visible = active.map(|(_, handle)| handle);
                let highlighted = visible.or_else(|| {
                    self.hovered
                        .filter(|(hovered_entry, _)| *hovered_entry == index)
                        .map(|(_, handle)| handle)
                });
                draw_entry(painter, *entry, visible, highlighted, context);
            }
        }
    }

    fn hover(
        &mut self,
        input: PointerInput,
        context: &dyn PreviewContext,
    ) -> (Option<Cursor>, bool) {
        let hit = self.hit_gizmo(input.sample.position, context);
        let redraw = self.hovered != hit;
        self.hovered = hit;
        (hit.map(|(_, handle)| handle_cursor(handle)), redraw)
    }

    fn leave(&mut self) -> bool {
        self.hovered.take().is_some()
    }

    fn begin(
        &mut self,
        input: PointerInput,
        context: &dyn PreviewContext,
    ) -> Option<(Drag, Cursor, bool)> {
        let modifiers = input.modifiers;
        let (kind, control) = if input.button == PointerButton::Middle {
            (
                DragKind::Camera(if modifiers.ctrl {
                    CameraDrag::Dolly
                } else if modifiers.shift {
                    CameraDrag::Pan
                } else {
                    CameraDrag::Orbit
                }),
                self.navigation,
            )
        } else {
            let (entry, handle) = self.hit_gizmo(input.sample.position, context)?;
            (
                DragKind::Gizmo { entry, handle },
                self.entries[entry].control,
            )
        };
        self.hovered = None;
        Some((Drag { kind, control }, Cursor::Grabbing, true))
    }

    fn drag(
        &mut self,
        drag: &PointerDrag<Drag>,
        modifiers: Modifiers,
        context: &dyn PreviewContext,
        target: PreviewTarget,
        edits: &mut dyn PreviewEditSink,
    ) -> bool {
        let viewport = context.viewport();
        let start = viewport.screen_point_to_canvas(drag.origin);
        let delta = viewport.screen_point_to_canvas(drag.position) - start;
        let control = drag.state.control;
        match drag.state.kind {
            DragKind::Gizmo { entry, handle } => control
                .drag(
                    handle,
                    delta,
                    start - control.anchor(),
                    DragOptions {
                        constrain_axis: modifiers.shift,
                    },
                )
                .is_some_and(|edit| self.apply_gizmo(entry, edit, target, edits)),
            DragKind::Camera(kind) => control
                .drag_camera(kind, delta)
                .is_some_and(|edit| self.apply_camera(edit, target, edits)),
        }
    }

    fn finish(
        &mut self,
        _drag: Drag,
        end: Option<Vec2>,
        context: &dyn PreviewContext,
    ) -> CursorUpdate {
        self.hovered = end.and_then(|point| self.hit_gizmo(point, context));
        self.hovered.map_or(CursorUpdate::Clear, |(_, handle)| {
            CursorUpdate::Set(handle_cursor(handle))
        })
    }
}

fn draw_entry(
    painter: &PreviewCanvas,
    entry: Entry,
    visible: Option<Handle>,
    highlighted: Option<Handle>,
    context: &dyn PreviewContext,
) {
    let scale = viewport_scale(context.viewport());
    let anchor = context
        .viewport()
        .canvas_point_to_screen(entry.control.anchor());
    let gizmo = entry
        .control
        .gizmo(scale, ARROW_LENGTH, ROTATION_RADIUS, SCALE_RADIUS);
    let show = |h: Handle| visible.is_none_or(|v| v == h);
    let tint = |c: Color, h: Handle| {
        if highlighted == Some(h) {
            Color::YELLOW3
        } else {
            c
        }
    };
    if matches!(entry.handles, Handles::Transform) && show(Handle::Scale) {
        drawing::circle(
            painter,
            anchor,
            gizmo.scale_radius,
            Paint::stroke(Stroke::new(
                tint(Color::LIGHT2.with_alpha(0.55), Handle::Scale),
                LINE_WIDTH,
            )),
        );
    }
    if !matches!(entry.handles, Handles::Position) {
        for axis in &gizmo.axes {
            let handle = Handle::Rotation(axis.axis);
            if !show(handle) {
                continue;
            }
            let points: Vec<_> = axis.rotation.iter().map(|p| anchor + *p).collect();
            drawing::polyline(
                painter,
                &points,
                false,
                Paint::stroke(Stroke::new(
                    tint(axis_color(axis.axis, 0.55), handle),
                    LINE_WIDTH,
                )),
            );
        }
    }
    if !matches!(entry.handles, Handles::Rotation) {
        for plane in &gizmo.planes {
            let handle = Handle::PositionPlane(plane.plane);
            if !show(handle) {
                continue;
            }
            let points = plane.corners.map(|point| anchor + point);
            let fill = if highlighted == Some(handle) {
                Color::YELLOW3.with_alpha(0.45)
            } else {
                plane_color(plane.plane, 0.22)
            };
            drawing::polyline(painter, &points, true, Paint::fill(fill));
        }
        for axis in &gizmo.axes {
            let handle = Handle::PositionAxis(axis.axis);
            if !show(handle) || axis.arrow.length_squared() <= f32::EPSILON {
                continue;
            }
            let color = tint(axis_color(axis.axis, 0.85), handle);
            let end = anchor + axis.arrow;
            drawing::line(
                painter,
                anchor,
                end,
                Stroke::new(Color::BLACK.with_alpha(0.55), SHADOW_WIDTH),
            );
            drawing::line(painter, anchor, end, Stroke::new(color, LINE_WIDTH));
            let direction = axis.arrow.normalize();
            let side = Vec2::new(-direction.y, direction.x) * 5.0;
            let base = end - direction * 9.0;
            drawing::polyline(
                painter,
                &[end, base + side, base - side],
                true,
                Paint::fill(color),
            );
        }
    }
    if show(Handle::Position) {
        drawing::circle(
            painter,
            anchor,
            POSITION_RADIUS + 2.0,
            Paint::fill(Color::BLACK.with_alpha(0.55)),
        );
        let color = if matches!(entry.handles, Handles::Position | Handles::Rotation) {
            Color::YELLOW3.with_alpha(0.9)
        } else {
            selection_color()
        };
        drawing::circle(
            painter,
            anchor,
            POSITION_RADIUS,
            Paint::fill(tint(color, Handle::Position)),
        );
    }
}

fn draw_world(painter: &PreviewCanvas, control: Control, context: &dyn PreviewContext) {
    let rect = context.viewport().content_rect;
    let margin = WORLD_MARGIN
        .min(rect.width() * 0.5)
        .min(rect.height() * 0.5);
    let anchor = Vec2::new(rect.left() + margin, rect.bottom() - margin);
    drawing::circle(
        painter,
        anchor,
        WORLD_RADIUS,
        Paint::fill(Color::BLACK.with_alpha(0.55)),
    );
    for axis in &control.world_coordinate_gizmo(WORLD_AXIS_LENGTH).axes {
        for (endpoint, alpha, positive) in
            [(axis.endpoint, 0.85, true), (-axis.endpoint, 0.35, false)]
        {
            let end = anchor + endpoint;
            drawing::line(
                painter,
                anchor,
                end,
                Stroke::new(axis_color(axis.axis, alpha), 2.0),
            );
            drawing::circle(
                painter,
                end,
                8.0,
                Paint::fill(axis_color(axis.axis, if positive { 1.0 } else { 0.45 })),
            );
            if positive {
                drawing::text(
                    painter,
                    end,
                    match axis.axis {
                        Axis::X => "X",
                        Axis::Y => "Y",
                        Axis::Z => "Z",
                    },
                    10.0,
                    Color::BLACK,
                );
            }
        }
    }
}

fn axis_color(axis: Axis, alpha: f32) -> Color {
    match axis {
        Axis::X => Color::RED1,
        Axis::Y => Color::GREEN3,
        Axis::Z => Color::BLUE3,
    }
    .with_alpha(alpha)
}

fn plane_color(plane: Plane, alpha: f32) -> Color {
    match plane {
        Plane::Xy => axis_color(Axis::Z, alpha),
        Plane::Yz => axis_color(Axis::X, alpha),
        Plane::Zx => axis_color(Axis::Y, alpha),
    }
}

fn handle_cursor(handle: Handle) -> Cursor {
    match handle {
        Handle::Position | Handle::PositionAxis(_) | Handle::PositionPlane(_) => Cursor::Move,
        Handle::Rotation(_) | Handle::Scale => Cursor::Grab,
    }
}
