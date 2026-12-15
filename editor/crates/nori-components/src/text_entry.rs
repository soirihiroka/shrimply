//! Text editing with shared Rust shaping, positioned OCR text, and AOSP touch controls.
mod overlay;
mod positioned;
mod touch;

pub use nori::animation::Instant;
pub use overlay::{ToolbarItem, draw_text_overlay};
pub use positioned::{PositionedLine, PositionedToken};
pub use touch::{
    CaretAnchor, DOUBLE_TAP_SLOP, DOUBLE_TAP_TIMEOUT, HandleKind, MOUSE_HIT_SLOP, OverlaySnapshot,
    TOUCH_HIT_SLOP, ToolbarCapabilities, TouchEventResult,
};

use crate::{
    canvas::{Color, FontId, Painter, Rect, Vec2, text_layout_with_style, vec2},
    math::{clipped, hbar},
    next_revision,
};
use ika_fonts::portable::{Affinity, Cursor, Selection, ShapedParagraph, VerticalLayout};
use std::{ops::Range, time::Duration};
use touch::{HANDLE_FADE_DELAY, LONG_PRESS_TIMEOUT};
use unicode_segmentation::UnicodeSegmentation;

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
    system_mask: bool,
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
    positioned: Option<positioned::PositionedText>,
    text_revision: u64,
    external_paragraph: Option<(u64, std::rc::Rc<ShapedParagraph>)>,
    touch: touch::TouchState,
}

enum LayoutKind {
    Cached(std::rc::Rc<crate::canvas::CachedText>),
    External(std::rc::Rc<ShapedParagraph>),
}

impl LayoutKind {
    fn horizontal(&self) -> Option<&ika_fonts::portable::Paragraph> {
        match self {
            Self::Cached(c) => Some(&c.paragraph),
            Self::External(p) => match p.as_ref() {
                ShapedParagraph::Horizontal(h) => Some(h),
                ShapedParagraph::Vertical(_) => None,
            },
        }
    }

    fn vertical(&self) -> Option<&VerticalLayout> {
        match self {
            Self::External(p) => match p.as_ref() {
                ShapedParagraph::Vertical(v) => Some(v),
                ShapedParagraph::Horizontal(_) => None,
            },
            Self::Cached(_) => None,
        }
    }

    fn height(&self) -> f32 {
        match self {
            Self::Cached(c) => c.size.y,
            Self::External(p) => p.height(),
        }
    }
}

fn clamp_char_boundary(text: &str, byte: usize) -> usize {
    let mut b = byte.min(text.len());
    while b > 0 && !text.is_char_boundary(b) {
        b -= 1;
    }
    b
}

fn parley_selection_rects(
    para: &ika_fonts::portable::Paragraph,
    start: Cursor,
    end: Cursor,
    origin: Vec2,
) -> Vec<Rect> {
    Selection::new(start, end)
        .geometry(para)
        .into_iter()
        .map(|(r, _)| {
            Rect::from_xywh(
                origin.x + r.x0 as f32,
                origin.y + r.y0 as f32,
                (r.x1 - r.x0) as f32,
                (r.y1 - r.y0) as f32,
            )
        })
        .collect()
}

fn vertical_column_at(v: &VerticalLayout, x: f32) -> Option<&ika_fonts::portable::VerticalColumn> {
    v.columns.iter().min_by(|a, b| {
        let dist = |c: &ika_fonts::portable::VerticalColumn| {
            if x < c.min_x {
                c.min_x - x
            } else if x > c.max_x {
                x - c.max_x
            } else {
                0.0
            }
        };
        dist(a).total_cmp(&dist(b))
    })
}

fn vertical_cursor_in_column(
    col: &ika_fonts::portable::VerticalColumn,
    text: &str,
    y: f32,
) -> usize {
    if col.clusters.is_empty() {
        return clamp_char_boundary(text, col.range.start);
    }
    for c in &col.clusters {
        if y <= c.max[1] {
            let mid = (c.min[1] + c.max[1]) * 0.5;
            return clamp_char_boundary(text, if y < mid { c.range.start } else { c.range.end });
        }
    }
    clamp_char_boundary(text, col.range.end)
}

fn vertical_cursor_at(v: &VerticalLayout, text: &str, local: Vec2) -> usize {
    vertical_column_at(v, local.x).map_or(0, |col| vertical_cursor_in_column(col, text, local.y))
}

fn vertical_column_index(v: &VerticalLayout, byte: usize, at_end: bool) -> Option<usize> {
    if v.columns.is_empty() {
        return None;
    }
    // For adjacent wrapped columns sharing boundary `byte` (Col 0 = 0..6, Col 1 = 6..12):
    // `at_end` belongs to the earlier column's end (`position`); start belongs to the later (`rposition`).
    if at_end {
        if let Some(i) = v
            .columns
            .iter()
            .position(|c| byte >= c.range.start && byte <= c.range.end)
        {
            return Some(i);
        }
    } else if let Some(i) = v
        .columns
        .iter()
        .rposition(|c| byte >= c.range.start && byte <= c.range.end)
    {
        return Some(i);
    }
    v.columns
        .iter()
        .enumerate()
        .min_by_key(|(_, c)| {
            if byte < c.range.start {
                c.range.start - byte
            } else {
                byte.saturating_sub(c.range.end)
            }
        })
        .map(|(i, _)| i)
}

fn vertical_caret_y(col: &ika_fonts::portable::VerticalColumn, byte: usize) -> f32 {
    if col.clusters.is_empty() {
        return col.min_y;
    }
    for c in &col.clusters {
        if byte <= c.range.start {
            return c.min[1];
        }
        if byte < c.range.end {
            let span = (c.range.end - c.range.start).max(1) as f32;
            let t = (byte - c.range.start) as f32 / span;
            return c.min[1] + (c.max[1] - c.min[1]) * t;
        }
    }
    col.clusters.last().map_or(col.min_y, |c| c.max[1])
}

fn vertical_caret_anchor(v: &VerticalLayout, byte: usize, at_end: bool) -> Option<CaretAnchor> {
    let col = &v.columns[vertical_column_index(v, byte, at_end)?];
    let y = vertical_caret_y(col, byte);
    // Horizontal caret bar across the vertical-rl column:
    // top = right edge, bottom = left edge -> down() = (-1, 0), right() = (0, 1).
    Some(CaretAnchor {
        top: vec2(col.max_x, y),
        bottom: vec2(col.min_x, y),
        is_rtl: false,
    })
}

fn vertical_selection_rects(v: &VerticalLayout, range: Range<usize>) -> Vec<Rect> {
    if range.is_empty() {
        return Vec::new();
    }
    let mut rects = Vec::new();
    for col in &v.columns {
        if col.range.end < range.start || col.range.start > range.end {
            continue;
        }
        let mut top = f32::INFINITY;
        let mut bottom = f32::NEG_INFINITY;
        for c in &col.clusters {
            if c.range.end > range.start && c.range.start < range.end {
                top = top.min(c.min[1]);
                bottom = bottom.max(c.max[1]);
            }
        }
        if top.is_finite() && bottom > top {
            rects.push(Rect::from_min_max(
                vec2(col.min_x, top),
                vec2(col.max_x, bottom),
            ));
        } else if col.clusters.is_empty()
            && range.start <= col.range.start
            && range.end > col.range.end
        {
            rects.push(Rect::from_min_max(
                vec2(col.min_x, col.min_y),
                vec2(col.max_x, col.max_y),
            ));
        }
    }
    rects
}

fn vertical_span_at(v: &VerticalLayout, text: &str, local: Vec2, paragraph: bool) -> Range<usize> {
    let Some(col) = vertical_column_at(v, local.x) else {
        return 0..text.len();
    };
    if paragraph {
        let idx = clamp_char_boundary(text, col.range.start);
        let start = text[..idx].rfind('\n').map_or(0, |i| i + 1);
        let end = text[idx..].find('\n').map_or(text.len(), |i| idx + i);
        return start..end;
    }
    let hit_start = col
        .clusters
        .iter()
        .find(|c| local.y <= c.max[1])
        .or_else(|| col.clusters.last())
        .map_or(col.range.start, |c| c.range.start);
    let idx = clamp_char_boundary(text, hit_start);
    for (start, word) in text.split_word_bound_indices() {
        let end = start + word.len();
        if idx >= start && idx < end {
            return start..end;
        }
    }
    text.split_word_bound_indices()
        .next_back()
        .map_or(0..text.len(), |(s, w)| s..s + w.len())
}

fn vertical_move_column(v: &VerticalLayout, text: &str, cursor: usize, dir: i32) -> usize {
    let Some(ci) = vertical_column_index(v, cursor, false) else {
        return clamp_char_boundary(text, cursor);
    };
    let y = vertical_caret_y(&v.columns[ci], cursor);
    let next_ci = (ci as isize + dir as isize).clamp(0, (v.columns.len() - 1) as isize) as usize;
    vertical_cursor_in_column(&v.columns[next_ci], text, y)
}

fn vertical_column_end(v: &VerticalLayout, text: &str, cursor: usize, dir: i32) -> usize {
    let Some(ci) = vertical_column_index(v, cursor, false) else {
        return clamp_char_boundary(text, cursor);
    };
    let r = &v.columns[ci].range;
    clamp_char_boundary(text, if dir < 0 { r.start } else { r.end })
}

fn grapheme_step(text: &str, index: usize, dir: i32) -> usize {
    let index = index.min(text.len());
    if dir < 0 {
        text[..index]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    } else {
        text[index..]
            .grapheme_indices(true)
            .next()
            .map_or(text.len(), |(_, g)| index + g.len())
    }
}

fn word_step(text: &str, index: usize, dir: i32) -> usize {
    let index = index.min(text.len());
    let mut in_word = false;
    let mut edge = index;
    if dir < 0 {
        for (start, g) in text[..index].grapheme_indices(true).rev() {
            if g.chars().any(char::is_alphanumeric) {
                in_word = true;
            } else if in_word {
                break;
            }
            edge = start;
        }
    } else {
        for (rel, g) in text[index..].grapheme_indices(true) {
            if g.chars().any(char::is_alphanumeric) {
                in_word = true;
            } else if in_word {
                break;
            }
            edge = index + rel + g.len();
        }
    }
    edge
}

const BULLET: &str = "•";
// SF Pro’s mediumsmallblackcircle. Both masks use three UTF-8 bytes
// per character, preserving the cursor and selection offset mapping.
const SYSTEM_MASK: &str = "\u{f79a}";
const MASK_64: &str = "••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••";

#[derive(Clone, Copy)]
enum SelectionGesture {
    Characters,
    Span {
        start: usize,
        end: usize,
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
            system_mask: false,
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
            positioned: None,
            text_revision: 0,
            external_paragraph: None,
            touch: touch::TouchState::default(),
        }
    }

    /// Bind an externally shaped paragraph (horizontal or native vertical, e.g., Preview TextItem)
    /// along with its layout-space bounds and layout-to-window transform.
    pub fn set_external_layout(
        &mut self,
        paragraph: std::rc::Rc<ShapedParagraph>,
        bounds: Rect,
        transform: panko::Affine2,
    ) {
        self.external_paragraph = Some((self.text_revision, paragraph));
        self.geometry = Some(EntryGeometry {
            bounds,
            content: bounds,
            transform,
        });
    }

    pub fn display_or_preedit(&self) -> &str {
        self.preedit
            .as_ref()
            .map_or(self.current.text.as_str(), |mark| mark.display.as_str())
    }

    /// Read-only text laid out over explicit normalized quads (e.g. OCR lines).
    pub fn positioned(lines: Vec<PositionedLine>) -> Self {
        let (text, positioned) = positioned::PositionedText::new(lines);
        let mut entry = Self::new(text).read_only();
        entry.current.cursor = 0;
        entry.current.anchor = 0;
        entry.positioned = Some(positioned);
        entry
    }

    pub fn is_positioned(&self) -> bool {
        self.positioned.is_some()
    }

    pub fn has_positioned_lines(&self) -> bool {
        self.positioned.as_ref().is_some_and(|p| !p.is_empty())
    }

    pub fn set_geometry(&mut self, geometry: EntryGeometry) {
        self.geometry = Some(geometry);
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
        let area = clipped(area, Some(clip));
        (!crate::math::is_empty(area)).then_some((node, area))
    }

    fn with_multiline_scroll(
        &mut self,
        action: impl FnOnce(&mut crate::VirtualList) -> bool,
    ) -> bool {
        if self.multiline.as_deref_mut().is_some_and(action) {
            self.scrolled();
            true
        } else {
            false
        }
    }

    pub fn adjust_scrollbar(&mut self, request: &nori_input::accesskit::ActionRequest) -> bool {
        self.with_multiline_scroll(|list| crate::scrollbar::adjust_list(list, request))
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
        self.with_multiline_scroll(|list| list.scroll(pixels, false))
    }

    fn layout(&self, text: &str) -> std::rc::Rc<crate::canvas::CachedText> {
        let wrap = self.read_only || self.is_multiline();
        let width = self
            .geometry
            .filter(|_| wrap)
            .map(|g| g.content.width().max(1.));
        text_layout_with_style(text, &self.font, width, wrap)
    }

    fn current_external(&self) -> Option<&std::rc::Rc<ShapedParagraph>> {
        self.external_paragraph
            .as_ref()
            .filter(|(rev, _)| *rev == self.text_revision)
            .map(|(_, p)| p)
    }

    fn active_paragraph(&self, text: &str) -> LayoutKind {
        if let Some(p) = self.current_external() {
            LayoutKind::External(std::rc::Rc::clone(p))
        } else {
            LayoutKind::Cached(self.layout(text))
        }
    }

    fn plain_paragraph(&self) -> Option<LayoutKind> {
        (!self.password).then(|| self.active_paragraph(self.text()))
    }

    fn to_display_offset(text: &str, offset: usize, password: bool) -> usize {
        if password {
            text[..offset].chars().count() * BULLET.len()
        } else {
            offset
        }
    }

    fn source_offset(&self, offset: usize) -> usize {
        if self.password {
            self.byte_index(offset / BULLET.len())
        } else {
            offset
        }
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
        // Accessibility and automation always use the standard bullet.
        self.display(self.text(), false)
    }

    fn layout_text(&self) -> std::borrow::Cow<'_, str> {
        self.display(self.text(), self.system_mask)
    }

    fn display<'a>(&self, text: &'a str, system_mask: bool) -> std::borrow::Cow<'a, str> {
        if !self.password {
            return text.into();
        }
        static SYSTEM_MASK_64: std::sync::LazyLock<String> =
            std::sync::LazyLock::new(|| SYSTEM_MASK.repeat(64));
        let mask = if system_mask {
            SYSTEM_MASK_64.as_str()
        } else {
            MASK_64
        };
        let count = text.chars().count();
        let bytes = count * BULLET.len();
        if bytes <= mask.len() {
            mask[..bytes].into()
        } else {
            mask[..BULLET.len()].repeat(count).into()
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
        self.text_revision = self.text_revision.wrapping_add(1);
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

    pub fn caret_window_bounds(&self) -> Option<Rect> {
        Some(crate::math::transform_rect(
            self.geometry?.transform,
            self.caret?,
        ))
    }

    pub fn text(&self) -> &str {
        &self.current.text
    }

    /// UTF-8 offsets into display_text, which may have different byte lengths.
    pub fn display_selection(&self) -> Range<usize> {
        let range = self.selection();
        Self::to_display_offset(self.text(), range.start, self.password)
            ..Self::to_display_offset(self.text(), range.end, self.password)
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
        let layout = self.plain_paragraph();
        let endpoint = |index, other| {
            let byte = self.byte_index(index);
            let Some(para) = layout.as_ref().and_then(LayoutKind::horizontal) else {
                return byte;
            };
            let cursor = Cursor::from_byte_index(para, byte, Affinity::Downstream);
            if index >= other
                && cursor.index() < byte
                && let Some(cluster) = cursor.downstream_cluster(para)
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
        let range = self.selection();
        if let Some(pos) = &self.positioned {
            &self.text()[pos.selected_byte_range(range)]
        } else {
            &self.text()[range]
        }
    }

    pub fn select_all(&mut self) {
        let keep_touch = self.touch.show_handles || self.touch.show_toolbar;
        self.set_selection_inner(self.text().len(), 0, !keep_touch);
        if keep_touch && !self.text().is_empty() {
            self.touch.show_handles = true;
            self.touch.show_toolbar = true;
            self.touch.insertion_fade_at = None;
        }
    }

    pub fn select_none(&mut self) {
        self.revision = next_revision();
        self.preedit = None;
        self.touch.clear_overlay();
        self.current.anchor = self.current.cursor;
        self.current.anchor_affinity = self.current.affinity;
    }

    fn reset_edit_state(&mut self, clear_gesture: bool) {
        self.revision = next_revision();
        self.blink.restart();
        self.preedit = None;
        if clear_gesture {
            self.gesture = None;
            self.touch.clear_overlay();
        }
    }

    fn set_selection(&mut self, cursor: usize, anchor: usize) {
        self.set_selection_inner(cursor, anchor, true);
    }

    fn set_selection_inner(&mut self, cursor: usize, anchor: usize, clear_touch: bool) {
        self.reset_edit_state(false);
        if clear_touch {
            self.touch.clear_overlay();
        }
        self.current.cursor = cursor;
        self.current.anchor = anchor;
        self.current.affinity = Affinity::Downstream;
        self.current.anchor_affinity = Affinity::Downstream;
    }

    pub fn insert(&mut self, text: &str) {
        let range = self.selection();
        if self.is_multiline() {
            if text.contains('\r') {
                let mut normalized = String::with_capacity(text.len());
                let mut chars = text.chars().peekable();
                while let Some(c) = chars.next() {
                    if c == '\r' {
                        chars.next_if_eq(&'\n');
                        normalized.push('\n');
                    } else {
                        normalized.push(c);
                    }
                }
                self.replace(range, &normalized);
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
        self.text_revision = self.text_revision.wrapping_add(1);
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
        self.text_revision = self.text_revision.wrapping_add(1);
        self.set_selection(cursor, cursor);
    }

    pub fn undo(&mut self, redo: bool) {
        if self.read_only {
            return;
        }
        self.reset_edit_state(true);
        let (from, to) = if redo {
            (&mut self.future, &mut self.past)
        } else {
            (&mut self.past, &mut self.future)
        };
        if let Some(next) = from.pop() {
            to.push(std::mem::replace(&mut self.current, next));
            self.text_revision = self.text_revision.wrapping_add(1);
        }
    }

    fn boundary(&self, index: usize, direction: i32, word: bool) -> usize {
        let text = self.text();
        let Some(layout) = self.plain_paragraph() else {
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
        };
        let Some(para) = layout.horizontal() else {
            return if word {
                word_step(text, index, direction)
            } else {
                grapheme_step(text, index, direction)
            };
        };
        let cursor = Cursor::from_byte_index(para, index, Affinity::Downstream);
        let backwards = direction < 0;
        let mut cluster = if backwards {
            cursor.upstream_cluster(para)
        } else {
            cursor.downstream_cluster(para)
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
        let Some(layout) = self
            .plain_paragraph()
            .filter(|_| !paragraph || self.is_multiline())
        else {
            return 0..self.text().len();
        };
        let range = if let Some(v) = layout.vertical() {
            vertical_span_at(v, self.text(), point, paragraph)
        } else {
            let para = layout.horizontal().expect("horizontal layout");
            if paragraph {
                Selection::hard_line_from_point(para, point.x, point.y).text_range()
            } else {
                Selection::word_from_point(para, point.x, point.y).text_range()
            }
        };
        let len = self.text().len();
        range.start.min(len)..range.end.min(len)
    }

    fn word_direction(&self, direction: i32) -> i32 {
        if self
            .plain_paragraph()
            .and_then(|l| l.horizontal().map(ika_fonts::portable::Paragraph::is_rtl))
            .unwrap_or(false)
        {
            -direction
        } else {
            direction
        }
    }

    fn selection_is_ltr(&self, range: &Range<usize>) -> bool {
        self.plain_paragraph().is_none_or(|layout| {
            let Some(para) = layout.horizontal() else {
                return true;
            };
            let pos = |i| {
                let r = Cursor::from_byte_index(para, i, Affinity::Downstream).geometry(para, 0.);
                (r.y0 as f32, r.x0 as f32)
            };
            pos(range.start) <= pos(range.end)
        })
    }

    pub fn move_cursor(&mut self, movement: Movement, extend: bool) {
        let range = self.selection();
        let cursor = self.current.cursor;
        let movement = match movement {
            Movement::Word(dir) => Movement::Word(self.word_direction(dir)),
            other => other,
        };
        let mut affinity = Affinity::Downstream;
        let mut vertical = None;
        let anchor_affinity = self.current.anchor_affinity;
        let next = match movement {
            Movement::Line(dir) | Movement::LineEnd(dir) => {
                let layout = self.active_paragraph(self.text());
                if let Some(v) = layout.vertical() {
                    if matches!(movement, Movement::Line(_)) {
                        vertical_move_column(v, self.text(), cursor, dir)
                    } else {
                        vertical_column_end(v, self.text(), cursor, dir)
                    }
                } else {
                    let para = layout.horizontal().expect("horizontal layout");
                    let at = Cursor::from_byte_index(para, cursor, self.current.affinity);
                    let sel = Selection::new(at, at);
                    let next = if matches!(movement, Movement::Line(_)) {
                        // Parley keeps the desired x across short intermediate lines.
                        let moved = self
                            .vertical
                            .filter(|(rev, _)| *rev == self.revision)
                            .map_or(sel, |(_, s)| s)
                            .move_lines(para, dir as isize, false);
                        vertical = Some(moved);
                        moved
                    } else if dir < 0 {
                        sel.line_start(para, false)
                    } else {
                        sel.line_end(para, false)
                    }
                    .focus();
                    affinity = next.affinity();
                    next.index()
                }
            }
            Movement::End(dir) => {
                if dir < 0 {
                    0
                } else {
                    self.text().len()
                }
            }
            Movement::Character(dir) if !extend && !range.is_empty() => {
                if self.selection_is_ltr(&range) == (dir < 0) {
                    range.start
                } else {
                    range.end
                }
            }
            Movement::Word(dir) if !extend && !range.is_empty() => {
                if dir < 0 {
                    range.start
                } else {
                    range.end
                }
            }
            Movement::Word(dir) => self.boundary(cursor, dir, true),
            Movement::Character(dir) if self.password => self.boundary(cursor, dir, false),
            Movement::Character(dir) => {
                let layout = self.active_paragraph(self.text());
                if let Some(para) = layout.horizontal() {
                    let c = Cursor::from_byte_index(para, cursor, self.current.affinity);
                    let c = if dir < 0 {
                        c.previous_visual(para)
                    } else {
                        c.next_visual(para)
                    };
                    affinity = c.affinity();
                    c.index()
                } else {
                    grapheme_step(self.text(), cursor, dir)
                }
            }
        };
        let next = clamp_char_boundary(self.text(), next);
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
        if self.external_paragraph.is_some() {
            return Vec2::ZERO;
        }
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
        let text = self.layout_text();
        let layout = self.active_paragraph(&text);
        let local = position - self.origin(entry, layout.height());
        if let Some(v) = layout.vertical() {
            return (
                vertical_cursor_at(v, self.text(), local),
                Affinity::Downstream,
                local,
            );
        }
        let para = layout.horizontal().expect("horizontal layout");
        let cursor = Cursor::from_point(para, local.x, local.y);
        (
            self.source_offset(cursor.index()).min(self.text().len()),
            cursor.affinity(),
            local,
        )
    }

    pub fn press(&mut self, entry: Rect, position: Vec2, clicks: u8, shift: bool) {
        self.press_at(entry, position, clicks, shift, true);
    }

    pub fn press_at(
        &mut self,
        entry: Rect,
        position: Vec2,
        clicks: u8,
        shift: bool,
        allow_scrollbar: bool,
    ) {
        let _ = self.press_hit(entry, position, clicks, shift, allow_scrollbar);
    }

    pub fn press_hit(
        &mut self,
        entry: Rect,
        position: Vec2,
        clicks: u8,
        shift: bool,
        allow_scrollbar: bool,
    ) -> bool {
        self.touch.clear_overlay();
        if allow_scrollbar
            && self
                .with_multiline_scroll(|list| list.hit(position) && list.begin_local_drag(position))
        {
            return true;
        }
        if self.preedit.take().is_some() {
            self.revision = next_revision();
            self.text_revision = self.text_revision.wrapping_add(1);
        }
        let Some((index, affinity)) = self.local_cursor_at(entry, position, MOUSE_HIT_SLOP) else {
            return false;
        };
        let old = self.selection();
        self.gesture = Some(match clicks {
            2 | 3 => {
                let paragraph = clicks == 3;
                let Some(range) = self.local_span_at(entry, position, paragraph, MOUSE_HIT_SLOP)
                else {
                    return false;
                };
                self.set_selection(range.end, range.start);
                SelectionGesture::Span {
                    start: range.start,
                    end: range.end,
                    paragraph,
                }
            }
            _ if shift => {
                let anchor = if self.positioned.is_some() && !old.is_empty() {
                    self.current.anchor
                } else if index > old.end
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
            _ if !self.is_positioned() && old.contains(&index) => SelectionGesture::Existing(index),
            _ => {
                self.set_selection(index, index);
                self.current.affinity = affinity;
                self.current.anchor_affinity = affinity;
                SelectionGesture::Characters
            }
        });
        true
    }

    pub fn dragging(&self) -> bool {
        self.gesture.is_some() || self.multiline.as_ref().is_some_and(|list| list.dragging())
    }

    pub fn drag(&mut self, entry: Rect, position: Vec2) -> bool {
        if self.with_multiline_scroll(|list| list.drag_local(position)) {
            return true;
        }
        let Some((index, affinity)) = self.local_cursor_at(entry, position, f32::INFINITY) else {
            return false;
        };
        let before = (
            self.current.cursor,
            self.current.anchor,
            self.current.affinity,
        );
        match self.gesture {
            Some(SelectionGesture::Characters) => {
                if self.current.cursor != index || self.current.affinity != affinity {
                    self.revision = next_revision();
                    self.current.cursor = index;
                    self.current.affinity = affinity;
                }
            }
            Some(SelectionGesture::Span {
                start,
                end,
                paragraph,
            }) => {
                if let Some(word) = self.local_span_at(entry, position, paragraph, f32::INFINITY) {
                    if word.start < start {
                        self.set_selection(word.start, end);
                    } else {
                        self.set_selection(word.end, start);
                    }
                }
            }
            Some(SelectionGesture::Existing(anchor)) if index != anchor => {
                self.set_selection(index, anchor);
                self.gesture = Some(SelectionGesture::Characters);
            }
            _ => {}
        }
        before
            != (
                self.current.cursor,
                self.current.anchor,
                self.current.affinity,
            )
    }

    pub fn release(&mut self) {
        if self.with_multiline_scroll(|list| list.end_drag()) {
            return;
        }
        if let Some(SelectionGesture::Existing(index)) = self.gesture.take() {
            self.set_selection(index, index);
        }
    }

    pub fn mapped_quads(&self, map: impl Fn([[f32; 2]; 4]) -> [Vec2; 4]) -> Vec<[Vec2; 4]> {
        self.positioned
            .as_ref()
            .map(|p| p.mapped_quads(self.selection(), map).collect())
            .unwrap_or_default()
    }

    pub fn draw_positioned_selection(
        &self,
        canvas: &ika::gpu::canvas::Canvas,
        content: Rect,
        fill: Color,
    ) {
        if let Some(pos) = &self.positioned {
            pos.draw_selection(canvas, content, self.selection(), fill);
        }
    }

    pub fn hit_text(&self, content: Rect, local_point: Vec2, slop: f32) -> bool {
        match &self.positioned {
            Some(pos) => pos.hit(content, local_point, slop),
            None => content.outset(Vec2::splat(slop)).contains(local_point),
        }
    }

    fn selection_rects(&self, content: Rect) -> Vec<Rect> {
        let range = self.selection();
        if range.is_empty() {
            return Vec::new();
        }
        let text = self.layout_text();
        let layout = self.active_paragraph(&text);
        let origin = self.origin(content, layout.height());
        if let Some(v) = layout.vertical() {
            return vertical_selection_rects(v, range)
                .into_iter()
                .map(|r| r.translated(origin))
                .collect();
        }
        let para = layout.horizontal().expect("horizontal layout");
        parley_selection_rects(
            para,
            Cursor::from_byte_index(
                para,
                Self::to_display_offset(self.text(), self.current.anchor, self.password),
                self.current.anchor_affinity,
            ),
            Cursor::from_byte_index(
                para,
                Self::to_display_offset(self.text(), self.current.cursor, self.password),
                self.current.affinity,
            ),
            origin,
        )
    }

    pub fn contains_selection(&self, content: Rect, local_point: Vec2, slop: f32) -> bool {
        let range = self.selection();
        if range.is_empty() {
            return false;
        }
        if let Some(pos) = &self.positioned {
            return pos.contains_selection(content, range, local_point, slop);
        }
        self.selection_rects(content)
            .into_iter()
            .any(|r| r.outset(Vec2::splat(slop)).contains(local_point))
    }

    fn local_cursor_at(
        &self,
        content: Rect,
        local_point: Vec2,
        max_dist: f32,
    ) -> Option<(usize, Affinity)> {
        if let Some(pos) = &self.positioned {
            return pos
                .cursor_at(content, local_point, max_dist)
                .map(|b| (b, Affinity::Downstream));
        }
        let (index, affinity, _) = self.cursor_at(content, local_point);
        Some((index, affinity))
    }

    fn local_span_at(
        &self,
        content: Rect,
        local_point: Vec2,
        paragraph: bool,
        max_dist: f32,
    ) -> Option<Range<usize>> {
        if let Some(pos) = &self.positioned {
            return pos.span_at(self.text(), content, local_point, paragraph, max_dist);
        }
        let (_, _, point) = self.cursor_at(content, local_point);
        let range = self.span_at(point, paragraph);
        (!range.is_empty()).then_some(range)
    }

    fn local_caret_anchor(
        &self,
        content: Rect,
        byte: usize,
        affinity: Affinity,
        at_end: bool,
    ) -> Option<CaretAnchor> {
        if let Some(pos) = &self.positioned {
            return pos.caret_anchor(content, byte, at_end);
        }
        let text = self.layout_text();
        let layout = self.active_paragraph(&text);
        let origin = self.origin(content, layout.height());
        if let Some(v) = layout.vertical() {
            return vertical_caret_anchor(v, byte.min(self.text().len()), at_end)
                .map(|a| a.translated(origin));
        }
        let para = layout.horizontal().expect("horizontal layout");
        let line = Cursor::from_byte_index(
            para,
            Self::to_display_offset(self.text(), byte.min(self.text().len()), self.password),
            affinity,
        )
        .geometry(para, 0.);
        let x = if self.external_paragraph.is_some() {
            origin.x + line.x0 as f32
        } else {
            (origin.x + line.x0 as f32).clamp(content.left(), content.right() - 1.0)
        };
        Some(CaretAnchor {
            top: vec2(x, origin.y + line.y0 as f32),
            bottom: vec2(x, origin.y + line.y1 as f32),
            is_rtl: para.is_rtl(),
        })
    }

    fn local_handle_anchors(&self, content: Rect) -> Option<(CaretAnchor, CaretAnchor)> {
        let range = self.selection();
        if range.is_empty() {
            return None;
        }
        if let Some(pos) = &self.positioned {
            return pos.handle_anchors(content, range);
        }
        let (start_aff, end_aff) = if self.current.anchor <= self.current.cursor {
            (self.current.anchor_affinity, self.current.affinity)
        } else {
            (self.current.affinity, self.current.anchor_affinity)
        };
        let start = self.local_caret_anchor(content, range.start, start_aff, false)?;
        let end = self.local_caret_anchor(content, range.end, end_aff, true)?;
        Some((start, end))
    }

    fn local_selection_bounds(&self, geometry: EntryGeometry) -> Option<Rect> {
        let range = self.selection();
        if let Some(pos) = &self.positioned {
            let bounds = pos.selection_bounds(geometry.content, range)?;
            let vis = clipped(bounds, Some(geometry.bounds));
            return (!crate::math::is_empty(vis)).then_some(vis);
        }
        let raw = if range.is_empty() {
            let caret = self.local_caret_anchor(
                geometry.content,
                self.current.cursor,
                self.current.affinity,
                false,
            )?;
            let min = caret.top.min(caret.bottom);
            let max = caret.top.max(caret.bottom);
            Rect::from_min_max(min, max.max(min + Vec2::ONE))
        } else {
            self.selection_rects(geometry.content)
                .into_iter()
                .reduce(|a, b| Rect::from_min_max(a.min.min(b.min), a.max.max(b.max)))?
        };
        if self.external_paragraph.is_some() {
            return Some(raw);
        }
        let vis = clipped(raw, Some(geometry.content));
        (!crate::math::is_empty(vis)).then_some(vis)
    }

    pub fn toolbar_capabilities(&self) -> ToolbarCapabilities {
        let has_selection = !self.selected_text().is_empty();
        let all_selected = !self.text().is_empty() && self.selection() == (0..self.text().len());
        ToolbarCapabilities {
            cut: !self.read_only && !self.password && has_selection,
            copy: !self.password && has_selection,
            paste: !self.read_only,
            select_all: !self.text().is_empty() && !all_selected,
        }
    }

    fn handle_anchor(&self, content: Rect, kind: HandleKind) -> Option<CaretAnchor> {
        match kind {
            HandleKind::Start => self.local_handle_anchors(content).map(|(s, _)| s),
            HandleKind::End => self.local_handle_anchors(content).map(|(_, e)| e),
            HandleKind::Insertion => {
                self.local_caret_anchor(content, self.current.cursor, self.current.affinity, false)
            }
        }
    }

    pub fn overlay_snapshot(&self, accent: Option<Color>) -> Option<OverlaySnapshot> {
        let geometry = self.geometry?;
        let dragging_accelerator =
            matches!(self.touch.mode, touch::TouchMode::DragAccelerator { .. });
        let show_handles = self.touch.show_handles && !dragging_accelerator;
        let show_toolbar = self.touch.show_toolbar && !self.touch.is_dragging();
        // Compute magnifier dynamically from current layout/scroll state to avoid 1-frame lag.
        let magnifier = if self.touch.magnifier_active {
            let local_anchor = match self.touch.mode {
                touch::TouchMode::Handle { kind, .. } => self.handle_anchor(geometry.content, kind),
                touch::TouchMode::DragAccelerator { .. } => self.local_caret_anchor(
                    geometry.content,
                    self.current.cursor,
                    self.current.affinity,
                    self.current.cursor >= self.current.anchor,
                ),
                _ => None,
            };
            local_anchor.map(|a| geometry.transform.transform_point2(a.mid()))
        } else {
            None
        };
        if !show_handles && !show_toolbar && magnifier.is_none() {
            return None;
        }
        let visible_anchor = |anchor: CaretAnchor| {
            if self.external_paragraph.is_some() {
                return Some(anchor.transformed(geometry.transform));
            }
            let vis = geometry.bounds.outset(vec2(4.0, 4.0));
            let min = anchor.top.min(anchor.bottom);
            let max = anchor.top.max(anchor.bottom);
            (max.y >= vis.top()
                && min.y <= vis.bottom()
                && max.x >= vis.left()
                && min.x <= vis.right())
            .then(|| anchor.transformed(geometry.transform))
        };
        let (start_handle, end_handle, insertion_handle) = if !show_handles {
            (None, None, None)
        } else if !self.selection().is_empty() {
            self.local_handle_anchors(geometry.content)
                .map_or((None, None, None), |(s, e)| {
                    (visible_anchor(s), visible_anchor(e), None)
                })
        } else if !self.read_only {
            let c = self
                .local_caret_anchor(
                    geometry.content,
                    self.current.cursor,
                    self.current.affinity,
                    false,
                )
                .and_then(visible_anchor);
            (None, None, c)
        } else {
            (None, None, None)
        };
        let toolbar_anchor = show_toolbar
            .then(|| self.local_selection_bounds(geometry))
            .flatten()
            .map(|r| crate::math::transform_rect(geometry.transform, r));
        if start_handle.is_none()
            && end_handle.is_none()
            && insertion_handle.is_none()
            && magnifier.is_none()
            && toolbar_anchor.is_none()
        {
            return None;
        }
        Some(OverlaySnapshot {
            start_handle,
            end_handle,
            insertion_handle,
            magnifier,
            toolbar_anchor,
            accent,
        })
    }

    pub fn hit_handle(&self, window_point: Vec2) -> Option<HandleKind> {
        self.overlay_snapshot(None)?.hit_handle(window_point)
    }

    pub fn touch_active(&self) -> bool {
        self.touch.is_dragging()
    }

    pub fn touch_deadline(&self) -> Option<Instant> {
        self.touch.deadline()
    }

    pub fn dismiss_touch_overlay(&mut self) -> bool {
        let changed = self.touch.clear_overlay();
        if changed {
            self.revision = next_revision();
        }
        changed
    }

    /// Unified AOSP touch gesture handler for all phases (Begin, Move, End, Cancel).
    pub fn touch(
        &mut self,
        change: nori::input::TouchChange,
        now: Instant,
        in_scroll: bool,
    ) -> TouchEventResult {
        match change.phase {
            nori::input::TouchPhase::Begin => self.touch_begin(change.point, now, in_scroll),
            nori::input::TouchPhase::Move => self.touch_move(change.point),
            nori::input::TouchPhase::End => self.touch_end(change.point, now),
            nori::input::TouchPhase::Cancel => {
                self.touch_cancel();
                TouchEventResult::Ignored
            }
        }
    }

    fn touch_begin(
        &mut self,
        window_point: Vec2,
        now: Instant,
        in_scroll: bool,
    ) -> TouchEventResult {
        let Some(geometry) = self.geometry else {
            return TouchEventResult::Ignored;
        };
        let local = geometry.transform.inverse().transform_point2(window_point);
        if let Some(kind) = self.hit_handle(window_point)
            && let Some(anchor) = self.handle_anchor(geometry.content, kind)
        {
            let mid = anchor.mid();
            self.touch.mode = touch::TouchMode::Handle {
                kind,
                origin: window_point,
                offset: mid - local,
                moved: false,
            };
            self.touch.show_toolbar = false;
            self.touch.insertion_fade_at = None;
            self.touch.magnifier_active = true;
            self.touch.last_tap = None;
            self.revision = next_revision();
            return TouchEventResult::Captured;
        }
        if self.is_positioned()
            && !self.hit_text(geometry.content, local, TOUCH_HIT_SLOP)
            && !self.contains_selection(geometry.content, local, TOUCH_HIT_SLOP)
        {
            return TouchEventResult::Ignored;
        }
        if let Some((tap, prev_count)) = self.touch.last_tap
            && tap.continues(now, window_point)
        {
            let paragraph = prev_count >= 2;
            if let Some(span) =
                self.local_span_at(geometry.content, local, paragraph, TOUCH_HIT_SLOP)
            {
                self.set_selection_inner(span.end, span.start, false);
                self.touch.mode = touch::TouchMode::DragAccelerator {
                    anchor_start: span.start,
                    anchor_end: span.end,
                    paragraph,
                    from_tap: true,
                };
                self.touch.show_handles = false;
                self.touch.show_toolbar = false;
                self.touch.insertion_fade_at = None;
                self.touch.magnifier_active = false;
                return TouchEventResult::Captured;
            }
        }
        self.touch.mode = touch::TouchMode::Pending {
            origin: window_point,
            started: now,
            in_scroll,
        };
        TouchEventResult::Pending
    }

    pub fn poll_touch(&mut self, now: Instant) -> bool {
        if let touch::TouchMode::Pending {
            origin, started, ..
        } = self.touch.mode
            && now >= started + LONG_PRESS_TIMEOUT
        {
            let Some(geometry) = self.geometry else {
                self.touch.mode = touch::TouchMode::Idle;
                return false;
            };
            let local = geometry.transform.inverse().transform_point2(origin);
            if let Some(span) = self.local_span_at(geometry.content, local, false, TOUCH_HIT_SLOP) {
                self.set_selection_inner(span.end, span.start, false);
                self.touch.mode = touch::TouchMode::DragAccelerator {
                    anchor_start: span.start,
                    anchor_end: span.end,
                    paragraph: false,
                    from_tap: false,
                };
                self.touch.show_handles = false;
                self.touch.show_toolbar = false;
                self.touch.insertion_fade_at = None;
                self.touch.last_tap = None;
                self.touch.magnifier_active = true;
                return true;
            }
            if !self.read_only {
                let (index, affinity, _) = self.cursor_at(geometry.content, local);
                self.set_selection_inner(index, index, false);
                self.current.affinity = affinity;
                self.current.anchor_affinity = affinity;
                self.touch.mode = touch::TouchMode::AwaitLift;
                self.touch.show_handles = true;
                self.touch.show_toolbar = true;
                self.touch.insertion_fade_at = None;
                self.touch.magnifier_active = false;
                self.touch.last_tap = None;
                return true;
            }
            self.touch.mode = touch::TouchMode::Idle;
            return false;
        }
        if let Some(at) = self.touch.insertion_fade_at
            && now >= at
            && matches!(self.touch.mode, touch::TouchMode::Idle)
            && self.selection().is_empty()
            && !self.touch.show_toolbar
        {
            self.touch.show_handles = false;
            self.touch.insertion_fade_at = None;
            self.revision = next_revision();
            return true;
        }
        false
    }

    fn touch_move(&mut self, window_point: Vec2) -> TouchEventResult {
        let Some(geometry) = self.geometry else {
            self.touch.mode = touch::TouchMode::Idle;
            return TouchEventResult::Ignored;
        };
        let inv = geometry.transform.inverse();
        let local = inv.transform_point2(window_point);
        match self.touch.mode {
            touch::TouchMode::Pending {
                origin, in_scroll, ..
            } => {
                let delta = window_point - origin;
                if delta.length() < nori_input::touch_slop() {
                    return TouchEventResult::Pending;
                }
                if !self.is_positioned()
                    && self.external_paragraph.is_none()
                    && !self.is_multiline()
                    && !self.read_only
                    && (!in_scroll || delta.x.abs() > delta.y.abs())
                {
                    let width = self.layout(&self.layout_text()).size.x;
                    if width > geometry.content.width() {
                        let local_origin = inv.transform_point2(origin);
                        let max_offset = (width - geometry.content.width() + 1.0).max(0.0);
                        self.offset =
                            (self.offset - (local.x - local_origin.x)).clamp(0.0, max_offset);
                        self.revision = next_revision();
                        self.manual_scroll = Some(self.revision);
                        self.touch.mode = touch::TouchMode::HorizontalPan {
                            last_local_x: local.x,
                        };
                        self.touch.show_toolbar = false;
                        return TouchEventResult::Captured;
                    }
                }
                self.touch.mode = touch::TouchMode::Idle;
                TouchEventResult::ReleasedToScroll
            }
            touch::TouchMode::HorizontalPan { last_local_x } => {
                let width = self.layout(&self.layout_text()).size.x;
                let max_offset = (width - geometry.content.width() + 1.0).max(0.0);
                self.offset = (self.offset - (local.x - last_local_x)).clamp(0.0, max_offset);
                self.revision = next_revision();
                self.manual_scroll = Some(self.revision);
                self.touch.mode = touch::TouchMode::HorizontalPan {
                    last_local_x: local.x,
                };
                TouchEventResult::Captured
            }
            touch::TouchMode::Handle {
                mut kind,
                origin,
                offset,
                mut moved,
            } => {
                moved |= window_point.distance(origin) >= nori_input::touch_slop();
                let target = local + offset;
                if let Some((index, affinity)) =
                    self.local_cursor_at(geometry.content, target, f32::INFINITY)
                {
                    let old = self.selection();
                    match kind {
                        HandleKind::Insertion => {
                            if self.current.cursor != index || self.current.affinity != affinity {
                                self.set_selection_inner(index, index, false);
                                self.current.affinity = affinity;
                                self.current.anchor_affinity = affinity;
                                self.manual_scroll = None;
                            }
                        }
                        HandleKind::Start | HandleKind::End => {
                            let is_start = kind == HandleKind::Start;
                            let fixed = if is_start { old.end } else { old.start };
                            let non_empty_positioned = self.positioned.as_ref().is_none_or(|p| {
                                !p.selected_byte_range(index.min(fixed)..index.max(fixed))
                                    .is_empty()
                            });
                            if index != fixed && non_empty_positioned {
                                let flipped = if is_start {
                                    index > fixed
                                } else {
                                    index < fixed
                                };
                                if flipped {
                                    kind = if is_start {
                                        HandleKind::End
                                    } else {
                                        HandleKind::Start
                                    };
                                }
                                if self.current.cursor != index
                                    || self.current.anchor != fixed
                                    || self.current.affinity != affinity
                                {
                                    let preserved_anchor_aff = if fixed == self.current.anchor {
                                        self.current.anchor_affinity
                                    } else {
                                        self.current.affinity
                                    };
                                    self.set_selection_inner(index, fixed, false);
                                    self.current.affinity = affinity;
                                    self.current.anchor_affinity = preserved_anchor_aff;
                                    self.manual_scroll = None;
                                }
                            }
                        }
                    }
                }
                self.touch.mode = touch::TouchMode::Handle {
                    kind,
                    origin,
                    offset,
                    moved,
                };
                TouchEventResult::Captured
            }
            touch::TouchMode::DragAccelerator {
                anchor_start,
                anchor_end,
                paragraph,
                from_tap,
            } => {
                if let Some(span) =
                    self.local_span_at(geometry.content, local, paragraph, f32::INFINITY)
                {
                    let (cursor, anchor) = if span.start < anchor_start {
                        (span.start, anchor_end)
                    } else {
                        (span.end.max(anchor_end), anchor_start)
                    };
                    let changed = self.current.cursor != cursor || self.current.anchor != anchor;
                    if changed {
                        self.set_selection_inner(cursor, anchor, false);
                        self.manual_scroll = None;
                    }
                    if !from_tap || changed {
                        self.touch.magnifier_active = true;
                    }
                }
                TouchEventResult::Captured
            }
            touch::TouchMode::AwaitLift => TouchEventResult::Captured,
            touch::TouchMode::Idle => TouchEventResult::Ignored,
        }
    }

    fn touch_end(&mut self, window_point: Vec2, now: Instant) -> TouchEventResult {
        let mode = std::mem::replace(&mut self.touch.mode, touch::TouchMode::Idle);
        let Some(geometry) = self.geometry else {
            self.touch.magnifier_active = false;
            return TouchEventResult::Ignored;
        };
        let local = geometry.transform.inverse().transform_point2(window_point);
        match mode {
            touch::TouchMode::Pending { origin, .. } => {
                if !self.read_only {
                    let tapped_caret = self.touch.show_handles
                        && self.selection().is_empty()
                        && self
                            .local_caret_anchor(
                                geometry.content,
                                self.current.cursor,
                                self.current.affinity,
                                false,
                            )
                            .is_some_and(|c| c.mid().distance(local) <= DOUBLE_TAP_SLOP);
                    if tapped_caret {
                        self.touch.show_toolbar = !self.touch.show_toolbar;
                        self.touch.insertion_fade_at =
                            (!self.touch.show_toolbar).then_some(now + HANDLE_FADE_DELAY);
                    } else {
                        let (index, affinity, _) = self.cursor_at(geometry.content, local);
                        self.set_selection_inner(index, index, false);
                        self.current.affinity = affinity;
                        self.current.anchor_affinity = affinity;
                        self.touch.show_handles = true;
                        self.touch.show_toolbar = false;
                        self.touch.insertion_fade_at = Some(now + HANDLE_FADE_DELAY);
                    }
                } else if self.contains_selection(geometry.content, local, TOUCH_HIT_SLOP) {
                    self.touch.show_handles = true;
                    self.touch.show_toolbar = !self.touch.show_toolbar;
                } else if !self.selection().is_empty() {
                    self.select_none();
                }
                self.touch.magnifier_active = false;
                self.touch.last_tap = Some((
                    nori_input::Tap {
                        at: now,
                        point: origin,
                    },
                    1,
                ));
                self.revision = next_revision();
                TouchEventResult::Captured
            }
            touch::TouchMode::Handle { kind, moved, .. } => {
                self.touch.magnifier_active = false;
                match kind {
                    HandleKind::Insertion => {
                        if !moved {
                            self.touch.show_toolbar = !self.touch.show_toolbar;
                        }
                        self.touch.show_handles = true;
                        self.touch.insertion_fade_at =
                            (!self.touch.show_toolbar).then_some(now + HANDLE_FADE_DELAY);
                    }
                    HandleKind::Start | HandleKind::End => {
                        let has = !self.selection().is_empty();
                        self.touch.show_handles = has;
                        self.touch.show_toolbar = has;
                    }
                }
                self.revision = next_revision();
                TouchEventResult::Captured
            }
            touch::TouchMode::DragAccelerator {
                paragraph,
                from_tap,
                ..
            } => {
                self.touch.magnifier_active = false;
                let has = !self.selection().is_empty();
                self.touch.show_handles = has;
                self.touch.show_toolbar = has;
                self.touch.last_tap = (from_tap && !paragraph).then_some((
                    nori_input::Tap {
                        at: now,
                        point: window_point,
                    },
                    2,
                ));
                self.revision = next_revision();
                TouchEventResult::Captured
            }
            touch::TouchMode::HorizontalPan { .. } | touch::TouchMode::AwaitLift => {
                self.touch.magnifier_active = false;
                self.revision = next_revision();
                TouchEventResult::Captured
            }
            touch::TouchMode::Idle => TouchEventResult::Ignored,
        }
    }

    fn touch_cancel(&mut self) {
        self.touch.mode = touch::TouchMode::Idle;
        self.touch.magnifier_active = false;
        self.revision = next_revision();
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

    /// Paint selection quads, IME preedit underline, and blinking caret for an
    /// externally rendered text item (horizontal or native vertical Preview TextItem).
    fn active_edit_state<'a>(
        preedit: &'a Option<Preedit>,
        current: &'a Edit,
    ) -> (&'a str, usize, usize, Affinity, Affinity, bool) {
        match preedit {
            Some(mark) => {
                let (a, c) = mark.cursor.unwrap_or((mark.marked.end, mark.marked.end));
                (
                    mark.display.as_str(),
                    a,
                    c,
                    Affinity::Downstream,
                    Affinity::Downstream,
                    mark.cursor.is_some(),
                )
            }
            None => (
                current.text.as_str(),
                current.anchor,
                current.cursor,
                current.affinity,
                current.anchor_affinity,
                true,
            ),
        }
    }

    pub fn draw_external_overlay(
        &mut self,
        canvas: &ika::gpu::canvas::Canvas,
        to_canvas: panko::Affine2,
        focused: bool,
        blink: CursorBlink,
        accent: Color,
        selection_bg: Color,
    ) -> Option<Instant> {
        let shaped = self.current_external()?.clone();
        let (text, anchor, cursor, affinity, anchor_affinity, show_cursor) =
            Self::active_edit_state(&self.preedit, &self.current);
        let len = text.len();
        let fill_quad = |rect: Rect, color: Color| {
            let corners = [
                rect.min,
                vec2(rect.max.x, rect.min.y),
                rect.max,
                vec2(rect.min.x, rect.max.y),
            ]
            .map(|p| to_canvas.transform_point2(p));
            let mut path = ika::draw::Path::builder();
            path.begin(ika::draw::Point::new(corners[0].x, corners[0].y));
            for pt in &corners[1..] {
                path.line_to(ika::draw::Point::new(pt.x, pt.y));
            }
            path.end(true);
            canvas.fill(&path.build(), color, ika::draw::FillRule::NonZero);
        };
        let stroke_segment = |a: Vec2, b: Vec2, width: f32, color: Color| {
            let p0 = to_canvas.transform_point2(a);
            let p1 = to_canvas.transform_point2(b);
            let mut path = ika::draw::Path::builder();
            path.begin(ika::draw::Point::new(p0.x, p0.y));
            path.line_to(ika::draw::Point::new(p1.x, p1.y));
            path.end(false);
            canvas.stroke(
                &path.build(),
                color,
                ika::draw::StrokeOptions::default()
                    .with_line_width(width)
                    .with_line_cap(ika::draw::LineCap::Round),
            );
        };

        let (caret_a, caret_b, sel_rects, preedit_bars) = match shaped.as_ref() {
            ShapedParagraph::Horizontal(paragraph) => {
                let at =
                    |offset: usize, aff| Cursor::from_byte_index(paragraph, offset.min(len), aff);
                let line = at(cursor, affinity).geometry(paragraph, 0.);
                let sel = if anchor != cursor {
                    parley_selection_rects(
                        paragraph,
                        at(anchor, anchor_affinity),
                        at(cursor, affinity),
                        Vec2::ZERO,
                    )
                } else {
                    Vec::new()
                };
                let preedit = self.preedit.as_ref().map_or_else(Vec::new, |mark| {
                    Selection::new(
                        at(mark.marked.start, Affinity::Downstream),
                        at(mark.marked.end, Affinity::Upstream),
                    )
                    .geometry(paragraph)
                    .into_iter()
                    .map(|(r, _)| {
                        (
                            vec2(r.x0 as f32, r.y1 as f32),
                            vec2(r.x1 as f32, r.y1 as f32),
                        )
                    })
                    .collect()
                });
                (
                    vec2(line.x0 as f32, line.y0 as f32),
                    vec2(line.x0 as f32, line.y1 as f32),
                    sel,
                    preedit,
                )
            }
            ShapedParagraph::Vertical(vlayout) => {
                let caret =
                    vertical_caret_anchor(vlayout, cursor.min(len), false).unwrap_or(CaretAnchor {
                        top: Vec2::ZERO,
                        bottom: Vec2::ZERO,
                        is_rtl: false,
                    });
                let range = anchor.min(cursor).min(len)..anchor.max(cursor).min(len);
                let sel = vertical_selection_rects(vlayout, range);
                // Vertical CJK IME preedit bar runs along the right side of the marked column.
                let preedit = self.preedit.as_ref().map_or_else(Vec::new, |mark| {
                    let mr = mark.marked.start.min(len)..mark.marked.end.min(len);
                    vertical_selection_rects(vlayout, mr)
                        .into_iter()
                        .map(|r| (vec2(r.max.x, r.min.y), vec2(r.max.x, r.max.y)))
                        .collect()
                });
                (caret.top, caret.bottom, sel, preedit)
            }
        };

        let min = caret_a.min(caret_b);
        let max = caret_a.max(caret_b);
        self.caret = Some(Rect::from_min_max(min, max.max(min + Vec2::splat(2.0))));

        for rect in sel_rects {
            fill_quad(rect, selection_bg);
        }
        for (a, b) in preedit_bars {
            stroke_segment(a, b, 1.5, accent);
        }
        let (alpha, next) = self.cursor_alpha(focused, blink);
        if anchor == cursor && show_cursor && alpha > 0.0 {
            stroke_segment(caret_a, caret_b, 2.0, accent.alpha_multiply(alpha));
        }
        next
    }

    pub(crate) fn draw(&mut self, painter: &Painter<'_>, bounds: Rect, style: EntryStyle<'_>) {
        let font = style.font;
        font.sync_style(&mut self.font);
        #[cfg(target_os = "macos")]
        {
            use ika_fonts::portable::{glyph_runs, is_system_face};
            // The code point is private to the system font. Keep the
            // geometric mask for custom fonts and other platforms.
            self.system_mask = self.password
                && style.round_mask
                && glyph_runs(&self.layout(SYSTEM_MASK).paragraph, None)
                    .next()
                    .is_some_and(|run| is_system_face(&run) && run.glyphs().any(|g| g.id != 0));
        }
        let round_mask = self.password && style.round_mask && !self.system_mask;
        if round_mask {
            // NSSecureTextField uses a 5/8 em advance. Keep hit testing,
            // scrolling and selection on exactly the same pitch as the dots.
            self.font.tracking = self.font.size * 0.625 - font.width(BULLET);
        }
        self.caret = None;
        if !style.focused {
            self.preedit = None;
        }
        if bounds.width() <= 1.0 || bounds.height() <= 0.0 {
            return;
        }
        let (text, anchor, cursor, affinity, anchor_affinity, show_cursor) =
            Self::active_edit_state(&self.preedit, &self.current);
        let empty = text.is_empty();
        if empty && !style.focused && self.multiline.is_none() {
            self.offset = 0.0;
            painter.draw_ellipsized(bounds, style.placeholder, font, style.placeholder_color);
            return;
        }
        let masked = self.display(text, self.system_mask);
        let layout = self.layout(&masked);
        let at = |offset, affinity| {
            Cursor::from_byte_index(
                &layout.paragraph,
                Self::to_display_offset(text, offset, self.password),
                affinity,
            )
        };
        let line = at(cursor, affinity).geometry(&layout.paragraph, 0.);
        let caret = line.x0 as f32;
        if let Some(list) = &mut self.multiline {
            list.set_extent(layout.size.y, bounds.height());
            if style.focused && self.manual_scroll != Some(self.revision) {
                list.reveal(line.y0 as f32..line.y1 as f32);
            }
        }
        self.offset = if self.read_only || self.is_multiline() {
            0.
        } else if style.alignment > 0. && layout.size.x + 1. <= bounds.width() {
            (layout.size.x + 1. - bounds.width()) * style.alignment
        } else if self.manual_scroll == Some(self.revision) {
            self.offset
                .clamp(0.0, (layout.size.x - bounds.width() + 1.0).max(0.0))
        } else {
            self.offset
                .clamp((caret - bounds.width() + 1.0).max(0.0), caret.max(0.0))
                .min((layout.size.x - bounds.width() + 1.0).max(0.0))
        };
        let origin = self.origin(bounds, layout.size.y);
        let needs_clip = self.multiline.is_some()
            || self.offset != 0.0
            || layout.size.x > bounds.width()
            || layout.size.y > bounds.height();
        let clipped = needs_clip.then(|| painter.with_clip_rect(bounds));
        let painter = clipped.as_deref().unwrap_or(painter);
        let paint_text = |painter: &Painter<'_>, color| {
            if round_mask {
                let count = masked.len() / BULLET.len();
                let pitch = layout.size.x / count.max(1) as f32;
                let first = ((bounds.left() - origin.x) / pitch).floor() as usize;
                let end = ((bounds.right() - origin.x) / pitch).ceil() as usize;
                for i in first..end.min(count) {
                    let center = vec2(
                        origin.x + (i as f32 + 0.5) * pitch,
                        bounds.center().y + pitch / 26.,
                    );
                    painter.circle_filled(center, pitch * 0.36, color);
                }
            } else {
                painter.draw_text(origin, &layout, color);
            }
        };
        if empty {
            painter.draw_ellipsized(bounds, style.placeholder, font, style.placeholder_color);
        } else {
            paint_text(painter, style.foreground);
        }
        if !style.focused {
            return;
        }
        let x = (origin.x + caret).clamp(bounds.left(), bounds.right() - 1.0);
        let (left, width) = if style.centered_caret {
            let left = if needs_clip {
                (x - 1.).max(bounds.left())
            } else {
                x - 1.
            };
            (left, 2.)
        } else {
            (x, 1.)
        };
        let area = Rect::from_xywh(
            left,
            origin.y + line.y0 as f32,
            width,
            (line.y1 - line.y0) as f32,
        );
        self.caret =
            (!self.read_only && area.bottom() > bounds.top() && area.top() < bounds.bottom())
                .then_some(area);
        let range_rects =
            |start, end| parley_selection_rects(&layout.paragraph, start, end, origin);
        if anchor != cursor {
            for selected in range_rects(at(anchor, anchor_affinity), at(cursor, affinity)) {
                painter.rect_filled(selected, 0.0, style.selection_bg);
                paint_text(&painter.with_clip_rect(selected), style.selection_fg);
            }
        } else if show_cursor && !self.read_only {
            painter.rect_filled(
                area,
                width - 1.,
                style.caret.alpha_multiply(style.cursor_alpha),
            );
        }
        if let Some(mark) = &self.preedit {
            for r in range_rects(
                at(mark.marked.start, Affinity::Downstream),
                at(mark.marked.end, Affinity::Upstream),
            ) {
                painter.rect_filled(hbar(r, r.bottom() - 1.0, 1.0), 0.0, style.foreground);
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
    pub round_mask: bool,
    pub centered_caret: bool,
    pub caret: Color,
    pub selection_bg: Color,
    pub selection_fg: Color,
}
