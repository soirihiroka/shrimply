//! Hit-test the same tessellated commands passed to WebGPU.
use crate::{
    Options, Renderer, Scene,
    draw::{Command, Image, Primitive},
};
use ebi_core::Fraction;
use panko::Vec2;

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub id: String,
    pub kind: &'static str,
    /// Outer to inner container identities, excluding this element.
    pub ancestors: Vec<String>,
    /// Full geometry bounds transformed to source canvas pixels, clockwise.
    pub quad: [[f32; 2]; 4],
}

fn hit(commands: &[Command], point: Vec2, tolerance: f32) -> Result<Option<&Hit>, String> {
    for command in commands.iter().rev() {
        let candidate = match command {
            Command::Replay(recording) => hit(&recording.commands, point, tolerance)?,
            Command::Layer {
                commands, depth, ..
            } => {
                if *depth {
                    hit_depth(commands, point, tolerance)
                } else {
                    hit(commands, point, tolerance)?
                }
            }
            Command::Draw(draw) => {
                let Some((candidate, _)) = pick_primitive(draw, point, tolerance) else {
                    continue;
                };
                let pixels;
                let image = match &draw.image {
                    Some(Image::Bitmap(image)) => image.as_ref(),
                    Some(Image::Shader(image)) => {
                        pixels = image.pixels()?;
                        pixels.as_ref()
                    }
                    #[cfg(target_arch = "wasm32")]
                    Some(Image::WebVideo(_)) => return Ok(Some(candidate)),
                    #[cfg(not(target_arch = "wasm32"))]
                    Some(Image::NativeVideo(_)) => return Ok(Some(candidate)),
                    None => return Ok(Some(candidate)),
                };
                let local = draw.geometry.transform.inverse().transform_point2(point);
                let x = (local.x - draw.geometry.bounds.min.x) / draw.geometry.bounds.width()
                    * image.width() as f32;
                let y = (local.y - draw.geometry.bounds.min.y) / draw.geometry.bounds.height()
                    * image.height() as f32;
                if x >= 0.
                    && y >= 0.
                    && x < image.width() as f32
                    && y < image.height() as f32
                    && image.pixels()[(y as usize * image.width() as usize + x as usize) * 4 + 3]
                        != 0
                {
                    Some(candidate)
                } else {
                    None
                }
            }
        };
        if candidate.is_some() {
            return Ok(candidate);
        }
    }
    Ok(None)
}

fn hit_depth(commands: &[Command], point: Vec2, tolerance: f32) -> Option<&Hit> {
    let mut nearest = None;
    let mut depth = f32::INFINITY;
    for command in commands.iter().rev() {
        let Command::Draw(draw) = command else {
            continue;
        };
        let Some((candidate, z)) = pick_primitive(draw, point, tolerance) else {
            continue;
        };
        let z = z.clamp(0., 1.);
        if z < depth {
            depth = z;
            nearest = Some(candidate);
        }
    }
    nearest
}

fn pick_primitive(draw: &Primitive, point: Vec2, tolerance: f32) -> Option<(&Hit, f32)> {
    let hit = draw.hit.as_deref()?;
    for clip in draw.geometry.clips.iter() {
        if !clip.contains(point) {
            return None;
        }
    }
    let inverse = draw.geometry.transform.inverse();
    let local = inverse.transform_point2(point);
    if draw.geometry.brush.alpha(local) * draw.geometry.opacity <= 0. {
        return None;
    }
    if let Some((stroke, width)) = &draw.stroke {
        let margin = tolerance
            * inverse
                .matrix2
                .x_axis
                .length()
                .max(inverse.matrix2.y_axis.length());
        if !draw
            .geometry
            .bounds
            .inflate(margin, margin)
            .contains(local.to_array().into())
        {
            return None;
        }
        return stroke
            .depth_at(local, width * 0.5 + margin)
            .map(|z| (hit, z));
    }
    let [x, y, offset] = draw.geometry.depth.unwrap_or_default();
    let hit = (hit, x * local.x + y * local.y + offset);
    let tolerance = if draw.stroke_hit { tolerance } else { 0. };
    for triangle in draw.geometry.mesh.indices.as_chunks::<3>().0 {
        let vertex = |i| Vec2::from_array(draw.geometry.mesh.vertices[triangle[i] as usize]);
        let [a, b, c] = [vertex(0), vertex(1), vertex(2)];
        if (b - a).perp_dot(c - a) == 0. {
            continue;
        }
        let sides = [(a, b), (b, c), (c, a)];
        let cross = sides.map(|(a, b)| (b - a).perp_dot(local - a));
        if cross.iter().all(|value| *value >= 0.) || cross.iter().all(|value| *value <= 0.) {
            return Some(hit);
        }
        if tolerance > 0.
            && sides.into_iter().any(|(a, b)| {
                let a = draw.geometry.transform.transform_point2(a);
                let b = draw.geometry.transform.transform_point2(b);
                let edge = b - a;
                let t = ((point - a).dot(edge) / edge.length_squared()).clamp(0., 1.);
                point.distance_squared(a + t * edge) <= tolerance * tolerance
            })
        {
            return Some(hit);
        }
    }
    None
}

impl Renderer {
    /// Source-canvas pixels, using the same shared recording cache as render.
    pub fn pick(
        &mut self,
        scene: &Scene,
        time: Fraction,
        options: &Options,
        point: [f32; 2],
        tolerance: f32,
    ) -> Result<Option<Hit>, String> {
        if point.iter().any(|value| !value.is_finite()) || !tolerance.is_finite() || tolerance < 0.
        {
            return Err("pick point and nonnegative tolerance must be finite".into());
        }
        if options.width == 0 || options.height == 0 {
            return Err("pick canvas dimensions must be positive".into());
        }
        if point[0] < 0.
            || point[1] < 0.
            || point[0] >= options.width as f32
            || point[1] >= options.height as f32
        {
            return Ok(None);
        }
        let recording = self.record(scene, time, options)?;
        Ok(hit(&recording.commands, Vec2::from_array(point), tolerance)?.cloned())
    }
}
