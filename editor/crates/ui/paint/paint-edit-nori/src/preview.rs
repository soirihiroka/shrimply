use std::collections::HashSet;

use panko::{Mat3, Vec2};
use panko_geometry::{
    ResolvedTransform2D, normalized_angle_degrees, try_inverse, vector_angle_degrees,
};
use shrimply_paint_geometry as geom;
use shrimply_paint_model::{
    PaintDrawing, PaintItem, PaintPoint, PaintStrokeEndOptions, PaintTransform,
    ResolvedPaintFillOptions, ResolvedPaintStrokeEndOptions, ResolvedPaintStrokeOptions,
    ResolvedPaintTextureOptions,
};
use shrimply_paint_render::{self as render, PaintCache, ResolvedPaintPaletteEntry};
use shrimply_preview_provider_nori::{
    self as preview, Color, Cursor, CursorUpdate, Key, KeyState, KeyboardEvent, LayerBlendMode,
    Modifiers, Paint, PointerButton, PointerEvent, PointerInput, PointerSample, PointerTool,
    PreviewBuilder, PreviewCanvas, PreviewContext, PreviewEditOutcome, PreviewEditSink,
    PreviewExtensionKey, PreviewFacetKey, PreviewItemGeometry, PreviewProvider, PreviewRefresh,
    PreviewResponse, PreviewTarget, Rect, Stroke,
    drawing::{self, CanvasOperation},
};
use shrimply_timeline_value::{
    Time, TimelineBase, TimelineKeyframe, TimelineValue, TimelineValueType,
};
use uuid::Uuid;

use crate::math::{
    MAX_TOOL_SIZE, MIN_TOOL_SIZE, max_axis_scale, rounded_tool_size, scale_component,
    step_fill_tolerance, step_tool_size,
};
use crate::{
    append_points, bump_revision, erase_objects, erase_sweep, move_samples, point_mut,
    remove_samples, toggle_fill,
};

pub const PAINT_PREVIEW_FACET: PreviewFacetKey = PreviewFacetKey::new("paint");
pub const PAINT_PREVIEW_STATE: PreviewExtensionKey =
    PreviewExtensionKey::new("paint.preview-state");
pub const DEFAULT_PAINT_ERASER_SCALE: f32 = 2.0;

pub use shrimply_paint_render::ResolvedShakyPath;

const HIT_RADIUS: f32 = preview::KEYPOINT_HIT_RADIUS;
const CONNECTION_WIDTH: f32 = 1.5;
const SELECTION_ALPHA: f32 = 0.75;

struct PaintLayer {
    mapping: PaintMapping,
    stroke_options: ResolvedPaintStrokeOptions,
    fill_options: ResolvedPaintFillOptions,
    path_offsets: Vec<geom::ResolvedPathOffset>,
    shaky_paths: Vec<ResolvedShakyPath>,
    canvas_operations: Vec<CanvasOperation>,
    opacity: f32,
    blend_mode: LayerBlendMode,
    palette: Vec<ResolvedPaintPaletteEntry>,
}

impl PaintLayer {
    fn resolve(
        paint: &PaintItem,
        geometry: PreviewItemGeometry,
        render: PaintPreviewRender,
        builder: &impl PreviewBuilder,
    ) -> Self {
        let end = |e: &PaintStrokeEndOptions| ResolvedPaintStrokeEndOptions {
            cap: builder.resolve(&e.cap).get(),
            taper: builder.resolve(&e.taper),
            taper_distance: builder.resolve(&e.taper_distance),
        };
        let stroke = resolve_transform(
            &paint.stroke_transform,
            |v| builder.resolve(v),
            |s| builder.resolve(s),
        );
        let palette = paint
            .palette
            .iter()
            .map(|e| ResolvedPaintPaletteEntry {
                color: builder.resolve(&e.color),
                texture: e.texture.as_ref().map(|t| render::ResolvedPaintTexture {
                    image_path: t.image_path.clone(),
                    options: ResolvedPaintTextureOptions {
                        repeat_scale: builder.resolve(&t.repeat_scale),
                        rotation_degrees: builder.resolve(&t.rotation_degrees),
                    },
                }),
            })
            .collect();
        let vp = builder.viewport();
        let ops = render.canvas_operations;
        let mapping = PaintMapping::new(
            geometry.local_to_canvas,
            vp.canvas_to_screen,
            vp.surface_rect,
            stroke,
            geometry.source_size,
            &ops,
        );
        Self {
            mapping,
            stroke_options: ResolvedPaintStrokeOptions {
                width: builder.resolve(&paint.stroke.width),
                thinning: builder.resolve(&paint.stroke.thinning),
                smoothing: builder.resolve(&paint.stroke.smoothing),
                streamline: builder.resolve(&paint.stroke.streamline),
                simplification_tolerance: builder.resolve(&paint.stroke.simplification_tolerance),
                maximum_subdivision_spacing: builder
                    .resolve(&paint.stroke.maximum_subdivision_spacing),
                start: end(&paint.stroke.start),
                end: end(&paint.stroke.end),
            },
            fill_options: ResolvedPaintFillOptions {
                closure_tolerance: builder.resolve(&paint.fill.closure_tolerance),
            },
            path_offsets: render.path_offsets,
            shaky_paths: render.shaky_paths,
            canvas_operations: ops,
            opacity: render.opacity,
            blend_mode: render.blend_mode,
            palette,
        }
    }

    fn draw_drawings(
        &self,
        canvas: &PreviewCanvas,
        fill_options: ResolvedPaintFillOptions,
        palette: &[ResolvedPaintPaletteEntry],
        mut items: [Option<(&mut PaintCache, &PaintDrawing, u64)>; 2],
    ) {
        let mut prepared = [None, None];
        for (slot, item) in prepared.iter_mut().zip(items.iter_mut()) {
            if let Some((cache, drawing, rev)) = item {
                *slot = Some(render::prepare_frame(
                    cache,
                    (*drawing, *rev),
                    &self.stroke_options,
                    fill_options,
                    &self.path_offsets,
                    self.mapping.stroke,
                    self.mapping.source_size,
                ));
            }
        }
        canvas.save();
        canvas.concat(self.mapping.canvas_to_screen);
        drawing::draw_composited(canvas, self.opacity, self.blend_mode, |canvas| {
            canvas
                .draw_operations(&self.canvas_operations, || {
                    canvas.save();
                    canvas.concat(self.mapping.local_to_canvas);
                    for (item, frame) in items.iter_mut().zip(prepared.iter()) {
                        if let (Some((cache, _, _)), Some(frame)) = (item, frame) {
                            let appearance = render::ResolvedPaintAppearance {
                                palette,
                                reveal: None,
                            };
                            render::draw(cache, canvas, frame, appearance, &self.shaky_paths)
                                .expect("preview paint could not be rendered");
                        }
                    }
                    canvas.restore();
                    Ok(())
                })
                .expect("paint overlay records into the canvas");
        });
        canvas.restore();
    }
}

pub struct PaintOnionFrame {
    drawing: PaintDrawing,
    revision: u64,
    layer: PaintLayer,
}

pub struct PaintPreviewRender {
    pub path_offsets: Vec<geom::ResolvedPathOffset>,
    pub shaky_paths: Vec<ResolvedShakyPath>,
    pub canvas_operations: Vec<CanvasOperation>,
    pub opacity: f32,
    pub blend_mode: LayerBlendMode,
}

pub fn resolve_onion_frame(
    paint: &PaintItem,
    drawing: PaintDrawing,
    geometry: PreviewItemGeometry,
    render: PaintPreviewRender,
    builder: &impl PreviewBuilder,
) -> PaintOnionFrame {
    PaintOnionFrame {
        drawing,
        revision: paint.revision,
        layer: PaintLayer::resolve(paint, geometry, render, builder),
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PaintPreviewMode {
    #[default]
    Pen,
    Fill,
    StrokeTransform,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum PaintPointSelection {
    Stroke {
        stroke_id: Uuid,
        sample_index: usize,
    },
    Fill {
        fill_id: Uuid,
        boundary_index: usize,
        point_index: usize,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct PaintPreviewState {
    pub mode: PaintPreviewMode,
    pub eraser: bool,
    pub pen_scale: f32,
    pub eraser_scale: f32,
    pub fill_tolerance: f32,
    pub palette_index: usize,
    pub onion_previous: bool,
    pub onion_next: bool,
    pub adjusting: bool,
    pub focused: Option<PaintPointSelection>,
    pub selected: Vec<PaintPointSelection>,
}

impl Default for PaintPreviewState {
    fn default() -> Self {
        Self {
            mode: PaintPreviewMode::Pen,
            eraser: false,
            pen_scale: shrimply_paint_model::DEFAULT_STROKE_WIDTH_SCALE,
            eraser_scale: 1.0,
            fill_tolerance: shrimply_paint_model::DEFAULT_FILL_CLOSURE_TOLERANCE,
            palette_index: 0,
            onion_previous: false,
            onion_next: false,
            adjusting: false,
            focused: None,
            selected: Vec::new(),
        }
    }
}

impl PaintPreviewState {
    pub fn set_mode(&mut self, mode: PaintPreviewMode) {
        self.mode = mode;
        self.adjusting = false;
        self.eraser = false;
        if mode != PaintPreviewMode::Pen {
            self.focused = None;
        }
    }

    pub fn set_eraser(&mut self, enabled: bool) {
        self.eraser = enabled;
        if enabled {
            self.adjusting = false;
            self.mode = PaintPreviewMode::Pen;
            self.focused = None;
        }
    }

    pub fn brush_scale(&self, eraser: bool) -> f32 {
        if eraser {
            self.eraser_scale
        } else {
            self.pen_scale
        }
    }

    pub fn tool_size(&self) -> f32 {
        if self.mode == PaintPreviewMode::Fill {
            self.fill_tolerance
        } else {
            self.brush_scale(self.eraser)
        }
    }

    pub fn stepped_size(&self, steps: i32) -> f32 {
        let step = if self.mode == PaintPreviewMode::Fill {
            step_fill_tolerance
        } else {
            step_tool_size
        };
        (0..steps.unsigned_abs()).fold(self.tool_size(), |v, _| step(v, steps > 0))
    }

    pub fn set_tool_size(&mut self, value: f32) {
        if !value.is_finite() {
            return;
        }
        if self.mode == PaintPreviewMode::Fill {
            self.fill_tolerance = value.round().clamp(1.0, MAX_TOOL_SIZE);
        } else {
            let scale = rounded_tool_size(value).clamp(MIN_TOOL_SIZE, MAX_TOOL_SIZE);
            *if self.eraser {
                &mut self.eraser_scale
            } else {
                &mut self.pen_scale
            } = scale;
        }
    }

    pub fn select_palette(&mut self, index: usize, palette_len: usize) {
        assert!(palette_len > 0, "paint palette is empty");
        self.palette_index = index.min(palette_len - 1);
    }

    pub fn set_onion_skin(&mut self, previous: bool, enabled: bool) {
        *if previous {
            &mut self.onion_previous
        } else {
            &mut self.onion_next
        } = enabled;
    }
}

pub fn preview_provider(
    paint: &PaintItem,
    render: PaintPreviewRender,
    onion_frames: [Option<PaintOnionFrame>; 2],
    target: PreviewTarget,
    builder: &impl PreviewBuilder,
) -> Box<dyn PreviewProvider> {
    assert_eq!(
        target.facet(),
        PAINT_PREVIEW_FACET,
        "invalid paint preview facet"
    );
    let geometry = builder
        .target_geometry(target)
        .expect("paint preview target geometry is missing");
    let state = builder
        .extension(target, PAINT_PREVIEW_STATE)
        .and_then(|s| s.downcast_ref::<PaintPreviewState>())
        .cloned()
        .unwrap_or_default();
    Box::new(PaintHandler {
        target,
        paint: paint.clone(),
        drawing: builder.resolve(&paint.drawing),
        layer: PaintLayer::resolve(paint, geometry, render, builder),
        onion_frames,
        caches: Default::default(),
        previous_mode: state.mode,
        state,
        control_adjusting: false,
        pointer: None,
        gesture: None,
        awaiting_frame: false,
        committed_revision: None,
    })
}

struct PaintHandler {
    target: PreviewTarget,
    paint: PaintItem,
    drawing: PaintDrawing,
    layer: PaintLayer,
    onion_frames: [Option<PaintOnionFrame>; 2],
    caches: [PaintCache; 3],
    state: PaintPreviewState,
    previous_mode: PaintPreviewMode,
    control_adjusting: bool,
    pointer: Option<PointerInput>,
    gesture: Option<PaintGesture>,
    awaiting_frame: bool,
    committed_revision: Option<u64>,
}

impl PaintHandler {
    fn start_gesture(&self, input: PointerInput) -> PaintGesture {
        let max_pal = self
            .paint
            .palette
            .len()
            .checked_sub(1)
            .expect("paint palette is empty");
        let palette_index = self.state.palette_index.min(max_pal);
        let eraser = self.state.eraser || matches!(input.tool, PointerTool::Eraser);
        let adjusting = self.state.adjusting
            || self.control_adjusting
            || input.modifiers.contains(Modifiers::CONTROL);
        let kind = match self.state.mode {
            PaintPreviewMode::Pen if eraser => GestureKind::Erase {
                scale: self.state.eraser_scale,
                previous_raw: None,
            },
            PaintPreviewMode::Pen if adjusting => GestureKind::Adjust {
                acted: false,
                drag: None,
            },
            PaintPreviewMode::Pen => GestureKind::Pen {
                live: PaintDrawing::default(),
                scale: self.state.pen_scale,
                palette_index,
            },
            PaintPreviewMode::Fill if eraser => GestureKind::ObjectErase {
                scale: self.state.eraser_scale,
                path: Vec::new(),
            },
            PaintPreviewMode::Fill => GestureKind::Fill {
                acted: false,
                palette_index,
            },
            PaintPreviewMode::StrokeTransform => GestureKind::Transform { drag: None },
        };
        PaintGesture {
            original: self.paint.clone(),
            fill_tolerance: self.state.fill_tolerance,
            initial: Some(input.sample),
            latest: input.sample,
            samples: Vec::new(),
            changed: false,
            state_changed: false,
            kind,
        }
    }

    fn current_state<'a>(&self, context: &'a dyn PreviewContext) -> Option<&'a PaintPreviewState> {
        context
            .extension(self.target, PAINT_PREVIEW_STATE)
            .and_then(|s| s.downcast_ref())
    }

    fn refresh_paint(&mut self, context: &dyn PreviewContext, edits: &mut dyn PreviewEditSink) {
        let time = context.local_time();
        self.paint = paint_mut(edits, self.target).clone();
        self.drawing = self.paint.drawing.value_at(time);
        let stroke = resolve_transform(
            &self.paint.stroke_transform,
            |v| v.value_at(time),
            |s| s.value_at(time),
        );
        self.layer.mapping = self.layer.mapping.with_stroke(stroke);
    }

    fn set_mode(&mut self, mode: PaintPreviewMode) {
        if mode == PaintPreviewMode::StrokeTransform {
            self.previous_mode = self.state.mode;
        }
        self.state.set_mode(mode);
    }
}

impl PreviewProvider for PaintHandler {
    fn on_draw(&mut self, canvas: &PreviewCanvas, context: &dyn PreviewContext) {
        let state = self.current_state(context).unwrap_or(&self.state);
        let adjusting = state.adjusting || self.control_adjusting;
        let [drawing_cache, active_cache, onion_cache] = &mut self.caches;
        let active = self.gesture.as_ref().and_then(|g| match &g.kind {
            GestureKind::Pen { live, .. } => live
                .strokes
                .first()
                .map(|s| (live, s.points.len() as u64, g.fill_tolerance)),
            _ => None,
        });
        let (fill_opt, second) = match active {
            Some((live, rev, tol)) => (
                ResolvedPaintFillOptions {
                    closure_tolerance: tol,
                },
                Some((active_cache, live, rev)),
            ),
            None => (self.layer.fill_options, None),
        };
        self.layer.draw_drawings(
            canvas,
            fill_opt,
            &self.layer.palette,
            [
                Some((drawing_cache, &self.drawing, self.paint.revision)),
                second,
            ],
        );

        let mut onion_palette = Vec::new();
        for (enabled, frame, color) in [
            (
                state.onion_previous,
                &self.onion_frames[0],
                Color::<u8>::new(240, 71, 71, 148),
            ),
            (
                state.onion_next,
                &self.onion_frames[1],
                Color::<u8>::new(71, 143, 255, 148),
            ),
        ] {
            let Some(f) = enabled.then_some(frame).and_then(Option::as_ref) else {
                continue;
            };
            onion_palette.clear();
            onion_palette.extend(f.layer.palette.iter().map(|e| ResolvedPaintPaletteEntry {
                color,
                texture: e.texture.clone(),
            }));
            f.layer.draw_drawings(
                canvas,
                f.layer.fill_options,
                &onion_palette,
                [Some((&mut *onion_cache, &f.drawing, f.revision)), None],
            );
        }

        preview::with_control_outline(canvas, |canvas| {
            let color = preview::selection_color();
            match state.mode {
                PaintPreviewMode::Pen if adjusting && !state.eraser => {
                    draw_adjust_nodes(canvas, &self.drawing, &self.layer.mapping, state, color);
                }
                PaintPreviewMode::StrokeTransform => {
                    draw_stroke_transform(canvas, &self.layer.mapping, color)
                }
                PaintPreviewMode::Pen | PaintPreviewMode::Fill => {}
            }
            let ring = match &self.gesture {
                Some(g) => match g.kind {
                    GestureKind::Erase { scale, .. } | GestureKind::ObjectErase { scale, .. } => {
                        Some((scale, g.latest))
                    }
                    _ => None,
                },
                None if !adjusting => self.pointer.and_then(|input| {
                    let eraser = state.eraser || matches!(input.tool, PointerTool::Eraser);
                    let show = state.mode != PaintPreviewMode::StrokeTransform
                        && (state.mode != PaintPreviewMode::Fill || eraser);
                    show.then(|| (state.brush_scale(eraser), input.sample))
                }),
                None => None,
            };
            if let Some((scale, sample)) = ring {
                let d = stroke_diameter(self.layer.stroke_options, scale, sample.pressure);
                let r = max_axis_scale(self.layer.mapping.item_to_screen, d * 0.5);
                drawing::circle(
                    canvas,
                    sample.position,
                    r,
                    Paint::stroke(Stroke::new(color, 2.0)),
                );
            }
        });
    }

    fn on_pointer(
        &mut self,
        event: PointerEvent<'_>,
        context: &dyn PreviewContext,
        edits: &mut dyn PreviewEditSink,
    ) -> PreviewResponse {
        let accepts = |m: PaintMapping, pos: Vec2, mode: PaintPreviewMode| {
            m.contains_screen(pos)
                || (mode == PaintPreviewMode::StrokeTransform
                    && hit_stroke_transform_handle(m, pos).is_some())
        };
        match event {
            PointerEvent::Hover(input) => {
                self.pointer = Some(input);
                let mode = self.current_state(context).unwrap_or(&self.state).mode;
                let cursor = if accepts(self.layer.mapping, input.sample.position, mode) {
                    CursorUpdate::Set(if mode == PaintPreviewMode::StrokeTransform {
                        Cursor::Move
                    } else {
                        Cursor::Crosshair
                    })
                } else {
                    CursorUpdate::Clear
                };
                PreviewResponse {
                    cursor,
                    ..PreviewResponse::handled()
                }
                .redraw()
            }
            PointerEvent::Leave => {
                self.pointer = None;
                PreviewResponse {
                    cursor: CursorUpdate::Clear,
                    ..PreviewResponse::handled()
                }
                .redraw()
            }
            PointerEvent::Scroll { .. } => PreviewResponse::IGNORED,
            PointerEvent::Begin(input) => {
                if let Some(s) = self.current_state(context) {
                    self.state.clone_from(s);
                }
                self.pointer = Some(input);
                if input.button != PointerButton::Primary {
                    return PreviewResponse::IGNORED;
                }
                if self.gesture.is_none()
                    && accepts(self.layer.mapping, input.sample.position, self.state.mode)
                {
                    self.gesture = Some(self.start_gesture(input));
                }
                if self.gesture.is_some() {
                    PreviewResponse {
                        cursor: CursorUpdate::Set(Cursor::Grabbing),
                        ..PreviewResponse::handled()
                    }
                } else {
                    PreviewResponse::IGNORED
                }
            }
            PointerEvent::Samples { input, samples } => {
                self.pointer = Some(input);
                let Some(gesture) = self.gesture.as_mut() else {
                    return PreviewResponse::IGNORED;
                };
                let last = (samples.last().copied() != Some(input.sample)).then_some(input.sample);
                let edit = gesture.update(
                    self.target,
                    &self.layer,
                    samples.iter().copied().chain(last),
                    context,
                    edits,
                );
                if edit.changed() && !matches!(gesture.kind, GestureKind::Pen { .. }) {
                    self.refresh_paint(context, edits);
                }
                PreviewResponse::edited(edit)
            }
            PointerEvent::End(input) => {
                self.pointer = Some(input);
                let Some(mut gesture) = self.gesture.take() else {
                    return PreviewResponse::IGNORED;
                };
                let mut edit = PreviewEditOutcome::UNCHANGED;
                if gesture.initial.is_some() || input.sample.position != gesture.latest.position {
                    edit.merge(gesture.update(
                        self.target,
                        &self.layer,
                        [input.sample],
                        context,
                        edits,
                    ));
                }
                let drew_stroke = matches!(&gesture.kind, GestureKind::Pen { live, .. } if !live.strokes.is_empty());
                edit.merge(gesture.finish(self.target, &self.layer, edits));
                self.state.clone_from(paint_state_mut(edits, self.target));
                if edit.changed() {
                    self.refresh_paint(context, edits);
                }
                self.awaiting_frame = edit.commits() && drew_stroke;
                PreviewResponse::edited(edit)
            }
            PointerEvent::Cancel => {
                let Some(gesture) = self.gesture.take() else {
                    return PreviewResponse::IGNORED;
                };
                let edit = if gesture.changed {
                    *paint_mut(edits, self.target) = gesture.original;
                    PreviewEditOutcome::live(PreviewRefresh::ALL)
                } else {
                    PreviewEditOutcome::UNCHANGED
                };
                self.state.clone_from(paint_state_mut(edits, self.target));
                self.refresh_paint(context, edits);
                self.awaiting_frame = false;
                self.committed_revision = None;
                PreviewResponse::edited(edit)
            }
        }
    }

    fn on_keyboard(
        &mut self,
        input: KeyboardEvent,
        context: &dyn PreviewContext,
        edits: &mut dyn PreviewEditSink,
    ) -> PreviewResponse {
        if let Some(s) = self.current_state(context) {
            self.state.clone_from(s);
        }
        if input.key == Key::Control {
            self.control_adjusting = input.state == KeyState::Pressed;
            return PreviewResponse::handled().redraw();
        }
        if self.gesture.is_some() || input.state != KeyState::Pressed {
            return PreviewResponse::IGNORED;
        }
        if input.key == Key::Delete {
            if self.state.selected.is_empty() {
                return PreviewResponse::IGNORED;
            }
            let (drawing, rev) = editable_drawing(edits, self.target);
            if !remove_samples(drawing, rev, &self.state.selected) {
                return PreviewResponse::IGNORED;
            }
            self.state.focused = None;
            self.state.selected.clear();
            paint_state_mut(edits, self.target).clone_from(&self.state);
            self.refresh_paint(context, edits);
            return PreviewResponse::edited(PreviewEditOutcome::committed(PreviewRefresh::ALL));
        }
        let Key::Character(ch) = input.key else {
            return PreviewResponse::IGNORED;
        };
        if input.modifiers.contains(Modifiers::ALT) || input.modifiers.contains(Modifiers::META) {
            return PreviewResponse::IGNORED;
        }
        let (ch, ctrl) = (
            ch.to_ascii_lowercase(),
            input.modifiers.contains(Modifiers::CONTROL),
        );
        let larger = matches!(ch, '+' | ']') || (ch == '=' && ctrl);
        if larger || matches!(ch, '-' | '[') {
            self.state
                .set_tool_size(self.state.stepped_size(if larger { 1 } else { -1 }));
        } else if ctrl {
            return PreviewResponse::IGNORED;
        } else {
            use PaintPreviewMode as M;
            match ch {
                'b' => self.set_mode(M::Pen),
                'e' => {
                    if self.state.mode == M::StrokeTransform {
                        self.set_mode(M::Pen);
                    }
                    self.state.set_eraser(!self.state.eraser);
                }
                'f' => self.set_mode(if self.state.mode == M::Fill {
                    M::Pen
                } else {
                    M::Fill
                }),
                't' => self.set_mode(if self.state.mode == M::StrokeTransform {
                    if self.previous_mode == M::StrokeTransform {
                        M::Pen
                    } else {
                        self.previous_mode
                    }
                } else {
                    M::StrokeTransform
                }),
                _ => return PreviewResponse::IGNORED,
            }
        }
        paint_state_mut(edits, self.target).clone_from(&self.state);
        PreviewResponse::handled().redraw()
    }

    fn on_project_committed(&mut self, revision: u64) {
        if self.awaiting_frame {
            self.committed_revision = Some(revision);
        }
    }

    fn on_base_frame_presented(&mut self, revision: u64) {
        if self.committed_revision.is_some_and(|c| revision >= c) {
            self.awaiting_frame = false;
            self.committed_revision = None;
        }
    }

    fn keeps_frame_until_base(&self) -> bool {
        self.awaiting_frame
    }

    fn base_frame_exclusion(&self) -> Option<Uuid> {
        Some(self.target.owner_id())
    }
}

#[derive(Clone, Copy)]
struct PaintMapping {
    stroke: ResolvedTransform2D,
    local_to_canvas: Mat3,
    canvas_to_screen: Mat3,
    raw_to_screen: Mat3,
    item_to_screen: Mat3,
    screen_to_raw: Option<Mat3>,
    screen_to_item: Option<Mat3>,
    source_size: Vec2,
    surface_rect: Rect,
}

impl PaintMapping {
    fn new(
        local_to_canvas: Mat3,
        canvas_to_screen: Mat3,
        surface_rect: Rect,
        stroke: ResolvedTransform2D,
        source_size: Vec2,
        ops: &[CanvasOperation],
    ) -> Self {
        let interactive = ops.iter().fold(local_to_canvas, |m, op| match op {
            CanvasOperation::Transform(t) => *t * m,
            _ => m,
        });
        let item_to_screen = canvas_to_screen * interactive;
        let raw_to_screen = item_to_screen * stroke.matrix();
        Self {
            stroke,
            local_to_canvas,
            canvas_to_screen,
            raw_to_screen,
            item_to_screen,
            screen_to_raw: try_inverse(raw_to_screen),
            screen_to_item: try_inverse(item_to_screen),
            source_size,
            surface_rect,
        }
    }

    fn with_stroke(self, stroke: ResolvedTransform2D) -> Self {
        let raw_to_screen = self.item_to_screen * stroke.matrix();
        Self {
            stroke,
            raw_to_screen,
            screen_to_raw: try_inverse(raw_to_screen),
            ..self
        }
    }

    fn screen_to_raw(self, p: Vec2) -> Option<Vec2> {
        self.screen_to_raw.map(|m| m.transform_point2(p))
    }

    fn screen_to_item(self, p: Vec2) -> Option<Vec2> {
        self.screen_to_item.map(|m| m.transform_point2(p))
    }

    fn contains_screen(self, p: Vec2) -> bool {
        self.screen_to_raw(p)
            .is_some_and(|p| p.cmpge(Vec2::ZERO).all() && p.cmple(self.source_size).all())
    }

    fn bounds(self) -> Rect {
        Rect::from_min_size(Vec2::ZERO, self.source_size)
    }

    fn screen_radius_to_raw(self, r: f32) -> f32 {
        self.screen_to_raw.map_or(0.0, |m| max_axis_scale(m, r))
    }
}

#[derive(Clone, Copy)]
enum StrokeTransformDrag {
    Move,
    Anchor,
    Scale { x: bool, y: bool },
    Rotate { start_angle: f32 },
}

enum GestureKind {
    Pen {
        live: PaintDrawing,
        scale: f32,
        palette_index: usize,
    },
    Erase {
        scale: f32,
        previous_raw: Option<Vec2>,
    },
    Adjust {
        acted: bool,
        drag: Option<(Vec2, Vec<(PaintPointSelection, Vec2)>)>,
    },
    Fill {
        acted: bool,
        palette_index: usize,
    },
    ObjectErase {
        scale: f32,
        path: Vec<(Vec2, Option<f32>)>,
    },
    Transform {
        drag: Option<(StrokeTransformDrag, ResolvedTransform2D, Vec2)>,
    },
}

struct PaintGesture {
    original: PaintItem,
    fill_tolerance: f32,
    initial: Option<PointerSample>,
    latest: PointerSample,
    samples: Vec<PointerSample>,
    changed: bool,
    state_changed: bool,
    kind: GestureKind,
}

impl PaintGesture {
    fn update(
        &mut self,
        target: PreviewTarget,
        layer: &PaintLayer,
        samples: impl IntoIterator<Item = PointerSample>,
        context: &dyn PreviewContext,
        edits: &mut dyn PreviewEditSink,
    ) -> PreviewEditOutcome {
        let mut mapped = std::mem::take(&mut self.samples);
        mapped.clear();
        mapped.extend(
            self.initial
                .take()
                .into_iter()
                .chain(samples)
                .filter(|s| s.position.is_finite()),
        );
        let Some(&latest) = mapped.last() else {
            self.samples = mapped;
            return PreviewEditOutcome::UNCHANGED;
        };
        self.latest = latest;
        let (m, opts) = (layer.mapping, layer.stroke_options);
        let fill_opt = ResolvedPaintFillOptions {
            closure_tolerance: self.fill_tolerance,
        };
        let changed = match &mut self.kind {
            GestureKind::Pen {
                live,
                scale,
                palette_index,
            } => {
                let pts = mapped.iter().filter_map(|s| {
                    Some(PaintPoint {
                        position: m.screen_to_raw(s.position)?,
                        pressure: s.pressure,
                    })
                });
                let (drawing, rev) = editable_drawing(edits, target);
                append_points(
                    drawing,
                    rev,
                    live.strokes.first().map(|s| s.id),
                    pts,
                    *scale,
                    *palette_index,
                )
                .is_some_and(|stroke| {
                    if let Some(active) = live.strokes.first_mut() {
                        active
                            .points
                            .extend_from_slice(&stroke.points[active.points.len()..]);
                    } else {
                        live.strokes.push(stroke.clone());
                    }
                    true
                })
            }
            GestureKind::Erase {
                scale,
                previous_raw,
            } => {
                let (drawing, rev) = editable_drawing(edits, target);
                let mut changed = false;
                for s in &mapped {
                    let Some(raw) = m.screen_to_raw(s.position) else {
                        continue;
                    };
                    let sr = max_axis_scale(
                        m.item_to_screen,
                        stroke_diameter(opts, *scale, s.pressure) * 0.5,
                    );
                    let r = m.screen_radius_to_raw(sr).max(f32::EPSILON);
                    changed |= erase_sweep(drawing, rev, previous_raw.unwrap_or(raw), raw, r);
                    *previous_raw = Some(raw);
                }
                if changed {
                    clear_selection(edits, target);
                }
                changed
            }
            GestureKind::Adjust { acted, drag } => {
                let Some(raw) = m.screen_to_raw(latest.position) else {
                    self.samples = mapped;
                    return PreviewEditOutcome::UNCHANGED;
                };
                if !std::mem::replace(acted, true)
                    && let Some(start) = m.screen_to_raw(mapped[0].position)
                {
                    let mut drawing = paint_mut(edits, target)
                        .drawing
                        .value_at(context.local_time());
                    let hit = hit_point(&drawing, start, m.screen_radius_to_raw(HIT_RADIUS));
                    let state = paint_state_mut(edits, target);
                    state.focused = hit;
                    self.state_changed = true;
                    if let Some(hit) = hit {
                        if !state.selected.contains(&hit) {
                            state.selected.push(hit);
                        }
                        let pts = state
                            .selected
                            .iter()
                            .filter_map(|&sel| Some((sel, *point_mut(&mut drawing, sel)?)))
                            .collect();
                        *drag = Some((start, pts));
                    } else {
                        state.selected.clear();
                    }
                }
                drag.as_ref().is_some_and(|(start, pts)| {
                    let (drawing, rev) = editable_drawing(edits, target);
                    move_samples(drawing, rev, pts, raw - *start)
                })
            }
            GestureKind::Fill {
                acted,
                palette_index,
            } => {
                let first = !std::mem::replace(acted, true);
                first
                    .then(|| m.screen_to_raw(mapped[0].position))
                    .flatten()
                    .is_some_and(|raw| {
                        let (drawing, rev) = editable_drawing(edits, target);
                        let g = geom::prepare_geometry(
                            drawing,
                            *rev,
                            &opts,
                            fill_opt,
                            m.stroke,
                            m.source_size,
                        );
                        toggle_fill(drawing, rev, &g, raw, m.stroke.matrix(), *palette_index)
                    })
            }
            GestureKind::ObjectErase { path, .. } => {
                for s in &mapped {
                    if let Some(raw) = m.screen_to_raw(s.position)
                        && path.last().is_none_or(|(p, _)| *p != raw)
                    {
                        path.push((raw, s.pressure));
                    }
                }
                false
            }
            GestureKind::Transform { drag } => {
                apply_stroke_transform(m, target, drag, mapped[0].position, latest.position, edits)
            }
        };
        self.samples = mapped;
        self.changed |= changed;
        if changed || std::mem::take(&mut self.state_changed) {
            PreviewEditOutcome::live(PreviewRefresh::INSPECTOR)
        } else {
            PreviewEditOutcome::UNCHANGED
        }
    }

    fn finish(
        mut self,
        target: PreviewTarget,
        layer: &PaintLayer,
        edits: &mut dyn PreviewEditSink,
    ) -> PreviewEditOutcome {
        if let GestureKind::ObjectErase { scale, ref path } = self.kind
            && !path.is_empty()
        {
            let (m, opts) = (layer.mapping, layer.stroke_options);
            let fill_opt = ResolvedPaintFillOptions {
                closure_tolerance: self.fill_tolerance,
            };
            let (drawing, rev) = editable_drawing(edits, target);
            let g = geom::prepare_geometry(drawing, *rev, &opts, fill_opt, m.stroke, m.source_size);
            let mat = m.stroke.matrix();
            let swept: Vec<_> = path.iter().map(|(p, _)| mat.transform_point2(*p)).collect();
            let radii: Vec<_> = path
                .iter()
                .map(|(_, p)| stroke_diameter(opts, scale, *p) * 0.5)
                .collect();
            let hits = geom::hit_test_objects_sweep(&g, &swept, &radii);
            let changed = erase_objects(drawing, rev, &hits.stroke_ids, &hits.fill_ids);
            if changed {
                clear_selection(edits, target);
            }
            self.changed |= changed;
        }
        if self.changed {
            PreviewEditOutcome::committed(PreviewRefresh::ALL)
        } else {
            PreviewEditOutcome::UNCHANGED
        }
    }
}

fn apply_stroke_transform(
    m: PaintMapping,
    target: PreviewTarget,
    drag_slot: &mut Option<(StrokeTransformDrag, ResolvedTransform2D, Vec2)>,
    first_pos: Vec2,
    latest_pos: Vec2,
    edits: &mut dyn PreviewEditSink,
) -> bool {
    let Some(item) = m.screen_to_item(latest_pos) else {
        return false;
    };
    let (drag, start, start_item) = *drag_slot.get_or_insert_with(|| {
        let drag = hit_stroke_transform_handle(m, first_pos).unwrap_or(StrokeTransformDrag::Move);
        (drag, m.stroke, m.screen_to_item(first_pos).unwrap_or(item))
    });
    let time = edits.keyframe_time();
    let paint = paint_mut(edits, target);
    let t = &mut paint.stroke_transform;
    let changed = match drag {
        StrokeTransformDrag::Move => {
            set_timeline_value(&mut t.position, time, start.position + item - start_item)
        }
        StrokeTransformDrag::Anchor => {
            let Some(inv) = try_inverse(start.matrix()) else {
                return false;
            };
            let anchor = inv.transform_point2(item);
            let moved = ((anchor - start.anchor) * start.scale)
                .rotate(Vec2::from_angle(start.rotation_degrees.to_radians()));
            set_timeline_value(&mut t.position, time, start.position + moved)
                | set_timeline_value(&mut t.anchor, time, anchor)
        }
        StrokeTransformDrag::Scale { x, y } => {
            let rot = Vec2::from_angle(-start.rotation_degrees.to_radians());
            let (loc, sloc) = (
                (item - start.position).rotate(rot),
                (start_item - start.position).rotate(rot),
            );
            let scale = Vec2::new(
                if x {
                    scale_component(loc.x, sloc.x, start.scale.x)
                } else {
                    start.scale.x
                },
                if y {
                    scale_component(loc.y, sloc.y, start.scale.y)
                } else {
                    start.scale.y
                },
            );
            set_timeline_value(&mut t.scale, time, scale)
        }
        StrokeTransformDrag::Rotate { start_angle } => {
            let Some(angle) = vector_angle_degrees(item - start.position) else {
                return false;
            };
            set_timeline_value(
                &mut t.rotation_degrees,
                time,
                start.rotation_degrees + normalized_angle_degrees(angle - start_angle),
            )
        }
    };
    if changed {
        bump_revision(&mut paint.revision);
    }
    changed
}

fn resolve_transform(
    t: &PaintTransform,
    mut vec: impl FnMut(&TimelineValue<Vec2>) -> Vec2,
    mut scalar: impl FnMut(&TimelineValue<f32>) -> f32,
) -> ResolvedTransform2D {
    ResolvedTransform2D {
        position: vec(&t.position),
        anchor: vec(&t.anchor),
        scale: vec(&t.scale),
        shear: vec(&t.shear),
        rotation_degrees: scalar(&t.rotation_degrees),
    }
}

fn editable_drawing(
    edits: &mut dyn PreviewEditSink,
    target: PreviewTarget,
) -> (&mut PaintDrawing, &mut u64) {
    let time = edits.keyframe_time();
    let paint = paint_mut(edits, target);
    let (drawing, _) = upsert_keyframe_mut(&mut paint.drawing, time, PaintDrawing::default);
    (drawing, &mut paint.revision)
}

fn upsert_keyframe_mut<T: TimelineValueType>(
    timeline: &mut TimelineValue<T>,
    time: Time,
    default_value: impl FnOnce() -> T,
) -> (&mut T, bool) {
    let mut changed_time = false;
    let current = match &mut timeline.base {
        TimelineBase::Const(c) => c,
        TimelineBase::Keyframes(keys) => {
            if let Some(key) = keys.iter_mut().find(|k| k.time().approx_eq(time)) {
                changed_time = key.time() != time;
                *key.time_mut() = time;
            } else {
                changed_time = true;
                keys.push(T::keyframe(time, default_value()));
            }
            keys.sort_by_key(|k| k.time());
            let idx = keys
                .iter()
                .position(|k| k.time() == time)
                .expect("timeline keyframe is missing");
            keys[idx].value_mut()
        }
    };
    (current, changed_time)
}

fn set_timeline_value<T: TimelineValueType + PartialEq>(
    timeline: &mut TimelineValue<T>,
    time: Time,
    value: T,
) -> bool {
    let (current, changed_time) = upsert_keyframe_mut(timeline, time, || value.clone());
    if *current == value {
        return changed_time;
    }
    *current = value;
    true
}

fn paint_mut(edits: &mut dyn PreviewEditSink, target: PreviewTarget) -> &mut PaintItem {
    edits
        .target_mut(target)
        .downcast_mut()
        .expect("paint preview target is not a PaintItem")
}

fn paint_state_mut(
    edits: &mut dyn PreviewEditSink,
    target: PreviewTarget,
) -> &mut PaintPreviewState {
    edits
        .extension_mut(target, PAINT_PREVIEW_STATE)
        .expect("paint preview state is missing")
        .downcast_mut()
        .expect("paint preview state has the wrong type")
}

fn clear_selection(edits: &mut dyn PreviewEditSink, target: PreviewTarget) {
    let state = paint_state_mut(edits, target);
    state.focused = None;
    state.selected.clear();
}

fn hit_point(drawing: &PaintDrawing, point: Vec2, radius: f32) -> Option<PaintPointSelection> {
    if let Some(h) = geom::hit_test_samples(drawing, Mat3::IDENTITY, point, radius) {
        return Some(PaintPointSelection::Stroke {
            stroke_id: h.stroke_id,
            sample_index: h.sample_index,
        });
    }
    let (max_d2, mut best) = (radius * radius, None::<(f32, PaintPointSelection)>);
    for f in &drawing.fills {
        for (bi, b) in f.loops.iter().enumerate() {
            for (pi, p) in b.iter().enumerate() {
                let d2 = p.distance_squared(point);
                if d2 <= max_d2 && best.is_none_or(|(d, _)| d2 < d) {
                    best = Some((
                        d2,
                        PaintPointSelection::Fill {
                            fill_id: f.id,
                            boundary_index: bi,
                            point_index: pi,
                        },
                    ));
                }
            }
        }
    }
    best.map(|(_, sel)| sel)
}

fn draw_adjust_nodes(
    painter: &PreviewCanvas,
    drawing: &PaintDrawing,
    m: &PaintMapping,
    state: &PaintPreviewState,
    selection_color: Color,
) {
    use PaintPointSelection as Sel;
    let conn = Paint::stroke(Stroke::new(
        Color::new(0.125, 0.5, 0.875, SELECTION_ALPHA),
        CONNECTION_WIDTH,
    ));
    let mut pts = Vec::new();
    for s in &drawing.strokes {
        pts.clear();
        pts.extend(
            s.points
                .iter()
                .map(|p| m.raw_to_screen.transform_point2(p.position)),
        );
        drawing::polyline(painter, &pts, false, conn);
    }
    for f in &drawing.fills {
        for b in &f.loops {
            pts.clear();
            pts.extend(b.iter().map(|p| m.raw_to_screen.transform_point2(*p)));
            drawing::polyline(painter, &pts, true, conn);
        }
    }
    let set: Option<HashSet<_>> =
        (state.selected.len() > 8).then(|| state.selected.iter().copied().collect());
    let (ring, focused, normal) = (
        Paint::fill(Color::new(1.0, 1.0, 1.0, 0.86)),
        Paint::fill(Color::new(1.0, 0.5, 0.0, 1.0)),
        Paint::fill(selection_color),
    );
    let draw = |raw: Vec2, sel: Sel| {
        let pos = m.raw_to_screen.transform_point2(raw);
        let on = set
            .as_ref()
            .map_or_else(|| state.selected.contains(&sel), |s| s.contains(&sel));
        let (outer, inner, fill) = if state.focused == Some(sel) {
            (7.0, 4.5, focused)
        } else if on {
            (6.0, 4.0, normal)
        } else {
            (5.0, 3.0, normal)
        };
        drawing::circle(painter, pos, outer, ring);
        drawing::circle(painter, pos, inner, fill);
    };
    for s in &drawing.strokes {
        for (i, p) in s.points.iter().enumerate() {
            draw(
                p.position,
                Sel::Stroke {
                    stroke_id: s.id,
                    sample_index: i,
                },
            );
        }
    }
    for f in &drawing.fills {
        for (bi, b) in f.loops.iter().enumerate() {
            for (pi, &p) in b.iter().enumerate() {
                draw(
                    p,
                    Sel::Fill {
                        fill_id: f.id,
                        boundary_index: bi,
                        point_index: pi,
                    },
                );
            }
        }
    }
}

fn draw_stroke_transform(painter: &PreviewCanvas, m: &PaintMapping, color: Color) {
    let bounds = m.bounds();
    let (stem, rotation) =
        preview::rotation_handle_segment(m.raw_to_screen, bounds, m.surface_rect);
    let anchor = m.item_to_screen.transform_point2(m.stroke.position);
    preview::draw_control_rect(painter, m.raw_to_screen, bounds, color);
    preview::draw_control_line(painter, stem, rotation, color);
    preview::draw_bounds_handles(painter, m.raw_to_screen, bounds, color);
    preview::draw_rotation_handle(painter, rotation);
    preview::draw_anchor(painter, anchor);
}

fn hit_stroke_transform_handle(m: PaintMapping, point: Vec2) -> Option<StrokeTransformDrag> {
    if preview::hit_keypoint(point, m.item_to_screen.transform_point2(m.stroke.position)) {
        return Some(StrokeTransformDrag::Anchor);
    }
    let (_, rotation) =
        preview::rotation_handle_segment(m.raw_to_screen, m.bounds(), m.surface_rect);
    if preview::hit_keypoint(point, rotation) {
        let start_angle = m
            .screen_to_item(point)
            .and_then(|p| vector_angle_degrees(p - m.stroke.position))
            .unwrap_or(m.stroke.rotation_degrees);
        return Some(StrokeTransformDrag::Rotate { start_angle });
    }
    preview::hit_bounds_handle(point, m.raw_to_screen, m.bounds()).map(|h| {
        let (x, y) = h.axes();
        StrokeTransformDrag::Scale {
            x: x != 0,
            y: y != 0,
        }
    })
}

fn stroke_diameter(options: ResolvedPaintStrokeOptions, scale: f32, pressure: Option<f32>) -> f32 {
    options.width * scale * geom::pressure_diameter_scale(options.thinning, pressure)
}
