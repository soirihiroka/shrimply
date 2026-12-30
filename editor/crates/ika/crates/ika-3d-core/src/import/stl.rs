//! Read triangle-soup STL and weld shared coordinates for topology edits.
use super::{ImportOptions, SourceUpAxis, obj};
use crate::{Ika3dError, asset::SceneAsset, math::yup_to_zup_vec3};
use panko::Vec3;
use std::collections::HashMap;

pub(super) fn load(
    bytes: &[u8],
    name: &str,
    options: ImportOptions,
) -> Result<SceneAsset, Ika3dError> {
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    let mut vertices = HashMap::new();
    let mut push = |p: Vec3| -> Result<(), Ika3dError> {
        let mut p = p * options.unit_scale;
        if options.up_axis == SourceUpAxis::YUp {
            p = yup_to_zup_vec3(p)
        }
        if !p.is_finite() {
            return Err(Ika3dError::new("STL vertex must be finite"));
        }
        let key = p.to_array().map(|v| if v == 0. { 0 } else { v.to_bits() });
        let next =
            u32::try_from(positions.len()).map_err(|_| Ika3dError::new("too many STL vertices"))?;
        let id = *vertices.entry(key).or_insert_with(|| {
            positions.push(p);
            next
        });
        indices.push(id);
        if indices.len().is_multiple_of(3) {
            let [a, b, c] =
                std::array::from_fn(|i| positions[indices[indices.len() - 3 + i] as usize]);
            if (b - a).cross(c - a).length_squared() == 0. {
                return Err(Ika3dError::new("degenerate STL triangle"));
            }
        }
        Ok(())
    };
    // A binary header is arbitrary and may also start with "solid".
    if let Some((prefix, data)) = bytes.split_at_checked(84)
        && data.len().is_multiple_of(50)
        && data.len() / 50 == u32::from_le_bytes(prefix[80..].try_into().unwrap()) as usize
    {
        for tri in data.as_chunks::<50>().0 {
            for v in tri[12..48].as_chunks::<12>().0 {
                push(Vec3::from_array(std::array::from_fn(|j| {
                    f32::from_le_bytes(v[4 * j..4 * j + 4].try_into().unwrap())
                })))?;
            }
        }
    } else {
        let source =
            std::str::from_utf8(bytes).map_err(|_| Ika3dError::new("invalid binary STL length"))?;
        let mut lines = source.lines().map(str::trim).filter(|s| !s.is_empty());
        let invalid = || Ika3dError::new("invalid ASCII STL facet or solid");
        let vector = |s: &str, prefix: &str| -> Result<Vec3, Ika3dError> {
            let mut values = s.split_whitespace();
            if !prefix
                .split_whitespace()
                .all(|word| values.next() == Some(word))
            {
                return Err(invalid());
            }
            let mut next = || {
                values
                    .next()
                    .and_then(|v| v.parse::<f32>().ok())
                    .ok_or_else(invalid)
            };
            let v = Vec3::new(next()?, next()?, next()?);
            if values.next().is_some() || !v.is_finite() {
                return Err(invalid());
            }
            Ok(v)
        };
        while let Some(header) = lines.next() {
            if header.split_whitespace().next() != Some("solid") {
                return Err(invalid());
            }
            loop {
                let line = lines.next().ok_or_else(invalid)?;
                if line.split_whitespace().next() == Some("endsolid") {
                    break;
                }
                vector(line, "facet normal")?;
                if !lines
                    .next()
                    .ok_or_else(invalid)?
                    .split_whitespace()
                    .eq(["outer", "loop"])
                {
                    return Err(invalid());
                }
                for _ in 0..3 {
                    push(vector(lines.next().ok_or_else(invalid)?, "vertex")?)?;
                }
                if lines.next() != Some("endloop") || lines.next() != Some("endfacet") {
                    return Err(invalid());
                }
            }
        }
    }
    obj::indexed(name, options, positions, indices)
}
