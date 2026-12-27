//! Adapt Ebi recordings and texture programs to Ika's WebGPU renderer.
use crate::Recording;
use ebi_core::math::texture::shader::workgroups;
use ika::gpu::{canvas::Canvas, scene};

#[cfg(not(target_arch = "wasm32"))]
mod shader_cache;

pub use ika::gpu::wgpu;

impl Recording {
    pub fn supports_operations(&self, operations: &[ika::gpu::canvas::Operation]) -> bool {
        use ika::gpu::canvas::Operation;
        fn is_affine(m: panko::Mat3) -> bool {
            let cols = m.to_cols_array();
            cols.iter().all(|v| v.is_finite())
                && cols[2].abs() <= 1e-6
                && cols[5].abs() <= 1e-6
                && (cols[8] - 1.0).abs() <= 1e-6
        }
        fn needs_raster_fallback(commands: &[crate::draw::Command]) -> bool {
            commands.iter().any(|cmd| match cmd {
                crate::draw::Command::Layer {
                    effect, commands, ..
                } => {
                    !matches!(effect, scene::LayerEffect::Normal) || needs_raster_fallback(commands)
                }
                crate::draw::Command::Draw(draw) => {
                    matches!(draw.payload, crate::draw::Payload::Surface(_))
                }
                crate::draw::Command::Canvas { .. } => true,
                crate::draw::Command::Replay(rec) => needs_raster_fallback(&rec.commands),
                crate::draw::Command::Transform { commands, .. } => needs_raster_fallback(commands),
                _ => false,
            })
        }
        if needs_raster_fallback(&self.commands) {
            return false;
        }
        for op in operations {
            match op {
                Operation::Transform(m) if !is_affine(*m) => return false,
                Operation::MotionBlur(ms) if ms.iter().any(|m| !is_affine(*m)) => {
                    return false;
                }
                _ => {}
            }
        }
        true
    }

    pub fn clear_color(&self) -> wgpu::Color {
        let [r, g, b, a] = self.clear;
        wgpu::Color {
            r: f64::from(r * a),
            g: f64::from(g * a),
            b: f64::from(b * a),
            a: f64::from(a),
        }
    }

    /// Submit to the host's existing Ika pipeline and resource caches.
    pub fn render_on(
        &self,
        gpu: &mut scene::GpuRenderer,
        target: &wgpu::TextureView,
    ) -> Result<Option<wgpu::SubmissionIndex>, String> {
        gpu.render(
            [self.width, self.height],
            &self.commands,
            target,
            self.clear_color(),
        )
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Hash, Eq, PartialEq)]
struct MeshSpec {
    vertex: Option<std::sync::Arc<str>>,
    fragment: Option<std::sync::Arc<str>>,
    opaque: bool,
}

struct AnimationPipelines<'a> {
    surfaces: Vec<crate::draw::Surface>,
    shaders: Vec<&'a str>,
    #[cfg(not(target_arch = "wasm32"))]
    meshes: Vec<MeshSpec>,
    #[cfg(not(target_arch = "wasm32"))]
    generators: Vec<std::sync::Arc<str>>,
}

pub struct GpuRenderer(scene::GpuRenderer);

impl GpuRenderer {
    pub fn memory_usage(&self) -> ika::gpu::memory::MemoryUsage {
        self.0.memory_usage()
    }

    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self(scene::GpuRenderer::new(device, queue, format))
    }

    pub fn begin_batch(&mut self) {
        self.0.begin_batch();
    }

    pub fn trim_critical(&mut self) {
        self.0.trim_critical();
    }

    fn collect_animation_pipelines(
        animation: &ebi_core::Animation,
        #[cfg(not(target_arch = "wasm32"))] include_meshes: bool,
    ) -> AnimationPipelines<'_> {
        let roots = animation
            .layers
            .iter()
            .map(|layer| (&layer.element, layer.birth));
        let mut surfaces = Vec::new();
        let mut seen_materials: std::collections::HashSet<(&str, u8)> =
            std::collections::HashSet::new();
        let mut shaders: Vec<&str> = Vec::new();
        let mut seen_shaders = std::collections::HashSet::new();
        #[cfg(not(target_arch = "wasm32"))]
        let mut meshes = Vec::new();
        #[cfg(not(target_arch = "wasm32"))]
        let mut seen_meshes: std::collections::HashSet<MeshSpec> = std::collections::HashSet::new();
        #[cfg(not(target_arch = "wasm32"))]
        let mut generators = Vec::new();
        #[cfg(not(target_arch = "wasm32"))]
        let mut seen_generators: std::collections::HashSet<std::sync::Arc<str>> =
            std::collections::HashSet::new();
        animation.list_views.visit_reachable(roots, |reachable| {
            let el = reachable.element;
            if let Some(mat) = el.layout.material.as_deref()
                && let Ok(Some(surface)) =
                    crate::draw::Surface::new(mat, el, panko::Affine2::IDENTITY)
            {
                let wgsl: &str = match (&surface, mat) {
                    (crate::draw::Surface::BuiltIn(m), _) => m.wgsl,
                    (
                        crate::draw::Surface::Shader { .. },
                        ebi_core::Material::Shader { source, .. },
                    ) => source.as_ref(),
                    _ => unreachable!(),
                };
                let backdrop = match surface.material().backdrop {
                    None => 0u8,
                    Some(scene::Backdrop::Raw) => 1,
                    Some(scene::Backdrop::Gaussian { sigma, .. }) if sigma > 0. => 2,
                    Some(scene::Backdrop::Gaussian { .. }) => 1,
                };
                if seen_materials.insert((wgsl, backdrop)) {
                    surfaces.push(surface);
                }
            }
            if let ebi_core::Geometry::Media { asset, .. } = el.geometry.as_ref() {
                let wgsl = match asset.source() {
                    ebi_core::media::Source::Kernel(kernel) => Some(kernel.wgsl.as_ref()),
                    ebi_core::media::Source::Shader(image) => Some(image.kernel.wgsl.as_ref()),
                    _ => None,
                };
                if let Some(wgsl) = wgsl
                    && seen_shaders.insert(wgsl)
                {
                    shaders.push(wgsl);
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            if include_meshes
                && let Some(ebi_core::math::projection::Plot::Scene(scene_3d)) =
                    el.layout.plot.as_deref()
            {
                for mat in scene_3d.shader_material_specs() {
                    let spec = MeshSpec {
                        vertex: mat.vertex.map(|s| s.source.clone()),
                        fragment: mat.fragment.map(|s| s.source.clone()),
                        opaque: mat.opaque,
                    };
                    if seen_meshes.insert(spec.clone()) {
                        meshes.push(spec);
                    }
                    if let Some(generator) = mat.generator {
                        for prog in [&generator.vertices.source, &generator.triangles.source] {
                            if seen_generators.insert(prog.clone()) {
                                generators.push(prog.clone());
                            }
                        }
                    }
                }
            }
        });
        AnimationPipelines {
            surfaces,
            shaders,
            #[cfg(not(target_arch = "wasm32"))]
            meshes,
            #[cfg(not(target_arch = "wasm32"))]
            generators,
        }
    }

    /// Compile built-in materials, custom material shaders, and live shader textures
    /// that can appear in a scene before playback.
    pub fn prepare_material_pipelines(
        &mut self,
        animation: &ebi_core::Animation,
    ) -> Result<bool, String> {
        let pipelines = Self::collect_animation_pipelines(
            animation,
            #[cfg(not(target_arch = "wasm32"))]
            false,
        );
        let compiled_materials = self.0.prepare_material_pipelines(
            pipelines
                .surfaces
                .iter()
                .map(crate::draw::Surface::material),
        )?;
        let compiled_shaders = self.0.prepare_shader_pipelines(pipelines.shaders)?;
        Ok(compiled_materials || compiled_shaders)
    }

    /// Enqueue uncached material, shader texture, and 3D mesh pipelines for off-thread
    /// background compilation so playback never stalls on cold shader builds.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn enqueue_animation_pipelines(
        &mut self,
        animation: &ebi_core::Animation,
        wake: Option<std::sync::Arc<dyn Fn() + Send + Sync>>,
    ) -> bool {
        let pipelines = Self::collect_animation_pipelines(animation, true);
        self.0.enqueue_pipeline_warmup(
            pipelines
                .surfaces
                .iter()
                .map(crate::draw::Surface::material),
            pipelines.shaders,
            pipelines.meshes.iter().map(|spec| scene::MeshPipelineSpec {
                vertex: spec.vertex.as_deref(),
                fragment: spec.fragment.as_deref(),
                opaque: spec.opaque,
            }),
            pipelines.generators.iter().map(|g| g.as_ref()),
            wake,
        )
    }

    /// Install any background-compiled pipelines into GPU caches.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn poll_compiled_pipelines(&mut self) -> bool {
        self.0.poll_compiled_pipelines()
    }

    pub fn render(
        &mut self,
        recording: &Recording,
        target: &wgpu::TextureView,
    ) -> Result<Option<wgpu::SubmissionIndex>, String> {
        recording.render_on(&mut self.0, target)
    }

    pub fn render_canvas(
        &mut self,
        canvas: &Canvas,
        target: &wgpu::TextureView,
    ) -> Result<Option<wgpu::SubmissionIndex>, String> {
        canvas.render(&mut self.0, target, panko::Color::TRANSPARENT)
    }

    pub fn render_canvas_region(
        &mut self,
        canvas: &Canvas,
        target: &wgpu::TextureView,
        region: scene::Region,
    ) -> Result<Option<wgpu::SubmissionIndex>, String> {
        canvas.render_region(&mut self.0, target, region)
    }

    pub fn render_with_inputs(
        &mut self,
        recording: &Recording,
        target: &wgpu::TextureView,
        inputs: impl IntoIterator<Item = (u64, wgpu::TextureView)>,
    ) -> Result<Option<wgpu::SubmissionIndex>, String> {
        self.0.render_with_inputs(
            [recording.width, recording.height],
            &recording.commands,
            target,
            recording.clear_color(),
            inputs,
        )
    }

    pub fn encode_into(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        recording: &Recording,
        target: &wgpu::TextureView,
    ) -> Result<(), String> {
        self.0.encode_into(
            encoder,
            [recording.width, recording.height],
            &recording.commands,
            target,
            recording.clear_color(),
        )
    }

    pub fn encode_canvas_into(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        canvas: &Canvas,
        target: &wgpu::TextureView,
    ) -> Result<(), String> {
        canvas.encode_into(&mut self.0, encoder, target, panko::Color::TRANSPARENT)
    }

    pub fn encode_canvas_region_into(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        canvas: &Canvas,
        target: &wgpu::TextureView,
        region: scene::Region,
    ) -> Result<(), String> {
        canvas.encode_region_into(&mut self.0, encoder, target, region)
    }

    pub fn encode_with_inputs_into(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        recording: &Recording,
        target: &wgpu::TextureView,
        inputs: impl IntoIterator<Item = (u64, wgpu::TextureView)>,
    ) -> Result<(), String> {
        self.0.encode_with_inputs_into(
            encoder,
            [recording.width, recording.height],
            &recording.commands,
            target,
            recording.clear_color(),
            inputs,
        )
    }

    /// Render a recording directly as vector under canvas operations (transforms,
    /// repeat, opacity, HSV, motion blur, and canvas scaling) without pre-rasterizing.
    /// The caller must first check Recording::supports_operations.
    #[allow(clippy::too_many_arguments)]
    pub fn encode_affine_into(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        recording: &std::sync::Arc<Recording>,
        render_size: [u32; 2],
        canvas_size: [u32; 2],
        operations: &[ika::gpu::canvas::Operation],
        target: &wgpu::TextureView,
        inputs: impl IntoIterator<Item = (u64, wgpu::TextureView)>,
    ) -> Result<(), String> {
        use ika::gpu::canvas::replay_operations;
        let bounds = ika::draw::rect([0., 0., recording.width as f32, recording.height as f32]);
        let background = (recording.clear[3] > 0.).then(|| scene::Geometry {
            mesh: ika::gpu::canvas::quad_mesh(crate::geometry::corners(bounds)),
            outline: None,
            depth: None,
            normal: None,
            transform: panko::Affine2::IDENTITY,
            clips: Default::default(),
            brush: scene::Brush::solid(panko::Color::from(recording.clear)),
            opacity: 1.,
            bounds,
        });
        let make_leaf = |world: panko::Affine2| {
            let mut cmds = Vec::with_capacity(1 + usize::from(background.is_some()));
            if let Some(geometry) = &background {
                cmds.push(crate::draw::Command::Draw(Box::new(
                    crate::draw::Primitive {
                        geometry: geometry.clone(),
                        payload: crate::draw::Payload::Plain,
                        stroke_hit: false,
                        hit: None,
                    },
                )));
            }
            cmds.push(crate::draw::Command::Replay(std::sync::Arc::clone(
                recording,
            )));
            crate::draw::Command::Transform {
                transform: world,
                clip: Some(scene::Clip {
                    inverse: panko::Affine2::IDENTITY,
                    bounds,
                    corners: ika::draw::Corners::from(0.),
                    exclude: false,
                }),
                commands: cmds,
            }
        };
        // Propagate accumulated affine transforms down to the leaf so intermediate
        // MotionBlur/Opacity/Hsv layers render at full render_size without cropping
        // off-canvas content brought into view by outer transforms or repeats.
        let full_region = scene::Region::full(render_size);
        let root_world = if render_size != canvas_size {
            panko::Affine2::from_scale(panko::Vec2::new(
                render_size[0] as f32 / canvas_size[0].max(1) as f32,
                render_size[1] as f32 / canvas_size[1].max(1) as f32,
            ))
        } else {
            panko::Affine2::IDENTITY
        };
        let mut state = (root_world, Vec::new());
        replay_operations(
            operations,
            &mut state,
            &mut |(world, commands)| {
                if commands.capacity() == 0 {
                    commands.reserve_exact(1);
                }
                commands.push(make_leaf(*world));
                Ok(())
            },
            &|(world, commands), transform, layer| {
                let previous = *world;
                if let Some(transform) = transform {
                    // Eligibility was checked before emitting any commands.
                    let [a, b, _, c, d, _, x, y, _] = transform.to_cols_array();
                    *world *= panko::Affine2::from_cols_array(&[a, b, c, d, x, y]);
                }
                (
                    previous,
                    layer.map(|(opacity, effect, samples)| {
                        if commands.capacity() == 0 {
                            commands.reserve_exact(samples);
                        }
                        (opacity, effect, std::mem::take(commands))
                    }),
                )
            },
            &|(world, commands), (previous, layer)| {
                *world = previous;
                if let Some((opacity, effect, parent)) = layer {
                    let children = std::mem::replace(commands, parent);
                    let backdrop = matches!(effect, scene::LayerEffect::Normal)
                        && children.iter().any(scene::DrawCommand::reads_backdrop);
                    commands.push(crate::draw::Command::Layer {
                        depth: false,
                        commands: children,
                        opacity,
                        region: full_region,
                        backdrop,
                        effect,
                    });
                }
            },
        )?;
        let (_, commands) = state;
        self.0.encode_with_inputs_into(
            encoder,
            render_size,
            &commands,
            target,
            wgpu::Color::TRANSPARENT,
            inputs,
        )
    }

    /// Present an inspector's text layer using the shared portable font and Ika paths.
    pub fn render_inspector(
        &mut self,
        size: [u32; 2],
        runs: &[crate::inspector::TextRun],
        target: &wgpu::TextureView,
    ) -> Result<Vec<u32>, String> {
        let canvas = Canvas::new(size);
        let painted = crate::inspector::draw_text(&canvas, runs)?;
        canvas.render(&mut self.0, target, panko::Color::TRANSPARENT)?;
        Ok(painted)
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) async fn shader_rgba(
        &mut self,
        wgsl: &str,
        size: [u32; 2],
        inputs: &[f32],
    ) -> Result<Vec<u8>, String> {
        self.0.shader_rgba(texture_shader(wgsl, size, inputs)).await
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) async fn read_rgba(&mut self, recording: &Recording) -> Result<Vec<u8>, String> {
        let (readback, _) = self.0.copy_frame(
            [recording.width, recording.height],
            &recording.commands,
            recording.clear_color(),
        )?;
        readback.ready().await?;
        readback.into_straight_pixels()
    }
}

fn texture_shader<'a>(wgsl: &'a str, size: [u32; 2], inputs: &'a [f32]) -> scene::Shader<'a> {
    scene::Shader {
        wgsl,
        inputs,
        size,
        groups: workgroups(size),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn read_frame(
    recording: &Recording,
    encode_png: bool,
    opaque: bool,
) -> Result<crate::Frame, String> {
    let started = crate::Instant::now();
    let [width, height] = [recording.width, recording.height];
    let clear = if recording.clear[3] >= 1.0 {
        recording.clear_color()
    } else if opaque {
        wgpu::Color::BLACK
    } else {
        recording.clear_color()
    };
    let readback = scene::copy_headless_frame([width, height], &recording.commands, clear)?;
    let rgba = if opaque {
        readback.into_pixels()?
    } else {
        readback.into_straight_pixels()?
    };
    let png = if encode_png {
        ika::image::encode_png(width, height, &rgba)?
    } else {
        Vec::new()
    };
    Ok(crate::Frame {
        width,
        height,
        rgba,
        png,
        render_micros: crate::elapsed_micros(started),
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn bake_shader(
    wgsl: &str,
    size: [u32; 2],
    inputs: &[f32],
    _: &str,
) -> Result<Vec<u8>, String> {
    let cache_key = shader_cache::key(wgsl, size, inputs);
    if let Some(pixels) = shader_cache::get(&cache_key, size) {
        return Ok(pixels);
    }
    let pixels = scene::bake_shader(texture_shader(wgsl, size, inputs))?;
    shader_cache::put(&cache_key, size, &pixels);
    ika::gpu::wgpu_util::flush_pipeline_cache_async();
    Ok(pixels)
}
