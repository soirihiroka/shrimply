use std::{fmt::Write as _, time::Duration};

use ika::draw::{Corners, Path, Point, StrokeOptions};
use nori_ui::layout::Revealer;
use panko::{Affine2, UVec2, Vec2, vec2};
use shrimply_components_nori::layout::PANEL_ANIMATION_DURATION_MS;
use shrimply_preview_provider_nori::{
    Cursor, CursorUpdate, PointerButton, PointerEvent, PreviewCanvas, PreviewResponse,
    PreviewViewport, Rect, drawing, math,
};
use shrimply_project_document::project::{CanvasSize, PreviewGuides};

use crate::surface::{Configuration, Layout};

const RULER_SIZE_PX: f32 = 24.0;
const GUIDE_WIDTH_PX: f32 = 1.5;
const REMOVAL_OPACITY: f32 = 0.3;
const REMOVAL_FADE: Duration = Duration::from_millis(120);
const GUIDE_HIT_RADIUS_PX: f32 = 5.0;
const RULER_DIVISIONS: usize = 20;
const MAJOR_TICK_INTERVAL: i32 = 5;

pub(crate) fn layout(
    cfg: Configuration,
    canvas: CanvasSize,
    progress: f32,
) -> (PreviewViewport, Rect) {
    let padding = if cfg.fullscreen {
        0.0
    } else {
        cfg.padding as f32
    };
    let padding = padding + (RULER_SIZE_PX - padding).max(0.0) * progress;
    let surface = cfg.size.round().as_ivec2();
    let content =
        math::video_content_rect(surface, UVec2::new(canvas.width, canvas.height), padding);
    let fit = PreviewViewport::new(
        vec2(canvas.width.max(1) as f32, canvas.height.max(1) as f32),
        content,
    )
    .with_surface_rect(Rect::from_min_size(
        Vec2::ZERO,
        surface.max(panko::IVec2::ONE).as_vec2(),
    ));
    (fit, math::padded_preview_rect(cfg.size, padding))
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

    fn push_segment(self, path: &mut ika::draw::PathBuilder, pos: f32, a: f32, b: f32) {
        let (p0, p1) = if self == Self::Vertical {
            (Point::new(pos, a), Point::new(pos, b))
        } else {
            (Point::new(a, pos), Point::new(b, pos))
        };
        path.begin(p0);
        path.line_to(p1);
        path.end(false);
    }
}

struct ActiveDrag {
    axis: GuideAxis,
    index: usize,
    original: Option<f32>,
    position: Vec2,
    removal: Revealer,
    moved: bool,
}

impl ActiveDrag {
    fn removing(&self, ruler_size: f32) -> bool {
        self.position[self.axis as usize] < ruler_size
    }

    fn update(&self, guides: &mut PreviewGuides, vp: PreviewViewport) {
        let i = self.axis as usize;
        self.axis.list_mut(guides)[self.index] =
            vp.screen_point_to_canvas(self.position)[i].clamp(0.0, vp.canvas_size[i]);
    }

    fn cancel(&self, guides: &mut PreviewGuides) {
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
    reveal: Option<Revealer>,
    pub progress: f32,
    drag: Option<ActiveDrag>,
    cursor: Option<Cursor>,
}

impl Guides {
    pub fn advance(&mut self, visible: bool, animating: &mut bool) {
        let reveal = self.reveal.get_or_insert_with(|| Revealer::new(visible));
        self.progress = reveal.progress(
            animating,
            visible,
            Duration::from_millis(PANEL_ANIMATION_DURATION_MS.into()),
        );
    }

    pub fn reset_pointer(&mut self) {
        self.drag = None;
        self.cursor = None;
    }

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
        let ruler_size = RULER_SIZE_PX * self.progress;
        let hit = |pos| {
            if visible && ruler_size > 0.0 {
                hit_guide(guides, viewport, pos, ruler_size)
            } else {
                None
            }
        };
        let resp = |cursor| PreviewResponse {
            cursor,
            ..PreviewResponse::handled().redraw()
        };
        match event {
            PointerEvent::Begin(input)
                if input.button == PointerButton::Primary && idle && self.drag.is_none() =>
            {
                let pos = input.sample.position;
                let (axis, hit) = hit(pos)?;
                let list = axis.list_mut(guides);
                let original = hit.map(|index| list[index]);
                let index = hit.unwrap_or_else(|| {
                    list.push(0.0);
                    list.len() - 1
                });
                let drag = ActiveDrag {
                    axis,
                    index,
                    original,
                    position: pos,
                    removal: Revealer::default(),
                    moved: false,
                };
                if original.is_none() {
                    drag.update(guides, viewport);
                }
                self.drag = Some(drag);
                self.cursor = Some(axis.cursor());
                Some((resp(CursorUpdate::Set(axis.cursor())), false))
            }
            PointerEvent::Hover(input) | PointerEvent::Samples { input, .. }
                if self.drag.is_some() =>
            {
                let drag = self.drag.as_mut()?;
                drag.moved |= drag.position != input.sample.position;
                drag.position = input.sample.position;
                drag.update(guides, viewport);
                Some((resp(CursorUpdate::Set(drag.axis.cursor())), false))
            }
            PointerEvent::Hover(input) => {
                self.cursor = hit(input.sample.position).map(|(axis, _)| axis.cursor());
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
                let mut drag = self.drag.take()?;
                self.cursor = None;
                drag.position = input.sample.position;
                let changed = if drag.removing(ruler_size) {
                    drag.axis.list_mut(guides).remove(drag.index);
                    drag.original.is_some()
                } else {
                    if drag.moved {
                        drag.update(guides, viewport);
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

fn vp_scale(vp: PreviewViewport) -> (Vec2, Vec2) {
    (vp.content_rect.min, vp.content_rect.size() / vp.canvas_size)
}

fn hit_guide(
    guides: &PreviewGuides,
    vp: PreviewViewport,
    pos: Vec2,
    ruler_size: f32,
) -> Option<(GuideAxis, Option<usize>)> {
    match (pos.x < ruler_size, pos.y < ruler_size) {
        (true, true) => return None,
        (true, false) => return Some((GuideAxis::Vertical, None)),
        (false, true) => return Some((GuideAxis::Horizontal, None)),
        (false, false) => {}
    }
    let (offset, scale) = vp_scale(vp);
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
                    (d <= GUIDE_HIT_RADIUS_PX).then_some((d, (axis, Some(idx))))
                })
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, hit)| hit)
}

pub(crate) fn draw(
    canvas: &PreviewCanvas,
    theme: &nori_theme::Colors,
    guides: &PreviewGuides,
    layout: Layout,
    state: &mut Guides,
    animating: &mut bool,
) {
    let vp = layout.viewport;
    let surface = layout.surface_rect;
    let ruler_size = RULER_SIZE_PX * state.progress;
    let (offset, scale) = vp_scale(vp);
    let mut lines = None;
    let mut dragged = None;
    for axis in GuideAxis::ALL {
        let (lo, hi) = if axis == GuideAxis::Vertical {
            (surface.top() + ruler_size, surface.bottom())
        } else {
            (surface.left() + ruler_size, surface.right())
        };
        let i = axis as usize;
        for (index, &g) in axis.list(guides).iter().enumerate() {
            let mut pos = offset[i] + g * scale[i];
            let path = if state
                .drag
                .as_ref()
                .is_some_and(|d| d.axis == axis && d.index == index)
            {
                // Keep the drag hint visible even when zoom puts the canvas edge behind the ruler.
                pos = pos.max(ruler_size + GUIDE_WIDTH_PX * 0.5);
                &mut dragged
            } else {
                &mut lines
            };
            axis.push_segment(path.get_or_insert_with(Path::builder), pos, lo, hi);
        }
    }
    let stroke = |path: ika::draw::PathBuilder, opacity| {
        canvas.stroke(
            &path.build(),
            theme.accent_bg.alpha_multiply(state.progress * opacity),
            StrokeOptions::default().with_line_width(GUIDE_WIDTH_PX),
        );
    };
    if let Some(path) = lines {
        stroke(path, 1.0);
    }
    if let (Some(path), Some(drag)) = (dragged, &mut state.drag) {
        let fade = drag.removal.progress(
            animating,
            drag.moved && drag.removing(ruler_size),
            REMOVAL_FADE,
        );
        stroke(path, 1.0 - fade * (1.0 - REMOVAL_OPACITY));
    }
    for strip in [
        Rect::from_min_size(surface.min, vec2(surface.width(), ruler_size)),
        Rect::from_min_size(
            surface.min + Vec2::Y * ruler_size,
            vec2(ruler_size, (surface.height() - ruler_size).max(0.0)),
        ),
    ] {
        canvas.rect(
            drawing::path_rect(strip),
            Corners::Round(0.0),
            theme.sidebar_bg,
        );
    }
    let (mut ticks, mut has_ticks, mut label) = (Path::builder(), false, String::new());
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
            axis.push_segment(
                &mut ticks,
                pos,
                ruler_size - if major { 9.0 } else { 5.0 },
                ruler_size,
            );
            has_ticks = true;
            if major {
                label.clear();
                let _ = write!(label, "{value:.0}");
                if axis == GuideAxis::Vertical {
                    drawing::text_at(
                        canvas,
                        vec2(pos + 2.0, ruler_size - RULER_SIZE_PX + 2.0),
                        &label,
                        9.0,
                        theme.sidebar_fg,
                    );
                } else {
                    canvas.save();
                    canvas.transform(Affine2::from_scale_angle_translation(
                        Vec2::ONE,
                        std::f32::consts::FRAC_PI_2,
                        vec2(ruler_size - 3.0, pos + 2.0),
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
