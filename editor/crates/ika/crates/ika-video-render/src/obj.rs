use crate::{
    Buffer, Renderer, Submission,
    device::{checked_pixel_bytes, checked_rgba_bytes, pod_bytes},
};
use half::f16;
use shrimply_asset::AssetSnapshot;
use shrimply_render_3d_core::{PreparedFrame, SceneIdentity, obj as shader};
use wgpu::util::DeviceExt;

pub(crate) struct State {
    obj_compute: wgpu::ComputePipeline,
    denoise_composite: wgpu::ComputePipeline,
    outline_distance: wgpu::ComputePipeline,
    outline_apply: wgpu::ComputePipeline,
    material_sampler: wgpu::Sampler,
    environment_sampler: wgpu::Sampler,
    empty_texture: wgpu::TextureView,
    uploaded: Option<Uploaded>,
    environment: Option<Environment>,
}

struct Uploaded {
    identity: SceneIdentity,
    vertices: wgpu::Buffer,
    materials: wgpu::Buffer,
    instances: wgpu::Buffer,
    bvh_nodes: wgpu::Buffer,
    bvh_triangles: wgpu::Buffer,
    material_texture: wgpu::TextureView,
}

struct Environment {
    identity: AssetSnapshot,
    texture: wgpu::TextureView,
}

impl State {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Shrimply 3D OBJ"),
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
        let material_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("3D material sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let environment_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("3D environment sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let empty = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("3D empty texture"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &[0, 0, 0, 0],
        );
        Self {
            obj_compute: compute(shader::OBJ_COMPUTE_ENTRY),
            denoise_composite: compute(shader::OBJ_DENOISE_COMPOSITE_COMPUTE_ENTRY),
            outline_distance: compute(shader::OBJ_OUTLINE_DISTANCE_COMPUTE_ENTRY),
            outline_apply: compute(shader::OBJ_OUTLINE_COMPUTE_ENTRY),
            material_sampler,
            environment_sampler,
            empty_texture: empty.create_view(&Default::default()),
            uploaded: None,
            environment: None,
        }
    }
}

impl Renderer {
    pub fn object(
        &mut self,
        plan: &PreparedFrame,
        background: Option<(&Buffer, (u32, u32))>,
        submissions: &mut Vec<Submission>,
    ) -> Result<Buffer, String> {
        let width = plan.width.max(1);
        let height = plan.height.max(1);
        let pixel_count = (width as usize)
            .checked_mul(height as usize)
            .ok_or("3D output dimensions overflow")?;
        let output = self.allocate(checked_rgba_bytes(width, height, "3D output")?)?;

        let composite_view =
            background.map(|(buf, size)| self.unpack_to_texture(buf, [size.0, size.1], true));

        let device = &self.device.device;
        let queue = &self.device.queue;
        if self.obj.is_none() {
            self.obj = Some(State::new(device, queue));
        }

        // Upload geometry + material atlas if identity changed
        let need_geo = self
            .obj
            .as_ref()
            .unwrap()
            .uploaded
            .as_ref()
            .is_none_or(|u| u.identity != *plan.session.identity());
        if need_geo {
            let vertices = plan.session.compute_vertices();
            let bvh = shrimply_render_3d_core::software_bvh(&plan.session)?;
            let atlas = plan.session.texture_atlas();
            let atlas_w = atlas.width.max(1);
            let atlas_h = atlas.height.max(1);
            let atlas_bytes: Vec<u8> = atlas
                .pixels
                .iter()
                .flat_map(|c| [c.r, c.g, c.b, c.a])
                .collect();
            let levels = atlas_w.max(atlas_h).ilog2() + 1;
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("3D material atlas"),
                size: wgpu::Extent3d {
                    width: atlas_w,
                    height: atlas_h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: levels,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_DST
                    | wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &atlas_bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(atlas_w * 4),
                    rows_per_image: Some(atlas_h),
                },
                wgpu::Extent3d {
                    width: atlas_w,
                    height: atlas_h,
                    depth_or_array_layers: 1,
                },
            );
            if levels > 1 {
                let mut enc = self
                    .device
                    .device
                    .create_command_encoder(&Default::default());
                self.generate_mips(&mut enc, &tex, levels);
                self.device.queue.submit(Some(enc.finish()));
            }
            let device = &self.device.device;
            self.obj.as_mut().unwrap().uploaded = Some(Uploaded {
                identity: plan.session.identity().clone(),
                vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("3D vertices"),
                    contents: pod_bytes(&vertices),
                    usage: wgpu::BufferUsages::STORAGE,
                }),
                materials: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("3D materials"),
                    contents: pod_bytes(plan.session.materials()),
                    usage: wgpu::BufferUsages::STORAGE,
                }),
                instances: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("3D instances"),
                    contents: pod_bytes(plan.session.mesh_instances()),
                    usage: wgpu::BufferUsages::STORAGE,
                }),
                bvh_nodes: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("3D BVH nodes"),
                    contents: pod_bytes(&bvh.nodes),
                    usage: wgpu::BufferUsages::STORAGE,
                }),
                bvh_triangles: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("3D BVH triangles"),
                    contents: pod_bytes(&bvh.triangles),
                    usage: wgpu::BufferUsages::STORAGE,
                }),
                material_texture: tex.create_view(&Default::default()),
            });
        }

        // Upload HDR environment map if needed
        if let Some(env_id) = &plan.environment {
            let need_env = self
                .obj
                .as_ref()
                .unwrap()
                .environment
                .as_ref()
                .is_none_or(|e| e.identity != *env_id);
            if need_env {
                let decoded = shrimply_render_3d_core::load_environment(env_id.path())
                    .map_err(|e| e.to_string())?;
                let w = decoded.width.max(1);
                let h = decoded.height.max(1);
                let levels = w.max(h).ilog2() + 1;
                let half_pixels: Vec<u16> = decoded
                    .pixels
                    .iter()
                    .flat_map(|p| p.map(|v| f16::from_f32(v).to_bits()).to_array())
                    .collect();
                let device = &self.device.device;
                let queue = &self.device.queue;
                let tex = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("3D environment"),
                    size: wgpu::Extent3d {
                        width: w,
                        height: h,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: levels,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba16Float,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::COPY_DST
                        | wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                });
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &tex,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    pod_bytes(&half_pixels),
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(w * 8),
                        rows_per_image: Some(h),
                    },
                    wgpu::Extent3d {
                        width: w,
                        height: h,
                        depth_or_array_layers: 1,
                    },
                );
                if levels > 1 {
                    let mut enc = self
                        .device
                        .device
                        .create_command_encoder(&Default::default());
                    self.generate_mips(&mut enc, &tex, levels);
                    self.device.queue.submit(Some(enc.finish()));
                }
                self.obj.as_mut().unwrap().environment = Some(Environment {
                    identity: env_id.clone(),
                    texture: tex.create_view(&Default::default()),
                });
            }
        }

        let denoising = plan.params.denoising != shrimply_scene_3d::DenoisingMethod::Off
            && plan.params.shading_model == shader::ShadingModel::Pbr;
        let region_outline = plan.params.toon_outline_mode != shader::OutlineMode::Off
            && plan.params.toon_outline_method == shader::OutlineMethod::RegionBoundary;

        let float_bytes = checked_pixel_bytes(width, height, size_of::<[f32; 4]>(), "3D float")?;
        let denoiser_stride = pixel_count.next_multiple_of(16) as u32;
        let denoiser_plane_bytes = denoiser_stride as usize * size_of::<[f32; 4]>();
        let denoiser_buf = if denoising {
            self.allocate(denoiser_plane_bytes * 4)?
        } else {
            self.allocate(64)?
        };
        let outline_guide = if region_outline {
            self.allocate(float_bytes)?
        } else {
            self.allocate(64)?
        };
        let outline_distance = if region_outline {
            self.allocate(checked_pixel_bytes(
                width,
                height,
                size_of::<[f32; 2]>(),
                "3D outline",
            )?)?
        } else {
            self.allocate(64)?
        };

        let mut uniforms = plan.uniforms;
        uniforms.pbr.denoising = u32::from(denoising);
        uniforms.transmission_background[1] = u32::from(background.is_some()) as f32;
        let out_size = shader::OutputSize {
            width,
            height,
            denoising: u32::from(denoising),
            denoiser_stride,
        };

        let device = &self.device.device;
        let queue = &self.device.queue;
        let scene_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("3D scene uniforms"),
            contents: uniforms.as_bytes(),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let size_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("3D output size"),
            contents: out_size.as_bytes(),
            usage: wgpu::BufferUsages::UNIFORM,
        });

        let state = self.obj.as_ref().unwrap();
        let u = state.uploaded.as_ref().unwrap();
        let env_view = state
            .environment
            .as_ref()
            .filter(|e| plan.environment.as_ref() == Some(&e.identity))
            .map_or(&state.empty_texture, |e| &e.texture);
        let comp_view = composite_view.as_ref().unwrap_or(&state.empty_texture);

        let gx = width.div_ceil(shader::OBJ_COMPUTE_WORKGROUP[0]);
        let gy = height.div_ceil(shader::OBJ_COMPUTE_WORKGROUP[1]);

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Shrimply 3D OBJ"),
        });

        // 1. Primary obj_compute pass
        {
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("obj_compute"),
                layout: &state.obj_compute.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: shader::SCENE_BINDING,
                        resource: scene_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::OUTPUT_SIZE_BINDING,
                        resource: size_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::VERTICES_BINDING,
                        resource: u.vertices.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::MATERIALS_BINDING,
                        resource: u.materials.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::MESH_INSTANCES_BINDING,
                        resource: u.instances.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::BVH_NODES_BINDING,
                        resource: u.bvh_nodes.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::BVH_TRIANGLES_BINDING,
                        resource: u.bvh_triangles.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::MATERIAL_TEXTURE_BINDING,
                        resource: wgpu::BindingResource::TextureView(&u.material_texture),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::MATERIAL_SAMPLER_BINDING,
                        resource: wgpu::BindingResource::Sampler(&state.material_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::ENVIRONMENT_TEXTURE_BINDING,
                        resource: wgpu::BindingResource::TextureView(env_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::ENVIRONMENT_SAMPLER_BINDING,
                        resource: wgpu::BindingResource::Sampler(&state.environment_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::COMPOSITE_TEXTURE_BINDING,
                        resource: wgpu::BindingResource::TextureView(comp_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::OUTPUT_PIXELS_BINDING,
                        resource: output.raw().as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::OUTLINE_GUIDE_BINDING,
                        resource: outline_guide.raw().as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::DENOISER_BUFFERS_BINDING,
                        resource: denoiser_buf.raw().as_entire_binding(),
                    },
                ],
            });
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&state.obj_compute);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(gx, gy, 1);
        }

        // 2. Optional region-boundary outline passes
        if region_outline {
            let dist_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("obj_outline_distance"),
                layout: &state.outline_distance.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: shader::SCENE_BINDING,
                        resource: scene_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::OUTPUT_SIZE_BINDING,
                        resource: size_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::OUTLINE_GUIDE_BINDING,
                        resource: outline_guide.raw().as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::OUTLINE_DISTANCE_BINDING,
                        resource: outline_distance.raw().as_entire_binding(),
                    },
                ],
            });
            let apply_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("obj_outline_apply"),
                layout: &state.outline_apply.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: shader::SCENE_BINDING,
                        resource: scene_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::OUTPUT_SIZE_BINDING,
                        resource: size_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::OUTLINE_GUIDE_BINDING,
                        resource: outline_guide.raw().as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::OUTLINE_DISTANCE_BINDING,
                        resource: outline_distance.raw().as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::OUTPUT_PIXELS_BINDING,
                        resource: output.raw().as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::DENOISER_BUFFERS_BINDING,
                        resource: denoiser_buf.raw().as_entire_binding(),
                    },
                ],
            });
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&state.outline_distance);
            pass.set_bind_group(0, &dist_bg, &[]);
            pass.dispatch_workgroups(gx, gy, 1);
            pass.set_pipeline(&state.outline_apply);
            pass.set_bind_group(0, &apply_bg, &[]);
            pass.dispatch_workgroups(gx, gy, 1);
        }

        let idx = queue.submit(Some(encoder.finish()));
        submissions.push(Submission::from_index(self.device.clone(), idx));

        // 3. Optional GPU à-trous denoiser + composite
        if denoising {
            let beauty = self.allocate(float_bytes)?;
            let bg_buf = self.allocate(float_bytes)?;
            let depth_normal = self.allocate(float_bytes)?;
            let filtered_beauty = self.allocate(float_bytes)?;
            let filtered_bg = self.allocate(float_bytes)?;
            let mut enc = self
                .device
                .device
                .create_command_encoder(&Default::default());
            let plane_u64 = denoiser_plane_bytes as u64;
            let copy_u64 = float_bytes as u64;
            enc.copy_buffer_to_buffer(denoiser_buf.raw(), 0, beauty.raw(), 0, copy_u64);
            enc.copy_buffer_to_buffer(denoiser_buf.raw(), plane_u64, bg_buf.raw(), 0, copy_u64);
            enc.copy_buffer_to_buffer(
                denoiser_buf.raw(),
                plane_u64 * 2,
                depth_normal.raw(),
                0,
                copy_u64,
            );
            self.device.queue.submit(Some(enc.finish()));

            self.denoise_atrous(
                &beauty,
                &filtered_beauty,
                &depth_normal,
                (width, height),
                submissions,
            )?;
            self.denoise_atrous(
                &bg_buf,
                &filtered_bg,
                &depth_normal,
                (width, height),
                submissions,
            )?;

            let device = &self.device.device;
            let state = self.obj.as_ref().unwrap();
            let comp_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("obj_denoise_composite"),
                layout: &state.denoise_composite.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: shader::OUTPUT_SIZE_BINDING,
                        resource: size_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::OUTPUT_PIXELS_BINDING,
                        resource: output.raw().as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::DENOISED_BEAUTY_BINDING,
                        resource: filtered_beauty.raw().as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::DENOISED_BACKGROUND_BINDING,
                        resource: filtered_bg.raw().as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::DENOISER_ALPHA_SOURCE_BINDING,
                        resource: beauty.raw().as_entire_binding(),
                    },
                ],
            });
            let mut enc = device.create_command_encoder(&Default::default());
            {
                let mut pass = enc.begin_compute_pass(&Default::default());
                pass.set_pipeline(&state.denoise_composite);
                pass.set_bind_group(0, &comp_bg, &[]);
                pass.dispatch_workgroups(gx, gy, 1);
            }
            let idx = self.device.queue.submit(Some(enc.finish()));
            submissions.push(Submission::from_index(self.device.clone(), idx));
        }

        Ok(output)
    }
}
