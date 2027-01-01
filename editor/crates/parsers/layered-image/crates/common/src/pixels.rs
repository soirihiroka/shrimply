use ika_compositing::Region;
use ika_compositing::layers::{LayerLayout, LayerPixels};

pub fn try_vec_zeroed(len: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(len).map_err(|e| e.to_string())?;
    bytes.resize(len, 0);
    Ok(bytes)
}

pub fn empty_pixels() -> LayerPixels {
    LayerPixels {
        layout: LayerLayout::Rgba {
            region: Region::full([0; 2]),
            pitch: 4,
        },
        bytes: vec![0; 4],
    }
}

pub fn solid_canvas_rgba(width: u32, height: u32, color: [u8; 4]) -> Result<LayerPixels, String> {
    let pixels = (width as usize)
        .checked_mul(height as usize)
        .ok_or("solid layer canvas dimensions overflow")?;
    let total = pixels
        .checked_mul(4)
        .ok_or("solid layer buffer size overflow")?;
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(total).map_err(|e| e.to_string())?;
    for _ in 0..pixels {
        bytes.extend_from_slice(&color);
    }
    pack_canvas_rgba_owned(width, height, 0, 0, width, height, bytes)
}

/// Return the intersection in canvas coordinates, including negative layer offsets.
pub fn canvas_region(canvas: [u32; 2], offset: [i64; 2], size: [u32; 2]) -> Option<Region> {
    let mut region = Region::full(size);
    for axis in 0..2 {
        let start = offset[axis].max(0);
        let end = offset[axis]
            .saturating_add(i64::from(size[axis]))
            .min(i64::from(canvas[axis]));
        if end <= start {
            return None;
        }
        region.origin[axis] = start as u32;
        region.size[axis] = (end - start) as u32;
    }
    Some(region)
}

/// Pack only visible rows, reusing the input allocation for uncropped layers.
pub fn pack_canvas_rgba_owned(
    canvas_w: u32,
    canvas_h: u32,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    src: Vec<u8>,
) -> Result<LayerPixels, String> {
    if w == 0 || h == 0 || canvas_w == 0 || canvas_h == 0 {
        return Ok(empty_pixels());
    }
    let expected = (w as usize)
        .checked_mul(h as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or("layer RGBA dimensions overflow")?;
    if src.len() != expected {
        return Err(format!(
            "layer RGBA buffer size mismatch: got {}, expected {expected}",
            src.len()
        ));
    }
    let Some(region) = canvas_region([canvas_w, canvas_h], [i64::from(x), i64::from(y)], [w, h])
    else {
        return Ok(empty_pixels());
    };
    let pitch = region.size[0]
        .checked_mul(4)
        .ok_or("layer pitch overflow")?;
    let bytes = if region.size == [w, h] {
        src
    } else {
        let src_x = (i64::from(region.origin[0]) - i64::from(x)) as usize;
        let src_y = (i64::from(region.origin[1]) - i64::from(y)) as usize;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(region.size[1] as usize * pitch as usize)
            .map_err(|e| e.to_string())?;
        for row in 0..region.size[1] as usize {
            let start = ((src_y + row) * w as usize + src_x) * 4;
            bytes.extend_from_slice(&src[start..start + pitch as usize]);
        }
        bytes
    };
    Ok(LayerPixels {
        layout: LayerLayout::Rgba { region, pitch },
        bytes,
    })
}

pub fn unpremultiply_rgba_in_place(rgba: &mut [u8]) {
    for px in rgba.as_chunks_mut::<4>().0 {
        let a = px[3];
        if a == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
        } else if a < 255 {
            let a16 = u16::from(a);
            px[0] = ((u16::from(px[0]) * 255 + a16 / 2) / a16).min(255) as u8;
            px[1] = ((u16::from(px[1]) * 255 + a16 / 2) / a16).min(255) as u8;
            px[2] = ((u16::from(px[2]) * 255 + a16 / 2) / a16).min(255) as u8;
        }
    }
}
