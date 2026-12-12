//! Typography for application controls and native shaping.

use crate::{Font, descriptor::validate_family};
use std::sync::Arc;

/// Ordered family preferences. The native shaper uses the first face that
/// covers each glyph, then its platform fallback.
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
        let mut entries = Vec::with_capacity(self.entries.len() + 1);
        entries.push(family.to_owned());
        entries.extend(
            self.entries
                .iter()
                .filter(|name| !name.eq_ignore_ascii_case(family))
                .cloned(),
        );
        Self::from_entries(entries)
    }

    pub fn fallback(self, family: impl Into<String>) -> Self {
        let family = family.into();
        if self
            .entries
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(&family))
        {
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
        let native_names = entries.join(",");
        Self {
            entries: entries.into(),
            native_names: native_names.into(),
        }
    }

    pub fn families(&self) -> &[String] {
        &self.entries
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FontWeight {
    Thin,
    ExtraLight,
    Light,
    #[default]
    Normal,
    Medium,
    Semibold,
    Bold,
    ExtraBold,
    Black,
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
}

impl TextStyle {
    pub fn new(families: FontStack) -> Self {
        Self {
            families,
            size: 14.0,
            weight: FontWeight::Normal,
            style: FontStyle::Normal,
            tracking: 0.0,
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

    pub fn style(mut self, style: FontStyle) -> Self {
        self.style = style;
        self
    }

    pub fn italic(self) -> Self {
        self.style(FontStyle::Italic)
    }

    pub fn tracking(mut self, pixels: f32) -> Self {
        assert!(pixels.is_finite(), "font tracking must be finite");
        self.tracking = pixels;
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

    pub fn body(mut self, style: TextStyle) -> Self {
        self.body = style;
        self
    }

    pub fn heading(mut self, level: HeadingLevel, style: TextStyle) -> Self {
        self.headings[level as usize] = style;
        self
    }

    pub fn monospace(mut self, style: TextStyle) -> Self {
        self.monospace = style;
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
