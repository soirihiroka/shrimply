//! High-performance recycled virtual list backed by a bounded slot arena of
//! row-local retained GPU layers (`Layer::draw_local`).
//!
//! Only visible rows plus a small overscan margin are ever laid out or painted.
//! Still-visible rows translate their cached GPU tiles without re-recording;
//! off-screen slots return to the arena free list and are reused for incoming rows.

use crate::{
    Frame, Layer, ScrollView, Theme, VirtualList,
    canvas::{Rect, Vec2},
};
use nori::virtual_list::{RecyclePool, VariableHeights};
use std::hash::Hash;

pub const DEFAULT_OVERSCAN: usize = 2;

pub struct RecycledList<A, K = (), T = nori_theme::ResolvedTheme> {
    pool: RecyclePool<Layer<A, K, T>>,
    overscan: usize,
}

impl<A, K, T> Default for RecycledList<A, K, T> {
    fn default() -> Self {
        Self {
            pool: RecyclePool::default(),
            overscan: DEFAULT_OVERSCAN,
        }
    }
}

fn edge_margins(view: ScrollView) -> (f32, f32) {
    (
        (view.content.top() - view.viewport.top()).max(0.0),
        (view.viewport.bottom() - view.content.bottom()).max(0.0),
    )
}

impl<A: Copy + Eq + Hash, K: Clone + PartialEq, T: Theme + Copy + PartialEq> RecycledList<A, K, T> {
    crate::setters!(overscan: usize);

    pub fn clear(&mut self) {
        self.pool.clear();
    }

    pub fn invalidate_all(&mut self) {
        self.pool.for_each_slot_mut(|layer| layer.invalidate());
    }

    fn render_slots(
        &mut self,
        ui: &mut Frame<'_, A, T>,
        view: ScrollView,
        visible: std::ops::Range<usize>,
        mut item_rect: impl FnMut(Rect, usize) -> Rect,
        mut props: impl FnMut(usize) -> K,
        mut render: impl FnMut(&mut Frame<'_, A, T>, usize, Rect),
    ) {
        view.clip(ui, |ui, content| {
            let mount = ui.controls.mount().cloned();
            if let Some(mount) = mount {
                let active_len = self
                    .pool
                    .sync(visible, || mount.layer(), |layer, _| layer.invalidate())
                    .len();
                for i in 0..active_len {
                    let (index, slot) = self.pool.active()[i];
                    let rect = item_rect(content, index);
                    let key = props(index);
                    self.pool
                        .slot_mut(slot)
                        .draw_local(ui, rect, &key, |ui, local| render(ui, index, local));
                }
            } else {
                for index in visible {
                    let rect = item_rect(content, index);
                    render(ui, index, rect);
                }
            }
        });
    }

    /// Render a uniform-height virtual list with O(1) visible-range calculation,
    /// overscan prefetch, and bounded slot-arena recycling.
    #[allow(clippy::too_many_arguments)]
    pub fn show_uniform(
        &mut self,
        ui: &mut Frame<'_, A, T>,
        view: impl Into<ScrollView>,
        scroll: &mut VirtualList,
        count: usize,
        row_height: f32,
        gap: f32,
        leading_space: f32,
        props: impl FnMut(usize) -> K,
        render: impl FnMut(&mut Frame<'_, A, T>, usize, Rect),
    ) {
        let view = view.into();
        let behavior = ui.theme.scroll_behavior();
        scroll.set_scroll_behavior(behavior);
        let total = (count as f32 * row_height - gap).max(0.0);
        scroll.set_extent(total, view.content.height());
        let offset = scroll.displaced_offset(behavior) - leading_space;
        let (top_margin, bottom_margin) = edge_margins(view);
        let visible = if count == 0 || row_height <= 0.0 || view.viewport.height() <= 0.0 {
            0..0
        } else {
            let start = ((offset - top_margin) / row_height).floor().max(0.0) as usize;
            let end = ((offset + view.content.height() + bottom_margin) / row_height)
                .ceil()
                .max(0.0) as usize;
            start.saturating_sub(self.overscan).min(count)..(end + self.overscan).min(count)
        };
        let item_height = (row_height - gap).max(0.0);
        self.render_slots(
            ui,
            view.scrolled(scroll),
            visible,
            |content, index| {
                Rect::from_min_size(
                    content.min + Vec2::new(0.0, index as f32 * row_height - offset),
                    Vec2::new(content.width(), item_height),
                )
            },
            props,
            render,
        );
    }

    /// Render a variable-height virtual list using a lazy O(log N) Fenwick height index
    /// and bounded slot-arena recycling. Unmeasured items lazily keep `estimated_height`
    /// until they enter the visible + overscan window.
    #[allow(clippy::too_many_arguments)]
    pub fn show_variable(
        &mut self,
        ui: &mut Frame<'_, A, T>,
        view: impl Into<ScrollView>,
        scroll: &mut VirtualList,
        heights: &mut VariableHeights,
        count: usize,
        estimated_height: f32,
        gap: f32,
        mut measure: impl FnMut(usize, f32) -> f32,
        props: impl FnMut(usize) -> K,
        render: impl FnMut(&mut Frame<'_, A, T>, usize, Rect),
    ) {
        let view = view.into();
        let behavior = ui.theme.scroll_behavior();
        scroll.set_scroll_behavior(behavior);
        let (top_margin, bottom_margin) = edge_margins(view);
        let visual_window = |off: f32| {
            let start = (off - top_margin).max(0.0);
            let end = (off + view.content.height() + bottom_margin).max(start);
            (start, end - start)
        };
        heights.reset(count, estimated_height, gap);
        let first_visible = heights.index_at(scroll.offset());
        let (start, span) = visual_window(scroll.offset());
        let visible = heights.visible_range(start, span, self.overscan);
        let mut anchor_delta = 0.0;
        for index in visible.clone() {
            let measured = measure(index, view.content.width());
            let delta = heights.set(index, measured);
            if index < first_visible {
                anchor_delta += delta;
            }
        }
        if anchor_delta != 0.0 {
            scroll.offset = (scroll.offset + anchor_delta).max(0.0);
        }
        scroll.set_extent(heights.total(), view.content.height());
        let offset = scroll.displaced_offset(behavior);
        let (start, span) = visual_window(offset);
        let visible = heights.visible_range(start, span, self.overscan);
        self.render_slots(
            ui,
            view.scrolled(scroll),
            visible,
            |content, index| {
                Rect::from_min_size(
                    content.min + Vec2::new(0.0, heights.offset_of(index) - offset),
                    Vec2::new(content.width(), heights.height(index)),
                )
            },
            props,
            render,
        );
    }
}
