//! Render pages once at native scale. During a transition, only their
//! transforms and opacity change. A paused Back gesture needs no frame clock.
use crate::{
    BackPreview, Frame, Theme,
    canvas::{Rect, ika_rect},
    math::canvas_size,
};
use ika::gpu::canvas::{Canvas, TileSampling, VectorTile};
use nori::animation::Instant;
use nori_theme::MaterialNavigation;
use panko::Affine2;
use std::hash::Hash;

pub struct PageTransition<P>(Option<Transition<P>>);

struct Transition<P> {
    other: P,
    motion: MaterialNavigation,
    gesture: Option<BackPreview>,
    start: Option<Instant>,
    tiles: [Option<VectorTile>; 2],
}

impl<P> Default for PageTransition<P> {
    fn default() -> Self {
        Self(None)
    }
}

impl<P> PageTransition<P> {
    pub fn start(&mut self, previous: P, motion: MaterialNavigation) {
        if let Some(active) = &mut self.0
            && active.start.is_none()
            && active.motion == motion
        {
            // Keep the same two layers and the last gesture pose on commit.
            active.other = previous;
            active.start = Some(Instant::now());
        } else {
            self.0 = Some(Transition {
                other: previous,
                motion,
                gesture: None,
                start: Some(Instant::now()),
                tiles: [None, None],
            });
        }
    }

    pub fn previewing(&self) -> bool {
        self.0.as_ref().is_some_and(|active| active.start.is_none())
    }

    pub fn cancel_preview(&mut self) {
        if self.previewing() {
            self.0 = None;
        }
    }

    /// The initial zero-progress sample is distinct from cancellation.
    pub fn preview(
        &mut self,
        back: BackPreview,
        motion: MaterialNavigation,
        parent: impl FnOnce() -> P,
    ) {
        if let Some(active) = &mut self.0
            && active.start.is_none()
        {
            active.gesture = Some(back);
        } else {
            self.0 = Some(Transition {
                other: parent(),
                motion,
                gesture: Some(back),
                start: None,
                tiles: [None, None],
            });
        }
    }

    /// Draw the current page for None, or the other side of the transition for Some.
    pub fn show<A: Copy + Eq + Hash, T: Theme + Copy>(
        &mut self,
        ui: &mut Frame<'_, A, T>,
        bounds: Rect,
        mut draw: impl FnMut(&mut Frame<'_, A, T>, Option<&mut P>),
    ) {
        let Some(active) = &mut self.0 else {
            return draw(ui, None);
        };
        let canvas = ui.painter.canvas();
        let scale = canvas.pixel_scale();
        let size = bounds.size() * scale;
        let preview = active.gesture.map(|back| {
            active.motion.preview(
                size,
                scale.x,
                back.interpolated(),
                back.swipe_edge == 1,
                back.delta_y,
            )
        });
        let poses = match active.start {
            Some(start) => active.motion.sample(start.elapsed(), size.x, preview),
            None => preview,
        };
        let Some(poses) = poses else {
            self.0 = None;
            return draw(ui, None);
        };
        ui.controls.animating |= active.start.is_some();
        let order = if active.motion == MaterialNavigation::Backward {
            [1, 0]
        } else {
            [0, 1]
        };
        ui.with_clip(bounds, |ui| {
            for i in order {
                let pose = poses[i];
                if pose.opacity <= 0. {
                    continue;
                }
                let tile = active.tiles[i].get_or_insert_with(|| {
                    let layer = Canvas::new(canvas_size(size));
                    layer.transform(Affine2::from_scale_angle_translation(
                        scale,
                        0.,
                        -bounds.min * scale,
                    ));
                    ui.on_canvas(&layer, |page| {
                        page.painter
                            .rect_filled(bounds, 0., page.colors().background);
                        let other = (i == 0) == active.start.is_some();
                        page.without_input(|page| draw(page, other.then_some(&mut active.other)));
                    });
                    layer.into_tile()
                });
                let dest = Rect::from_center_size(
                    bounds.center() + pose.offset / scale,
                    bounds.size() * pose.scale,
                );
                canvas.image_tile(
                    ika_rect(dest),
                    tile,
                    TileSampling::RetainedLinear,
                    pose.opacity,
                );
                if pose.veil > 0. {
                    let alpha = if ui.colors().dark { 0.8 } else { 0.2 };
                    ui.painter.rect_filled(
                        bounds,
                        0.,
                        ui.theme.modal_style().scrim.with_alpha(alpha * pose.veil),
                    );
                }
            }
        });
    }
}
