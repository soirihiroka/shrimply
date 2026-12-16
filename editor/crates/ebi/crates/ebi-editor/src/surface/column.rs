//! Rectangular selections use shaped visual rows and unscrolled layout coordinates.
use super::{Editor, InputStamp, Key, KeyboardEvent, Vec2};
use crate::cursors::Selection;
use parley::{Cluster, editing::Cursor};

#[derive(Clone, Copy)]
pub(super) struct Column {
    pub(super) anchor: Vec2,
    end: Vec2,
    stamp: Option<InputStamp>,
}

impl Editor {
    pub(super) fn column_shortcut(&mut self, input: KeyboardEvent) -> bool {
        use Key::*;
        let m = input.modifiers;
        if !(m.shift
            && m.alt
            && m.primary()
            && self.is_script()
            && matches!(
                input.key,
                ArrowLeft | ArrowRight | ArrowUp | ArrowDown | PageUp | PageDown
            ))
        {
            return false;
        }
        self.remember_cursors();
        let caret = self.code_caret_rect();
        let point = Vec2::new(caret.left(), caret.center().y) - self.code_origin();
        let (anchor, mut end) = self
            .column
            .filter(|c| c.stamp == self.input_stamp())
            .map_or((point, point), |c| (c.anchor, c.end));
        let line = caret.height();
        let page = (self.height - line).max(line);
        match input.key {
            ArrowUp => end.y -= line,
            ArrowDown => end.y += line,
            PageUp => end.y -= page,
            PageDown => end.y += page,
            ArrowLeft | ArrowRight => {
                let x = if input.key == ArrowLeft {
                    end.x.next_down()
                } else {
                    end.x.next_up()
                };
                let layout = self.layout();
                let advance = Cluster::from_point(layout, x, end.y)
                    .map(|(cluster, _)| cluster.advance())
                    .filter(|&advance| advance > 0.)
                    .or_else(|| {
                        Cluster::from_point(layout, anchor.x, anchor.y)
                            .map(|(cluster, _)| cluster.advance())
                    })
                    .unwrap_or_default();
                end.x += if input.key == ArrowLeft {
                    -advance
                } else {
                    advance
                };
            }
            _ => unreachable!(),
        }
        self.select_column(anchor, end);
        self.reveal_caret();
        true
    }

    pub(super) fn select_column(&mut self, anchor: Vec2, mut end: Vec2) {
        self.buffer.commit_composition();
        self.layout();
        let layout = self.layout.as_ref().unwrap();
        let display = self.buffer.display();
        let line_index = |y: f32| {
            Cluster::from_point(layout, 0., y.max(0.)).map_or_else(
                || layout.len().saturating_sub(1),
                |(c, _)| c.path().line_index(),
            )
        };
        let start = line_index(anchor.y);
        let last = line_index(end.y);
        let mut rows = Vec::with_capacity(start.abs_diff(last) + 1);
        end.x = end.x.clamp(0., layout.full_width());
        for i in start.min(last)..=start.max(last) {
            let Some(line) = layout.get(i) else { continue };
            let metrics = line.metrics();
            let y = (metrics.block_min_coord + metrics.block_max_coord) * 0.5;
            let hit = |x: f32| {
                let byte = Cursor::from_point(layout, x.max(0.), y).index();
                display.source_byte(byte.min(display.text.len()))
            };
            rows.push(Selection {
                anchor: hit(anchor.x),
                caret: hit(end.x),
            });
            if i == last {
                end.y = y;
            }
        }
        if start > last {
            rows.reverse();
        }
        self.buffer.select_many(rows);
        self.column = Some(Column {
            anchor,
            end,
            stamp: self.input_stamp(),
        });
    }
}
