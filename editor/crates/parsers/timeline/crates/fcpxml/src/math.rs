use panko_core::{Fraction, Time, fraction_denominator, fraction_new, fraction_numerator};
use roxmltree::Node;
use shrimply_project_document::CanvasSize;

pub fn time_attribute(node: Node<'_, '_>, attribute: &str) -> Result<Option<Time>, String> {
    node.attribute(attribute)
        .map(|value| {
            parse_time(value).ok_or_else(|| {
                format!(
                    "Invalid FCPXML {} {attribute}: {value}",
                    node.tag_name().name()
                )
            })
        })
        .transpose()
}

pub fn parse_time(value: &str) -> Option<Time> {
    let value = value.trim().strip_suffix('s')?;
    let (numerator, denominator) = value.split_once('/').unwrap_or((value, "1"));
    let denominator = denominator.parse::<u32>().ok()?;
    (denominator > 0).then_some(())?;
    Some(Time::from_fraction(
        numerator.parse().ok()?,
        i64::from(denominator),
    ))
}

pub fn frame_rate(duration: Time) -> Option<Fraction> {
    (duration > Time::ZERO).then(|| {
        Fraction::new(
            fraction_denominator(duration.seconds) as u64,
            fraction_numerator(duration.seconds) as u64,
        )
    })
}

pub fn conform_rate_fps(value: &str) -> Option<Fraction> {
    match value.trim() {
        "23.98" => Some(fraction_new(24_000, 1_001)),
        "24" => Some(fraction_new(24, 1)),
        "25" => Some(fraction_new(25, 1)),
        "29.97" => Some(fraction_new(30_000, 1_001)),
        "30" => Some(fraction_new(30, 1)),
        "47.95" => Some(fraction_new(48_000, 1_001)),
        "48" => Some(fraction_new(48, 1)),
        "50" => Some(fraction_new(50, 1)),
        "59.94" => Some(fraction_new(60_000, 1_001)),
        "60" => Some(fraction_new(60, 1)),
        other => other
            .parse::<f64>()
            .ok()
            .and_then(shrimply_media_import::interchange::math::frame_rate),
    }
}

pub fn predefined_format(name: &str) -> Option<(CanvasSize, Time)> {
    let name = name.strip_prefix("FFVideoFormat")?;
    let (dimensions, rate) = name.split_once(['p', 'i'])?;
    let dimensions = dimensions.strip_prefix("DV").unwrap_or(dimensions);
    let (width, height) = if let Some((width, height)) = dimensions.split_once('x') {
        (width.parse().ok()?, height.parse().ok()?)
    } else {
        match dimensions {
            "720" => (1280, 720),
            "1080" => (1920, 1080),
            "2160" => (3840, 2160),
            _ => return None,
        }
    };
    let mut duration = match rate {
        "2398" => Time::from_fraction(1001, 24000),
        "2997" => Time::from_fraction(1001, 30000),
        "5994" => Time::from_fraction(1001, 60000),
        "11988" => Time::from_fraction(1001, 120000),
        integer => {
            let fps = integer.parse::<u32>().ok()?;
            if fps == 0 {
                return None;
            }
            Time::from_fraction(1, fps.into())
        }
    };
    if name.contains('i') {
        duration = duration.saturating_add(duration);
    }
    Some((CanvasSize { width, height }, duration))
}
