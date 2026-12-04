use super::Material;
use panko::Color;

/// Smooth matte paper with fine pulp fibers in surface-local coordinates.
pub struct Paper {
    pub color: Color,
    /// Texture strength from zero to one.
    pub grain: f32,
    /// Grain size multiplier from 0.01 to 100.
    pub scale: f32,
    /// Integer seeds are repeatable. Fractions blend adjacent patterns.
    pub seed: f32,
}

impl Paper {
    pub fn material(self) -> Material<'static> {
        self.surface(include_str!("paper.wgsl"))
    }

    fn surface(self, wgsl: &'static str) -> Material<'static> {
        Material {
            wgsl,
            inputs: [
                self.color.to_array(),
                [self.grain, self.scale, self.seed, 0.],
                [0.; 4],
                [0.; 4],
            ],
            backdrop: None,
        }
    }
}

/// A softly textured eggshell finish with the same base color and grain controls as paper.
pub struct Eggshell(pub Paper);

impl Eggshell {
    pub fn material(self) -> Material<'static> {
        self.0.surface(include_str!("eggshell.wgsl"))
    }
}
