//! Bounded Python-style numeric and string formatting for labels/interpolation.
use crate::{Fraction, Number, Type, Unit, Value};
use fraction::Sign;

pub const MAX_WIDTH: usize = 16_384;
pub const MAX_PRECISION: usize = 1_024;
pub const MAX_OUTPUT_BYTES: usize = 1_048_576;
pub const CONVERSIONS: [&str; 3] = ["s", "r", "a"];

#[derive(Default)]
struct Spec {
    fill: Option<char>,
    align: Option<char>,
    sign: Option<char>,
    normalize_zero: bool,
    alternate: bool,
    zero: bool,
    width: usize,
    grouping: Option<char>,
    precision: Option<usize>,
    kind: Option<char>,
}

impl Spec {
    fn parse(text: &str) -> Result<Self, String> {
        if text.len() > MAX_WIDTH {
            return Err("format specification is too long".into());
        }
        let chars: Vec<_> = text.chars().collect();
        let (mut spec, mut at) = (Self::default(), 0);
        let take = |at: &mut usize, set: &str| {
            let c = chars.get(*at).copied().filter(|&c| set.contains(c))?;
            *at += 1;
            Some(c)
        };
        if chars.get(1).is_some_and(|&c| "<>=^".contains(c)) {
            (spec.fill, spec.align, at) = (Some(chars[0]), Some(chars[1]), 2);
        } else {
            spec.align = take(&mut at, "<>=^");
        }
        spec.sign = take(&mut at, "+- ");
        spec.normalize_zero = take(&mut at, "z").is_some();
        spec.alternate = take(&mut at, "#").is_some();
        spec.zero = take(&mut at, "0").is_some();
        spec.width = digits(&chars, &mut at, MAX_WIDTH)?.unwrap_or(0);
        spec.grouping = take(&mut at, ",_");
        if take(&mut at, ".").is_some() {
            spec.precision = Some(
                digits(&chars, &mut at, MAX_PRECISION)?
                    .ok_or("format precision requires digits after '.'")?,
            );
        }
        if let Some(&kind) = chars.get(at) {
            if !"bcdoxXeEfFgGs%".contains(kind) {
                return Err(format!(
                    "unsupported format type '{kind}'; use b/o/x/X/d/c, f/e/g/%, or s"
                ));
            }
            spec.kind = Some(kind);
            at += 1;
        }
        if at != chars.len() {
            return Err(format!("invalid format specification '{text}'"));
        }
        Ok(spec)
    }

    fn string_options(&self) -> Result<(), String> {
        if self.sign.is_some()
            || self.alternate
            || self.normalize_zero
            || self.grouping.is_some()
            || self.align == Some('=')
            || self.kind.is_some_and(|k| k != 's')
        {
            return Err("numeric format options cannot be applied to String; use !s/!r with string alignment and precision".into());
        }
        Ok(())
    }

    fn numeric_options(&self) -> Result<(), String> {
        if self.kind == Some('s') {
            return Err("String format 's' cannot be applied to Number; use !s".into());
        }
        if self.kind.is_some_and(|k| "bcdoxX".contains(k))
            && (self.precision.is_some() || self.normalize_zero)
        {
            return Err("integer formats require an integral value without precision or z; use f/e/g for fractions".into());
        }
        if self.grouping == Some(',') && self.kind.is_some_and(|k| "boxX".contains(k)) {
            return Err("comma grouping is only supported for decimal numbers; use '_' with binary/octal/hex".into());
        }
        if self.kind == Some('c')
            && (self.sign.is_some() || self.alternate || self.grouping.is_some())
        {
            return Err("character format 'c' requires an unsigned Unicode scalar without sign, alternate, or grouping options".into());
        }
        Ok(())
    }

    fn known_type(&self, ty: &Type) -> Result<(), String> {
        match ty {
            Type::Unknown | Type::Variable(_) | Type::BoundedVariable(..) | Type::Data => Ok(()),
            Type::Union(alts) => {
                let mut err = None;
                for t in alts {
                    match self.known_type(t) {
                        Ok(()) => return Ok(()),
                        Err(m) => err = Some(m),
                    }
                }
                err.map_or(Ok(()), Err)
            }
            Type::Numeric(_) | Type::RefinedNumeric(_) | Type::Fraction | Type::Bool => {
                self.numeric_options()
            }
            _ => self.string_options(),
        }
    }
}

/// Validate literal format syntax and statically known value types without allocating output.
pub fn validate(format: &str, ty: &Type, conversion: Option<&str>) -> Result<(), String> {
    let spec = Spec::parse(format)?;
    conversion_options(conversion)?;
    if conversion.is_some() {
        spec.string_options()
    } else {
        spec.known_type(ty)
    }
}

fn conversion_options(conversion: Option<&str>) -> Result<(), String> {
    if let Some(c) = conversion
        && !CONVERSIONS.contains(&c)
    {
        return Err(format!("unknown conversion '!{c}'; use !s, !r, or !a"));
    }
    Ok(())
}

fn digits(chars: &[char], at: &mut usize, limit: usize) -> Result<Option<usize>, String> {
    let (start, mut value) = (*at, 0usize);
    while let Some(&c) = chars.get(*at).filter(|c| c.is_ascii_digit()) {
        value = value
            .checked_mul(10)
            .and_then(|v| v.checked_add(c as usize - '0' as usize))
            .filter(|&v| v <= limit)
            .ok_or_else(|| format!("format width/precision exceeds the supported limit {limit}"))?;
        *at += 1;
    }
    Ok((*at > start).then_some(value))
}

pub fn value(value: &Value, format: &str, conversion: Option<&str>) -> Result<String, String> {
    let spec = Spec::parse(format)?;
    conversion_options(conversion)?;
    if let Some(conv) = conversion {
        let text = match conv {
            "s" => plain(value)?,
            "r" | "a" => match value {
                Value::String(text) => quote(text, conv == "a")?,
                _ => {
                    let text = plain(value)?;
                    if conv == "a" {
                        let mut out = String::new();
                        for c in text.chars() {
                            if c.is_ascii() {
                                out.push(c);
                            } else {
                                unicode_escape(&mut out, c);
                            }
                            if out.len() > MAX_OUTPUT_BYTES {
                                return Err("ascii conversion exceeds the output byte limit".into());
                            }
                        }
                        out
                    } else {
                        text
                    }
                }
            },
            _ => unreachable!("validated conversion"),
        };
        return string(&text, &spec);
    }
    match value {
        Value::Number(n) if format.is_empty() => default_number(*n),
        Value::Number(n) => number_value(n.value, &spec),
        Value::Fraction(n) => number_value(*n, &spec),
        Value::Bool(b) if !format.is_empty() => number_value(Fraction::from(u64::from(*b)), &spec),
        Value::String(text) => string(text, &spec),
        _ => string(&plain(value)?, &spec),
    }
}

fn plain(value: &Value) -> Result<String, String> {
    match value {
        Value::Template(t) => t.render(MAX_OUTPUT_BYTES),
        Value::String(text) => {
            if text.len() > MAX_OUTPUT_BYTES {
                return Err("formatted string exceeds the output byte limit".into());
            }
            Ok(text.to_string())
        }
        Value::Number(n) => default_number(*n),
        Value::Fraction(n) => number_value(*n, &Spec::default()),
        Value::Bool(b) => Ok(b.to_string()),
        other => {
            let mut output = BoundedOutput(Vec::new());
            serde_json::to_writer(&mut output, other).map_err(|e| e.to_string())?;
            String::from_utf8(output.0).map_err(|e| e.to_string())
        }
    }
}

fn default_number(number: Number) -> Result<String, String> {
    if number.unit != Unit::Duration {
        return number_value(number.value, &Spec::default());
    }
    let Fraction::Rational(sign, ratio) = number.value else {
        return Err("cannot format a non-finite duration".into());
    };
    let (numer, denom) = (*ratio.numer(), *ratio.denom());
    let (secs, rem, d128) = (
        numer / denom,
        u128::from(numer % denom) * 1_000,
        u128::from(denom),
    );
    if !rem.is_multiple_of(d128) {
        return Ok(format!("{}s", number.value));
    }
    let sign = if sign == Sign::Minus && numer != 0 {
        "-"
    } else {
        ""
    };
    Ok(match (secs, rem / d128) {
        (s, 0) => format!("{sign}{s}s"),
        (0, ms) => format!("{sign}{ms}ms"),
        (s, ms) => format!("{sign}{s}s{ms}ms"),
    })
}

struct BoundedOutput(Vec<u8>);
impl std::io::Write for BoundedOutput {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if self.0.len().saturating_add(bytes.len()) > MAX_OUTPUT_BYTES {
            return Err(std::io::Error::other(
                "formatted value exceeds the output byte limit",
            ));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn quote(text: &str, ascii: bool) -> Result<String, String> {
    let delim = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::from(delim);
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == delim => {
                out.push('\\');
                out.push(c);
            }
            c if c.is_control() || ascii && !c.is_ascii() => unicode_escape(&mut out, c),
            c => out.push(c),
        }
        if out.len() >= MAX_OUTPUT_BYTES {
            return Err("repr exceeds the output byte limit".into());
        }
    }
    out.push(delim);
    Ok(out)
}

fn unicode_escape(out: &mut String, c: char) {
    use std::fmt::Write;
    let n = c as u32;
    if n <= 0xff {
        write!(out, "\\x{n:02x}")
    } else if n <= 0xffff {
        write!(out, "\\u{n:04x}")
    } else {
        write!(out, "\\U{n:08x}")
    }
    .expect("write String");
}

fn string(text: &str, spec: &Spec) -> Result<String, String> {
    spec.string_options()?;
    let text = if let Some(p) = spec.precision {
        text.chars().take(p).collect::<String>()
    } else {
        if text.len() > MAX_OUTPUT_BYTES {
            return Err("formatted string exceeds the output byte limit".into());
        }
        text.to_owned()
    };
    Ok(pad(&text, 0, spec, false))
}

fn number_value(value: Fraction, spec: &Spec) -> Result<String, String> {
    spec.numeric_options()?;
    let Fraction::Rational(sign, ratio) = value else {
        return Err("cannot format a non-finite number".into());
    };
    let (mut negative, integral) = (sign == Sign::Minus, *ratio.denom() == 1);
    let integer_kind = spec.kind.is_some_and(|k| "bcdoxX".contains(k));
    if integer_kind && !integral {
        return Err("integer formats require an integral value without precision or z; use f/e/g for fractions".into());
    }
    let mut prefix = String::new();
    let mut body = if integer_kind || spec.kind.is_none() && integral && spec.precision.is_none() {
        let integer = *ratio.numer();
        match spec.kind.unwrap_or('d') {
            k @ ('b' | 'o' | 'x' | 'X') => {
                if spec.alternate {
                    prefix.push('0');
                    prefix.push(k);
                }
                match k {
                    'b' => format!("{integer:b}"),
                    'o' => format!("{integer:o}"),
                    'x' => format!("{integer:x}"),
                    _ => format!("{integer:X}"),
                }
            }
            'c' => {
                if negative {
                    return Err("character format 'c' requires an unsigned Unicode scalar without sign, alternate, or grouping options".into());
                }
                let code =
                    u32::try_from(integer).map_err(|_| "character code exceeds Unicode range")?;
                let ch = char::from_u32(code).ok_or("character code is not a Unicode scalar")?;
                return Ok(pad(&ch.to_string(), 0, spec, true));
            }
            _ => integer.to_string(),
        }
    } else {
        let float = super::to_f64(value)?.abs();
        let precision = spec.precision.unwrap_or(6);
        let mut result = match spec.kind.unwrap_or('\0') {
            'f' | 'F' => format!("{float:.precision$}"),
            '%' => format!("{:.precision$}%", float * 100.),
            k @ ('e' | 'E') => exponent(&format!("{float:.precision$e}"), k == 'E')?,
            k @ ('g' | 'G') => general(float, precision.max(1), spec.alternate, k == 'G', false)?,
            '\0' if spec.precision.is_some() => {
                general(float, precision.max(1), spec.alternate, false, true)?
            }
            '\0' if float != 0. && !(1e-4..1e16).contains(&float) => {
                exponent(&format!("{float:e}"), false)?
            }
            '\0' => float.to_string(),
            _ => return Err("unsupported numeric format".into()),
        };
        if spec.alternate && !result.contains('.') {
            result.insert(result.find(['e', 'E', '%']).unwrap_or(result.len()), '.');
        }
        if spec.normalize_zero
            && result
                .split(['e', 'E', '%'])
                .next()
                .unwrap_or(&result)
                .chars()
                .all(|c| c == '0' || c == '.')
        {
            negative = false;
        }
        result
    };
    let sign = if negative {
        "-"
    } else {
        match spec.sign {
            Some('+') => "+",
            Some(' ') => " ",
            _ => "",
        }
    };
    if let Some(sep) = spec.grouping {
        let group = if integer_kind && spec.kind.is_some_and(|k| "boxX".contains(k)) {
            4
        } else {
            3
        };
        if spec.zero && spec.fill.is_none() && spec.align.is_none_or(|a| a == '=') {
            let end = int_end(&body, integer_kind);
            let target = spec
                .width
                .saturating_sub(sign.len() + prefix.len() + body.len() - end);
            let (mut lo, mut hi) = (end, target.max(end));
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                if mid + mid.saturating_sub(1) / group < target {
                    lo = mid + 1;
                } else {
                    hi = mid;
                }
            }
            body.insert_str(0, &"0".repeat(lo - end));
        }
        body = grouped(&body, sep, group, integer_kind);
    }
    Ok(pad(
        &format!("{sign}{prefix}{body}"),
        sign.len() + prefix.len(),
        spec,
        true,
    ))
}

fn int_end(body: &str, integer: bool) -> usize {
    if integer {
        body.len()
    } else {
        body.find(['.', 'e', 'E', '%']).unwrap_or(body.len())
    }
}

fn grouped(body: &str, sep: char, group: usize, integer: bool) -> String {
    let end = int_end(body, integer);
    let mut out = String::with_capacity(body.len() + end / group);
    for (i, c) in body[..end].chars().enumerate() {
        if i > 0 && (end - i).is_multiple_of(group) {
            out.push(sep);
        }
        out.push(c);
    }
    out.push_str(&body[end..]);
    out
}

pub(crate) fn pad_text(
    body: &str,
    width: usize,
    fill: char,
    align: char,
    reserve: impl FnOnce(usize) -> Result<(), String>,
) -> Result<String, String> {
    if width > MAX_WIDTH {
        return Err(format!("padding width exceeds {MAX_WIDTH}"));
    }
    let padding = width.saturating_sub(body.chars().count());
    reserve(body.len().saturating_add(padding * fill.len_utf8()))?;
    Ok(pad_body(body, 0, padding, fill, align))
}

fn pad(body: &str, head: usize, spec: &Spec, numeric: bool) -> String {
    let padding = spec.width.saturating_sub(body.chars().count());
    let fill = spec.fill.unwrap_or(if spec.zero { '0' } else { ' ' });
    let align = spec.align.unwrap_or(if numeric {
        if spec.zero { '=' } else { '>' }
    } else {
        '<'
    });
    pad_body(body, head, padding, fill, align)
}

fn pad_body(body: &str, head: usize, padding: usize, fill: char, align: char) -> String {
    if padding == 0 {
        return body.into();
    }
    let rep = |n| std::iter::repeat_n(fill, n).collect::<String>();
    match align {
        '<' => format!("{body}{}", rep(padding)),
        '^' => format!("{}{body}{}", rep(padding / 2), rep(padding - padding / 2)),
        '=' => format!("{}{}{}", &body[..head], rep(padding), &body[head..]),
        _ => format!("{}{body}", rep(padding)),
    }
}

fn split_scientific(body: &str) -> Result<(&str, i32), String> {
    let (m, exp) = body.split_once('e').ok_or("invalid scientific format")?;
    Ok((
        m,
        exp.parse()
            .map_err(|e: std::num::ParseIntError| e.to_string())?,
    ))
}

fn format_exp(mantissa: &str, exp: i32, upper: bool) -> String {
    format!("{mantissa}{}{exp:+03}", if upper { 'E' } else { 'e' })
}

fn exponent(body: &str, upper: bool) -> Result<String, String> {
    let (m, exp) = split_scientific(body)?;
    Ok(format_exp(m, exp, upper))
}

fn general(
    value: f64,
    precision: usize,
    alternate: bool,
    upper: bool,
    default_type: bool,
) -> Result<String, String> {
    let sci = format!("{value:.p$e}", p = precision - 1);
    let (m, exp) = split_scientific(&sci)?;
    fn trim(s: &str) -> &str {
        s.trim_end_matches('0').trim_end_matches('.')
    }
    if exp < -4 || exp >= precision.saturating_sub(usize::from(default_type)) as i32 {
        Ok(format_exp(if alternate { m } else { trim(m) }, exp, upper))
    } else {
        let fixed = format!(
            "{value:.p$}",
            p = (precision as i32 - exp - 1).max(0) as usize
        );
        let mut res: String = if !alternate && fixed.contains('.') {
            trim(&fixed).into()
        } else {
            fixed
        };
        if default_type && !res.contains('.') {
            res.push_str(".0");
        }
        Ok(res)
    }
}
