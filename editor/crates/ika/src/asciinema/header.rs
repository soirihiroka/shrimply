//! Asciicast v2/v3 header colors.
use panko::code_theme::{CodePalette, CodeTheme};

/// Parse a theme from asciicast v2/v3 header fields (`fg`, `bg`, colon-separated `palette`).
pub(super) fn parse_theme(
    fg: Option<&str>,
    bg: Option<&str>,
    palette: Option<&str>,
) -> Option<CodePalette> {
    let base = CodePalette::for_theme(CodeTheme::Asciinema);
    let parsed_fg = fg.and_then(parse_color);
    let parsed_bg = bg.and_then(parse_color);
    let parsed_palette = palette.and_then(parse_palette);
    if parsed_fg.is_none() && parsed_bg.is_none() && parsed_palette.is_none() {
        return None;
    }
    Some(CodePalette {
        fg: parsed_fg.unwrap_or(base.fg),
        bg: parsed_bg.unwrap_or(base.bg),
        ansi: parsed_palette.unwrap_or(base.ansi),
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
    let colors: Vec<[u8; 3]> = raw.split(':').filter_map(parse_color).collect();
    if colors.len() >= 16 {
        let mut out = [[0u8; 3]; 16];
        out.copy_from_slice(&colors[..16]);
        Some(out)
    } else if colors.len() >= 8 {
        let mut out = [[0u8; 3]; 16];
        out[..8].copy_from_slice(&colors[..8]);
        out[8..16].copy_from_slice(&colors[..8]);
        Some(out)
    } else {
        None
    }
}
