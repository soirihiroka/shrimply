//! Sony Pictures Imageworks LUTs, converted to the compositor's red-fastest table.

use std::str::FromStr;

use shrimply_braw::{CubeLut, lut::MAX_LUT_3D_SIZE};

fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(|line| line.split('#').next().unwrap_or_default().trim())
        .filter(|line| !line.is_empty())
}

fn number<T: FromStr>(word: Option<&str>) -> Result<T, &'static str> {
    word.ok_or("Missing SPI LUT value")?
        .parse()
        .map_err(|_| "Invalid SPI LUT value")
}

fn finite(word: Option<&str>) -> Result<f32, &'static str> {
    let value = number::<f32>(word)?;
    value
        .is_finite()
        .then_some(value)
        .ok_or("Non-finite SPI LUT value")
}

pub(super) fn parse_1d(text: &str) -> Result<CubeLut, &'static str> {
    let mut lines = lines(text);
    let mut version = None;
    let mut length = None;
    let mut components = None;
    let mut domain = [0.0, 1.0];
    for line in lines.by_ref() {
        let mut words = line.split_ascii_whitespace();
        match words.next() {
            Some("Version") => version = Some(number::<u32>(words.next())?),
            Some("Length") => length = Some(number::<u32>(words.next())?),
            Some("Components") => components = Some(number::<u32>(words.next())?),
            Some("From") => domain = [finite(words.next())?, finite(words.next())?],
            Some("{") if words.next().is_none() => break,
            _ => return Err("Invalid SPI1D header"),
        }
    }

    let size = length
        .filter(|size| (2..=65536).contains(size))
        .ok_or("SPI1D length out of supported range")?;
    let components = components
        .filter(|count| (1..=3).contains(count))
        .ok_or("SPI1D requires one to three components")?;
    if version != Some(1) || domain[0] >= domain[1] {
        return Err("Invalid SPI1D version or domain");
    }

    let mut table = Vec::with_capacity(size as usize);
    for line in lines.by_ref().take(size as usize) {
        let mut words = line.split_ascii_whitespace();
        let mut rgb = [0.0; 3];
        for value in &mut rgb[..components as usize] {
            *value = finite(words.next())?;
        }
        if words.next().is_some() {
            return Err("SPI1D row has too many components");
        }
        table.push(if components == 1 { [rgb[0]; 3] } else { rgb });
    }
    if table.len() != size as usize || lines.next() != Some("}") {
        return Err("SPI1D entry count does not match declared length");
    }

    Ok(CubeLut {
        title: None,
        size,
        is_3d: false,
        domain_min: [domain[0]; 3],
        domain_max: [domain[1]; 3],
        table,
    })
}

pub(super) fn parse_3d(text: &str) -> Result<CubeLut, &'static str> {
    let mut lines = lines(text);
    if !lines
        .next()
        .is_some_and(|line| line.eq_ignore_ascii_case("SPILUT 1.0"))
        || !lines
            .next()
            .is_some_and(|line| line.split_ascii_whitespace().eq(["3", "3"]))
    {
        return Err("Invalid SPI3D header");
    }
    let mut dimensions = lines
        .next()
        .ok_or("Missing SPI3D dimensions")?
        .split_ascii_whitespace();
    let size = number::<u32>(dimensions.next())?;
    if !(2..=MAX_LUT_3D_SIZE).contains(&size)
        || number::<u32>(dimensions.next())? != size
        || number::<u32>(dimensions.next())? != size
        || dimensions.next().is_some()
    {
        return Err("SPI3D requires a supported cubic grid");
    }

    let n = size as usize;
    let mut table = vec![[f32::NAN; 3]; n.pow(3)];
    for line in lines.take(table.len()) {
        let mut words = line.split_ascii_whitespace();
        let [r, g, b] = [
            number::<usize>(words.next())?,
            number::<usize>(words.next())?,
            number::<usize>(words.next())?,
        ];
        if r >= n || g >= n || b >= n {
            return Err("SPI3D coordinate lies outside the grid");
        }
        let entry = &mut table[(b * n + g) * n + r];
        if entry[0].is_finite() {
            return Err("Duplicate SPI3D coordinate");
        }
        *entry = [
            finite(words.next())?,
            finite(words.next())?,
            finite(words.next())?,
        ];
        if words.next().is_some() {
            return Err("SPI3D row has too many components");
        }
    }
    if table.iter().any(|entry| !entry[0].is_finite()) {
        return Err("SPI3D entries do not fill the grid");
    }

    Ok(CubeLut {
        title: None,
        size,
        is_3d: true,
        domain_min: [0.0; 3],
        domain_max: [1.0; 3],
        table,
    })
}
