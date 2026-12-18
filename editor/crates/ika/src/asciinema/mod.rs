//! Asciicast (v1/v2/v3) decoding, VT replay, and vector/glyph rendering.
pub mod themes;

#[cfg(feature = "asciinema-render")]
mod render;

use serde::{Deserialize, Serialize};
use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    sync::{Arc, Mutex},
};

#[cfg(feature = "asciinema-render")]
pub use render::{draw, natural_size};
pub use themes::{ThemePalette, ThemePreset};

pub const DEFAULT_FONT_SIZE: f32 = 16.0;
pub const DEFAULT_LINE_HEIGHT: f32 = 1.33;
pub const DEFAULT_PADDING: f32 = 16.0;
pub const DEFAULT_CELL_ASPECT: f32 = 0.6;
pub const CURSOR_BLINK_PERIOD_SECONDS: f64 = 0.53;

const MIN_COLS: usize = 1;
const MAX_COLS: usize = 1024;
const MIN_ROWS: usize = 1;
const MAX_ROWS: usize = 512;
const MAX_DURATION_SECONDS: f64 = 1_000_000.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CursorStyle {
    #[default]
    Block,
    Bar,
    Underline,
}

impl CursorStyle {
    pub const ALL: &'static [Self] = &[Self::Block, Self::Bar, Self::Underline];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Block => "block",
            Self::Bar => "bar",
            Self::Underline => "underline",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "block" => Some(Self::Block),
            "bar" | "beam" => Some(Self::Bar),
            "underline" => Some(Self::Underline),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Style {
    pub theme: ThemePreset,
    pub font: Option<ika_fonts::Font>,
    pub font_size: f32,
    pub line_height: f32,
    pub padding: f32,
    pub show_cursor: bool,
    pub cursor_style: CursorStyle,
    pub cursor_blink: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            theme: ThemePreset::Auto,
            font: None,
            font_size: DEFAULT_FONT_SIZE,
            line_height: DEFAULT_LINE_HEIGHT,
            padding: DEFAULT_PADDING,
            show_cursor: true,
            cursor_style: CursorStyle::Block,
            cursor_blink: true,
        }
    }
}

impl Style {
    pub fn resolved_font(&self) -> ika_fonts::Font {
        self.font.clone().unwrap_or_else(|| {
            ika_fonts::Font::Family(
                vec![
                    ika_fonts::Font::DEFAULT_MONOSPACE_FAMILY.to_owned(),
                    "monospace".to_owned(),
                ]
                .into(),
            )
        })
    }

    pub fn clamped_font_size(&self) -> f32 {
        if self.font_size.is_finite() {
            self.font_size.clamp(4.0, 256.0)
        } else {
            DEFAULT_FONT_SIZE
        }
    }

    pub fn clamped_line_height(&self) -> f32 {
        if self.line_height.is_finite() {
            self.line_height.clamp(0.8, 4.0)
        } else {
            DEFAULT_LINE_HEIGHT
        }
    }

    pub fn clamped_padding(&self) -> f32 {
        if self.padding.is_finite() {
            self.padding.clamp(0.0, 512.0)
        } else {
            DEFAULT_PADDING
        }
    }

    pub fn cursor_visible_at(&self, time_seconds: f64) -> bool {
        if !self.show_cursor {
            return false;
        }
        if !self.cursor_blink {
            return true;
        }
        let t = time_seconds.max(0.0);
        ((t / CURSOR_BLINK_PERIOD_SECONDS).floor() as i64) % 2 == 0
    }
}

#[derive(Clone, Debug)]
enum EventKind {
    Output(Box<str>),
    Resize(usize, usize),
}

#[derive(Clone, Debug)]
struct Event {
    time: f64,
    kind: EventKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CellColor {
    Default,
    Indexed(u8),
    Rgb([u8; 3]),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CellFlags {
    pub bold: bool,
    pub italic: bool,
    pub faint: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub inverse: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Cell {
    pub ch: char,
    pub fg: CellColor,
    pub bg: CellColor,
    pub flags: CellFlags,
    pub width: u8,
}

#[derive(Clone, Debug)]
pub(crate) struct Frame {
    pub lines: Vec<Vec<Cell>>,
    pub cursor: Option<(usize, usize)>,
}

struct ReplayState {
    event_index: usize,
    vt: avt::Vt,
    cached_frame: Option<Arc<Frame>>,
}

struct ParsedRecording {
    cols: usize,
    rows: usize,
    max_cols: usize,
    max_rows: usize,
    duration: f64,
    embedded_theme: Option<ThemePalette>,
    events: Vec<Event>,
}

pub struct Recording {
    cols: usize,
    rows: usize,
    max_cols: usize,
    max_rows: usize,
    duration: f64,
    embedded_theme: Option<ThemePalette>,
    events: Box<[Event]>,
    fingerprint: u64,
    retained_bytes: usize,
    replay: Mutex<ReplayState>,
}

impl std::fmt::Debug for Recording {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Recording")
            .field("cols", &self.cols)
            .field("rows", &self.rows)
            .field("max_cols", &self.max_cols)
            .field("max_rows", &self.max_rows)
            .field("duration", &self.duration)
            .field("events", &self.events.len())
            .finish()
    }
}

fn new_vt(cols: usize, rows: usize) -> avt::Vt {
    avt::Vt::builder()
        .size(cols, rows)
        .scrollback_limit(0)
        .build()
}

impl Recording {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let text = std::str::from_utf8(bytes)
            .map_err(|e| format!("asciinema recording is not valid UTF-8: {e}"))?;
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);

        let mut hasher = DefaultHasher::new();
        bytes.hash(&mut hasher);
        let fingerprint = hasher.finish();

        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err("asciinema recording is empty".into());
        }

        let mut lines = text.lines();
        let first_line = loop {
            let Some(line) = lines.next() else {
                return Err("asciinema recording has no header line".into());
            };
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') {
                continue;
            }
            break t;
        };

        let parsed = if let Ok(header_val) = serde_json::from_str::<serde_json::Value>(first_line)
            && let Some(version) = header_val.get("version").and_then(|v| v.as_u64())
        {
            match version {
                1 => Self::parse_v1(&header_val)?,
                2 => Self::parse_v2(&header_val, lines)?,
                3 => Self::parse_v3(&header_val, lines)?,
                other => return Err(format!("unsupported asciicast version {other}")),
            }
        } else {
            // Multi-line formatted v1 JSON fallback.
            let full: serde_json::Value = serde_json::from_str(trimmed)
                .map_err(|e| format!("invalid asciicast header: {e}"))?;
            match full.get("version").and_then(|v| v.as_u64()) {
                Some(1) => Self::parse_v1(&full)?,
                Some(other) => return Err(format!("unsupported asciicast version {other}")),
                None => return Err("missing asciicast version in header".into()),
            }
        };

        let event_bytes: usize = parsed
            .events
            .iter()
            .map(|e| {
                size_of::<Event>()
                    + match &e.kind {
                        EventKind::Output(s) => s.len(),
                        EventKind::Resize(_, _) => 0,
                    }
            })
            .sum();
        let retained_bytes = size_of::<Self>()
            + event_bytes
            + parsed.max_cols * parsed.max_rows * size_of::<Cell>() * 2;
        Ok(Self {
            cols: parsed.cols,
            rows: parsed.rows,
            max_cols: parsed.max_cols,
            max_rows: parsed.max_rows,
            duration: parsed.duration.clamp(0.0, MAX_DURATION_SECONDS),
            embedded_theme: parsed.embedded_theme,
            events: parsed.events.into_boxed_slice(),
            fingerprint,
            retained_bytes,
            replay: Mutex::new(ReplayState {
                event_index: 0,
                vt: new_vt(parsed.cols, parsed.rows),
                cached_frame: None,
            }),
        })
    }

    fn parse_v1(doc: &serde_json::Value) -> Result<ParsedRecording, String> {
        let cols = clamp_cols(
            doc.get("width")
                .and_then(|v| v.as_u64())
                .ok_or("missing width in asciicast v1 header")?,
        );
        let rows = clamp_rows(
            doc.get("height")
                .and_then(|v| v.as_u64())
                .ok_or("missing height in asciicast v1 header")?,
        );
        let stdout = doc
            .get("stdout")
            .and_then(|v| v.as_array())
            .ok_or("missing stdout array in asciicast v1")?;
        let mut events = Vec::with_capacity(stdout.len());
        let mut elapsed = 0.0_f64;
        for entry in stdout {
            let Some(pair) = entry.as_array() else {
                continue;
            };
            if pair.len() < 2 {
                continue;
            }
            let delta = pair[0]
                .as_f64()
                .filter(|v| v.is_finite())
                .unwrap_or(0.0)
                .max(0.0);
            elapsed += delta;
            if let Some(data) = pair[1].as_str() {
                events.push(Event {
                    time: elapsed,
                    kind: EventKind::Output(data.into()),
                });
            }
        }
        let duration = doc
            .get("duration")
            .and_then(|v| v.as_f64())
            .filter(|d| d.is_finite() && *d >= 0.0)
            .map(|d| d.max(elapsed))
            .unwrap_or(elapsed);
        Ok(ParsedRecording {
            cols,
            rows,
            max_cols: cols,
            max_rows: rows,
            duration,
            embedded_theme: None,
            events,
        })
    }

    fn parse_v2<'a>(
        header: &serde_json::Value,
        lines: impl Iterator<Item = &'a str>,
    ) -> Result<ParsedRecording, String> {
        let cols = clamp_cols(
            header
                .get("width")
                .and_then(|v| v.as_u64())
                .ok_or("missing width in asciicast v2 header")?,
        );
        let rows = clamp_rows(
            header
                .get("height")
                .and_then(|v| v.as_u64())
                .ok_or("missing height in asciicast v2 header")?,
        );
        let idle_limit = header
            .get("idle_time_limit")
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite() && *v > 0.0);
        let embedded_theme = header.get("theme").and_then(parse_header_theme);
        let (events, max_cols, max_rows, effective_time) =
            parse_stream(lines, cols, rows, idle_limit, false, false);
        let duration = if idle_limit.is_some() {
            effective_time
        } else {
            header
                .get("duration")
                .and_then(|v| v.as_f64())
                .filter(|d| d.is_finite() && *d >= 0.0)
                .map(|d| d.max(effective_time))
                .unwrap_or(effective_time)
        };
        Ok(ParsedRecording {
            cols,
            rows,
            max_cols,
            max_rows,
            duration,
            embedded_theme,
            events,
        })
    }

    fn parse_v3<'a>(
        header: &serde_json::Value,
        lines: impl Iterator<Item = &'a str>,
    ) -> Result<ParsedRecording, String> {
        let term = header
            .get("term")
            .ok_or("missing term object in asciicast v3 header")?;
        let cols = clamp_cols(
            term.get("cols")
                .and_then(|v| v.as_u64())
                .ok_or("missing term.cols in asciicast v3 header")?,
        );
        let rows = clamp_rows(
            term.get("rows")
                .and_then(|v| v.as_u64())
                .ok_or("missing term.rows in asciicast v3 header")?,
        );
        let idle_limit = header
            .get("idle_time_limit")
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite() && *v > 0.0);
        let embedded_theme = term.get("theme").and_then(parse_header_theme);
        let (events, max_cols, max_rows, effective_time) =
            parse_stream(lines, cols, rows, idle_limit, true, true);
        Ok(ParsedRecording {
            cols,
            rows,
            max_cols,
            max_rows,
            duration: effective_time,
            embedded_theme,
            events,
        })
    }

    /// Stable layout grid dimensions (maximum across initial and resize events).
    pub fn layout_grid(&self) -> (usize, usize) {
        (self.max_cols, self.max_rows)
    }

    pub fn duration_fraction(&self) -> panko_core::Fraction {
        let millis = (self.duration.clamp(0.0, MAX_DURATION_SECONDS) * 1000.0).round() as u64;
        if millis == 0 {
            panko_core::Fraction::from(1u64)
        } else {
            panko_core::Fraction::new(millis, 1000u64)
        }
    }

    pub fn embedded_theme(&self) -> Option<&ThemePalette> {
        self.embedded_theme.as_ref()
    }

    pub fn fingerprint(&self) -> u64 {
        self.fingerprint
    }

    pub fn retained_bytes(&self) -> usize {
        self.retained_bytes
    }

    /// Approximate natural size in pixels without requiring native font metrics.
    pub fn estimated_size(&self, style: &Style) -> [f32; 2] {
        let font_size = style.clamped_font_size();
        let line_height = style.clamped_line_height();
        let padding = style.clamped_padding();
        let cell_w = font_size * DEFAULT_CELL_ASPECT;
        let cell_h = font_size * line_height;
        [
            (self.max_cols as f32 * cell_w + padding * 2.0).max(1.0),
            (self.max_rows as f32 * cell_h + padding * 2.0).max(1.0),
        ]
    }

    pub fn event_index_at(&self, time_seconds: f64) -> usize {
        if !time_seconds.is_finite() || time_seconds < 0.0 {
            return 0;
        }
        self.events.partition_point(|e| e.time <= time_seconds)
    }

    pub(crate) fn frame_at(&self, time_seconds: f64) -> Arc<Frame> {
        let target = self.event_index_at(time_seconds);
        let mut state = self
            .replay
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if state.event_index == target
            && let Some(frame) = &state.cached_frame
        {
            return Arc::clone(frame);
        }
        if target < state.event_index {
            state.vt = new_vt(self.cols, self.rows);
            state.event_index = 0;
            state.cached_frame = None;
        }
        for event in &self.events[state.event_index..target] {
            match &event.kind {
                EventKind::Output(text) => {
                    let _ = state.vt.feed_str(text);
                }
                EventKind::Resize(cols, rows) => {
                    let _ = state.vt.resize(*cols, *rows);
                }
            }
        }
        state.event_index = target;
        let frame = Arc::new(extract_frame(&state.vt));
        state.cached_frame = Some(Arc::clone(&frame));
        frame
    }
}

fn clamp_cols(v: u64) -> usize {
    usize::try_from(v)
        .unwrap_or(MAX_COLS)
        .clamp(MIN_COLS, MAX_COLS)
}

fn clamp_rows(v: u64) -> usize {
    usize::try_from(v)
        .unwrap_or(MAX_ROWS)
        .clamp(MIN_ROWS, MAX_ROWS)
}

fn parse_header_theme(val: &serde_json::Value) -> Option<ThemePalette> {
    ThemePalette::from_header(
        val.get("fg").and_then(|v| v.as_str()),
        val.get("bg").and_then(|v| v.as_str()),
        val.get("palette").and_then(|v| v.as_str()),
    )
}

fn parse_resize(data: &str) -> Option<(usize, usize)> {
    let mut parts = data.split(['x', 'X']);
    let cols = parts.next()?.trim().parse::<u64>().ok()?;
    let rows = parts.next()?.trim().parse::<u64>().ok()?;
    Some((clamp_cols(cols), clamp_rows(rows)))
}

fn parse_stream<'a>(
    lines: impl Iterator<Item = &'a str>,
    initial_cols: usize,
    initial_rows: usize,
    idle_limit: Option<f64>,
    relative_time: bool,
    allow_comments: bool,
) -> (Vec<Event>, usize, usize, f64) {
    let mut events = Vec::new();
    let mut max_cols = initial_cols;
    let mut max_rows = initial_rows;
    let mut prev_raw_time = 0.0_f64;
    let mut effective_time = 0.0_f64;

    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() || (allow_comments && trimmed.starts_with('#')) {
            continue;
        }
        let Ok(arr) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            continue;
        };
        let Some(items) = arr.as_array() else {
            continue;
        };
        if items.len() < 3 {
            continue;
        }
        let Some(raw_time) = items[0].as_f64().filter(|t| t.is_finite()) else {
            continue;
        };
        let mut delta = if relative_time {
            raw_time.max(0.0)
        } else {
            let d = (raw_time - prev_raw_time).max(0.0);
            prev_raw_time = raw_time.max(prev_raw_time);
            d
        };
        if let Some(limit) = idle_limit {
            delta = delta.min(limit);
        }
        effective_time += delta;

        let Some(code) = items[1].as_str() else {
            continue;
        };
        let Some(data) = items[2].as_str() else {
            continue;
        };
        match code {
            "o" => events.push(Event {
                time: effective_time,
                kind: EventKind::Output(data.into()),
            }),
            "r" => {
                if let Some((cols, rows)) = parse_resize(data) {
                    max_cols = max_cols.max(cols);
                    max_rows = max_rows.max(rows);
                    events.push(Event {
                        time: effective_time,
                        kind: EventKind::Resize(cols, rows),
                    });
                }
            }
            _ => {}
        }
    }

    (events, max_cols, max_rows, effective_time)
}

fn map_avt_color(color: Option<avt::Color>) -> CellColor {
    match color {
        None => CellColor::Default,
        Some(avt::Color::Indexed(i)) => CellColor::Indexed(i),
        Some(avt::Color::RGB(rgb)) => CellColor::Rgb([rgb.r, rgb.g, rgb.b]),
    }
}

fn extract_frame(vt: &avt::Vt) -> Frame {
    let (cols, rows) = vt.size();
    let mut lines = Vec::with_capacity(rows);
    for line in vt.view() {
        let mut row = Vec::with_capacity(cols);
        for cell in line.cells() {
            let width = cell.width();
            // Skip WideTail continuation cells; the preceding WideHead already spans 2 columns.
            if width == 0 {
                continue;
            }
            let pen = cell.pen();
            row.push(Cell {
                ch: cell.char(),
                fg: map_avt_color(pen.foreground()),
                bg: map_avt_color(pen.background()),
                flags: CellFlags {
                    bold: pen.is_bold(),
                    italic: pen.is_italic(),
                    faint: pen.is_faint(),
                    underline: pen.is_underline(),
                    strikethrough: pen.is_strikethrough(),
                    inverse: pen.is_inverse(),
                },
                width,
            });
        }
        lines.push(row);
    }
    let c = vt.cursor();
    let cursor = if c.visible && c.col < cols && c.row < rows {
        Some((c.col, c.row))
    } else {
        None
    };
    Frame { lines, cursor }
}
