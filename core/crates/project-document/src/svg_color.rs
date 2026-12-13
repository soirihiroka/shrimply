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
    collect_attr_colors(svg, "fill", SvgPaintKind::Fill, &mut colors);
    collect_attr_colors(svg, "stroke", SvgPaintKind::Stroke, &mut colors);
    collect_style_colors(svg, &mut colors);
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

fn collect_attr_colors(
    svg: &str,
    attr: &'static str,
    kind: SvgPaintKind,
    colors: &mut Vec<SvgPaintColor>,
) {
    let mut rest = svg;
    while colors.len() < SVG_COLOR_LIMIT {
        let Some((_, value, next)) = find_attr(rest, attr) else {
            break;
        };
        if let Some(color) = parse_svg_color(value) {
            push_unique(colors, SvgPaintColor { kind, color });
        }
        rest = next;
    }
}

fn collect_style_colors(svg: &str, colors: &mut Vec<SvgPaintColor>) {
    let mut rest = svg;
    while colors.len() < SVG_COLOR_LIMIT {
        let Some((_, style, next)) = find_attr(rest, "style") else {
            break;
        };
        for declaration in style.split(';') {
            let Some((name, value)) = declaration.split_once(':') else {
                continue;
            };
            let kind = match name.trim() {
                "fill" => SvgPaintKind::Fill,
                "stroke" => SvgPaintKind::Stroke,
                _ => continue,
            };
            if let Some(color) = parse_svg_color(value) {
                push_unique(colors, SvgPaintColor { kind, color });
            }
            if colors.len() >= SVG_COLOR_LIMIT {
                break;
            }
        }
        rest = next;
    }
}

fn rewrite_tag<'a>(
    tag: &'a str,
    overrides: &[SvgColorOverride],
    default_fill: Option<Color<u8>>,
) -> Cow<'a, str> {
    let t1 = rewrite_attr_value(tag, "fill", |v| {
        replaced_color_str(v, SvgPaintKind::Fill, overrides)
    });
    let t2 = match t1 {
        Cow::Borrowed(s) => rewrite_attr_value(s, "stroke", |v| {
            replaced_color_str(v, SvgPaintKind::Stroke, overrides)
        }),
        Cow::Owned(s) => Cow::Owned(
            rewrite_attr_value(&s, "stroke", |v| {
                replaced_color_str(v, SvgPaintKind::Stroke, overrides)
            })
            .into_owned(),
        ),
    };
    let rewritten = match t2 {
        Cow::Borrowed(s) => rewrite_attr_value(s, "style", |v| rewrite_style(v, overrides)),
        Cow::Owned(s) => Cow::Owned(
            rewrite_attr_value(&s, "style", |v| rewrite_style(v, overrides)).into_owned(),
        ),
    };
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
    if tag.starts_with(['!', '?']) {
        return None;
    }
    tag.split(|c: char| c.is_ascii_whitespace() || matches!(c, '/' | '>'))
        .next()
}

fn rewrite_attr_value<'a>(
    tag: &'a str,
    attr: &str,
    mut replace: impl FnMut(&str) -> Option<String>,
) -> Cow<'a, str> {
    let Some((first_prefix, first_val, first_next)) = find_attr(tag, attr) else {
        return Cow::Borrowed(tag);
    };
    let mut output = String::with_capacity(tag.len());
    let mut rest = tag;
    let mut next_match = Some((first_prefix, first_val, first_next));
    while let Some((prefix_len, value, next)) = next_match {
        output.push_str(&rest[..prefix_len]);
        let quote = rest[prefix_len..].chars().next().unwrap_or('"');
        output.push(quote);
        match replace(value) {
            Some(replaced) => output.push_str(&replaced),
            None => output.push_str(value),
        }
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
        let kind = match name.trim() {
            "fill" => SvgPaintKind::Fill,
            "stroke" => SvgPaintKind::Stroke,
            _ => {
                output.push_str(declaration);
                continue;
            }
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
    let mut rest = input;
    let mut offset = 0;
    loop {
        let index = rest.find(attr)?;
        let before = rest[..index].chars().next_back();
        let after = rest[index + attr.len()..].chars().next();
        if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            || after.is_some_and(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            offset += index + attr.len();
            rest = &rest[index + attr.len()..];
            continue;
        }

        let tail = &rest[index + attr.len()..];
        let tail = tail.trim_start();
        let skipped_before_equals = rest[index + attr.len()..].len() - tail.len();
        if !tail.starts_with('=') {
            offset += index + attr.len();
            rest = &rest[index + attr.len()..];
            continue;
        }
        let value = tail[1..].trim_start();
        let skipped_after_equals = tail[1..].len() - value.len();
        let quote = value.chars().next()?;
        if quote != '"' && quote != '\'' {
            return None;
        }
        let value = &value[quote.len_utf8()..];
        let end = value.find(quote)?;
        let quote_index =
            offset + index + attr.len() + skipped_before_equals + 1 + skipped_after_equals;
        let value_start = quote_index + quote.len_utf8();
        let value_end = value_start + end;
        let next_start = value_end + quote.len_utf8();
        return Some((
            quote_index,
            &input[value_start..value_end],
            &input[next_start..],
        ));
    }
}

fn push_unique(colors: &mut Vec<SvgPaintColor>, color: SvgPaintColor) {
    if colors.len() >= SVG_COLOR_LIMIT || colors.contains(&color) {
        return;
    }
    colors.push(color);
}

fn override_color(
    overrides: &[SvgColorOverride],
    kind: SvgPaintKind,
    original: Color<u8>,
) -> Option<Color<u8>> {
    overrides
        .iter()
        .find(|override_color| override_color.kind == kind && override_color.original == original)
        .map(|override_color| override_color.replacement)
}

fn parse_svg_color(value: &str) -> Option<Color<u8>> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("none")
        || value.eq_ignore_ascii_case("currentColor")
        || value.starts_with("url(")
    {
        return None;
    }
    if let Some(hex) = value.strip_prefix('#') {
        return parse_hex_color(hex);
    }
    parse_rgb_function(value)
}

fn parse_hex_color(hex: &str) -> Option<Color<u8>> {
    let byte = |i: usize| match hex.len() {
        3 | 4 => Some((hex.as_bytes().get(i).copied()? as char).to_digit(16)? as u8 * 17),
        6 | 8 => u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok(),
        _ => None,
    };
    let a = match hex.len() {
        3 | 6 => u8::MAX,
        4 | 8 => byte(3)?,
        _ => return None,
    };
    Some(Color::<u8>::from_rgba(byte(0)?, byte(1)?, byte(2)?, a))
}

fn parse_rgb_function(value: &str) -> Option<Color<u8>> {
    let (alpha, body) = value
        .strip_prefix("rgba(")
        .and_then(|v| v.strip_suffix(')'))
        .map(|b| (true, b))
        .or_else(|| {
            value
                .strip_prefix("rgb(")
                .and_then(|v| v.strip_suffix(')'))
                .map(|b| (false, b))
        })?;
    let mut parts = body.split(',').map(str::trim);
    let r = parse_channel(parts.next()?, false)?;
    let g = parse_channel(parts.next()?, false)?;
    let b = parse_channel(parts.next()?, false)?;
    let a = if alpha {
        parse_channel(parts.next()?, true)?
    } else {
        u8::MAX
    };
    parts
        .next()
        .is_none()
        .then(|| Color::<u8>::from_rgba(r, g, b, a))
}

fn parse_channel(value: &str, normalized_alpha: bool) -> Option<u8> {
    if let Some(percent) = value.strip_suffix('%') {
        return Some((percent.parse::<f32>().ok()?.clamp(0.0, 100.0) * 2.55).round() as u8);
    }
    let value = value.parse::<f32>().ok()?;
    Some(if normalized_alpha {
        (value.clamp(0.0, 1.0) * 255.0).round() as u8
    } else {
        value.round().clamp(0.0, 255.0) as u8
    })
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
