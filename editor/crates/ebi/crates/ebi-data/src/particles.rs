use super::Limits;
use ebi_core::{
    Type, Unit, Value,
    math::{
        color,
        projection::{output_vector, vector_list},
        spatial::Op,
    },
};
use panko::{DQuat, EulerRot};

pub(super) fn decode(
    format: &str,
    bytes: &[u8],
    ty: &Type,
    limits: Limits,
) -> Result<Value, String> {
    if *ty != Op::Cloud.signature().1 {
        return Err("read a point cloud as PointCloud3D".into());
    }
    // Each row includes position, rotation, scale, radius, color, opacity and
    // four matrix columns. Reserve for nested lists as well as scalar values.
    let count = (limits.max_values / 40).min(ebi_core::math::chart::plot::MAX_POINTS);
    let compressed = format == "spz";
    let particles = if compressed {
        spz(bytes, count, limits.max_bytes)?
    } else {
        shrimply_3dgs::decode_gaussian_ply(bytes, count)
            .map_err(|e| e.to_string())?
            .gaussians
    };
    let n = particles.len();
    let mut points = Vec::with_capacity(n);
    let mut scales = Vec::with_capacity(n);
    let mut rotations = Vec::with_capacity(n);
    let mut opacity = Vec::with_capacity(n);
    let mut colors = Vec::with_capacity(n);
    for p in particles {
        let [w, x, y, z] = p.rotation.map(f64::from);
        let q = DQuat::from_xyzw(x, y, z, w);
        let (a, b, c) = q.normalize().to_euler(EulerRot::XYZ);
        rotations.push([a, b, c].map(f64::to_degrees));
        points.push(p.position.to_array().map(f64::from));
        scales.push(p.scale.to_array().map(|x| f64::from(x).exp()));
        opacity.push(if compressed {
            f64::from(p.opacity)
        } else {
            1. / (1. + (-f64::from(p.opacity)).exp())
        });
        let [r, g, b] = p.base_color();
        colors.push(Value::Color(color::from_rgba([r, g, b, 1.])?));
    }
    let input = Value::record([
        ("kind", Value::String("gaussian".into())),
        ("points", vector_list(&points, Unit::Length)?),
        ("scales", vector_list(&scales, Unit::Number)?),
        ("rotations", vector_list(&rotations, Unit::Angle)?),
        ("opacity", output_vector(opacity, Unit::Number)?),
        ("colors", Value::List(colors.into())),
    ]);
    Op::Cloud.evaluate(input.fields()?, |cost| {
        if cost.output_bytes > limits.max_bytes {
            Err("point cloud exceeds the byte budget".into())
        } else {
            Ok(())
        }
    })
}

// SPZ layout from https://github.com/nianticlabs/spz.
// Keep coordinates in file space, like the PLY reader.
fn spz(
    bytes: &[u8],
    limit: usize,
    max_bytes: usize,
) -> Result<Vec<shrimply_3dgs::Gaussian>, String> {
    use std::io::Read;
    let v4 = bytes.starts_with(b"NGSP");
    let mut decoder = (!v4).then(|| flate2::bufread::GzDecoder::new(bytes));
    let mut header = [0; 16];
    if let Some(reader) = &mut decoder {
        reader.read_exact(&mut header).map_err(|e| e.to_string())?;
    } else {
        header.copy_from_slice(bytes.get(..16).ok_or("truncated SPZ header")?);
    }
    let version = u32::from_le_bytes(header[4..8].try_into().unwrap());
    let count = u32::from_le_bytes(header[8..12].try_into().unwrap()) as usize;
    let [degree, bits, flags, streams]: [u8; 4] = header[12..].try_into().unwrap();
    if &header[..4] != b"NGSP"
        || if v4 {
            version != 4
        } else {
            !(1..=3).contains(&version)
        }
        || degree > 4
        || bits > 30
        || flags & !1 != 0
        || (!v4 && streams != 0)
    {
        return Err("unsupported SPZ version, extension or encoding".into());
    }
    if !(1..=limit).contains(&count) {
        return Err("invalid SPZ particle count or point limit exceeded".into());
    }
    let pos_width = if version == 1 { 6 } else { 9 };
    let rot_width = if version >= 3 { 4 } else { 3 };
    let harmonics = usize::from(degree) * (usize::from(degree) + 2) * 3;
    let size = count * (pos_width + 7 + rot_width + harmonics);
    if size > max_bytes {
        return Err("SPZ data exceeds the byte budget".into());
    }
    let mut raw = vec![0; size];
    if let Some(mut decoder) = decoder {
        decoder.read_exact(&mut raw).map_err(|e| e.to_string())?;
        if decoder.read(&mut [0]).map_err(|e| e.to_string())? != 0
            || !decoder.into_inner().is_empty()
        {
            return Err("unexpected trailing SPZ data".into());
        }
    } else {
        let widths = [pos_width, 1, 3, 3, rot_width, harmonics];
        let n = usize::from(streams);
        if n != 5 + usize::from(degree > 0)
            || bytes.get(16..20) != Some(&32u32.to_le_bytes())
            || bytes.get(20..32) != Some(&[0; 12])
        {
            return Err("unsupported SPZ stream layout".into());
        }
        let (table, mut data) = bytes[32..]
            .split_at_checked(16 * n)
            .ok_or("truncated SPZ table")?;
        let mut dst = raw.as_mut_slice();
        for (entry, width) in table.as_chunks::<16>().0.iter().zip(widths) {
            let packed = usize::try_from(u64::from_le_bytes(entry[..8].try_into().unwrap()))
                .map_err(|_| "SPZ stream too large")?;
            let size = width * count;
            if u64::from_le_bytes(entry[8..].try_into().unwrap()) != size as u64 {
                return Err("wrong SPZ attribute length".into());
            }
            let (stream, tail) = data
                .split_at_checked(packed)
                .ok_or("truncated SPZ stream")?;
            let (attribute, rest) = dst.split_at_mut(size);
            let mut reader = ruzstd::decoding::StreamingDecoder::new_with_max_window_size(
                stream,
                max_bytes.min(8 << 20) as u64,
            )
            .map_err(|e| e.to_string())?;
            reader.read_exact(attribute).map_err(|e| e.to_string())?;
            if reader.read(&mut [0]).map_err(|e| e.to_string())? != 0
                || reader
                    .decoder
                    .get_checksum_from_data()
                    .is_some_and(|sum| Some(sum) != reader.decoder.get_calculated_checksum())
                || !reader.into_inner().is_empty()
            {
                return Err("invalid SPZ stream length or checksum".into());
            }
            dst = rest;
            data = tail;
        }
        if !data.is_empty() {
            return Err("unexpected trailing SPZ data".into());
        }
    }
    let (positions, rest) = raw.split_at(pos_width * count);
    let (alpha, rest) = rest.split_at(count);
    let (colors, rest) = rest.split_at(3 * count);
    let (scales, rotations) = rest.split_at(3 * count);
    let unit = 1. / (1u32 << bits) as f32;
    let mut out = Vec::with_capacity(count);
    for (i, &a) in alpha.iter().enumerate() {
        let position = panko::Vec3::from_array(std::array::from_fn(|j| {
            let k = i * 3 + j;
            if version == 1 {
                half::f16::from_le_bytes([positions[2 * k], positions[2 * k + 1]]).to_f32()
            } else {
                let p = &positions[k * 3..];
                (i32::from_le_bytes([0, p[0], p[1], p[2]]) >> 8) as f32 * unit
            }
        }));
        if !position.is_finite() {
            return Err("nonfinite SPZ position".into());
        }
        let data = &rotations[i * rot_width..];
        let mut q = [0f32; 4];
        if version >= 3 {
            let mut packed = u32::from_le_bytes(data[..4].try_into().unwrap());
            let largest = (packed >> 30) as usize;
            let mut norm = 0.;
            for (j, v) in q.iter_mut().enumerate().rev() {
                if j == largest {
                    continue;
                }
                let magnitude = (packed & 511) as f32 * std::f32::consts::FRAC_1_SQRT_2 / 511.;
                *v = if packed & 512 != 0 {
                    -magnitude
                } else {
                    magnitude
                };
                norm += *v * *v;
                packed >>= 10;
            }
            if norm > 1. {
                return Err("invalid SPZ rotation".into());
            }
            q[largest] = (1. - norm).sqrt();
        } else {
            let xyz =
                panko::Vec3::from_array(std::array::from_fn(|j| f32::from(data[j]) / 127.5 - 1.));
            q = xyz
                .extend((1. - xyz.length_squared()).max(0.).sqrt())
                .to_array();
        }
        let [x, y, z, w] = q;
        out.push(shrimply_3dgs::Gaussian {
            position,
            rotation: [w, x, y, z],
            scale: panko::Vec3::from_array(std::array::from_fn(|j| {
                f32::from(scales[i * 3 + j]) / 16. - 10.
            })),
            opacity: f32::from(a) / 255.,
            spherical_harmonics: std::array::from_fn(|j| {
                (f32::from(colors[i * 3 + j]) / 255. - 0.5) / 0.15
            }),
        });
    }
    Ok(out)
}
