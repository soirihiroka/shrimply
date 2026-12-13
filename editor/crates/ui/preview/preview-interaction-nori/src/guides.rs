use ika::draw::{Corners, Path, Point, StrokeOptions};
use panko::{Affine2, IVec2, Vec2, vec2};
use shrimply_preview_provider_nori::{Cursor, PreviewCanvas, PreviewViewport, Rect, drawing};
use shrimply_project_document::project::{CanvasSize, PreviewGuides};

const RULER_SIZE_PX: f32 = 24.0;
const GUIDE_HIT_RADIUS_PX: f32 = 5.0;
const RULER_DIVISIONS: usize = 20;
const MAJOR_TICK_INTERVAL: i32 = 5;

pub fn padding_px(preview_padding_px: u32, visible: bool, fullscreen: bool) -> u32 {
    let padding = if fullscreen { 0 } else { preview_padding_px };
    if visible {
        padding.max(RULER_SIZE_PX as u32)
    } else {
        padding
    }
}

pub fn bounds(surface: Vec2, preview_padding_px: u32, visible: bool, fullscreen: bool) -> Rect {
    shrimply_preview_provider_nori::math::padded_preview_rect(
        surface,
        padding_px(preview_padding_px, visible, fullscreen),
    )
}

pub fn viewport(
    surface: IVec2,
    canvas: CanvasSize,
    preview_padding_px: u32,
    visible: bool,
    fullscreen: bool,
) -> PreviewViewport {
    crate::geometry::preview_viewport(
        surface,
        canvas,
        padding_px(preview_padding_px, visible, fullscreen),
    )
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

    fn point(self, value: f32) -> Vec2 {
        match self {
            Self::Vertical => vec2(value, 0.0),
            Self::Horizontal => vec2(0.0, value),
        }
    }

    const fn cursor(self) -> Cursor {
        match self {
            Self::Vertical => Cursor::ResizeHorizontal,
            Self::Horizontal => Cursor::ResizeVertical,
        }
    }
}

#[derive(Clone, Copy)]
struct GuideDrag {
    axis: GuideAxis,
    index: usize,
    original: Option<f32>,
}

impl GuideDrag {
    fn begin(
        guides: &mut PreviewGuides,
        viewport: PreviewViewport,
        position: Vec2,
    ) -> Option<Self> {
        if let Some(axis) = ruler_axis(position) {
            let list = axis.list_mut(guides);
            list.push(0.0);
            let drag = Self {
                axis,
                index: list.len() - 1,
                original: None,
            };
            drag.update(guides, viewport, position);
            return Some(drag);
        }
        Self::existing(guides, viewport, position)
    }

    fn existing(guides: &PreviewGuides, viewport: PreviewViewport, position: Vec2) -> Option<Self> {
        if position.x < RULER_SIZE_PX || position.y < RULER_SIZE_PX {
            return None;
        }
        GuideAxis::ALL
            .into_iter()
            .flat_map(|axis| {
                axis.list(guides)
                    .iter()
                    .copied()
                    .enumerate()
                    .filter_map(move |(index, value)| {
                        let coord =
                            viewport.canvas_point_to_screen(axis.point(value))[axis as usize];
                        let distance = (position[axis as usize] - coord).abs();
                        (distance <= GUIDE_HIT_RADIUS_PX).then_some((
                            distance,
                            Self {
                                axis,
                                index,
                                original: Some(value),
                            },
                        ))
                    })
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, drag)| drag)
    }

    fn update(self, guides: &mut PreviewGuides, viewport: PreviewViewport, position: Vec2) {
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

    fn finish(
        self,
        guides: &mut PreviewGuides,
        viewport: PreviewViewport,
        position: Vec2,
        moved: bool,
    ) -> bool {
        if position[self.axis as usize] < RULER_SIZE_PX {
            if self.original.is_none() {
                self.cancel(guides);
                false
            } else {
                self.axis.list_mut(guides).remove(self.index);
                true
            }
        } else if moved {
            self.update(guides, viewport, position);
            true
        } else {
            self.cancel(guides);
            false
        }
    }
}

#[derive(Default)]
pub(crate) struct GuideInput {
    drag: Option<GuideDrag>,
    origin: Option<Vec2>,
    moved: bool,
    cursor: Option<Cursor>,
    history_revision: Option<u64>,
}

impl GuideInput {
    fn synchronize_history(&mut self) {
        if self.history_revision.is_some_and(|revision| {
            revision != shrimply_project_document::project::history_revision()
        }) {
            self.drag = None;
            self.reset();
        }
    }

    pub fn pointer_move(
        &mut self,
        guides: &mut PreviewGuides,
        viewport: PreviewViewport,
        visible: bool,
        position: Vec2,
    ) {
        self.synchronize_history();
        if let Some(drag) = self.drag {
            self.moved |= self.origin.is_some_and(|origin| origin != position);
            drag.update(guides, viewport, position);
            return;
        }
        self.cursor = visible
            .then(|| {
                ruler_axis(position).map(GuideAxis::cursor).or_else(|| {
                    GuideDrag::existing(guides, viewport, position).map(|d| d.axis.cursor())
                })
            })
            .flatten();
    }

    pub fn pointer_press(
        &mut self,
        guides: &mut PreviewGuides,
        viewport: PreviewViewport,
        visible: bool,
        position: Vec2,
    ) -> bool {
        self.synchronize_history();
        if !visible || self.drag.is_some() {
            return false;
        }
        let Some(drag) = GuideDrag::begin(guides, viewport, position) else {
            return false;
        };
        self.drag = Some(drag);
        self.history_revision = Some(shrimply_project_document::project::history_revision());
        self.origin = Some(position);
        self.moved = false;
        self.cursor = Some(drag.axis.cursor());
        true
    }

    pub fn pointer_release(
        &mut self,
        guides: &mut PreviewGuides,
        viewport: PreviewViewport,
        position: Vec2,
    ) -> Option<bool> {
        self.synchronize_history();
        let drag = self.drag.take()?;
        let changed = drag.finish(guides, viewport, position, self.moved);
        self.reset();
        Some(changed)
    }

    pub fn pointer_cancel(&mut self, guides: &mut PreviewGuides) -> bool {
        self.synchronize_history();
        let Some(drag) = self.drag.take() else {
            return false;
        };
        drag.cancel(guides);
        self.reset();
        true
    }

    pub fn pointer_leave(&mut self) {
        if self.drag.is_none() {
            self.cursor = None;
        }
    }

    pub const fn active(&self) -> bool {
        self.drag.is_some()
    }

    pub const fn cursor(&self) -> Option<Cursor> {
        self.cursor
    }

    fn reset(&mut self) {
        self.history_revision = None;
        self.origin = None;
        self.moved = false;
        self.cursor = None;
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

pub fn draw(
    canvas: &PreviewCanvas,
    guides: &PreviewGuides,
    viewport: PreviewViewport,
    surface_rect: Rect,
) {
    if !guides.vertical.is_empty() || !guides.horizontal.is_empty() {
        let mut path = Path::builder();
        for &guide in &guides.vertical {
            let x = viewport.canvas_point_to_screen(vec2(guide, 0.0)).x;
            path.begin(Point::new(x, surface_rect.top() + RULER_SIZE_PX));
            path.line_to(Point::new(x, surface_rect.bottom()));
            path.end(false);
        }
        for &guide in &guides.horizontal {
            let y = viewport.canvas_point_to_screen(vec2(0.0, guide)).y;
            path.begin(Point::new(surface_rect.left() + RULER_SIZE_PX, y));
            path.line_to(Point::new(surface_rect.right(), y));
            path.end(false);
        }
        canvas.stroke(
            &path.build(),
            shrimply_preview_provider_nori::selection_color(),
            StrokeOptions::default().with_line_width(1.5),
        );
    }
    draw_rulers(canvas, viewport, surface_rect);
}

fn draw_rulers(canvas: &PreviewCanvas, viewport: PreviewViewport, surface_rect: Rect) {
    let content_rect = viewport.content_rect;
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
    for (axis, start_pt, end_pt) in [
        (
            GuideAxis::Vertical,
            vec2(surface_rect.left(), content_rect.top()),
            vec2(surface_rect.right(), content_rect.top()),
        ),
        (
            GuideAxis::Horizontal,
            vec2(content_rect.left(), surface_rect.top()),
            vec2(content_rect.left(), surface_rect.bottom()),
        ),
    ] {
        let i = axis as usize;
        let step = viewport.canvas_size[i] / RULER_DIVISIONS as f32;
        let first = viewport.screen_point_to_canvas(start_pt)[i].div_euclid(step) as i32;
        let last = (viewport.screen_point_to_canvas(end_pt)[i] / step).ceil() as i32;
        let min_screen = surface_rect.min[i] + RULER_SIZE_PX;
        for index in first..=last {
            let major = index.rem_euclid(MAJOR_TICK_INTERVAL) == 0;
            let tick = if major { 9.0 } else { 5.0 };
            let value = index as f32 * step;
            let pos = viewport.canvas_point_to_screen(axis.point(value))[i];
            if pos <= min_screen {
                continue;
            }
            let (a, b) = if axis == GuideAxis::Vertical {
                (vec2(pos, RULER_SIZE_PX - tick), vec2(pos, RULER_SIZE_PX))
            } else {
                (vec2(RULER_SIZE_PX - tick, pos), vec2(RULER_SIZE_PX, pos))
            };
            ticks.begin(Point::new(a.x, a.y));
            ticks.line_to(Point::new(b.x, b.y));
            ticks.end(false);
            has_ticks = true;
            if major {
                use std::fmt::Write as _;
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
