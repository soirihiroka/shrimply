//! Typography for application controls and shaping.
use crate::{Font, validate_family};
use std::sync::Arc;

/// Inline emphasis, indexed by UTF-8 byte offsets in the plain text.
#[derive(Clone, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub struct InlineStyle {
    pub range: std::ops::Range<usize>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

impl InlineStyle {
    /// Recover a single edit from an inspector field that supplies only the final string.
    pub fn rebase(styles: &mut Vec<Self>, before: &str, after: &str) {
        let prefix = before
            .bytes()
            .zip(after.bytes())
            .take_while(|(a, b)| a == b)
            .count();
        let start = before.floor_char_boundary(prefix);
        let suffix = before[start..]
            .bytes()
            .rev()
            .zip(after[start..].bytes().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let end = before.ceil_char_boundary(before.len() - suffix);
        let new_len = after.len() - (before.len() - end) - start;
        Self::replace_range(styles, start..end, new_len);
    }

    /// Preserve unaffected ranges and inherit emphasis when replacing a styled word.
    pub fn replace_range(styles: &mut Vec<Self>, old: std::ops::Range<usize>, new_len: usize) {
        let end = old.start + new_len;
        styles.retain_mut(|style| {
            let range = &mut style.range;
            if range.end <= old.start {
                return true;
            }
            if range.start >= old.end {
                range.start = end.saturating_add(range.start - old.end);
            } else if range.start > old.start {
                range.start = end;
            }
            range.end = if range.end >= old.end {
                end.saturating_add(range.end - old.end)
            } else {
                old.start
            };
            range.start < range.end
        });
    }
}

/// Ordered family preferences. The shaper uses the first face covering each glyph.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct FontStack {
    entries: Arc<[String]>,
    native_names: Arc<str>,
}

impl FontStack {
    pub fn new(family: impl Into<String>) -> Self {
        Self::from_entries(vec![family.into()])
    }

    /// Try a user-selected face before the original fallbacks. Invalid display
    /// names from imported documents leave the UI stack unchanged.
    pub fn prefer(self, family: &str) -> Self {
        if validate_family(family).is_err() || self.entries[0].eq_ignore_ascii_case(family) {
            return self;
        }
        let entries = std::iter::once(family.to_owned())
            .chain(
                self.entries
                    .iter()
                    .filter(|name| !name.eq_ignore_ascii_case(family))
                    .cloned(),
            )
            .collect();
        Self::from_entries(entries)
    }

    pub fn fallback(self, family: impl Into<String>) -> Self {
        let family = family.into();
        if self.entries.iter().any(|e| e.eq_ignore_ascii_case(&family)) {
            return self;
        }
        let mut entries = self.entries.to_vec();
        entries.push(family);
        Self::from_entries(entries)
    }

    fn from_entries(entries: Vec<String>) -> Self {
        for entry in &entries {
            validate_family(entry).expect("valid font stack family");
        }
        let native_names = entries.join(",").into();
        Self {
            entries: entries.into(),
            native_names,
        }
    }

    pub fn native_names(&self) -> &Arc<str> {
        &self.native_names
    }
}

impl From<&FontStack> for Font {
    fn from(stack: &FontStack) -> Self {
        Self::Family(stack.entries.clone())
    }
}

#[repr(u16)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FontWeight {
    Thin = 100,
    ExtraLight = 200,
    Light = 300,
    #[default]
    Normal = 400,
    Medium = 500,
    Semibold = 600,
    Bold = 700,
    ExtraBold = 800,
    Black = 900,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FontStyle {
    #[default]
    Normal,
    Italic,
    Oblique,
}

#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct TextStyle {
    pub families: FontStack,
    pub size: f32,
    pub weight: FontWeight,
    pub style: FontStyle,
    pub tracking: f32,
    pub tabular_digits: bool,
}

impl TextStyle {
    pub fn new(families: FontStack) -> Self {
        Self {
            families,
            size: 14.0,
            weight: FontWeight::Normal,
            style: FontStyle::Normal,
            tracking: 0.0,
            tabular_digits: false,
        }
    }

    pub fn size(mut self, pixels: f32) -> Self {
        assert!(
            pixels.is_finite() && pixels > 0.0,
            "font size must be positive and finite"
        );
        self.size = pixels;
        self
    }

    pub fn weight(mut self, weight: FontWeight) -> Self {
        self.weight = weight;
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct Typography {
    pub body: TextStyle,
    headings: [TextStyle; 6],
    pub monospace: TextStyle,
    pub label: TextStyle,
    pub supporting: TextStyle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextRole {
    Body,
    Heading(HeadingLevel),
    Monospace,
    Label,
    Supporting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeadingLevel {
    H1,
    H2,
    H3,
    H4,
    H5,
    H6,
}

impl Typography {
    pub fn new(body: TextStyle) -> Self {
        Self {
            headings: [32.0, 26.0, 22.0, 19.0, 17.0, 15.0]
                .map(|size| body.clone().size(size).weight(FontWeight::Semibold)),
            monospace: TextStyle::new(FontStack::new("monospace")).size(body.size),
            label: body.clone().size(13.0),
            supporting: body.clone().size(12.0),
            body,
        }
    }

    pub fn heading(mut self, level: HeadingLevel, style: TextStyle) -> Self {
        self.headings[level as usize] = style;
        self
    }

    pub fn label(mut self, style: TextStyle) -> Self {
        self.label = style;
        self
    }

    pub fn supporting(mut self, style: TextStyle) -> Self {
        self.supporting = style;
        self
    }

    pub fn resolve(&self, role: TextRole) -> &TextStyle {
        match role {
            TextRole::Body => &self.body,
            TextRole::Heading(level) => &self.headings[level as usize],
            TextRole::Monospace => &self.monospace,
            TextRole::Label => &self.label,
            TextRole::Supporting => &self.supporting,
        }
    }
}

impl Default for Typography {
    fn default() -> Self {
        Self::new(TextStyle::new(
            FontStack::new("system-ui").fallback("sans-serif"),
        ))
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum SubpixelOrder {
    Rgb,
    Bgr,
    VerticalRgb,
    VerticalBgr,
}
