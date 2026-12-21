use super::{Mesh, Projection, Scene};
use crate::gpu::{
    scene::{self, DrawCommand, Geometry, MeshPixels, MeshTexture, Region},
    wgpu,
};

pub use scene::MeshSurface as Surface;

enum Draw<'a> {
    Group(Region, Vec<Self>),
    Mesh(&'a Mesh<Surface>, Projection, &'a Geometry),
}

impl DrawCommand for Draw<'_> {
    fn draw_command(&self) -> scene::Command<'_, Self> {
        match self {
            Self::Group(region, commands) => scene::Command::Layer {
                depth: true,
                commands,
                region: *region,
                opacity: 1.,
                effect: scene::LayerEffect::Normal,
            },
            Self::Mesh(mesh, projection, geometry) => {
                let m = &mesh.material;
                let mut draw = mesh.draw(*projection, m.alpha_cutoff.is_some());
                if let Some(texture) = &m.texture {
                    draw.textures.push(MeshTexture {
                        revision: texture.revision(),
                        size: texture.size(),
                        pixels: MeshPixels::Srgb8(texture.pixels()),
                    });
                }
                draw.surface = Some(m);
                scene::Command::Mesh {
                    geometry,
                    mesh: draw,
                }
            }
        }
    }
}

impl Scene<Surface> {
    pub fn render(
        &self,
        renderer: &mut scene::GpuRenderer,
        size: [u32; 2],
        target: &wgpu::TextureView,
    ) -> Result<(), String> {
        let [width, height] = size.map(|v| v as f32);
        let geometry = Geometry {
            mesh: Default::default(),
            outline: None,
            depth: None,
            normal: None,
            transform: panko::Affine2::from_translation(panko::Vec2::new(width, height) * 0.5),
            clips: Default::default(),
            brush: scene::Brush::solid(panko::Color::WHITE),
            opacity: 1.,
            bounds: crate::draw::rect([0., 0., width, height]),
        };
        let commands = self
            .meshes
            .iter()
            .map(|mesh| Draw::Mesh(mesh, self.projection, &geometry))
            .collect();
        renderer.render(
            size,
            &[Draw::Group(Region::full(size), commands)],
            target,
            wgpu::Color::TRANSPARENT,
        )?;
        Ok(())
    }
}
