use crate::ObjRenderSession;
use panko::{Mat4, Vec3};

use super::point3;

const LEAF_TRIANGLES: usize = 4;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SoftwareBvhNode {
    pub minimum: [f32; 4],
    pub maximum: [f32; 4],
    pub range: [u32; 4],
}

pub struct SoftwareBvh {
    pub nodes: Vec<SoftwareBvhNode>,
    pub triangles: Vec<[u32; 4]>,
}

struct Triangle {
    reference: [u32; 4],
    minimum: Vec3,
    maximum: Vec3,
    center_2: Vec3,
}

pub fn software_bvh(session: &ObjRenderSession) -> Result<SoftwareBvh, String> {
    let instances = session.acceleration_instances();
    let geometries = session.geometries();
    let positions = session.positions();
    let total_triangles: usize = instances
        .iter()
        .map(|instance| {
            let g = &geometries[instance.geometry_index as usize];
            g.primitive_counts[..g.geometry_count as usize]
                .iter()
                .map(|&count| count as usize)
                .sum::<usize>()
        })
        .sum();
    if total_triangles == 0 {
        return Err("3D scene has no triangles".into());
    }

    let mut triangles = Vec::with_capacity(total_triangles);
    for (index, instance) in instances.iter().enumerate() {
        let instance_id = u32::try_from(index).map_err(|_| "Too many 3D instances")?;
        let geometry = &geometries[instance.geometry_index as usize];
        let transform = Mat4::from_cols_array(&instance.transform);
        for part in 0..geometry.geometry_count as usize {
            let base = geometry.vertex_offsets[part] as usize;
            for primitive in 0..geometry.primitive_counts[part] {
                let first = base + primitive as usize * 3;
                let p0 = transform.transform_point3(point3(positions[first]));
                let p1 = transform.transform_point3(point3(positions[first + 1]));
                let p2 = transform.transform_point3(point3(positions[first + 2]));
                let minimum = p0.min(p1).min(p2);
                let maximum = p0.max(p1).max(p2);
                if !minimum.is_finite() || !maximum.is_finite() {
                    return Err("3D geometry contains non-finite positions".into());
                }
                triangles.push(Triangle {
                    reference: [instance_id, part as u32, primitive, 0],
                    minimum,
                    maximum,
                    center_2: minimum + maximum,
                });
            }
        }
    }

    let mut result = SoftwareBvh {
        nodes: Vec::with_capacity((total_triangles / LEAF_TRIANGLES) * 2 + 1),
        triangles: Vec::with_capacity(total_triangles),
    };
    build(&mut triangles, &mut result)?;
    Ok(result)
}

fn build(triangles: &mut [Triangle], result: &mut SoftwareBvh) -> Result<(), String> {
    let (minimum, maximum) = triangles.iter().fold(
        (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
        |(minimum, maximum), tri| (minimum.min(tri.minimum), maximum.max(tri.maximum)),
    );
    let node = result.nodes.len();
    result.nodes.push(SoftwareBvhNode {
        minimum: minimum.extend(0.0).to_array(),
        maximum: maximum.extend(0.0).to_array(),
        range: [0; 4],
    });
    if triangles.len() <= LEAF_TRIANGLES {
        result.nodes[node].range[0] =
            u32::try_from(result.triangles.len()).map_err(|_| "Too many BVH triangles")?;
        result.nodes[node].range[1] = triangles.len() as u32;
        result
            .triangles
            .extend(triangles.iter().map(|tri| tri.reference));
    } else {
        let extent = maximum - minimum;
        let axis = if extent.x >= extent.y && extent.x >= extent.z {
            0
        } else if extent.y >= extent.z {
            1
        } else {
            2
        };
        let middle = triangles.len() / 2;
        triangles.select_nth_unstable_by(middle, |left, right| {
            left.center_2[axis].total_cmp(&right.center_2[axis])
        });
        let (left, right) = triangles.split_at_mut(middle);
        build(left, result)?;
        build(right, result)?;
    }
    result.nodes[node].range[2] =
        u32::try_from(result.nodes.len()).map_err(|_| "Too many BVH nodes")?;
    Ok(())
}
