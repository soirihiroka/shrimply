use std::borrow::Cow;

use crate::project::{Color, SvgColorOverride, SvgPaintKind};

pub const SVG_COLOR_LIMIT: usize = 32;
const DEFAULT_FILL: Color<u8> = Color::<u8>::BLACK;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SvgPaintColor {
    pub kind: SvgPaintKind,
    pub color: Color<u8>,
}

pub fn paint_colors(svg: &str) -> Vec<SvgPaintColor> {
    let mut colors = Vec::new();
    for (attr, kind) in [
        ("fill", SvgPaintKind::Fill),
        ("stroke", SvgPaintKind::Stroke),
    ] {
        let mut rest = svg;
        while colors.len() < SVG_COLOR_LIMIT {
            let Some((_, value, next)) = find_attr(rest, attr) else {
                break;
            };
            if let Some(color) = parse_svg_color(value) {
                push_unique(&mut colors, SvgPaintColor { kind, color });
            }
            rest = next;
        }
    }
    let mut rest = svg;
    while colors.len() < SVG_COLOR_LIMIT {
        let Some((_, style, next)) = find_attr(rest, "style") else {
            break;
        };
        for (name, value) in style.split(';').filter_map(|d| d.split_once(':')) {
            if let Some(kind) = paint_kind(name.trim())
                && let Some(color) = parse_svg_color(value)
            {
                push_unique(&mut colors, SvgPaintColor { kind, color });
            }
        }
        rest = next;
    }
    if uses_default_fill(svg) {
        push_unique(
            &mut colors,
            SvgPaintColor {
                kind: SvgPaintKind::Fill,
                color: DEFAULT_FILL,
            },
        );
    }
    colors
}

pub fn apply_overrides(svg: &str, overrides: &[SvgColorOverride]) -> String {
    if overrides.is_empty() {
        return svg.to_string();
    }
    let default_fill = uses_default_fill(svg)
        .then(|| override_color(overrides, SvgPaintKind::Fill, DEFAULT_FILL))
        .flatten();
    let mut output = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(start) = rest.find('<') {
        output.push_str(&rest[..start]);
        rest = &rest[start..];
        let Some(end) = rest.find('>') else {
            output.push_str(rest);
            return output;
        };
        output.push_str(&rewrite_tag(&rest[..=end], overrides, default_fill));
        rest = &rest[end + 1..];
    }
    output.push_str(rest);
    output
}

fn paint_kind(name: &str) -> Option<SvgPaintKind> {
    match name {
        "fill" => Some(SvgPaintKind::Fill),
        "stroke" => Some(SvgPaintKind::Stroke),
        _ => None,
    }
}

fn rewrite_cow<'a>(
    input: Cow<'a, str>,
    attr: &str,
    replace: impl FnMut(&str) -> Option<String>,
) -> Cow<'a, str> {
    match input {
        Cow::Borrowed(s) => rewrite_attr_value(s, attr, replace),
        Cow::Owned(s) => Cow::Owned(rewrite_attr_value(&s, attr, replace).into_owned()),
    }
}

fn rewrite_tag<'a>(
    tag: &'a str,
    overrides: &[SvgColorOverride],
    default_fill: Option<Color<u8>>,
) -> Cow<'a, str> {
    let mut rewritten = Cow::Borrowed(tag);
    for (attr, kind) in [
        ("fill", SvgPaintKind::Fill),
        ("stroke", SvgPaintKind::Stroke),
    ] {
        rewritten = rewrite_cow(rewritten, attr, |v| replaced_color_str(v, kind, overrides));
    }
    rewritten = rewrite_cow(rewritten, "style", |v| rewrite_style(v, overrides));
    if let Some(default_fill) = default_fill
        && tag_name(&rewritten) == Some("path")
    {
        let end = rewritten.len() - if rewritten.ends_with("/>") { 2 } else { 1 };
        return Cow::Owned(format!(
            "{} fill=\"{}\"{}",
            &rewritten[..end],
            svg_color_string(default_fill),
            &rewritten[end..]
        ));
    }
    rewritten
}

fn parse_svg_color(value: &str) -> Option<Color<u8>> {
    let value = value.trim();
    (!value.eq_ignore_ascii_case("transparent"))
        .then(|| panko::parse_css_color(value))
        .flatten()
}

fn replaced_color_str(
    value: &str,
    kind: SvgPaintKind,
    overrides: &[SvgColorOverride],
) -> Option<String> {
    parse_svg_color(value)
        .and_then(|color| override_color(overrides, kind, color))
        .map(svg_color_string)
}

fn uses_default_fill(svg: &str) -> bool {
    find_attr(svg, "fill").is_none() && !svg.contains("fill:") && svg.contains("<path")
}

fn tag_name(tag: &str) -> Option<&str> {
    let tag = tag.trim_start().strip_prefix('<')?.trim_start();
    let tag = tag.strip_prefix('/').unwrap_or(tag);
    (!tag.starts_with(['!', '?']))
        .then(|| {
            tag.split(|c: char| c.is_ascii_whitespace() || matches!(c, '/' | '>'))
                .next()
        })
        .flatten()
}

fn rewrite_attr_value<'a>(
    tag: &'a str,
    attr: &str,
    mut replace: impl FnMut(&str) -> Option<String>,
) -> Cow<'a, str> {
    let Some(first) = find_attr(tag, attr) else {
        return Cow::Borrowed(tag);
    };
    let mut output = String::with_capacity(tag.len());
    let mut rest = tag;
    let mut next_match = Some(first);
    while let Some((prefix_len, value, next)) = next_match {
        output.push_str(&rest[..prefix_len]);
        let quote = rest[prefix_len..].chars().next().unwrap_or('"');
        output.push(quote);
        output.push_str(replace(value).as_deref().unwrap_or(value));
        output.push(quote);
        rest = next;
        next_match = find_attr(rest, attr);
    }
    output.push_str(rest);
    Cow::Owned(output)
}

fn rewrite_style(style: &str, overrides: &[SvgColorOverride]) -> Option<String> {
    let mut output = String::with_capacity(style.len());
    let mut changed = false;
    for (index, declaration) in style.split(';').enumerate() {
        if index > 0 {
            output.push(';');
        }
        let Some((name, value)) = declaration.split_once(':') else {
            output.push_str(declaration);
            continue;
        };
        let Some(kind) = paint_kind(name.trim()) else {
            output.push_str(declaration);
            continue;
        };
        output.push_str(name);
        output.push(':');
        if let Some(color) = replaced_color_str(value, kind, overrides) {
            output.push_str(&color);
            changed = true;
        } else {
            output.push_str(value);
        }
    }
    changed.then_some(output)
}

fn find_attr<'a>(input: &'a str, attr: &str) -> Option<(usize, &'a str, &'a str)> {
    let is_ident = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
    let mut offset = 0;
    while let Some(index) = input[offset..].find(attr) {
        let start = offset + index;
        let after_name = start + attr.len();
        offset = after_name;
        if input[..start].chars().next_back().is_some_and(is_ident)
            || input[after_name..].chars().next().is_some_and(is_ident)
        {
            continue;
        }
        let Some(after_eq) = input[after_name..].trim_start().strip_prefix('=') else {
            continue;
        };
        let quoted = after_eq.trim_start();
        let quote = quoted.chars().next()?;
        if !matches!(quote, '"' | '\'') {
            return None;
        }
        let quote_index = input.len() - quoted.len();
        let value_start = quote_index + quote.len_utf8();
        let value_end = value_start + input[value_start..].find(quote)?;
        return Some((
            quote_index,
            &input[value_start..value_end],
            &input[value_end + quote.len_utf8()..],
        ));
    }
    None
}

fn push_unique(colors: &mut Vec<SvgPaintColor>, color: SvgPaintColor) {
    if colors.len() < SVG_COLOR_LIMIT && !colors.contains(&color) {
        colors.push(color);
    }
}

fn override_color(
    overrides: &[SvgColorOverride],
    kind: SvgPaintKind,
    original: Color<u8>,
) -> Option<Color<u8>> {
    overrides
        .iter()
        .find(|o| o.kind == kind && o.original == original)
        .map(|o| o.replacement)
}

fn svg_color_string(color: Color<u8>) -> String {
    if color.a == 255 {
        format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b)
    } else {
        format!(
            "#{:02x}{:02x}{:02x}{:02x}",
            color.r, color.g, color.b, color.a
        )
    }
}
