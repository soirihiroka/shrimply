use crate::{Buffer, Renderer, device::pod_bytes};
use ika_compositing::wgpu_util::{self, Stage};
use rayon::prelude::*;
use shrimply_3dgs_core::{RenderParams, RenderSession};
use shrimply_3dgs_shaders::shader;
use shrimply_asset::AssetSnapshot;
use std::num::NonZeroU64;

const SORT_THREADS: u32 = 256;
const RADIX_BITS: u32 = 4;
const RADIX_PASSES: usize = (u32::BITS / RADIX_BITS) as usize;
const RADIX_SIZE: u64 = 1 << RADIX_BITS;

pub(crate) struct State {
    prepare_sort: Stage<wgpu::ComputePipeline>,
    radix_histogram: Stage<wgpu::ComputePipeline>,
    radix_prefix: Stage<wgpu::ComputePipeline>,
    radix_scatter: Stage<wgpu::ComputePipeline>,
    accumulation: Stage<wgpu::RenderPipeline>,
    resolve: Stage<wgpu::RenderPipeline>,
    uniform: wgpu::Buffer,
    uploaded: Option<UploadedCloud>,
    target: Option<Target>,
}

struct UploadedCloud {
    identity: AssetSnapshot,
    draw_indirect: wgpu::Buffer,
    group_count: u32,
    prepare_bg: wgpu::BindGroup,
    radix_bgs: [(wgpu::BindGroup, wgpu::BindGroup, wgpu::BindGroup); RADIX_PASSES],
    draw_bg: wgpu::BindGroup,
}

struct Target {
    size: (u32, u32),
    accumulation: wgpu::TextureView,
    color: wgpu::TextureView,
    resolve_bg: wgpu::BindGroup,
}

impl State {
    fn new(device: &wgpu::Device) -> Self {
        let module = wgpu_util::wgsl_module(device, "Shrimply 3DGS", shader::WGSL);
        let accumulation_pipeline =
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("3DGS accumulation"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(shader::GAUSSIAN_VERTEX_ENTRY),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(shader::GAUSSIAN_FRAGMENT_ENTRY),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu_util::color_target(
                        wgpu::TextureFormat::Rgba16Float,
                        Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    ))],
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: wgpu_util::pipeline_cache(device).as_ref(),
            });
        let accumulation = Stage {
            layout: accumulation_pipeline.get_bind_group_layout(0),
            pipeline: accumulation_pipeline,
        };
        Self {
            prepare_sort: Stage::compute(device, &module, shader::PREPARE_DEPTH_SORT_ENTRY, 0),
            radix_histogram: Stage::compute(device, &module, shader::RADIX_HISTOGRAM_PASS_ENTRY, 0),
            radix_prefix: Stage::compute(device, &module, shader::RADIX_PREFIX_PASS_ENTRY, 0),
            radix_scatter: Stage::compute(device, &module, shader::RADIX_SCATTER_PASS_ENTRY, 0),
            accumulation,
            resolve: Stage::fullscreen(
                device,
                &module,
                shader::RESOLVE_VERTEX_ENTRY,
                shader::RESOLVE_FRAGMENT_ENTRY,
                wgpu::TextureFormat::Rgba8Unorm,
                0,
            ),
            uniform: wgpu_util::buffer(
                device,
                "3DGS uniforms",
                size_of::<shader::GaussianUniforms>() as u64,
                wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            ),
            uploaded: None,
            target: None,
        }
    }

    fn ensure_uploaded(
        &mut self,
        device: &wgpu::Device,
        session: &RenderSession,
    ) -> Result<(), String> {
        if self
            .uploaded
            .as_ref()
            .is_some_and(|u| u.identity == *session.identity())
        {
            return Ok(());
        }
        let cloud = session.cloud();
        let count = u32::try_from(cloud.gaussians.len()).map_err(|_| "Too many Gaussians")?;
        if count == 0 {
            return Err("3DGS cloud is empty".into());
        }
        let sources: Vec<shader::GaussianSource> = cloud
            .gaussians
            .par_iter()
            .map(shader::GaussianSource::from_gaussian)
            .collect();
        let higher_order_slice: &[f32] = if cloud.higher_order_spherical_harmonics.is_empty() {
            &[0.0]
        } else {
            &cloud.higher_order_spherical_harmonics
        };
        let storage_rw = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
        let u32_bytes = (u64::from(count) * 4).max(16);
        let group_count = count.div_ceil(SORT_THREADS);

        let gaussians = wgpu_util::buffer_init_bytes(
            device,
            "3DGS gaussians",
            pod_bytes(&sources),
            wgpu::BufferUsages::STORAGE,
        );
        let higher_order = wgpu_util::buffer_init_bytes(
            device,
            "3DGS SH",
            pod_bytes(higher_order_slice),
            wgpu::BufferUsages::STORAGE,
        );
        let sort_keys = wgpu_util::buffer(device, "3DGS sort keys", u32_bytes, storage_rw);
        let sorted_indices =
            wgpu_util::buffer(device, "3DGS sorted indices", u32_bytes, storage_rw);
        let scratch_keys = wgpu_util::buffer(device, "3DGS scratch keys", u32_bytes, storage_rw);
        let scratch_indices =
            wgpu_util::buffer(device, "3DGS scratch indices", u32_bytes, storage_rw);
        let sort_group_offsets = wgpu_util::buffer(
            device,
            "3DGS sort offsets",
            (u64::from(group_count) * RADIX_SIZE * 4).max(16),
            storage_rw,
        );
        let draw_indirect = wgpu_util::buffer(
            device,
            "3DGS draw indirect",
            16,
            storage_rw | wgpu::BufferUsages::INDIRECT,
        );

        let align = device.limits().min_uniform_buffer_offset_alignment.max(1) as usize;
        let sc_size = size_of::<shader::SortConstants>();
        let stride = sc_size.next_multiple_of(align);
        let mut sc_bytes = vec![0u8; stride * RADIX_PASSES];
        for pass_idx in 0..RADIX_PASSES {
            let c = shader::SortConstants {
                count,
                shift: pass_idx as u32 * RADIX_BITS,
                group_count,
                _padding: 0,
            };
            sc_bytes[pass_idx * stride..][..sc_size].copy_from_slice(c.as_bytes());
        }
        let sort_constants = wgpu_util::buffer_init_bytes(
            device,
            "3DGS sort constants",
            &sc_bytes,
            wgpu::BufferUsages::UNIFORM,
        );
        let sc_entry = |pass_idx: usize| {
            wgpu_util::bg_entry(
                shader::SORT_CONSTANTS_BINDING,
                wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &sort_constants,
                    offset: (pass_idx * stride) as u64,
                    size: NonZeroU64::new(sc_size as u64),
                }),
            )
        };

        let prepare_bg = wgpu_util::bind_group(
            device,
            "3DGS prepare",
            &self.prepare_sort.layout,
            &[
                wgpu_util::bg_buf(shader::GAUSSIANS_BINDING, &gaussians),
                wgpu_util::bg_buf(shader::UNIFORMS_BINDING, &self.uniform),
                wgpu_util::bg_buf(shader::SORT_KEYS_OUT_BINDING, &sort_keys),
                wgpu_util::bg_buf(shader::SORT_INDICES_OUT_BINDING, &sorted_indices),
                wgpu_util::bg_buf(shader::DRAW_INDIRECT_BINDING, &draw_indirect),
                sc_entry(0),
            ],
        );
        let radix_bgs = std::array::from_fn(|pass_idx| {
            let (keys_in, indices_in, keys_out, indices_out) = if pass_idx % 2 == 0 {
                (&sort_keys, &sorted_indices, &scratch_keys, &scratch_indices)
            } else {
                (&scratch_keys, &scratch_indices, &sort_keys, &sorted_indices)
            };
            let hist = wgpu_util::bind_group(
                device,
                "3DGS hist",
                &self.radix_histogram.layout,
                &[
                    wgpu_util::bg_buf(shader::SORT_KEYS_IN_BINDING, keys_in),
                    wgpu_util::bg_buf(shader::SORT_GROUP_OFFSETS_BINDING, &sort_group_offsets),
                    sc_entry(pass_idx),
                ],
            );
            let pref = wgpu_util::bind_group(
                device,
                "3DGS prefix",
                &self.radix_prefix.layout,
                &[
                    wgpu_util::bg_buf(shader::SORT_GROUP_OFFSETS_BINDING, &sort_group_offsets),
                    sc_entry(pass_idx),
                ],
            );
            let scat = wgpu_util::bind_group(
                device,
                "3DGS scatter",
                &self.radix_scatter.layout,
                &[
                    wgpu_util::bg_buf(shader::SORT_KEYS_IN_BINDING, keys_in),
                    wgpu_util::bg_buf(shader::SORT_INDICES_IN_BINDING, indices_in),
                    wgpu_util::bg_buf(shader::SORT_KEYS_OUT_BINDING, keys_out),
                    wgpu_util::bg_buf(shader::SORT_INDICES_OUT_BINDING, indices_out),
                    wgpu_util::bg_buf(shader::SORT_GROUP_OFFSETS_BINDING, &sort_group_offsets),
                    sc_entry(pass_idx),
                ],
            );
            (hist, pref, scat)
        });
        let draw_bg = wgpu_util::bind_group(
            device,
            "3DGS draw",
            &self.accumulation.layout,
            &[
                wgpu_util::bg_buf(shader::GAUSSIANS_BINDING, &gaussians),
                wgpu_util::bg_buf(shader::HIGHER_ORDER_SH_BINDING, &higher_order),
                wgpu_util::bg_buf(shader::SORT_INDICES_IN_BINDING, &sorted_indices),
                wgpu_util::bg_buf(shader::UNIFORMS_BINDING, &self.uniform),
            ],
        );

        self.uploaded = Some(UploadedCloud {
            identity: session.identity().clone(),
            draw_indirect,
            group_count,
            prepare_bg,
            radix_bgs,
            draw_bg,
        });
        Ok(())
    }

    fn ensure_target(&mut self, device: &wgpu::Device, size: (u32, u32)) {
        if self.target.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let (_, accumulation) = wgpu_util::texture_view_2d(
            device,
            "3DGS accumulation",
            [size.0, size.1],
            wgpu::TextureFormat::Rgba16Float,
            1,
            usage,
        );
        let (_, color) = wgpu_util::texture_view_2d(
            device,
            "3DGS color",
            [size.0, size.1],
            wgpu::TextureFormat::Rgba8Unorm,
            1,
            usage,
        );
        let resolve_bg = wgpu_util::bind_group(
            device,
            "3DGS resolve",
            &self.resolve.layout,
            &[wgpu_util::bg_tex(
                shader::ACCUMULATION_TEXTURE_BINDING,
                &accumulation,
            )],
        );
        self.target = Some(Target {
            size,
            accumulation,
            color,
            resolve_bg,
        });
    }
}

impl Renderer {
    pub fn gaussian(
        &mut self,
        session: &RenderSession,
        size: (u32, u32),
        params: &RenderParams,
    ) -> Result<Buffer, String> {
        if !session.identity().is_current() {
            return Err(format!("PLY changed on disk: {}", session.path().display()));
        }
        let (width, height) = (size.0.max(1), size.1.max(1));
        let output = self.allocate(width as usize * height as usize * 4)?;
        let device = &self.device.device;
        let queue = &self.device.queue;
        let state = self.gaussian.get_or_insert_with(|| State::new(device));
        state.ensure_uploaded(device, session)?;
        state.ensure_target(device, (width, height));
        let uniforms =
            shader::GaussianUniforms::from_render_params(params, session.cloud(), width, height)?;
        queue.write_buffer(&state.uniform, 0, uniforms.as_bytes());
        let u = state.uploaded.as_ref().expect("uploaded 3DGS cloud");
        let t = state.target.as_ref().expect("3DGS render target");
        queue.write_buffer(&u.draw_indirect, 0, pod_bytes(&[4u32, 0, 0, 0]));

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Shrimply 3DGS"),
        });

        // 1. Depth sort preparation + 8-pass ping-pong GPU radix sort in one compute pass
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&state.prepare_sort.pipeline);
            pass.set_bind_group(0, &u.prepare_bg, &[]);
            pass.dispatch_workgroups(u.group_count, 1, 1);
            for (hist, pref, scat) in &u.radix_bgs {
                pass.set_pipeline(&state.radix_histogram.pipeline);
                pass.set_bind_group(0, hist, &[]);
                pass.dispatch_workgroups(u.group_count, 1, 1);
                pass.set_pipeline(&state.radix_prefix.pipeline);
                pass.set_bind_group(0, pref, &[]);
                pass.dispatch_workgroups(1, 1, 1);
                pass.set_pipeline(&state.radix_scatter.pipeline);
                pass.set_bind_group(0, scat, &[]);
                pass.dispatch_workgroups(u.group_count, 1, 1);
            }
        }

        // 2. Accumulation render pass
        {
            let mut pass = wgpu_util::render_pass(
                &mut encoder,
                "3DGS accumulation",
                &[Some(wgpu_util::color_attachment(
                    &t.accumulation,
                    None,
                    wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    wgpu::StoreOp::Store,
                ))],
                None,
            );
            pass.set_pipeline(&state.accumulation.pipeline);
            pass.set_bind_group(0, &u.draw_bg, &[]);
            pass.draw_indirect(&u.draw_indirect, 0);
        }

        // 3. Resolve to Rgba8Unorm
        {
            let mut pass = wgpu_util::render_pass(
                &mut encoder,
                "3DGS resolve",
                &[Some(wgpu_util::color_attachment(
                    &t.color,
                    None,
                    wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    wgpu::StoreOp::Store,
                ))],
                None,
            );
            pass.set_pipeline(&state.resolve.pipeline);
            pass.set_bind_group(0, &t.resolve_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        // 4. Pack texture to straight RGBA storage buffer
        self.device
            .compositor()
            .pack_rgba(device, &mut encoder, &t.color, output.raw());
        queue.submit(Some(encoder.finish()));
        Ok(output)
    }
}
