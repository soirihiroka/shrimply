//! Text editing with shared Rust shaping and visual cursor movement.
use crate::canvas::{Color, FontId, Rect, TimelinePainter, Vec2, text_layout_with_style, vec2};
use crate::next_revision;
use ika_fonts::portable::{Affinity, Cursor, Selection};
use nori::animation::Instant;
use std::{ops::Range, time::Duration};

#[derive(Clone, Copy, Default)]
pub struct CursorTimer(Option<(Instant, bool)>);

impl CursorTimer {
    pub fn restart(&mut self) {
        self.0 = Some((Instant::now(), true));
    }

    pub fn alpha(&mut self, active: bool, blink: CursorBlink) -> (f32, Option<Instant>) {
        if !active {
            self.0 = None;
            return (1., None);
        }
        let now = Instant::now();
        let (start, delay) = *self.0.get_or_insert((now, false));
        let (alpha, next) = blink.sample(now.saturating_duration_since(start), delay);
        (alpha, next.map(|interval| now + interval))
    }
}

/// GTK's four-phase insertion cursor. Static phases need just one timer.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CursorBlink {
    pub period: Duration,
    pub timeout: Duration,
}

impl Default for CursorBlink {
    fn default() -> Self {
        Self {
            period: Duration::from_millis(1200),
            timeout: Duration::from_secs(10),
        }
    }
}

impl CursorBlink {
    pub fn sample(self, elapsed: Duration, after_edit: bool) -> (f32, Option<Duration>) {
        if self.period.is_zero() || elapsed >= self.timeout {
            return (1., None);
        }
        let delay = if after_edit {
            self.period / 2
        } else {
            Duration::ZERO
        };
        let quarter = self.period / 4;
        let next = |time: Duration| Some(time.min(self.timeout - elapsed));
        if elapsed < delay {
            return (1., next(delay - elapsed + quarter));
        }
        let ticks = (elapsed - delay).as_nanos() % self.period.as_nanos();
        let phase = ticks as f32 / self.period.as_nanos() as f32;
        let remaining = |end: f32| next(self.period.mul_f32((end - phase).max(0.)));
        match phase {
            p if p < 0.25 => (1., remaining(0.25)),
            p if p < 0.5 => (2. - 4. * p, Some(Duration::ZERO)),
            p if p < 0.75 => (0., remaining(0.75)),
            p => (4. * p - 3., Some(Duration::ZERO)),
        }
    }
}

#[derive(Clone, Copy)]
pub enum Movement {
    Character(i32),
    Line(i32),
    LineEnd(i32),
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

struct Preedit {
    display: String,
    marked: Range<usize>,
    cursor: Option<(usize, usize)>,
}

#[derive(Clone, Copy)]
pub struct EntryGeometry {
    pub bounds: Rect,
    pub content: Rect,
    pub transform: panko::Affine2,
}

pub struct TextEntry {
    revision: u64,
    password: bool,
    read_only: bool,
    max_length: Option<usize>,
    pub(crate) geometry: Option<EntryGeometry>,
    preedit: Option<Preedit>,
    caret: Option<Rect>,
    blink: CursorTimer,
    current: Edit,
    past: Vec<Edit>,
    future: Vec<Edit>,
    gesture: Option<SelectionGesture>,
    offset: f32,
    pub(crate) multiline: Option<Box<crate::VirtualList>>,
    manual_scroll: Option<u64>,
    vertical: Option<(u64, Selection)>,
    font: ika_fonts::typography::TextStyle,
}

#[derive(Clone)]
enum SelectionGesture {
    Characters,
    Span {
        range: Range<usize>,
        paragraph: bool,
    },
    Existing(usize),
}

impl TextEntry {
    pub fn new(text: String) -> Self {
        let cursor = text.len();
        Self {
            revision: next_revision(),
            password: false,
            read_only: false,
            max_length: None,
            geometry: None,
            preedit: None,
            caret: None,
            blink: CursorTimer::default(),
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
            multiline: None,
            manual_scroll: None,
            vertical: None,
            font: FontId::body().resolve(),
        }
    }

    /// An opaque key for retained drawing. Includes the entry identity,
    /// selection and IME changes without copying text into a cache key.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// A selectable, wrapping label. It uses the same shaped paragraph for
    /// pointer hit testing, selection geometry and rendering as editable text.
    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// Maximum Unicode scalar count, including unselected text when pasting.
    pub fn max_length(mut self, limit: usize) -> Self {
        self.max_length = Some(limit);
        self
    }

    pub fn multiline(mut self) -> Self {
        self.multiline.get_or_insert_with(Box::default);
        self.revision = next_revision();
        self
    }

    pub fn is_multiline(&self) -> bool {
        self.multiline.is_some()
    }

    pub fn can_scroll(&self) -> bool {
        self.multiline
            .as_ref()
            .is_some_and(|list| list.limit() > 0.)
    }

    pub fn accessible_scrollbar(
        &self,
        label: &str,
        clip: Rect,
    ) -> Option<(nori_input::accesskit::Node, Rect)> {
        let (node, area) = crate::scrollbar::accessible_list(self.multiline.as_ref()?, label)?;
        let area = crate::math::clipped(area, Some(clip));
        (area.size().min_element() > 0.).then_some((node, area))
    }

    pub fn adjust_scrollbar(&mut self, request: &nori_input::accesskit::ActionRequest) -> bool {
        if let Some(list) = &mut self.multiline
            && crate::scrollbar::adjust_list(list, request)
        {
            self.scrolled();
            true
        } else {
            false
        }
    }

    pub fn scrollbar_hit(&self, position: Vec2) -> bool {
        self.multiline
            .as_ref()
            .is_some_and(|list| list.hit(position))
    }

    fn scrolled(&mut self) {
        self.revision = next_revision();
        self.manual_scroll = Some(self.revision);
    }

    /// Return false at an edge so the parent scroll view can take over.
    pub fn scroll_by(&mut self, pixels: f32) -> bool {
        if !self
            .multiline
            .as_mut()
            .is_some_and(|list| list.scroll(pixels, false))
        {
            return false;
        }
        self.scrolled();
        true
    }

    fn layout(&self, text: &str) -> std::rc::Rc<crate::canvas::CachedText> {
        let width = self
            .geometry
            .filter(|_| self.read_only || self.is_multiline())
            .map(|g| g.content.width().max(1.));
        text_layout_with_style(
            text,
            &self.font,
            width,
            self.read_only || self.is_multiline(),
        )
    }

    pub fn password(mut self, password: bool) -> Self {
        self.revision = next_revision();
        self.password = password;
        self
    }
    pub fn is_password(&self) -> bool {
        self.password
    }
    pub fn display_text(&self) -> std::borrow::Cow<'_, str> {
        Self::display(self.text(), self.password)
    }
    fn display(text: &str, password: bool) -> std::borrow::Cow<'_, str> {
        if password {
            "•".repeat(text.chars().count()).into()
        } else {
            text.into()
        }
    }
    fn byte_index(&self, character: usize) -> usize {
        self.text()
            .char_indices()
            .nth(character)
            .map_or(self.text().len(), |(i, _)| i)
    }

    /// Replace the transient marked string without changing the selection,
    /// undo history or value observed by the application. Offsets are UTF-8
    /// bytes relative to the marked string. A missing cursor hides the caret.
    pub fn set_preedit(&mut self, text: &str, cursor: Option<(usize, usize)>) {
        // Wayland clipboard helpers can briefly take keyboard focus. An IME
        // reset with no marked text leaves the current edit target unchanged.
        if self.read_only || (text.is_empty() && !self.composing()) {
            return;
        }
        self.revision = next_revision();
        if text.is_empty() {
            self.preedit = None;
            return;
        }
        self.gesture = None;
        let range = self.selection();
        let start = range.start;
        let mut display = self.current.text.clone();
        display.replace_range(range, text);
        self.preedit = Some(Preedit {
            display,
            marked: start..start + text.len(),
            cursor: cursor
                .filter(|&(a, b)| text.is_char_boundary(a) && text.is_char_boundary(b))
                .map(|(a, b)| (start + a, start + b)),
        });
    }

    pub fn composing(&self) -> bool {
        self.preedit.is_some()
    }

    /// Logical placement for the platform candidate window, after shaping
    /// and horizontal scrolling, in the same coordinate system as draw().
    /// Initialize the hit geometry of an end-aligned inline label on
    /// pointer down, before the first editable frame has been painted.
    pub fn mount_inline_end(&mut self, bounds: Rect) {
        let content = crate::TextField::content_bounds(bounds);
        self.offset = (self.layout(self.text()).size.x + 1. - content.width()).min(0.);
        self.geometry = Some(EntryGeometry {
            bounds,
            content,
            transform: panko::Affine2::IDENTITY,
        });
    }

    pub fn geometry(&self) -> Option<EntryGeometry> {
        self.geometry
    }

    pub fn caret_bounds(&self) -> Option<Rect> {
        self.caret
    }

    pub fn text(&self) -> &str {
        &self.current.text
    }

    /// UTF-8 offsets into display_text, which may have different byte lengths.
    pub fn display_selection(&self) -> Range<usize> {
        let range = self.selection();
        if !self.password {
            return range;
        }
        let masked = |byte| self.text()[..byte].chars().count() * '•'.len_utf8();
        masked(range.start)..masked(range.end)
    }

    pub fn selection(&self) -> Range<usize> {
        let Edit { cursor, anchor, .. } = self.current;
        cursor.min(anchor)..cursor.max(anchor)
    }

    /// Directional anchor and caret for text accessibility APIs. The editing
    /// model uses byte offsets, AccessKit counts Unicode characters.
    pub fn selection_chars(&self) -> [usize; 2] {
        [self.current.anchor, self.current.cursor].map(|byte| self.text()[..byte].chars().count())
    }

    pub fn select_chars(&mut self, anchor: usize, focus: usize) {
        // Assistive clients count scalar values. A requested endpoint may
        // fall inside a shaped cluster. Expand ranges outwards and place a
        // collapsed caret after the cluster, as for a trailing-edge click.
        let layout = (!self.password).then(|| self.layout(self.text()));
        let endpoint = |index, other| {
            let byte = self.byte_index(index);
            let Some(layout) = &layout else { return byte };
            let cursor = Cursor::from_byte_index(&layout.paragraph, byte, Affinity::Downstream);
            if index >= other
                && cursor.index() < byte
                && let Some(cluster) = cursor.downstream_cluster(&layout.paragraph)
            {
                cluster.text_range().end
            } else {
                cursor.index()
            }
        };
        self.set_selection(endpoint(focus, anchor), endpoint(anchor, focus));
        self.gesture = None;
    }

    pub fn selected_text(&self) -> &str {
        &self.text()[self.selection()]
    }

    pub fn select_all(&mut self) {
        self.set_selection(self.text().len(), 0);
    }

    pub fn select_none(&mut self) {
        self.revision = next_revision();
        self.preedit = None;
        self.current.anchor = self.current.cursor;
        self.current.anchor_affinity = self.current.affinity;
    }

    fn set_selection(&mut self, cursor: usize, anchor: usize) {
        self.revision = next_revision();
        self.blink.restart();
        self.preedit = None;
        self.current.cursor = cursor;
        self.current.anchor = anchor;
        self.current.affinity = Affinity::Downstream;
        self.current.anchor_affinity = Affinity::Downstream;
    }

    pub fn insert(&mut self, text: &str) {
        let range = self.selection();
        if self.is_multiline() {
            if text.contains('\r') {
                self.replace(range, &text.replace("\r\n", "\n").replace('\r', "\n"));
            } else {
                self.replace(range, text);
            }
        } else {
            let line = text.split(['\r', '\n']).next().unwrap_or_default();
            if line.contains('\t') {
                self.replace(range, &line.replace('\t', ""));
            } else {
                self.replace(range, line);
            }
        }
    }

    /// Keep a drag or other continuous edit in one undo step without
    /// remounting the field or taking focus away from the editing control.
    pub fn preview_value(&mut self, text: &str) {
        if self.read_only || self.text() == text {
            return;
        }
        self.gesture = None;
        self.current.text.clear();
        self.current.text.push_str(text);
        self.set_selection(text.len(), text.len());
        self.future.clear();
    }

    pub fn begin_value_edit(&mut self) {
        if self.read_only {
            return;
        }
        self.gesture = None;
        self.preedit = None;
        self.past.push(self.current.clone());
    }
    fn replace(&mut self, range: Range<usize>, text: &str) {
        if self.read_only || (range.is_empty() && text.is_empty()) {
            return;
        }
        let text = if let Some(limit) = self.max_length
            && !text.is_empty()
        {
            let retained = self.text()[..range.start].chars().count()
                + self.text()[range.end..].chars().count();
            let capacity = limit.saturating_sub(retained);
            if capacity == 0 {
                return;
            }
            text.char_indices()
                .nth(capacity)
                .map_or(text, |(end, _)| &text[..end])
        } else {
            text
        };
        let cursor = range.start + text.len();
        self.begin_value_edit();
        self.future.clear();
        self.current.text.replace_range(range, text);
        self.set_selection(cursor, cursor);
    }

    pub fn undo(&mut self, redo: bool) {
        if self.read_only {
            return;
        }
        self.revision = next_revision();
        self.gesture = None;
        self.blink.restart();
        self.preedit = None;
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
        if self.password {
            if word {
                return if direction < 0 { 0 } else { text.len() };
            }
            return if direction < 0 {
                text[..index]
                    .char_indices()
                    .next_back()
                    .map_or(0, |(i, _)| i)
            } else {
                index + text[index..].chars().next().map_or(0, char::len_utf8)
            };
        }
        let layout = self.layout(text);
        // Deletion is logical even in a visual RTL run. Follow only the
        // clusters being crossed, without collecting or sorting the paragraph.
        let cursor = Cursor::from_byte_index(&layout.paragraph, index, Affinity::Downstream);
        let backwards = direction < 0;
        let mut cluster = if backwards {
            cursor.upstream_cluster(&layout.paragraph)
        } else {
            cursor.downstream_cluster(&layout.paragraph)
        };
        let mut edge = index;
        let mut in_word = false;
        while let Some(current) = cluster {
            let range = current.text_range();
            let next = if backwards { range.start } else { range.end };
            if !word {
                return next;
            }
            if text[range].chars().any(char::is_alphanumeric) {
                in_word = true;
            } else if in_word {
                break;
            }
            edge = next;
            cluster = if backwards {
                current.previous_logical()
            } else {
                current.next_logical()
            };
        }
        edge
    }

    fn span_at(&self, point: Vec2, paragraph: bool) -> Range<usize> {
        if self.password || (paragraph && !self.is_multiline()) {
            return 0..self.text().len();
        }
        let layout = self.layout(self.text());
        if paragraph {
            return Selection::hard_line_from_point(&layout.paragraph, point.x, point.y)
                .text_range();
        }
        Selection::word_from_point(&layout.paragraph, point.x, point.y).text_range()
    }

    fn word_direction(&self, direction: i32) -> i32 {
        if self.password {
            return direction;
        }
        if self.layout(self.text()).paragraph.is_rtl() {
            -direction
        } else {
            direction
        }
    }

    fn visual_position(&self, index: usize) -> (f32, f32) {
        if self.password {
            return (0., index as f32);
        }
        let layout = self.layout(self.text());
        let rect = Cursor::from_byte_index(&layout.paragraph, index, Affinity::Downstream)
            .geometry(&layout.paragraph, 0.);
        (rect.y0 as f32, rect.x0 as f32)
    }

    pub fn move_cursor(&mut self, movement: Movement, extend: bool) {
        self.blink.restart();
        let range = self.selection();
        let cursor = self.current.cursor;
        let movement = match movement {
            Movement::Word(direction) => Movement::Word(self.word_direction(direction)),
            movement => movement,
        };
        let mut affinity = Affinity::Downstream;
        let mut vertical = None;
        let anchor_affinity = self.current.anchor_affinity;
        let next = match movement {
            Movement::Line(direction) | Movement::LineEnd(direction) => {
                let layout = self.layout(self.text());
                let at = Cursor::from_byte_index(&layout.paragraph, cursor, self.current.affinity);
                let selection = Selection::new(at, at);
                let next = if matches!(movement, Movement::Line(_)) {
                    // Parley keeps the desired x across short intermediate lines.
                    let moved = self
                        .vertical
                        .filter(|(revision, _)| *revision == self.revision)
                        .map_or(selection, |(_, s)| s)
                        .move_lines(&layout.paragraph, direction as isize, false);
                    vertical = Some(moved);
                    moved
                } else if direction < 0 {
                    selection.line_start(&layout.paragraph, false)
                } else {
                    selection.line_end(&layout.paragraph, false)
                }
                .focus();
                affinity = next.affinity();
                next.index()
            }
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
            Movement::Character(direction) if self.password => {
                self.boundary(cursor, direction, false)
            }
            Movement::Character(direction) => {
                let layout = self.layout(self.text());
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
        self.vertical = vertical.map(|s| (self.revision, s));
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

    fn origin(&self, bounds: Rect, height: f32) -> Vec2 {
        vec2(
            bounds.left() - self.offset,
            if let Some(list) = &self.multiline {
                bounds.top() - list.offset()
            } else {
                bounds.center().y - height * 0.5
            },
        )
    }

    fn cursor_at(&self, entry: Rect, position: Vec2) -> (usize, Affinity, Vec2) {
        let text = self.display_text();
        let layout = self.layout(&text);
        let local = position - self.origin(entry, layout.size.y);
        let cursor = Cursor::from_point(&layout.paragraph, local.x, local.y);
        let index = if self.password {
            self.byte_index(cursor.index() / '•'.len_utf8())
        } else {
            cursor.index()
        };
        (index, cursor.affinity(), local)
    }

    pub fn press(&mut self, entry: Rect, position: Vec2, clicks: u8, shift: bool) {
        if self
            .multiline
            .as_mut()
            .is_some_and(|list| list.begin_local_drag(position))
        {
            self.scrolled();
            return;
        }
        if self.preedit.take().is_some() {
            self.revision = next_revision();
        }
        let (index, affinity, point) = self.cursor_at(entry, position);
        let old = self.selection();
        self.gesture = Some(match clicks {
            2 | 3 => {
                let paragraph = clicks == 3;
                let range = self.span_at(point, paragraph);
                self.set_selection(range.end, range.start);
                SelectionGesture::Span { range, paragraph }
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
                self.current.affinity = affinity;
                self.current.anchor_affinity = affinity;
                SelectionGesture::Characters
            }
        });
    }

    pub fn dragging(&self) -> bool {
        self.gesture.is_some() || self.multiline.as_ref().is_some_and(|list| list.dragging())
    }

    pub fn drag(&mut self, entry: Rect, position: Vec2) {
        if self
            .multiline
            .as_mut()
            .is_some_and(|list| list.drag_local(position))
        {
            self.scrolled();
            return;
        }
        let (index, affinity, point) = self.cursor_at(entry, position);
        match self.gesture.clone() {
            Some(SelectionGesture::Characters) => {
                if self.current.cursor == index && self.current.affinity == affinity {
                    return;
                }
                self.revision = next_revision();
                self.current.cursor = index;
                self.current.affinity = affinity;
            }
            Some(SelectionGesture::Span {
                range: start,
                paragraph,
            }) => {
                let word = self.span_at(point, paragraph);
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
        if self.multiline.as_mut().is_some_and(|list| list.end_drag()) {
            self.scrolled();
            return;
        }
        if let Some(SelectionGesture::Existing(index)) = self.gesture.take() {
            self.set_selection(index, index);
        }
    }

    pub(crate) fn cursor_alpha(
        &mut self,
        focused: bool,
        blink: CursorBlink,
    ) -> (f32, Option<Instant>) {
        self.blink.alpha(
            focused && !self.composing() && self.selection().is_empty(),
            blink,
        )
    }

    pub(crate) fn draw(
        &mut self,
        painter: &TimelinePainter<'_>,
        bounds: Rect,
        style: EntryStyle<'_>,
    ) {
        let font = style.font;
        font.sync_style(&mut self.font);
        self.caret = None;
        if !style.focused {
            self.preedit = None;
        }
        if bounds.width() <= 1.0 || bounds.height() <= 0.0 {
            return;
        }
        let (text, anchor, cursor, affinity, anchor_affinity, show_cursor) =
            if let Some(mark) = &self.preedit {
                let (anchor, cursor) = mark.cursor.unwrap_or((mark.marked.end, mark.marked.end));
                (
                    mark.display.as_str(),
                    anchor,
                    cursor,
                    Affinity::Downstream,
                    Affinity::Downstream,
                    mark.cursor.is_some(),
                )
            } else {
                (
                    self.current.text.as_str(),
                    self.current.anchor,
                    self.current.cursor,
                    self.current.affinity,
                    self.current.anchor_affinity,
                    true,
                )
            };
        let empty = text.is_empty();
        if empty && !style.focused && self.multiline.is_none() {
            self.offset = 0.0;
            painter.draw_ellipsized(bounds, style.placeholder, font, style.placeholder_color);
            return;
        }
        let masked = Self::display(text, self.password);
        let layout = self.layout(&masked);
        let at = |offset, affinity| {
            let index = if self.password {
                text[..offset].chars().count() * '•'.len_utf8()
            } else {
                offset
            };
            Cursor::from_byte_index(&layout.paragraph, index, affinity)
        };
        let line = at(cursor, affinity).geometry(&layout.paragraph, 0.);
        let caret = line.x0 as f32;
        if let Some(list) = &mut self.multiline {
            list.set_extent(layout.size.y, bounds.height());
            if style.focused && self.manual_scroll != Some(self.revision) {
                list.reveal(line.y0 as f32..line.y1 as f32);
            }
        }
        // Keep the caret visible without jumping back to the start of an overlong line.
        self.offset = self
            .offset
            .clamp((caret - bounds.width() + 1.0).max(0.0), caret.max(0.0));
        self.offset = self
            .offset
            .min((layout.size.x - bounds.width() + 1.0).max(0.0));
        if self.read_only || self.is_multiline() {
            self.offset = 0.;
        } else if style.alignment > 0. && layout.size.x + 1. <= bounds.width() {
            self.offset = (layout.size.x + 1. - bounds.width()) * style.alignment;
        }
        let origin = self.origin(bounds, layout.size.y);
        let needs_clip = self.multiline.is_some()
            || self.offset != 0.0
            || layout.size.x > bounds.width()
            || layout.size.y > bounds.height();
        let clipped = needs_clip.then(|| painter.with_clip_rect(bounds));
        let painter = clipped.as_ref().unwrap_or(painter);
        if empty {
            painter.draw_ellipsized(bounds, style.placeholder, font, style.placeholder_color);
        } else {
            painter.draw_text(origin, &layout, style.foreground);
        }
        if !style.focused {
            return;
        }
        let x = (origin.x + caret).clamp(bounds.left(), bounds.right() - 1.0);
        let area = Rect::from_xywh(x, origin.y + line.y0 as f32, 1., (line.y1 - line.y0) as f32);
        self.caret =
            (!self.read_only && area.bottom() > bounds.top() && area.top() < bounds.bottom())
                .then_some(area);
        if anchor != cursor {
            let selection = Selection::new(at(anchor, anchor_affinity), at(cursor, affinity));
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
        } else if show_cursor && !self.read_only {
            painter.rect_filled(
                area,
                0.0,
                style.foreground.alpha_multiply(style.cursor_alpha),
            );
        }
        if let Some(mark) = &self.preedit {
            let selection = Selection::new(
                at(mark.marked.start, Affinity::Downstream),
                at(mark.marked.end, Affinity::Upstream),
            );
            for (region, _) in selection.geometry(&layout.paragraph) {
                painter.rect_filled(
                    Rect::from_xywh(
                        origin.x + region.x0 as f32,
                        origin.y + region.y1 as f32 - 1.0,
                        (region.x1 - region.x0) as f32,
                        1.0,
                    ),
                    0.0,
                    style.foreground,
                );
            }
        }
    }
}

pub(crate) struct EntryStyle<'a> {
    pub font: FontId,
    pub alignment: f32,
    pub cursor_alpha: f32,
    pub placeholder_color: Color,
    pub placeholder: &'a str,
    pub focused: bool,
    pub foreground: Color,
    pub selection_bg: Color,
    pub selection_fg: Color,
}
