use std::fmt::Write as _;

use ika::draw::{Corners, Path, Point, StrokeOptions};
use panko::{Affine2, IVec2, UVec2, Vec2, vec2};
use shrimply_preview_provider_nori::{
    Cursor, CursorUpdate, PointerButton, PointerEvent, PreviewCanvas, PreviewResponse,
    PreviewViewport, Rect, drawing, math,
};
use shrimply_project_document::project::{CanvasSize, PreviewGuides};

const RULER_SIZE_PX: f32 = 24.0;
const GUIDE_HIT_RADIUS_PX: f32 = 5.0;
const RULER_DIVISIONS: usize = 20;
const MAJOR_TICK_INTERVAL: i32 = 5;

fn padding_px(preview_padding_px: u32, visible: bool, fullscreen: bool) -> u32 {
    let padding = if fullscreen { 0 } else { preview_padding_px };
    if visible {
        padding.max(RULER_SIZE_PX as u32)
    } else {
        padding
    }
}

pub(crate) fn bounds(
    surface: Vec2,
    preview_padding_px: u32,
    visible: bool,
    fullscreen: bool,
) -> Rect {
    math::padded_preview_rect(surface, padding_px(preview_padding_px, visible, fullscreen))
}

pub(crate) fn viewport(
    surface: IVec2,
    canvas: CanvasSize,
    preview_padding_px: u32,
    visible: bool,
    fullscreen: bool,
) -> PreviewViewport {
    let content_rect = math::video_content_rect(
        surface,
        UVec2::new(canvas.width, canvas.height),
        padding_px(preview_padding_px, visible, fullscreen),
    );
    PreviewViewport::new(
        vec2(canvas.width.max(1) as f32, canvas.height.max(1) as f32),
        content_rect,
    )
    .with_surface_rect(Rect::from_min_size(
        Vec2::ZERO,
        vec2(surface.x.max(1) as f32, surface.y.max(1) as f32),
    ))
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum GuideAxis {
    Vertical = 0,
    Horizontal = 1,
}

impl GuideAxis {
    const ALL: [Self; 2] = [Self::Vertical, Self::Horizontal];

    fn list(self, guides: &PreviewGuides) -> &[f32] {
        match self {
            Self::Vertical => &guides.vertical,
            Self::Horizontal => &guides.horizontal,
        }
    }

    fn list_mut(self, guides: &mut PreviewGuides) -> &mut Vec<f32> {
        match self {
            Self::Vertical => &mut guides.vertical,
            Self::Horizontal => &mut guides.horizontal,
        }
    }

    const fn cursor(self) -> Cursor {
        match self {
            Self::Vertical => Cursor::ResizeHorizontal,
            Self::Horizontal => Cursor::ResizeVertical,
        }
    }

    fn segment(self, pos: f32, a: f32, b: f32) -> (Point, Point) {
        match self {
            Self::Vertical => (Point::new(pos, a), Point::new(pos, b)),
            Self::Horizontal => (Point::new(a, pos), Point::new(b, pos)),
        }
    }
}

#[derive(Clone, Copy)]
struct ActiveDrag {
    axis: GuideAxis,
    index: usize,
    original: Option<f32>,
    origin: Vec2,
    moved: bool,
}

impl ActiveDrag {
    fn update(&self, guides: &mut PreviewGuides, viewport: PreviewViewport, position: Vec2) {
        let i = self.axis as usize;
        let canvas = viewport.screen_point_to_canvas(position);
        self.axis.list_mut(guides)[self.index] = canvas[i].clamp(0.0, viewport.canvas_size[i]);
    }

    fn cancel(self, guides: &mut PreviewGuides) {
        let list = self.axis.list_mut(guides);
        match self.original {
            Some(value) => list[self.index] = value,
            None => {
                list.remove(self.index);
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Guides {
    drag: Option<ActiveDrag>,
    cursor: Option<Cursor>,
}

impl Guides {
    pub const fn active(&self) -> bool {
        self.drag.is_some()
    }

    pub const fn cursor(&self) -> Option<Cursor> {
        self.cursor
    }

    pub fn leave(&mut self) {
        if self.drag.is_none() {
            self.cursor = None;
        }
    }

    pub fn cancel(&mut self, guides: &mut PreviewGuides) -> bool {
        let Some(drag) = self.drag.take() else {
            return false;
        };
        drag.cancel(guides);
        self.cursor = None;
        true
    }

    pub fn pointer(
        &mut self,
        guides: &mut PreviewGuides,
        viewport: PreviewViewport,
        visible: bool,
        idle: bool,
        event: PointerEvent<'_>,
    ) -> Option<(PreviewResponse, bool)> {
        let drag_response = |cursor| PreviewResponse {
            handled: true,
            redraw: true,
            cursor,
            ..PreviewResponse::IGNORED
        };
        match event {
            PointerEvent::Begin(input)
                if input.button == PointerButton::Primary
                    && idle
                    && visible
                    && self.drag.is_none() =>
            {
                let pos = input.sample.position;
                let drag = if let Some(axis) = ruler_axis(pos) {
                    let list = axis.list_mut(guides);
                    list.push(0.0);
                    let drag = ActiveDrag {
                        axis,
                        index: list.len() - 1,
                        original: None,
                        origin: pos,
                        moved: false,
                    };
                    drag.update(guides, viewport, pos);
                    drag
                } else {
                    let (axis, index, value) = hit_guide(guides, viewport, pos)?;
                    ActiveDrag {
                        axis,
                        index,
                        original: Some(value),
                        origin: pos,
                        moved: false,
                    }
                };
                self.drag = Some(drag);
                self.cursor = Some(drag.axis.cursor());
                Some((drag_response(CursorUpdate::Set(drag.axis.cursor())), false))
            }
            PointerEvent::Hover(input) => {
                let pos = input.sample.position;
                if let Some(drag) = &mut self.drag {
                    drag.moved |= drag.origin != pos;
                    drag.update(guides, viewport, pos);
                    return Some((drag_response(CursorUpdate::Set(drag.axis.cursor())), false));
                }
                self.cursor = visible
                    .then(|| {
                        ruler_axis(pos).map(GuideAxis::cursor).or_else(|| {
                            hit_guide(guides, viewport, pos).map(|(a, _, _)| a.cursor())
                        })
                    })
                    .flatten();
                self.cursor.map(|cursor| {
                    (
                        PreviewResponse {
                            handled: true,
                            cursor: CursorUpdate::Set(cursor),
                            ..PreviewResponse::IGNORED
                        },
                        false,
                    )
                })
            }
            PointerEvent::Samples { input, .. } if self.drag.is_some() => {
                let drag = self.drag.as_mut()?;
                drag.moved |= drag.origin != input.sample.position;
                drag.update(guides, viewport, input.sample.position);
                Some((drag_response(CursorUpdate::Set(drag.axis.cursor())), false))
            }
            PointerEvent::End(input) => {
                let drag = self.drag.take()?;
                self.cursor = None;
                let pos = input.sample.position;
                let changed = if pos[drag.axis as usize] < RULER_SIZE_PX {
                    if drag.original.is_none() {
                        drag.cancel(guides);
                        false
                    } else {
                        drag.axis.list_mut(guides).remove(drag.index);
                        true
                    }
                } else if drag.moved {
                    drag.update(guides, viewport, pos);
                    true
                } else {
                    drag.cancel(guides);
                    false
                };
                Some((drag_response(CursorUpdate::Clear), changed))
            }
            PointerEvent::Cancel => self
                .cancel(guides)
                .then_some((drag_response(CursorUpdate::Clear), false)),
            _ => None,
        }
    }
}

fn ruler_axis(position: Vec2) -> Option<GuideAxis> {
    if position.y < RULER_SIZE_PX && position.x >= RULER_SIZE_PX {
        Some(GuideAxis::Horizontal)
    } else if position.x < RULER_SIZE_PX && position.y >= RULER_SIZE_PX {
        Some(GuideAxis::Vertical)
    } else {
        None
    }
}

fn hit_guide(
    guides: &PreviewGuides,
    viewport: PreviewViewport,
    position: Vec2,
) -> Option<(GuideAxis, usize, f32)> {
    if position.x < RULER_SIZE_PX || position.y < RULER_SIZE_PX {
        return None;
    }
    let offset = viewport.content_rect.min;
    let scale = viewport.content_rect.size() / viewport.canvas_size;
    GuideAxis::ALL
        .into_iter()
        .flat_map(|axis| {
            let i = axis as usize;
            axis.list(guides)
                .iter()
                .copied()
                .enumerate()
                .filter_map(move |(index, value)| {
                    let distance = (position[i] - (offset[i] + value * scale[i])).abs();
                    (distance <= GUIDE_HIT_RADIUS_PX).then_some((distance, (axis, index, value)))
                })
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, hit)| hit)
}

pub(crate) fn draw(
    canvas: &PreviewCanvas,
    guides: &PreviewGuides,
    viewport: PreviewViewport,
    surface_rect: Rect,
) {
    let offset = viewport.content_rect.min;
    let scale = viewport.content_rect.size() / viewport.canvas_size;
    if !guides.vertical.is_empty() || !guides.horizontal.is_empty() {
        let mut path = Path::builder();
        for axis in GuideAxis::ALL {
            let i = axis as usize;
            let (lo, hi) = match axis {
                GuideAxis::Vertical => (surface_rect.top() + RULER_SIZE_PX, surface_rect.bottom()),
                GuideAxis::Horizontal => {
                    (surface_rect.left() + RULER_SIZE_PX, surface_rect.right())
                }
            };
            for &guide in axis.list(guides) {
                let (a, b) = axis.segment(offset[i] + guide * scale[i], lo, hi);
                path.begin(a);
                path.line_to(b);
                path.end(false);
            }
        }
        canvas.stroke(
            &path.build(),
            shrimply_preview_provider_nori::selection_color(),
            StrokeOptions::default().with_line_width(1.5),
        );
    }
    draw_rulers(canvas, viewport, surface_rect, offset, scale);
}

fn draw_rulers(
    canvas: &PreviewCanvas,
    viewport: PreviewViewport,
    surface_rect: Rect,
    offset: Vec2,
    scale: Vec2,
) {
    let theme = shrimply_cross_ui_theme::current();
    let (background, foreground) = (theme.sidebar_bg, theme.sidebar_fg);
    for strip in [
        Rect::from_min_size(surface_rect.min, vec2(surface_rect.width(), RULER_SIZE_PX)),
        Rect::from_min_size(
            surface_rect.min + Vec2::Y * RULER_SIZE_PX,
            vec2(
                RULER_SIZE_PX,
                (surface_rect.height() - RULER_SIZE_PX).max(0.0),
            ),
        ),
    ] {
        canvas.rect(drawing::path_rect(strip), Corners::Round(0.0), background);
    }
    let mut ticks = Path::builder();
    let mut has_ticks = false;
    let mut label = String::new();
    for axis in GuideAxis::ALL {
        let i = axis as usize;
        let step = viewport.canvas_size[i] / RULER_DIVISIONS as f32;
        let first = ((surface_rect.min[i] - offset[i]) / scale[i]).div_euclid(step) as i32;
        let last = (((surface_rect.max[i] - offset[i]) / scale[i]) / step).ceil() as i32;
        let min_screen = surface_rect.min[i] + RULER_SIZE_PX;
        for index in first..=last {
            let major = index.rem_euclid(MAJOR_TICK_INTERVAL) == 0;
            let tick = if major { 9.0 } else { 5.0 };
            let value = index as f32 * step;
            let pos = offset[i] + value * scale[i];
            if pos <= min_screen {
                continue;
            }
            let (a, b) = axis.segment(pos, RULER_SIZE_PX - tick, RULER_SIZE_PX);
            ticks.begin(a);
            ticks.line_to(b);
            ticks.end(false);
            has_ticks = true;
            if major {
                label.clear();
                let _ = write!(label, "{value:.0}");
                if axis == GuideAxis::Vertical {
                    drawing::text_at(canvas, vec2(pos + 2.0, 2.0), &label, 9.0, foreground);
                } else {
                    canvas.save();
                    canvas.transform(Affine2::from_scale_angle_translation(
                        Vec2::ONE,
                        std::f32::consts::FRAC_PI_2,
                        vec2(RULER_SIZE_PX - 3.0, pos + 2.0),
                    ));
                    drawing::text_at(canvas, Vec2::ZERO, &label, 9.0, foreground);
                    canvas.restore();
                }
            }
        }
    }
    if has_ticks {
        canvas.stroke(
            &ticks.build(),
            foreground,
            StrokeOptions::default().with_line_width(1.0),
        );
    }
}
