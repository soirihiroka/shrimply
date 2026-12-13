use std::fmt::Write as _;

use ika::draw::{Corners, Path, Point, StrokeOptions};
use panko::{Affine2, UVec2, Vec2, vec2};
use shrimply_preview_provider_nori::{
    Cursor, CursorUpdate, PointerButton, PointerEvent, PreviewCanvas, PreviewResponse,
    PreviewViewport, Rect, drawing, math,
};
use shrimply_project_document::project::{CanvasSize, PreviewGuides};

use crate::surface::Configuration;

const RULER_SIZE_PX: f32 = 24.0;
const GUIDE_HIT_RADIUS_PX: f32 = 5.0;
const RULER_DIVISIONS: usize = 20;
const MAJOR_TICK_INTERVAL: i32 = 5;

fn padding_px(cfg: Configuration) -> u32 {
    let p = if cfg.fullscreen { 0 } else { cfg.padding };
    if cfg.guides_visible {
        p.max(RULER_SIZE_PX as u32)
    } else {
        p
    }
}

pub(crate) fn bounds(cfg: Configuration) -> Rect {
    math::padded_preview_rect(cfg.size, padding_px(cfg))
}

pub(crate) fn viewport(cfg: Configuration, canvas: CanvasSize) -> PreviewViewport {
    let surface = cfg.size.round().as_ivec2();
    let content = math::video_content_rect(
        surface,
        UVec2::new(canvas.width, canvas.height),
        padding_px(cfg),
    );
    PreviewViewport::new(
        vec2(canvas.width.max(1) as f32, canvas.height.max(1) as f32),
        content,
    )
    .with_surface_rect(Rect::from_min_size(
        Vec2::ZERO,
        surface.max(panko::IVec2::ONE).as_vec2(),
    ))
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum GuideAxis {
    Vertical = 0,
    Horizontal = 1,
}

impl GuideAxis {
    const ALL: [Self; 2] = [Self::Vertical, Self::Horizontal];

    fn list(self, g: &PreviewGuides) -> &[f32] {
        if self == Self::Vertical {
            &g.vertical
        } else {
            &g.horizontal
        }
    }

    fn list_mut(self, g: &mut PreviewGuides) -> &mut Vec<f32> {
        if self == Self::Vertical {
            &mut g.vertical
        } else {
            &mut g.horizontal
        }
    }

    const fn cursor(self) -> Cursor {
        match self {
            Self::Vertical => Cursor::ResizeHorizontal,
            Self::Horizontal => Cursor::ResizeVertical,
        }
    }

    fn segment(self, pos: f32, a: f32, b: f32) -> (Point, Point) {
        if self == Self::Vertical {
            (Point::new(pos, a), Point::new(pos, b))
        } else {
            (Point::new(a, pos), Point::new(b, pos))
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
    fn update(&self, guides: &mut PreviewGuides, viewport: PreviewViewport, pos: Vec2) {
        let i = self.axis as usize;
        self.axis.list_mut(guides)[self.index] =
            viewport.screen_point_to_canvas(pos)[i].clamp(0.0, viewport.canvas_size[i]);
    }

    fn cancel(self, guides: &mut PreviewGuides) {
        let list = self.axis.list_mut(guides);
        match self.original {
            Some(v) => list[self.index] = v,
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
        let resp = |cursor| PreviewResponse {
            cursor,
            ..PreviewResponse::handled().redraw()
        };
        match event {
            PointerEvent::Begin(input)
                if input.button == PointerButton::Primary
                    && idle
                    && visible
                    && self.drag.is_none() =>
            {
                let pos = input.sample.position;
                let (axis, index, original) = if let Some(axis) = ruler_axis(pos) {
                    let list = axis.list_mut(guides);
                    list.push(0.0);
                    (axis, list.len() - 1, None)
                } else {
                    let (axis, index, value) = hit_guide(guides, viewport, pos)?;
                    (axis, index, Some(value))
                };
                let drag = ActiveDrag {
                    axis,
                    index,
                    original,
                    origin: pos,
                    moved: false,
                };
                if original.is_none() {
                    drag.update(guides, viewport, pos);
                }
                self.drag = Some(drag);
                self.cursor = Some(axis.cursor());
                Some((resp(CursorUpdate::Set(axis.cursor())), false))
            }
            PointerEvent::Hover(input) | PointerEvent::Samples { input, .. }
                if self.drag.is_some() =>
            {
                let drag = self.drag.as_mut()?;
                drag.moved |= drag.origin != input.sample.position;
                drag.update(guides, viewport, input.sample.position);
                Some((resp(CursorUpdate::Set(drag.axis.cursor())), false))
            }
            PointerEvent::Hover(input) => {
                let pos = input.sample.position;
                self.cursor = visible
                    .then(|| {
                        ruler_axis(pos).map(GuideAxis::cursor).or_else(|| {
                            hit_guide(guides, viewport, pos).map(|(a, _, _)| a.cursor())
                        })
                    })
                    .flatten();
                self.cursor.map(|c| {
                    (
                        PreviewResponse {
                            cursor: CursorUpdate::Set(c),
                            ..PreviewResponse::handled()
                        },
                        false,
                    )
                })
            }
            PointerEvent::End(input) => {
                let drag = self.drag.take()?;
                self.cursor = None;
                let pos = input.sample.position;
                let changed = if pos[drag.axis as usize] < RULER_SIZE_PX {
                    drag.axis.list_mut(guides).remove(drag.index);
                    drag.original.is_some()
                } else {
                    if drag.moved {
                        drag.update(guides, viewport, pos);
                    } else {
                        drag.cancel(guides);
                    }
                    drag.moved
                };
                Some((resp(CursorUpdate::Clear), changed))
            }
            PointerEvent::Cancel => self
                .cancel(guides)
                .then_some((resp(CursorUpdate::Clear), false)),
            _ => None,
        }
    }
}

fn ruler_axis(p: Vec2) -> Option<GuideAxis> {
    if p.y < RULER_SIZE_PX && p.x >= RULER_SIZE_PX {
        Some(GuideAxis::Horizontal)
    } else if p.x < RULER_SIZE_PX && p.y >= RULER_SIZE_PX {
        Some(GuideAxis::Vertical)
    } else {
        None
    }
}

fn hit_guide(
    guides: &PreviewGuides,
    vp: PreviewViewport,
    pos: Vec2,
) -> Option<(GuideAxis, usize, f32)> {
    if pos.x < RULER_SIZE_PX || pos.y < RULER_SIZE_PX {
        return None;
    }
    let (offset, scale) = (vp.content_rect.min, vp.content_rect.size() / vp.canvas_size);
    GuideAxis::ALL
        .into_iter()
        .flat_map(|axis| {
            let i = axis as usize;
            axis.list(guides)
                .iter()
                .copied()
                .enumerate()
                .filter_map(move |(idx, val)| {
                    let d = (pos[i] - (offset[i] + val * scale[i])).abs();
                    (d <= GUIDE_HIT_RADIUS_PX).then_some((d, (axis, idx, val)))
                })
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, hit)| hit)
}

pub(crate) fn draw(
    canvas: &PreviewCanvas,
    guides: &PreviewGuides,
    vp: PreviewViewport,
    surface: Rect,
) {
    let (offset, scale) = (vp.content_rect.min, vp.content_rect.size() / vp.canvas_size);
    if !guides.vertical.is_empty() || !guides.horizontal.is_empty() {
        let mut path = Path::builder();
        for axis in GuideAxis::ALL {
            let (lo, hi) = if axis == GuideAxis::Vertical {
                (surface.top() + RULER_SIZE_PX, surface.bottom())
            } else {
                (surface.left() + RULER_SIZE_PX, surface.right())
            };
            let i = axis as usize;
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
    let theme = shrimply_cross_ui_theme::current();
    for strip in [
        Rect::from_min_size(surface.min, vec2(surface.width(), RULER_SIZE_PX)),
        Rect::from_min_size(
            surface.min + Vec2::Y * RULER_SIZE_PX,
            vec2(RULER_SIZE_PX, (surface.height() - RULER_SIZE_PX).max(0.0)),
        ),
    ] {
        canvas.rect(
            drawing::path_rect(strip),
            Corners::Round(0.0),
            theme.sidebar_bg,
        );
    }
    let mut ticks = Path::builder();
    let mut has_ticks = false;
    let mut label = String::new();
    for axis in GuideAxis::ALL {
        let i = axis as usize;
        let step = vp.canvas_size[i] / RULER_DIVISIONS as f32;
        let first = ((surface.min[i] - offset[i]) / scale[i]).div_euclid(step) as i32;
        let last = (((surface.max[i] - offset[i]) / scale[i]) / step).ceil() as i32;
        let min_screen = surface.min[i] + RULER_SIZE_PX;
        for index in first..=last {
            let major = index.rem_euclid(MAJOR_TICK_INTERVAL) == 0;
            let value = index as f32 * step;
            let pos = offset[i] + value * scale[i];
            if pos <= min_screen {
                continue;
            }
            let (a, b) = axis.segment(
                pos,
                RULER_SIZE_PX - if major { 9.0 } else { 5.0 },
                RULER_SIZE_PX,
            );
            ticks.begin(a);
            ticks.line_to(b);
            ticks.end(false);
            has_ticks = true;
            if major {
                label.clear();
                let _ = write!(label, "{value:.0}");
                if axis == GuideAxis::Vertical {
                    drawing::text_at(canvas, vec2(pos + 2.0, 2.0), &label, 9.0, theme.sidebar_fg);
                } else {
                    canvas.save();
                    canvas.transform(Affine2::from_scale_angle_translation(
                        Vec2::ONE,
                        std::f32::consts::FRAC_PI_2,
                        vec2(RULER_SIZE_PX - 3.0, pos + 2.0),
                    ));
                    drawing::text_at(canvas, Vec2::ZERO, &label, 9.0, theme.sidebar_fg);
                    canvas.restore();
                }
            }
        }
    }
    if has_ticks {
        canvas.stroke(
            &ticks.build(),
            theme.sidebar_fg,
            StrokeOptions::default().with_line_width(1.0),
        );
    }
}
