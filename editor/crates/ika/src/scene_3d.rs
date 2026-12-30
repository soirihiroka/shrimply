//! Camera and indexed geometry shared by procedural scenes and imported models.
//! The material is retained by the caller, so a programmable draw can keep its
//! shader resources without the scene depending on a particular language.
mod math;
pub use math::{Stroke, View};

#[derive(Clone, Copy)]
pub struct Projection {
    /// Pixels per camera unit before the homogeneous divide.
    pub zoom: f32,
    /// Coefficients of camera z and 1 for clip-space z and w.
    pub depth: [f32; 2],
    pub weight: [f32; 2],
}

pub struct Scene<M> {
    pub projection: Projection,
    pub meshes: Vec<Mesh<M>>,
}

pub struct Mesh<M> {
    pub vertices: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub camera: [[f32; 4]; 3],
    /// Additional object-to-camera transforms sharing the same geometry and material.
    pub instances: Vec<[[f32; 4]; 3]>,
    /// Linear RGB8 for all placements, including the primary camera. Empty means white.
    pub tints: Vec<u32>,
    pub material: M,
}

impl<M> Scene<M> {
    pub fn new(projection: Projection) -> Result<Self, String> {
        if !projection.zoom.is_finite()
            || projection.zoom <= 0.
            || projection
                .depth
                .iter()
                .chain(&projection.weight)
                .any(|v| !v.is_finite())
        {
            return Err("3D camera exceeds the WebGPU numeric range".into());
        }
        Ok(Self {
            projection,
            meshes: Vec::new(),
        })
    }

    pub fn push(&mut self, mesh: Mesh<M>) -> Result<(), String> {
        if (!mesh.tints.is_empty() && mesh.tints.len() != mesh.instances.len() + 1)
            || mesh.vertices.len() != mesh.normals.len()
            || !mesh.indices.len().is_multiple_of(3)
            || mesh
                .indices
                .iter()
                .any(|&i| i as usize >= mesh.vertices.len())
        {
            return Err("Invalid indexed triangle mesh".into());
        }
        if mesh
            .vertices
            .iter()
            .chain(&mesh.normals)
            .flatten()
            .chain(mesh.camera.iter().flatten())
            .chain(mesh.instances.iter().flatten().flatten())
            .any(|v| !v.is_finite())
        {
            return Err("shader mesh exceeds the WebGPU numeric range".into());
        }
        self.meshes.push(mesh);
        Ok(())
    }
}

#[cfg(feature = "scene")]
impl<M> Mesh<M> {
    /// Retain the validated geometry when adapting a material for a render pass.
    pub fn map_material<N>(self, map: impl FnOnce(M) -> N) -> Mesh<N> {
        Mesh {
            vertices: self.vertices,
            normals: self.normals,
            indices: self.indices,
            camera: self.camera,
            instances: self.instances,
            tints: self.tints,
            material: map(self.material),
        }
    }

    pub fn draw<C>(
        &self,
        projection: Projection,
        opaque: bool,
    ) -> crate::gpu::scene::ProgrammableMesh<'_, C> {
        crate::gpu::scene::ProgrammableMesh {
            projection: crate::gpu::scene::Projection {
                positions: &self.vertices,
                normals: &self.normals,
                zoom: projection.zoom,
                weight: projection.weight,
                clip_depth: projection.depth,
            },
            indices: &self.indices,
            camera: self.camera,
            instances: &self.instances,
            tints: &self.tints,
            opaque,
            vertex: None,
            fragment: None,
            textures: Vec::new(),
            generator: None,
            surface: None,
        }
    }
}

#[cfg(feature = "scene")]
mod raster;
#[cfg(all(feature = "scene", not(target_arch = "wasm32")))]
mod raytrace;
#[cfg(feature = "scene")]
pub use raster::Surface;
