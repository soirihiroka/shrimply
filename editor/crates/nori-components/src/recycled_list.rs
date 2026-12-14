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
        viewport: Rect,
        visible: std::ops::Range<usize>,
        mut item_rect: impl FnMut(Rect, usize) -> Rect,
        mut props: impl FnMut(usize) -> K,
        mut render: impl FnMut(&mut Frame<'_, A, T>, usize, Rect),
    ) {
        ScrollView::new(viewport).clip(ui, |ui, content| {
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
        viewport: Rect,
        scroll: &mut VirtualList,
        count: usize,
        row_height: f32,
        gap: f32,
        leading_space: f32,
        props: impl FnMut(usize) -> K,
        render: impl FnMut(&mut Frame<'_, A, T>, usize, Rect),
    ) {
        let total = (count as f32 * row_height - gap).max(0.0);
        scroll.set_extent(total, viewport.height());
        let offset = scroll.displaced_offset(ui.theme.scroll_behavior()) - leading_space;
        let visible = if count == 0 || row_height <= 0.0 || viewport.height() <= 0.0 {
            0..0
        } else {
            let start = (offset / row_height).floor().max(0.0) as usize;
            let end = ((offset + viewport.height()) / row_height).ceil().max(0.0) as usize;
            start.saturating_sub(self.overscan).min(count)..(end + self.overscan).min(count)
        };
        let item_height = (row_height - gap).max(0.0);
        self.render_slots(
            ui,
            viewport,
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
        viewport: Rect,
        scroll: &mut VirtualList,
        heights: &mut VariableHeights,
        count: usize,
        estimated_height: f32,
        gap: f32,
        mut measure: impl FnMut(usize, f32) -> f32,
        props: impl FnMut(usize) -> K,
        render: impl FnMut(&mut Frame<'_, A, T>, usize, Rect),
    ) {
        heights.reset(count, estimated_height, gap);
        let first_visible = heights.index_at(scroll.offset());
        let visible = heights.visible_range(scroll.offset(), viewport.height(), self.overscan);
        let mut anchor_delta = 0.0;
        for index in visible.clone() {
            let measured = measure(index, viewport.width());
            let delta = heights.set(index, measured);
            if index < first_visible {
                anchor_delta += delta;
            }
        }
        if anchor_delta != 0.0 {
            scroll.offset = (scroll.offset + anchor_delta).max(0.0);
        }
        scroll.set_extent(heights.total(), viewport.height());
        let offset = scroll.displaced_offset(ui.theme.scroll_behavior());
        let visible = heights.visible_range(offset.max(0.0), viewport.height(), self.overscan);
        self.render_slots(
            ui,
            viewport,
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
