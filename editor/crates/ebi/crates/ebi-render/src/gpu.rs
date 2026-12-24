//! Adapt Ebi recordings and texture programs to Ika's WebGPU renderer.
use crate::Recording;
use ebi_core::math::texture::shader::workgroups;
use ika::gpu::{canvas::Canvas, scene};

#[cfg(not(target_arch = "wasm32"))]
mod shader_cache;

pub use ika::gpu::wgpu;

impl Recording {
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
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self(scene::GpuRenderer::new(device, queue, format))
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
    /// Returns `Ok(false)` if any operation is non-affine (perspective).
    #[allow(clippy::too_many_arguments)]
    pub fn encode_with_operations_into(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        recording: &std::sync::Arc<Recording>,
        render_size: [u32; 2],
        canvas_size: [u32; 2],
        operations: &[ika::gpu::canvas::Operation],
        target: &wgpu::TextureView,
        inputs: impl IntoIterator<Item = (u64, wgpu::TextureView)>,
    ) -> Result<bool, String> {
        use ika::gpu::canvas::{Operation, repeat_offsets};
        fn affine_from_mat3(m: panko::Mat3) -> Option<panko::Affine2> {
            let cols = m.to_cols_array();
            if !cols.iter().all(|v| v.is_finite())
                || cols[2].abs() > 1e-6
                || cols[5].abs() > 1e-6
                || (cols[8] - 1.0).abs() > 1e-6
            {
                return None;
            }
            Some(panko::Affine2 {
                matrix2: panko::Mat2::from_cols(
                    panko::Vec2::new(cols[0], cols[1]),
                    panko::Vec2::new(cols[3], cols[4]),
                ),
                translation: panko::Vec2::new(cols[6], cols[7]),
            })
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
        if needs_raster_fallback(&recording.commands) {
            return Ok(false);
        }
        for op in operations {
            match op {
                Operation::Transform(m) if affine_from_mat3(*m).is_none() => return Ok(false),
                Operation::MotionBlur(ms) if ms.iter().any(|m| affine_from_mat3(*m).is_none()) => {
                    return Ok(false);
                }
                _ => {}
            }
        }
        let make_leaf = |world: panko::Affine2| -> Vec<crate::draw::Command> {
            let [w, h] = [recording.width as f32, recording.height as f32];
            let bounds = ika::draw::rect([0., 0., w, h]);
            let mut cmds = Vec::with_capacity(2);
            if recording.clear[3] > 0.0 {
                let mesh = std::sync::Arc::new(ika::draw::Mesh {
                    vertices: [[0., 0.], [w, 0.], [w, h], [0., h]].into(),
                    indices: [0, 1, 2, 0, 2, 3].into(),
                });
                let [r, g, b, a] = recording.clear;
                cmds.push(crate::draw::Command::Draw(Box::new(
                    crate::draw::Primitive {
                        geometry: scene::Geometry {
                            mesh,
                            outline: None,
                            depth: None,
                            normal: None,
                            transform: panko::Affine2::IDENTITY,
                            clips: std::sync::Arc::new(Vec::new()),
                            brush: scene::Brush::solid(panko::Color::from([r, g, b, a])),
                            opacity: 1.0,
                            bounds,
                        },
                        payload: crate::draw::Payload::Plain,
                        stroke_hit: false,
                        hit: None,
                    },
                )));
            }
            cmds.push(crate::draw::Command::Replay(std::sync::Arc::clone(
                recording,
            )));
            vec![crate::draw::Command::Transform {
                transform: world,
                clip: Some(scene::Clip {
                    inverse: panko::Affine2::IDENTITY,
                    bounds,
                    corners: ika::draw::Corners::from(0.),
                    exclude: false,
                }),
                commands: cmds,
            }]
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
        fn wrap(
            ops: &[Operation],
            world: panko::Affine2,
            full_region: scene::Region,
            make_leaf: &impl Fn(panko::Affine2) -> Vec<crate::draw::Command>,
        ) -> Vec<crate::draw::Command> {
            let Some((op, preceding)) = ops.split_last() else {
                return make_leaf(world);
            };
            match op {
                Operation::Transform(m) => {
                    let transform = affine_from_mat3(*m).expect("verified affine");
                    wrap(preceding, world * transform, full_region, make_leaf)
                }
                Operation::MotionBlur(transforms) => {
                    let weight = 1.0 / transforms.len().max(1) as f32;
                    transforms
                        .iter()
                        .map(|m| {
                            let transform = affine_from_mat3(*m).expect("verified affine");
                            crate::draw::Command::Layer {
                                depth: false,
                                commands: wrap(
                                    preceding,
                                    world * transform,
                                    full_region,
                                    make_leaf,
                                ),
                                opacity: weight,
                                region: full_region,
                                backdrop: false,
                                effect: scene::LayerEffect::Add,
                            }
                        })
                        .collect()
                }
                Operation::Opacity(opacity) => {
                    let commands = wrap(preceding, world, full_region, make_leaf);
                    let backdrop = commands
                        .iter()
                        .any(ika::gpu::scene::DrawCommand::reads_backdrop);
                    vec![crate::draw::Command::Layer {
                        depth: false,
                        commands,
                        opacity: *opacity,
                        region: full_region,
                        backdrop,
                        effect: scene::LayerEffect::Normal,
                    }]
                }
                Operation::Hsv {
                    hue_turns,
                    saturation,
                    value,
                } => vec![crate::draw::Command::Layer {
                    depth: false,
                    commands: wrap(preceding, world, full_region, make_leaf),
                    opacity: 1.0,
                    region: full_region,
                    backdrop: false,
                    effect: scene::LayerEffect::Hsv {
                        hue_turns: *hue_turns,
                        saturation: *saturation,
                        value: *value,
                    },
                }],
                Operation::Repeat {
                    copies_x,
                    copies_y,
                    step,
                    row_offset,
                } => repeat_offsets((*copies_x).max(1), (*copies_y).max(1), *step, *row_offset)
                    .flat_map(|offset| {
                        wrap(
                            preceding,
                            world * panko::Affine2::from_translation(offset),
                            full_region,
                            make_leaf,
                        )
                    })
                    .collect(),
            }
        }
        let commands = wrap(operations, root_world, full_region, &make_leaf);
        self.0.encode_with_inputs_into(
            encoder,
            render_size,
            &commands,
            target,
            wgpu::Color::TRANSPARENT,
            inputs,
        )?;
        Ok(true)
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
