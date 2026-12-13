use super::{EditorBuffer, byte_at_utf16, context, identifier, line_at};
use ebi_lang::core::code::Highlight;
use serde::Deserialize;
use std::{ops::Range, time::Duration};
use unicode_segmentation::UnicodeSegmentation;

const MULTI_CLICK_INTERVAL: Duration = Duration::from_millis(500);
const POINTER_SLOP: f32 = 5.0;
const TOUCH_SLOP: f32 = 8.0;
const TOUCH_HOLD: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Modifiers {
    pub control: bool,
    pub shift: bool,
    pub alt: bool,
    pub meta: bool,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub struct Pointer {
    pub id: i32,
    pub x: f32,
    pub y: f32,
    #[serde(default)]
    pub touch: bool,
    #[serde(default)]
    pub time: f64,
    #[serde(flatten)]
    pub modifiers: Modifiers,
    #[serde(default)]
    pub offset: usize,
    #[serde(default)]
    pub glyph_offset: Option<usize>,
    /// The viewport moved while the pointer extended a selection.
    #[serde(default)]
    pub autoscroll: bool,
}

impl Pointer {
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }

    pub fn time(self) -> Duration {
        Duration::try_from_secs_f64(self.time / 1000.0).unwrap_or_default()
    }

    fn position(self) -> [f32; 2] {
        [self.x, self.y]
    }
}

pub enum PointerMove {
    Ignored,
    Pending,
    Selection,
    Scroll { dx: f32, dy: f32 },
}

#[derive(Clone, Copy)]
struct Press {
    position: [f32; 2],
    time: Duration,
    count: u8,
    initial: [usize; 2],
    dragged: bool,
    extend: bool,
}

impl Press {
    fn is_near(self, [x, y]: [f32; 2]) -> bool {
        (x - self.position[0]).abs() <= POINTER_SLOP && (y - self.position[1]).abs() <= POINTER_SLOP
    }
}

struct Touch {
    down: Pointer,
    last: [f32; 2],
    scrolling: bool,
}

impl Touch {
    fn moved(&self, pointer: Pointer) -> bool {
        (pointer.x - self.down.x).hypot(pointer.y - self.down.y) >= TOUCH_SLOP
    }

    fn can_select(&self, pointer: Pointer) -> bool {
        self.down.id == pointer.id && !self.scrolling && !self.moved(pointer)
    }

    fn held(&self, pointer: Pointer) -> bool {
        pointer.time().saturating_sub(self.down.time()) >= TOUCH_HOLD
    }
}

#[derive(Default)]
pub(crate) struct PointerState {
    press: Option<Press>,
    pub(crate) mouse: Option<i32>,
    touch: Option<Touch>,
}

impl PointerState {
    pub(crate) fn clear_press(&mut self) {
        self.press = None;
    }

    pub(crate) fn clear(&mut self) {
        self.press = None;
        self.mouse = None;
        self.touch = None;
    }

    pub(crate) fn active(&self) -> bool {
        self.mouse.is_some() || self.touch.is_some()
    }

    fn take_touch(&mut self, id: i32) -> Option<Touch> {
        self.touch.as_ref().filter(|t| t.down.id == id)?;
        self.touch.take()
    }
}

impl EditorBuffer {
    pub fn pointer_down(&mut self, pointer: Pointer) -> bool {
        if pointer.touch {
            self.pointer.press = None;
            self.pointer.touch = Some(Touch {
                down: pointer,
                last: pointer.position(),
                scrolling: false,
            });
            return false;
        }
        if pointer.modifiers.control
            && let Some(offset) = pointer.glyph_offset
            && let Some(target) = self.definition_at_glyph_utf16(offset)
        {
            self.unfold_where(|fold| !fold.contains(&target));
            self.pointer.mouse = None;
            self.pointer.press = None;
            self.set_caret(target, false);
            return true;
        }
        self.pointer.mouse = Some(pointer.id);
        self.pointer_press(
            pointer.offset,
            pointer.position(),
            pointer.time(),
            pointer.modifiers.shift,
        );
        true
    }

    pub fn pointer_move(&mut self, pointer: Pointer) -> PointerMove {
        if !pointer.touch {
            if self.pointer.mouse != Some(pointer.id) {
                return PointerMove::Ignored;
            }
            if pointer.autoscroll
                && let Some(press) = &mut self.pointer.press
            {
                press.dragged = true;
            }
            self.pointer_drag(pointer.offset, pointer.position());
            return PointerMove::Selection;
        }
        let Some(touch) = self
            .pointer
            .touch
            .as_mut()
            .filter(|t| t.down.id == pointer.id)
        else {
            return PointerMove::Ignored;
        };
        touch.scrolling |= touch.moved(pointer);
        if !touch.scrolling {
            return PointerMove::Pending;
        }
        let [x, y] = std::mem::replace(&mut touch.last, pointer.position());
        PointerMove::Scroll {
            dx: x - pointer.x,
            dy: y - pointer.y,
        }
    }

    pub fn pointer_up(&mut self, pointer: Pointer) -> bool {
        if !pointer.touch {
            if self.pointer.mouse == Some(pointer.id) {
                self.pointer.mouse = None;
            }
            return false;
        }
        let Some(touch) = self.pointer.take_touch(pointer.id) else {
            return false;
        };
        if !touch.can_select(pointer) {
            return false;
        }
        if touch.held(pointer) {
            self.pointer_hold(pointer.offset);
        } else {
            self.move_utf16(pointer.offset, false);
        }
        true
    }

    pub fn pointer_is_tap(&self, pointer: Pointer) -> bool {
        pointer.touch
            && self
                .pointer
                .touch
                .as_ref()
                .is_some_and(|t| t.can_select(pointer) && !t.held(pointer))
    }

    pub fn pointer_cancel(&mut self, pointer: Pointer) {
        if pointer.touch {
            self.pointer.take_touch(pointer.id);
        } else if self.pointer.mouse == Some(pointer.id) {
            self.pointer.mouse = None;
            self.pointer.press = None;
        }
    }

    pub fn pointer_long_press(&mut self, pointer: Pointer) -> bool {
        if !self
            .pointer
            .touch
            .as_ref()
            .is_some_and(|t| t.can_select(pointer))
        {
            return false;
        }
        self.pointer.touch = None;
        self.pointer_hold(pointer.offset);
        true
    }

    pub(crate) fn pointer_press(
        &mut self,
        offset: usize,
        position: [f32; 2],
        time: Duration,
        extend: bool,
    ) {
        let count = self
            .pointer
            .press
            .filter(|p| {
                !extend
                    && !p.extend
                    && !p.dragged
                    && p.is_near(position)
                    && time
                        .checked_sub(p.time)
                        .is_some_and(|e| e <= MULTI_CLICK_INTERVAL)
            })
            .map_or(1, |p| p.count % 3 + 1);
        let offset = byte_at_utf16(self.source(), offset);
        if count == 1 {
            self.set_caret(offset, extend);
        } else {
            let range = self.pointer_unit(offset, count);
            self.select_bytes(range.start, range.end);
        }
        self.pointer.press = Some(Press {
            position,
            time,
            count,
            initial: [self.core.anchor, self.core.caret],
            dragged: false,
            extend,
        });
    }

    pub(crate) fn pointer_drag(&mut self, offset: usize, position: [f32; 2]) {
        let Some(mut press) = self.pointer.press else {
            self.move_utf16(offset, true);
            return;
        };
        if !press.dragged && press.is_near(position) {
            return;
        }
        press.dragged = true;
        self.pointer.press = Some(press);
        let offset = byte_at_utf16(self.source(), offset);
        if press.count == 1 {
            self.set_caret(offset, true);
            return;
        }
        let range = self.pointer_unit(offset, press.count);
        let [start, end] = press.initial;
        let (anchor, caret) = if offset < start {
            (end, range.start)
        } else {
            (start, end.max(range.end))
        };
        self.select_bytes(anchor, caret);
    }

    pub(crate) fn pointer_hold(&mut self, offset: usize) {
        self.pointer.press = None;
        let offset = byte_at_utf16(self.source(), offset);
        let range = self.pointer_unit(offset, 2);
        self.select_bytes(range.start, range.end);
    }

    fn pointer_unit(&mut self, offset: usize, count: u8) -> Range<usize> {
        if count == 3 {
            let mut line = line_at(self.source(), offset);
            line.end += usize::from(line.end < self.source().len());
            line
        } else {
            self.parse_if_needed();
            let source = &self.core.source;
            let highlights = &self.parsed.as_ref().expect("editor syntax").1;
            delimiter_contents(source, highlights, offset)
                .unwrap_or_else(|| code_word(source, offset))
        }
    }
}

fn code_word(source: &str, offset: usize) -> Range<usize> {
    let before = source[..offset].grapheme_indices(true).rev();
    let after = source[offset..].graphemes(true);
    if let Some(next) = after.clone().next()
        && !identifier(next)
        && !next.chars().all(char::is_whitespace)
    {
        return offset..offset + next.len();
    }
    let start = before
        .take_while(|(_, part)| identifier(part))
        .last()
        .map_or(offset, |(s, _)| s);
    let end = offset
        + after
            .take_while(|part| identifier(part))
            .map(str::len)
            .sum::<usize>();
    start..end
}

fn delimiter_contents(
    source: &str,
    highlights: &[Highlight],
    offset: usize,
) -> Option<Range<usize>> {
    let bytes = source.as_bytes();
    let before = offset.checked_sub(1).and_then(|at| bytes.get(at)).copied();
    let after = bytes.get(offset).copied();
    if matches!(before, Some(b'\'' | b'"')) || matches!(after, Some(b'\'' | b'"')) {
        for span in highlights.iter().filter(|span| {
            span.kind.as_ref() == "string" && span.start <= offset && offset <= span.end
        }) {
            let value = &source[span.start..span.end];
            let Some(quote) = value.find(['\'', '"']) else {
                continue;
            };
            let rest = &value[quote..];
            let length = if rest.starts_with("\"\"\"") || rest.starts_with("'''") {
                3
            } else {
                1
            };
            if rest.len() < length * 2 || !rest.ends_with(&rest[..length]) {
                continue;
            }
            let range = span.start + quote + length..span.end - length;
            if offset == range.start || offset == range.end {
                return Some(range);
            }
        }
    }
    if !matches!(before, Some(b'(' | b'[' | b'{')) && !matches!(after, Some(b')' | b']' | b'}')) {
        return None;
    }
    context::delimiter_pairs(source, highlights)
        .into_iter()
        .find(|[start, end]| start + 1 == offset || *end == offset)
        .map(|[start, end]| start + 1..end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touch_distinguishes_taps_holds_and_swipes() {
        let mut editor = EditorBuffer::script("first second".into());
        editor.move_utf16(2, false);
        let touch = Pointer {
            id: 1,
            touch: true,
            offset: 8,
            ..Pointer::default()
        };
        assert!(!editor.pointer_down(touch));
        assert_eq!(editor.caret_utf16(), 2);
        let swipe = Pointer { y: -30.0, ..touch };
        assert!(matches!(
            editor.pointer_move(swipe),
            PointerMove::Scroll { dx: 0.0, dy: 30.0 }
        ));
        assert!(!editor.pointer_up(swipe));
        assert_eq!(editor.caret_utf16(), 2);

        editor.pointer_down(touch);
        assert!(editor.pointer_up(touch));
        assert_eq!(editor.caret_utf16(), 8);

        editor.pointer_down(touch);
        assert!(editor.pointer_up(Pointer {
            time: 550.0,
            ..touch
        }));
        assert_eq!(editor.anchor_utf16()..editor.caret_utf16(), 6..12);

        editor.pointer_down(touch);
        editor.pointer_cancel(touch);
        assert!(!editor.pointer_up(touch));
        assert_eq!(editor.anchor_utf16()..editor.caret_utf16(), 6..12);
    }

    #[test]
    fn forwards_all_modifiers_and_control_click_jumps_without_starting_selection() {
        let source = "let total = 1\nlet result = total + 1";
        let mut editor = EditorBuffer::script(source.into());
        let occurrence = source.rfind("total").unwrap();
        let glyph = editor.display().offset(occurrence, true);
        assert_eq!(
            editor.definition_link(glyph),
            Some(glyph..glyph + "total".len())
        );
        let inlay = editor
            .display()
            .offset(source.find("total").unwrap() + "total".len(), false);
        assert!(editor.definition_link(inlay).is_none());
        let pointer = Pointer::from_json(&format!(
            r#"{{"id":1,"x":0,"y":0,"offset":{occurrence},"glyph_offset":{glyph},"control":true,"alt":true,"shift":true,"meta":true}}"#,
        ))
        .unwrap();
        assert!(
            pointer.modifiers.control
                && pointer.modifiers.alt
                && pointer.modifiers.shift
                && pointer.modifiers.meta
        );
        assert!(editor.pointer_down(pointer));
        assert_eq!(editor.caret_utf16(), source.find("total").unwrap());
        assert!(editor.selection_utf16().is_empty());
        assert!(matches!(editor.pointer_move(pointer), PointerMove::Ignored));
    }
}
