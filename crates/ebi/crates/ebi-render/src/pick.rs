//! Hit-test the same tessellated commands passed to WebGPU.
use crate::{
    Options, Renderer, Scene,
    draw::{Command, Primitive},
};
use ebi_core::Fraction;
use glam::Vec2;

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub id: String,
    pub kind: &'static str,
    /// Outer to inner container identities, excluding this element.
    pub ancestors: Vec<String>,
    /// Full geometry bounds transformed to source canvas pixels, clockwise.
    pub quad: [[f32; 2]; 4],
}

fn hit(commands: &[Command], point: Vec2, tolerance: f32) -> Option<&Hit> {
    commands.iter().rev().find_map(|command| match command {
        Command::Replay(recording) => hit(&recording.commands, point, tolerance),
        Command::Layer { commands, .. } => hit(commands, point, tolerance),
        Command::Draw(draw) => pick_primitive(draw, point, tolerance),
    })
}

fn pick_primitive(draw: &Primitive, point: Vec2, tolerance: f32) -> Option<&Hit> {
    let hit = draw.hit.as_deref()?;
    for clip in draw.clips.iter() {
        let local = clip.inverse.transform_point2(point);
        if local.x < clip.bounds.min.x
            || local.x > clip.bounds.max.x
            || local.y < clip.bounds.min.y
            || local.y > clip.bounds.max.y
        {
            return None;
        }
    }
    let local = draw.transform.inverse().transform_point2(point);
    if draw.brush.alpha(local) * draw.opacity <= 0. {
        return None;
    }
    if let Some(image) = &draw.image {
        let x = (local.x - draw.bounds.min.x) / draw.bounds.width() * image.width() as f32;
        let y = (local.y - draw.bounds.min.y) / draw.bounds.height() * image.height() as f32;
        if x < 0.
            || y < 0.
            || x >= image.width() as f32
            || y >= image.height() as f32
            || image.pixels()[(y as usize * image.width() as usize + x as usize) * 4 + 3] == 0
        {
            return None;
        }
    }
    let tolerance = if draw.stroke_hit { tolerance } else { 0. };
    for triangle in draw.mesh.indices.as_chunks::<3>().0 {
        let vertex = |i| Vec2::from_array(draw.mesh.vertices[triangle[i] as usize]);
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
                let a = draw.transform.transform_point2(a);
                let b = draw.transform.transform_point2(b);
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
        Ok(hit(&recording.commands, Vec2::from_array(point), tolerance).cloned())
    }
}
