//! Asciicast v2/v3 header colors.
use panko::code_theme::{CodePalette, CodeTheme};

/// Parse a theme from asciicast v2/v3 header fields (`fg`, `bg`, colon-separated `palette`).
pub(super) fn parse_theme(theme: &serde_json::Value) -> Option<CodePalette> {
    let field = |name: &str| theme.get(name)?.as_str();
    let fg = field("fg").and_then(parse_color);
    let bg = field("bg").and_then(parse_color);
    let ansi = field("palette").and_then(parse_palette);
    if fg.is_none() && bg.is_none() && ansi.is_none() {
        return None;
    }
    let base = CodePalette::for_theme(CodeTheme::Asciinema);
    Some(CodePalette {
        fg: fg.unwrap_or(base.fg),
        bg: bg.unwrap_or(base.bg),
        ansi: ansi.unwrap_or(base.ansi),
    })
}

fn parse_color(raw: &str) -> Option<[u8; 3]> {
    let s = raw.trim();
    if let Some(hex) = s.strip_prefix('#') {
        return matches!(hex.len(), 3 | 6)
            .then(|| panko::parse_css_color(s).map(|color| color.to_rgb_array()))
            .flatten();
    }
    if let Some(rest) = s.strip_prefix("rgb:") {
        let mut parts = rest.split('/');
        let parse_chan = |part: &str| -> Option<u8> {
            match part.len() {
                1 => u8::from_str_radix(part, 16).ok().map(|v| v * 17),
                2 => u8::from_str_radix(part, 16).ok(),
                4 => u16::from_str_radix(part, 16).ok().map(|v| (v >> 8) as u8),
                _ => None,
            }
        };
        let r = parse_chan(parts.next()?)?;
        let g = parse_chan(parts.next()?)?;
        let b = parse_chan(parts.next()?)?;
        return Some([r, g, b]);
    }
    None
}

fn parse_palette(raw: &str) -> Option<[[u8; 3]; 16]> {
    let mut palette = [[0; 3]; 16];
    let mut colors = raw.split(':').filter_map(parse_color);
    for (i, slot) in palette.iter_mut().enumerate() {
        match colors.next() {
            Some(color) => *slot = color,
            None if i < 8 => return None,
            None => {
                palette.copy_within(..8, 8);
                break;
            }
        }
    }
    Some(palette)
}
