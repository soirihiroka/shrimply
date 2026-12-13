use crate::{Buffer, Renderer, device::pod_bytes};
use rayon::prelude::*;
use shrimply_3dgs_core::{RenderParams, RenderSession};
use shrimply_3dgs_shaders::shader;
use shrimply_asset::AssetSnapshot;
use wgpu::util::DeviceExt;

const SORT_THREADS: u32 = 256;
const RADIX_BITS: u32 = 4;
const RADIX_PASSES: u32 = u32::BITS / RADIX_BITS;
const RADIX_SIZE: u64 = 1 << RADIX_BITS;

pub(crate) struct State {
    prepare_sort: wgpu::ComputePipeline,
    radix_histogram: wgpu::ComputePipeline,
    radix_prefix: wgpu::ComputePipeline,
    radix_scatter: wgpu::ComputePipeline,
    accumulation: wgpu::RenderPipeline,
    resolve: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    uploaded: Option<UploadedCloud>,
    target: Option<Target>,
}

struct UploadedCloud {
    identity: AssetSnapshot,
    gaussians: wgpu::Buffer,
    higher_order: wgpu::Buffer,
    sort_keys: wgpu::Buffer,
    sorted_indices: wgpu::Buffer,
    scratch_keys: wgpu::Buffer,
    scratch_indices: wgpu::Buffer,
    sort_group_offsets: wgpu::Buffer,
    draw_indirect: wgpu::Buffer,
    count: u32,
    group_count: u32,
}

struct Target {
    size: (u32, u32),
    accumulation: wgpu::TextureView,
    color: wgpu::TextureView,
}

impl State {
    fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Shrimply 3DGS"),
            source: wgpu::ShaderSource::Wgsl(shader::WGSL.trim_end_matches('\0').into()),
        });
        let compute = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let accumulation = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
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
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let resolve = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("3DGS resolve"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some(shader::RESOLVE_VERTEX_ENTRY),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(shader::RESOLVE_FRAGMENT_ENTRY),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("3DGS uniforms"),
            size: size_of::<shader::GaussianUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            prepare_sort: compute(shader::PREPARE_DEPTH_SORT_ENTRY),
            radix_histogram: compute(shader::RADIX_HISTOGRAM_PASS_ENTRY),
            radix_prefix: compute(shader::RADIX_PREFIX_PASS_ENTRY),
            radix_scatter: compute(shader::RADIX_SCATTER_PASS_ENTRY),
            accumulation,
            resolve,
            uniform,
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
        let u32_bytes = u64::from(count) * 4;
        let group_count = count.div_ceil(SORT_THREADS);
        let mk = |label, size: u64, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size.max(16),
                usage,
                mapped_at_creation: false,
            })
        };
        self.uploaded = Some(UploadedCloud {
            identity: session.identity().clone(),
            gaussians: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("3DGS gaussians"),
                contents: pod_bytes(&sources),
                usage: wgpu::BufferUsages::STORAGE,
            }),
            higher_order: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("3DGS SH"),
                contents: pod_bytes(higher_order_slice),
                usage: wgpu::BufferUsages::STORAGE,
            }),
            sort_keys: mk("3DGS sort keys", u32_bytes, storage_rw),
            sorted_indices: mk("3DGS sorted indices", u32_bytes, storage_rw),
            scratch_keys: mk("3DGS scratch keys", u32_bytes, storage_rw),
            scratch_indices: mk("3DGS scratch indices", u32_bytes, storage_rw),
            sort_group_offsets: mk(
                "3DGS sort offsets",
                u64::from(group_count) * RADIX_SIZE * 4,
                storage_rw,
            ),
            draw_indirect: mk(
                "3DGS draw indirect",
                16,
                storage_rw | wgpu::BufferUsages::INDIRECT,
            ),
            count,
            group_count,
        });
        Ok(())
    }

    fn ensure_target(&mut self, device: &wgpu::Device, size: (u32, u32)) {
        if self.target.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        let mk = |label, format| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: size.0,
                        height: size.1,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                })
                .create_view(&Default::default())
        };
        self.target = Some(Target {
            size,
            accumulation: mk("3DGS accumulation", wgpu::TextureFormat::Rgba16Float),
            color: mk("3DGS color", wgpu::TextureFormat::Rgba8Unorm),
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
        let indirect = [4u32, 0, 0, 0];
        queue.write_buffer(&u.draw_indirect, 0, pod_bytes(&indirect));

        let sort_const_buf = |shift: u32| {
            let c = shader::SortConstants {
                count: u.count,
                shift,
                group_count: u.group_count,
                _padding: 0,
            };
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("3DGS sort constants"),
                contents: c.as_bytes(),
                usage: wgpu::BufferUsages::UNIFORM,
            })
        };

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Shrimply 3DGS"),
        });

        // 1. Prepare depth sort
        {
            let sc = sort_const_buf(0);
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("3DGS prepare"),
                layout: &state.prepare_sort.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: shader::GAUSSIANS_BINDING,
                        resource: u.gaussians.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::UNIFORMS_BINDING,
                        resource: state.uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::SORT_KEYS_OUT_BINDING,
                        resource: u.sort_keys.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::SORT_INDICES_OUT_BINDING,
                        resource: u.sorted_indices.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::DRAW_INDIRECT_BINDING,
                        resource: u.draw_indirect.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::SORT_CONSTANTS_BINDING,
                        resource: sc.as_entire_binding(),
                    },
                ],
            });
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&state.prepare_sort);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(u.group_count, 1, 1);
        }

        // 2. 8-pass ping-pong GPU radix sort (even passes write scratch, odd write primary)
        for pass_idx in 0..RADIX_PASSES {
            let sc = sort_const_buf(pass_idx * RADIX_BITS);
            let (keys_in, indices_in, keys_out, indices_out) = if pass_idx % 2 == 0 {
                (
                    &u.sort_keys,
                    &u.sorted_indices,
                    &u.scratch_keys,
                    &u.scratch_indices,
                )
            } else {
                (
                    &u.scratch_keys,
                    &u.scratch_indices,
                    &u.sort_keys,
                    &u.sorted_indices,
                )
            };
            let hist_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("3DGS hist"),
                layout: &state.radix_histogram.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: shader::SORT_KEYS_IN_BINDING,
                        resource: keys_in.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::SORT_GROUP_OFFSETS_BINDING,
                        resource: u.sort_group_offsets.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::SORT_CONSTANTS_BINDING,
                        resource: sc.as_entire_binding(),
                    },
                ],
            });
            let pref_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("3DGS prefix"),
                layout: &state.radix_prefix.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: shader::SORT_GROUP_OFFSETS_BINDING,
                        resource: u.sort_group_offsets.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::SORT_CONSTANTS_BINDING,
                        resource: sc.as_entire_binding(),
                    },
                ],
            });
            let scat_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("3DGS scatter"),
                layout: &state.radix_scatter.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: shader::SORT_KEYS_IN_BINDING,
                        resource: keys_in.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::SORT_INDICES_IN_BINDING,
                        resource: indices_in.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::SORT_KEYS_OUT_BINDING,
                        resource: keys_out.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::SORT_INDICES_OUT_BINDING,
                        resource: indices_out.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::SORT_GROUP_OFFSETS_BINDING,
                        resource: u.sort_group_offsets.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::SORT_CONSTANTS_BINDING,
                        resource: sc.as_entire_binding(),
                    },
                ],
            });
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&state.radix_histogram);
            pass.set_bind_group(0, &hist_bg, &[]);
            pass.dispatch_workgroups(u.group_count, 1, 1);
            pass.set_pipeline(&state.radix_prefix);
            pass.set_bind_group(0, &pref_bg, &[]);
            pass.dispatch_workgroups(1, 1, 1);
            pass.set_pipeline(&state.radix_scatter);
            pass.set_bind_group(0, &scat_bg, &[]);
            pass.dispatch_workgroups(u.group_count, 1, 1);
        }

        // 3. Accumulation render pass
        {
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("3DGS draw"),
                layout: &state.accumulation.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: shader::GAUSSIANS_BINDING,
                        resource: u.gaussians.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::HIGHER_ORDER_SH_BINDING,
                        resource: u.higher_order.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::SORT_INDICES_IN_BINDING,
                        resource: u.sorted_indices.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::UNIFORMS_BINDING,
                        resource: state.uniform.as_entire_binding(),
                    },
                ],
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("3DGS accumulation"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &t.accumulation,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&state.accumulation);
            pass.set_bind_group(0, &bg, &[]);
            pass.draw_indirect(&u.draw_indirect, 0);
        }

        // 4. Resolve to Rgba8Unorm
        {
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("3DGS resolve"),
                layout: &state.resolve.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry {
                    binding: shader::ACCUMULATION_TEXTURE_BINDING,
                    resource: wgpu::BindingResource::TextureView(&t.accumulation),
                }],
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("3DGS resolve"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &t.color,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&state.resolve);
            pass.set_bind_group(0, &bg, &[]);
            pass.draw(0..3, 0..1);
        }

        // 5. Pack texture to straight RGBA storage buffer
        self.compositor
            .pack_rgba(device, &mut encoder, &t.color, output.raw());
        queue.submit(Some(encoder.finish()));
        Ok(output)
    }
}
