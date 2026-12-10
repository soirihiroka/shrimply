//! Single-line editing with shared Rust shaping and visual cursor movement.
use crate::canvas::{Color, FontId, Rect, TimelinePainter, Vec2, text_layout_with_style, vec2};
use ika_fonts::portable::{Affinity, Cursor, Selection};
use std::ops::Range;

#[derive(Clone, Copy)]
pub enum Movement {
    Character(i32),
    Word(i32),
    End(i32),
}

#[derive(Clone, Default)]
struct Edit {
    text: String,
    cursor: usize,
    anchor: usize,
    affinity: Affinity,
    anchor_affinity: Affinity,
}

pub struct TextEntry {
    current: Edit,
    past: Vec<Edit>,
    future: Vec<Edit>,
    gesture: Option<SelectionGesture>,
    offset: f32,
    font: ika_fonts::typography::TextStyle,
}

#[derive(Clone)]
enum SelectionGesture {
    Characters,
    Word(Range<usize>),
    Line,
    Existing(usize),
}

impl TextEntry {
    pub fn new(text: String) -> Self {
        let cursor = text.len();
        Self {
            current: Edit {
                text,
                cursor,
                anchor: cursor,
                ..Edit::default()
            },
            past: Vec::new(),
            future: Vec::new(),
            gesture: None,
            offset: 0.0,
            font: FontId::body().resolve(),
        }
    }

    pub fn text(&self) -> &str {
        &self.current.text
    }

    pub fn selection(&self) -> Range<usize> {
        let Edit { cursor, anchor, .. } = self.current;
        cursor.min(anchor)..cursor.max(anchor)
    }

    pub fn selected_text(&self) -> &str {
        &self.text()[self.selection()]
    }

    pub fn select_all(&mut self) {
        self.set_selection(self.text().len(), 0);
    }

    pub fn select_none(&mut self) {
        self.current.anchor = self.current.cursor;
        self.current.anchor_affinity = self.current.affinity;
    }

    fn set_selection(&mut self, cursor: usize, anchor: usize) {
        self.current.cursor = cursor;
        self.current.anchor = anchor;
        self.current.affinity = Affinity::Downstream;
        self.current.anchor_affinity = Affinity::Downstream;
    }

    pub fn insert(&mut self, text: &str) {
        let text = text
            .split(['\r', '\n'])
            .next()
            .unwrap_or_default()
            .replace('\t', "");
        self.replace(self.selection(), &text);
    }

    fn replace(&mut self, range: Range<usize>, text: &str) {
        if range.is_empty() && text.is_empty() {
            return;
        }
        let cursor = range.start + text.len();
        self.past.push(self.current.clone());
        self.future.clear();
        self.current.text.replace_range(range, text);
        self.set_selection(cursor, cursor);
    }

    pub fn undo(&mut self, redo: bool) {
        let (from, to) = if redo {
            (&mut self.future, &mut self.past)
        } else {
            (&mut self.past, &mut self.future)
        };
        if let Some(next) = from.pop() {
            to.push(std::mem::replace(&mut self.current, next));
        }
    }

    fn boundary(&self, index: usize, direction: i32, word: bool) -> usize {
        let text = self.text();
        let layout = text_layout_with_style(text, &self.font, None);
        let mut clusters = layout
            .paragraph
            .lines()
            .flat_map(|line| line.runs())
            .flat_map(|run| run.clusters())
            .map(|cluster| cluster.text_range())
            .collect::<Vec<_>>();
        clusters.sort_unstable_by_key(|cluster| cluster.start);
        let mut result = if direction < 0 { 0 } else { text.len() };
        for (position, cluster) in clusters.iter().enumerate() {
            let boundary = if word {
                let is_word = |range: &Range<usize>| {
                    text.get(range.clone())
                        .is_some_and(|part| part.chars().any(char::is_alphanumeric))
                };
                if !is_word(cluster) {
                    continue;
                }
                let neighbor = if direction < 0 {
                    position.checked_sub(1)
                } else {
                    Some(position + 1)
                };
                if neighbor
                    .and_then(|position| clusters.get(position))
                    .is_some_and(is_word)
                {
                    continue;
                }
                if direction < 0 {
                    cluster.start
                } else {
                    cluster.end
                }
            } else if direction < 0 {
                cluster.start
            } else {
                cluster.end
            };
            if direction < 0 && boundary < index {
                result = result.max(boundary);
            }
            if direction > 0 && boundary > index {
                result = result.min(boundary);
            }
        }
        result
    }

    fn word_at(&self, index: usize) -> Range<usize> {
        let layout = text_layout_with_style(self.text(), &self.font, None);
        let cursor = Cursor::from_byte_index(&layout.paragraph, index, Affinity::Downstream);
        Selection::word_from_point(
            &layout.paragraph,
            cursor.geometry(&layout.paragraph, 0.0).x0 as f32,
            0.0,
        )
        .text_range()
    }

    fn word_direction(&self, direction: i32) -> i32 {
        if text_layout_with_style(self.text(), &self.font, None)
            .paragraph
            .is_rtl()
        {
            -direction
        } else {
            direction
        }
    }

    fn visual_position(&self, index: usize) -> f32 {
        let layout = text_layout_with_style(self.text(), &self.font, None);
        Cursor::from_byte_index(&layout.paragraph, index, Affinity::Downstream)
            .geometry(&layout.paragraph, 0.0)
            .x0 as f32
    }

    pub fn move_cursor(&mut self, movement: Movement, extend: bool) {
        let range = self.selection();
        let cursor = self.current.cursor;
        let movement = match movement {
            Movement::Word(direction) => Movement::Word(self.word_direction(direction)),
            movement => movement,
        };
        let mut affinity = Affinity::Downstream;
        let anchor_affinity = self.current.anchor_affinity;
        let next = match movement {
            Movement::End(direction) => {
                if direction < 0 {
                    0
                } else {
                    self.text().len()
                }
            }
            Movement::Character(direction) if !extend && !range.is_empty() => {
                let start_left =
                    self.visual_position(range.start) <= self.visual_position(range.end);
                if start_left == (direction < 0) {
                    range.start
                } else {
                    range.end
                }
            }
            Movement::Word(direction) if !extend && !range.is_empty() => {
                if direction < 0 {
                    range.start
                } else {
                    range.end
                }
            }
            Movement::Word(direction) => {
                if direction < 0 {
                    self.boundary(cursor, -1, true)
                } else {
                    self.boundary(cursor, 1, true)
                }
            }
            Movement::Character(direction) => {
                let layout = text_layout_with_style(self.text(), &self.font, None);
                let cursor =
                    Cursor::from_byte_index(&layout.paragraph, cursor, self.current.affinity);
                let cursor = if direction < 0 {
                    cursor.previous_visual(&layout.paragraph)
                } else {
                    cursor.next_visual(&layout.paragraph)
                };
                affinity = cursor.affinity();
                cursor.index()
            }
        };
        self.set_selection(next, if extend { self.current.anchor } else { next });
        self.current.affinity = affinity;
        self.current.anchor_affinity = if extend { anchor_affinity } else { affinity };
    }

    pub fn delete(&mut self, backwards: bool, word: bool) {
        let mut range = self.selection();
        if range.is_empty() {
            let cursor = self.current.cursor;
            if backwards {
                range.start = self.boundary(cursor, -1, word);
            } else {
                range.end = self.boundary(cursor, 1, word);
            }
        }
        self.replace(range, "");
    }

    fn cursor_at(&self, entry: Rect, position: Vec2) -> Cursor {
        let layout = text_layout_with_style(self.text(), &self.font, None);
        let x = position.x - entry.left() + self.offset;
        Cursor::from_point(&layout.paragraph, x, 0.0)
    }

    pub fn press(&mut self, entry: Rect, position: Vec2, clicks: u8, shift: bool) {
        let cursor = self.cursor_at(entry, position);
        let index = cursor.index();
        let old = self.selection();
        self.gesture = Some(match clicks {
            3 => {
                self.select_all();
                SelectionGesture::Line
            }
            2 => {
                let word = self.word_at(index);
                self.set_selection(word.end, word.start);
                SelectionGesture::Word(word)
            }
            _ if shift => {
                let anchor = if index > old.end
                    || (old.contains(&index)
                        && self.text()[old.start..index].chars().count()
                            > self.text()[index..old.end].chars().count())
                {
                    old.start
                } else {
                    old.end
                };
                self.set_selection(index, anchor);
                SelectionGesture::Characters
            }
            _ if old.contains(&index) => SelectionGesture::Existing(index),
            _ => {
                self.set_selection(index, index);
                self.current.affinity = cursor.affinity();
                self.current.anchor_affinity = cursor.affinity();
                SelectionGesture::Characters
            }
        });
    }

    pub fn dragging(&self) -> bool {
        self.gesture.is_some()
    }

    pub fn drag(&mut self, entry: Rect, position: Vec2) {
        let cursor = self.cursor_at(entry, position);
        let index = cursor.index();
        match self.gesture.clone() {
            Some(SelectionGesture::Characters) => {
                self.current.cursor = index;
                self.current.affinity = cursor.affinity();
            }
            Some(SelectionGesture::Word(start)) => {
                let word = self.word_at(index);
                if index < start.start {
                    self.set_selection(word.start, start.end);
                } else {
                    self.set_selection(word.end, start.start);
                }
            }
            Some(SelectionGesture::Existing(anchor)) if index != anchor => {
                self.set_selection(index, anchor);
                self.gesture = Some(SelectionGesture::Characters);
            }
            _ => {}
        }
    }

    pub fn release(&mut self) {
        if let Some(SelectionGesture::Existing(index)) = self.gesture.take() {
            self.set_selection(index, index);
        }
    }

    pub fn draw(&mut self, painter: &TimelinePainter<'_>, bounds: Rect, style: EntryStyle<'_>) {
        let font = FontId::body();
        self.font = font.resolve();
        if bounds.width() <= 1.0 || bounds.height() <= 0.0 {
            return;
        }
        let layout = text_layout_with_style(self.text(), &self.font, None);
        let caret = Cursor::from_byte_index(
            &layout.paragraph,
            self.current.cursor,
            self.current.affinity,
        )
        .geometry(&layout.paragraph, 0.0)
        .x0 as f32;
        // Keep the caret visible without jumping back to the start of an overlong line.
        self.offset = self
            .offset
            .clamp((caret - bounds.width() + 1.0).max(0.0), caret.max(0.0));
        self.offset = self
            .offset
            .min((layout.size.x - bounds.width() + 1.0).max(0.0));
        let y = bounds.center().y - layout.size.y * 0.5;
        let origin = vec2(bounds.left() - self.offset, y);
        let painter = painter.with_clip_rect(bounds);
        if self.text().is_empty() {
            painter.system_text_ellipsized(
                bounds,
                style.placeholder,
                font,
                style.foreground.alpha_multiply(0.65),
            );
        } else {
            painter.draw_text(origin, &layout, style.foreground);
        }
        let selection = self.selection();
        if style.focused && !selection.is_empty() {
            let cursor =
                |index, affinity| Cursor::from_byte_index(&layout.paragraph, index, affinity);
            let selection = Selection::new(
                cursor(self.current.anchor, self.current.anchor_affinity),
                cursor(self.current.cursor, self.current.affinity),
            );
            for (region, _) in selection.geometry(&layout.paragraph) {
                let selected = Rect::from_xywh(
                    origin.x + region.x0 as f32,
                    origin.y + region.y0 as f32,
                    (region.x1 - region.x0) as f32,
                    (region.y1 - region.y0) as f32,
                );
                painter.rect_filled(selected, 0.0, style.selection_bg);
                painter
                    .with_clip_rect(selected)
                    .draw_text(origin, &layout, style.selection_fg);
            }
        } else if style.focused {
            let x = (origin.x + caret).min(bounds.right() - 1.0);
            painter.rect_filled(
                Rect::from_xywh(x, y, 1.0, layout.size.y),
                0.0,
                style.foreground,
            );
        }
    }
}

pub struct EntryStyle<'a> {
    pub placeholder: &'a str,
    pub focused: bool,
    pub foreground: Color,
    pub selection_bg: Color,
    pub selection_fg: Color,
}
