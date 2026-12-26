use crate::{
    Buffer, Renderer, Submission,
    device::{Device, checked_pixel_bytes, checked_rgba_bytes, pod_bytes},
};
use half::f16;
use ika_3d::{PreparedFrame, SceneIdentity, obj as shader};
use ika_compositing::wgpu_util::{self, Stage};
use shrimply_asset::AssetSnapshot;
use std::{num::NonZeroU64, sync::Arc};
use wgpu::util::DeviceExt;

pub(crate) struct State {
    obj_compute: Stage<wgpu::ComputePipeline>,
    obj_compute_hw_rt: Option<Stage<wgpu::ComputePipeline>>,
    denoise_composite: Stage<wgpu::ComputePipeline>,
    outline_distance: Stage<wgpu::ComputePipeline>,
    outline_apply: Stage<wgpu::ComputePipeline>,
    material_sampler: wgpu::Sampler,
    environment_sampler: wgpu::Sampler,
    empty_texture: wgpu::TextureView,
    scene_buf: wgpu::Buffer,
    size_buf: wgpu::Buffer,
    uploaded: Option<Uploaded>,
    environment: Option<Environment>,
    denoise_scratch: Option<DenoiseScratch>,
    outline_scratch: Option<OutlineScratch>,
}

struct Uploaded {
    identity: SceneIdentity,
    vertices: wgpu::Buffer,
    materials: wgpu::Buffer,
    instances: wgpu::Buffer,
    bvh_nodes: Option<wgpu::Buffer>,
    bvh_triangles: Option<wgpu::Buffer>,
    hw_rt: Option<ika_3d::hw_rt::HardwareAcceleration>,
    material_texture: wgpu::TextureView,
}

struct Environment {
    identity: AssetSnapshot,
    texture: wgpu::TextureView,
}

struct DenoiseScratch {
    size: (u32, u32),
    denoiser_buf: Buffer,
    beauty: Buffer,
    bg_buf: Buffer,
    depth_normal: Buffer,
    filtered_beauty: Buffer,
    filtered_bg: Buffer,
}

struct OutlineScratch {
    size: (u32, u32),
    guide: Buffer,
    distance: Buffer,
}

impl State {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let module = wgpu_util::wgsl_module(device, "Shrimply 3D OBJ", shader::WGSL);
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
        let obj_compute_hw_rt = ika_3d::hw_rt::supports_hardware_ray_query(device).then(|| {
            let hw_module =
                wgpu_util::wgsl_module(device, "Shrimply 3D OBJ HW-RT", shader::WGSL_HW_RT);
            Stage::compute(device, &hw_module, shader::OBJ_COMPUTE_ENTRY, 0)
        });
        let uniform_usage = wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST;
        Self {
            obj_compute: Stage::compute(device, &module, shader::OBJ_COMPUTE_ENTRY, 0),
            obj_compute_hw_rt,
            denoise_composite: Stage::compute(
                device,
                &module,
                shader::OBJ_DENOISE_COMPOSITE_COMPUTE_ENTRY,
                0,
            ),
            outline_distance: Stage::compute(
                device,
                &module,
                shader::OBJ_OUTLINE_DISTANCE_COMPUTE_ENTRY,
                0,
            ),
            outline_apply: Stage::compute(device, &module, shader::OBJ_OUTLINE_COMPUTE_ENTRY, 0),
            material_sampler: wgpu_util::sampler(
                device,
                "3D material sampler",
                true,
                true,
                [wgpu::AddressMode::ClampToEdge; 2],
            ),
            environment_sampler: wgpu_util::sampler(
                device,
                "3D environment sampler",
                true,
                true,
                [wgpu::AddressMode::Repeat, wgpu::AddressMode::ClampToEdge],
            ),
            empty_texture: empty.create_view(&Default::default()),
            scene_buf: wgpu_util::buffer(
                device,
                "3D scene uniforms",
                size_of::<shader::SceneUniforms>() as u64,
                uniform_usage,
            ),
            size_buf: wgpu_util::buffer(
                device,
                "3D output size",
                size_of::<shader::OutputSize>() as u64,
                uniform_usage,
            ),
            uploaded: None,
            environment: None,
            denoise_scratch: None,
            outline_scratch: None,
        }
    }

    fn ensure_denoise(
        &mut self,
        device: &Arc<Device>,
        size: (u32, u32),
        float_bytes: usize,
        denoiser_plane_bytes: usize,
    ) -> Result<(), String> {
        if self
            .denoise_scratch
            .as_ref()
            .is_some_and(|s| s.size == size)
        {
            return Ok(());
        }
        self.denoise_scratch = Some(DenoiseScratch {
            size,
            denoiser_buf: Buffer::allocate(device, denoiser_plane_bytes * 4)?,
            beauty: Buffer::allocate(device, float_bytes)?,
            bg_buf: Buffer::allocate(device, float_bytes)?,
            depth_normal: Buffer::allocate(device, float_bytes)?,
            filtered_beauty: Buffer::allocate(device, float_bytes)?,
            filtered_bg: Buffer::allocate(device, float_bytes)?,
        });
        Ok(())
    }

    fn ensure_outline(
        &mut self,
        device: &Arc<Device>,
        size: (u32, u32),
        float_bytes: usize,
    ) -> Result<(), String> {
        if self
            .outline_scratch
            .as_ref()
            .is_some_and(|s| s.size == size)
        {
            return Ok(());
        }
        let dist_bytes = checked_pixel_bytes(size.0, size.1, size_of::<[f32; 2]>(), "3D outline")?;
        self.outline_scratch = Some(OutlineScratch {
            size,
            guide: Buffer::allocate(device, float_bytes)?,
            distance: Buffer::allocate(device, dist_bytes)?,
        });
        Ok(())
    }
}

fn software_buffers(
    device: &wgpu::Device,
    plan: &PreparedFrame,
) -> Result<(Option<wgpu::Buffer>, Option<wgpu::Buffer>), String> {
    let storage = wgpu::BufferUsages::STORAGE;
    let bvh = ika_3d::software_bvh(&plan.session)?;
    Ok((
        Some(wgpu_util::buffer_init_bytes(
            device,
            "3D BVH nodes",
            pod_bytes(&bvh.nodes),
            storage,
        )),
        Some(wgpu_util::buffer_init_bytes(
            device,
            "3D BVH triangles",
            pod_bytes(&bvh.triangles),
            storage,
        )),
    ))
}

impl Renderer {
    pub fn object(
        &mut self,
        plan: &PreparedFrame,
        background: Option<(&Buffer, (u32, u32))>,
        submissions: &mut Vec<Submission>,
    ) -> Result<Buffer, String> {
        if plan.is_rasterized() {
            let scene = plan.raster_scene()?;
            // A new scene may reuse the previous draw's upload buffers.
            if let Some(submission) = self.flush_frame_encoder() {
                submissions.push(submission);
            }
            let format = wgpu::TextureFormat::Rgba8Unorm;
            let size = [plan.width, plan.height];
            let target = ika::gpu::texture_2d(
                self.device(),
                "Ika raster scene",
                size,
                format,
                1,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            )
            .create_view(&Default::default());
            let renderer = self.raster_3d.get_or_insert_with(|| {
                ika::gpu::scene::GpuRenderer::new(
                    self.device.device.clone(),
                    self.device.queue.clone(),
                    format,
                )
            });
            scene.render(renderer, size, &target)?;
            let (buffer, submission) = self.pack_texture_view(&target)?;
            submissions.push(submission);
            return Ok(buffer);
        }
        let width = plan.width.max(1);
        let height = plan.height.max(1);
        let pixel_count = (width as usize)
            .checked_mul(height as usize)
            .ok_or("3D output dimensions overflow")?;
        let output = self.allocate(checked_rgba_bytes(width, height, "3D output")?)?;
        let composite_view =
            background.map(|(buf, size)| self.unpack_to_texture(buf, [size.0, size.1], true));

        if self.obj.is_none() {
            self.obj = Some(State::new(&self.device.device, &self.device.queue));
        }

        // Preserve immutable GPU data across material edits and rigid motion.
        let identity = plan.session.identity();
        let device = &self.device.device;
        if let Some(uploaded) = self.obj.as_mut().unwrap().uploaded.as_mut()
            && uploaded.identity != *identity
            && uploaded.identity.same_geometry(identity)
        {
            if !uploaded.identity.same_instances(identity) {
                if let Some(rt) = &mut uploaded.hw_rt {
                    rt.update_instances(device, &self.device.queue, &plan.session);
                } else {
                    (uploaded.bvh_nodes, uploaded.bvh_triangles) = software_buffers(device, plan)?;
                }
                uploaded.instances = wgpu_util::buffer_init_bytes(
                    device,
                    "3D instances",
                    pod_bytes(plan.session.mesh_instances()),
                    wgpu::BufferUsages::STORAGE,
                );
            }
            if !uploaded.identity.same_materials(identity) {
                uploaded.materials = wgpu_util::buffer_init_bytes(
                    device,
                    "3D materials",
                    pod_bytes(plan.session.materials()),
                    wgpu::BufferUsages::STORAGE,
                );
            }
            uploaded.identity = identity.clone();
        }

        let need_geo = self
            .obj
            .as_ref()
            .unwrap()
            .uploaded
            .as_ref()
            .is_none_or(|u| u.identity != *plan.session.identity());
        if need_geo {
            let vertices = plan.session.compute_vertices();
            let atlas = plan.session.texture_atlas();
            if atlas.width.max(atlas.height) > device.limits().max_texture_dimension_2d {
                return Err("3D texture atlas exceeds device dimensions".into());
            }
            let mut atlas_bytes = Vec::with_capacity(atlas.pixels.len() * 4);
            for c in &atlas.pixels {
                atlas_bytes.extend_from_slice(&[c.r, c.g, c.b, c.a]);
            }
            let material_texture = self.upload_mipmapped_texture(
                "3D material atlas",
                [atlas.width, atlas.height],
                wgpu::TextureFormat::Rgba8Unorm,
                4,
                &atlas_bytes,
            );
            let device = &self.device.device;
            let queue = &self.device.queue;
            let storage = wgpu::BufferUsages::STORAGE;
            let use_hw_rt = self.obj.as_ref().unwrap().obj_compute_hw_rt.is_some();
            let vertex_usage = if use_hw_rt {
                storage | wgpu::BufferUsages::BLAS_INPUT
            } else {
                storage
            };
            let vertices_buf = wgpu_util::buffer_init_bytes(
                device,
                "3D vertices",
                pod_bytes(&vertices),
                vertex_usage,
            );
            let hw_rt = if use_hw_rt {
                ika_3d::hw_rt::build_hardware_acceleration(
                    device,
                    queue,
                    &vertices_buf,
                    &plan.session,
                )
            } else {
                None
            };
            let (bvh_nodes, bvh_triangles) = if hw_rt.is_none() {
                software_buffers(device, plan)?
            } else {
                (None, None)
            };
            self.obj.as_mut().unwrap().uploaded = Some(Uploaded {
                identity: plan.session.identity().clone(),
                vertices: vertices_buf,
                materials: wgpu_util::buffer_init_bytes(
                    device,
                    "3D materials",
                    pod_bytes(plan.session.materials()),
                    storage,
                ),
                instances: wgpu_util::buffer_init_bytes(
                    device,
                    "3D instances",
                    pod_bytes(plan.session.mesh_instances()),
                    storage,
                ),
                bvh_nodes,
                bvh_triangles,
                hw_rt,
                material_texture,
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
                let decoded = ika_3d::load_environment(env_id.path()).map_err(|e| e.to_string())?;
                let mut half_pixels = Vec::with_capacity(decoded.pixels.len() * 4);
                for p in &decoded.pixels {
                    half_pixels
                        .extend_from_slice(&p.map(|v| f16::from_f32(v).to_bits()).to_array());
                }
                let texture = self.upload_mipmapped_texture(
                    "3D environment",
                    [decoded.width, decoded.height],
                    wgpu::TextureFormat::Rgba16Float,
                    8,
                    pod_bytes(&half_pixels),
                );
                self.obj.as_mut().unwrap().environment = Some(Environment {
                    identity: env_id.clone(),
                    texture,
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
        if denoising {
            self.obj.as_mut().unwrap().ensure_denoise(
                &self.device,
                (width, height),
                float_bytes,
                denoiser_plane_bytes,
            )?;
        }
        if region_outline {
            self.obj.as_mut().unwrap().ensure_outline(
                &self.device,
                (width, height),
                float_bytes,
            )?;
        }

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
        let state = self.obj.as_ref().unwrap();
        queue.write_buffer(&state.scene_buf, 0, uniforms.as_bytes());
        queue.write_buffer(&state.size_buf, 0, out_size.as_bytes());

        let u = state.uploaded.as_ref().unwrap();
        let denoiser_raw = state
            .denoise_scratch
            .as_ref()
            .filter(|_| denoising)
            .map_or(&self.device.dummy_storage, |s| s.denoiser_buf.raw());
        let outline_guide_raw = state
            .outline_scratch
            .as_ref()
            .filter(|_| region_outline)
            .map_or(&self.device.dummy_storage, |s| s.guide.raw());
        let env_view = state
            .environment
            .as_ref()
            .filter(|e| plan.environment.as_ref() == Some(&e.identity))
            .map_or(&state.empty_texture, |e| &e.texture);
        let comp_view = composite_view.as_ref().unwrap_or(&state.empty_texture);

        let gx = width.div_ceil(shader::OBJ_COMPUTE_WORKGROUP[0]);
        let gy = height.div_ceil(shader::OBJ_COMPUTE_WORKGROUP[1]);

        let _ = self.flush_frame_encoder();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Shrimply 3D OBJ"),
        });

        // 1. Primary obj_compute (hardware wgpu_ray_query BLAS/TLAS when supported, software BVH fallback)
        let (compute_stage, obj_bg) = match (&state.obj_compute_hw_rt, &u.hw_rt) {
            (Some(hw_stage), Some(hw_rt)) => (
                hw_stage,
                wgpu_util::bind_group(
                    device,
                    "obj_compute_hw_rt",
                    &hw_stage.layout,
                    &[
                        wgpu_util::bg_buf(shader::SCENE_BINDING, &state.scene_buf),
                        wgpu_util::bg_buf(shader::OUTPUT_SIZE_BINDING, &state.size_buf),
                        wgpu_util::bg_buf(shader::VERTICES_BINDING, &u.vertices),
                        wgpu_util::bg_buf(shader::MATERIALS_BINDING, &u.materials),
                        wgpu_util::bg_buf(shader::MESH_INSTANCES_BINDING, &u.instances),
                        wgpu_util::bg_tlas(shader::SCENE_ACCELERATION_BINDING, &hw_rt.tlas),
                        wgpu_util::bg_tex(shader::MATERIAL_TEXTURE_BINDING, &u.material_texture),
                        wgpu_util::bg_sampler(
                            shader::MATERIAL_SAMPLER_BINDING,
                            &state.material_sampler,
                        ),
                        wgpu_util::bg_tex(shader::ENVIRONMENT_TEXTURE_BINDING, env_view),
                        wgpu_util::bg_sampler(
                            shader::ENVIRONMENT_SAMPLER_BINDING,
                            &state.environment_sampler,
                        ),
                        wgpu_util::bg_tex(shader::COMPOSITE_TEXTURE_BINDING, comp_view),
                        wgpu_util::bg_buf(shader::OUTPUT_PIXELS_BINDING, output.raw()),
                        wgpu_util::bg_buf(shader::OUTLINE_GUIDE_BINDING, outline_guide_raw),
                        wgpu_util::bg_buf(shader::DENOISER_BUFFERS_BINDING, denoiser_raw),
                    ],
                ),
            ),
            _ => (
                &state.obj_compute,
                wgpu_util::bind_group(
                    device,
                    "obj_compute",
                    &state.obj_compute.layout,
                    &[
                        wgpu_util::bg_buf(shader::SCENE_BINDING, &state.scene_buf),
                        wgpu_util::bg_buf(shader::OUTPUT_SIZE_BINDING, &state.size_buf),
                        wgpu_util::bg_buf(shader::VERTICES_BINDING, &u.vertices),
                        wgpu_util::bg_buf(shader::MATERIALS_BINDING, &u.materials),
                        wgpu_util::bg_buf(shader::MESH_INSTANCES_BINDING, &u.instances),
                        wgpu_util::bg_buf(
                            shader::BVH_NODES_BINDING,
                            u.bvh_nodes.as_ref().expect("software BVH nodes"),
                        ),
                        wgpu_util::bg_buf(
                            shader::BVH_TRIANGLES_BINDING,
                            u.bvh_triangles.as_ref().expect("software BVH triangles"),
                        ),
                        wgpu_util::bg_tex(shader::MATERIAL_TEXTURE_BINDING, &u.material_texture),
                        wgpu_util::bg_sampler(
                            shader::MATERIAL_SAMPLER_BINDING,
                            &state.material_sampler,
                        ),
                        wgpu_util::bg_tex(shader::ENVIRONMENT_TEXTURE_BINDING, env_view),
                        wgpu_util::bg_sampler(
                            shader::ENVIRONMENT_SAMPLER_BINDING,
                            &state.environment_sampler,
                        ),
                        wgpu_util::bg_tex(shader::COMPOSITE_TEXTURE_BINDING, comp_view),
                        wgpu_util::bg_buf(shader::OUTPUT_PIXELS_BINDING, output.raw()),
                        wgpu_util::bg_buf(shader::OUTLINE_GUIDE_BINDING, outline_guide_raw),
                        wgpu_util::bg_buf(shader::DENOISER_BUFFERS_BINDING, denoiser_raw),
                    ],
                ),
            ),
        };
        let outline_bgs = region_outline.then(|| {
            let outline = state.outline_scratch.as_ref().unwrap();
            let dist_bg = wgpu_util::bind_group(
                device,
                "obj_outline_distance",
                &state.outline_distance.layout,
                &[
                    wgpu_util::bg_buf(shader::SCENE_BINDING, &state.scene_buf),
                    wgpu_util::bg_buf(shader::OUTPUT_SIZE_BINDING, &state.size_buf),
                    wgpu_util::bg_buf(shader::OUTLINE_GUIDE_BINDING, outline.guide.raw()),
                    wgpu_util::bg_buf(shader::OUTLINE_DISTANCE_BINDING, outline.distance.raw()),
                ],
            );
            let apply_bg = wgpu_util::bind_group(
                device,
                "obj_outline_apply",
                &state.outline_apply.layout,
                &[
                    wgpu_util::bg_buf(shader::SCENE_BINDING, &state.scene_buf),
                    wgpu_util::bg_buf(shader::OUTPUT_SIZE_BINDING, &state.size_buf),
                    wgpu_util::bg_buf(shader::OUTLINE_GUIDE_BINDING, outline.guide.raw()),
                    wgpu_util::bg_buf(shader::OUTLINE_DISTANCE_BINDING, outline.distance.raw()),
                    wgpu_util::bg_buf(shader::OUTPUT_PIXELS_BINDING, output.raw()),
                    wgpu_util::bg_buf(shader::DENOISER_BUFFERS_BINDING, denoiser_raw),
                ],
            );
            (dist_bg, apply_bg)
        });
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&compute_stage.pipeline);
            pass.set_bind_group(0, &obj_bg, &[]);
            pass.dispatch_workgroups(gx, gy, 1);
            if let Some((dist_bg, apply_bg)) = &outline_bgs {
                pass.set_pipeline(&state.outline_distance.pipeline);
                pass.set_bind_group(0, dist_bg, &[]);
                pass.dispatch_workgroups(gx, gy, 1);
                pass.set_pipeline(&state.outline_apply.pipeline);
                pass.set_bind_group(0, apply_bg, &[]);
                pass.dispatch_workgroups(gx, gy, 1);
            }
        }

        // 2. Optional GPU à-trous denoiser + composite (same CommandEncoder -> 1 submit total)
        if denoising {
            let d = state.denoise_scratch.as_ref().unwrap();
            let plane_u64 = denoiser_plane_bytes as u64;
            let copy_u64 = float_bytes as u64;
            encoder.copy_buffer_to_buffer(d.denoiser_buf.raw(), 0, d.beauty.raw(), 0, copy_u64);
            encoder.copy_buffer_to_buffer(
                d.denoiser_buf.raw(),
                plane_u64,
                d.bg_buf.raw(),
                0,
                copy_u64,
            );
            encoder.copy_buffer_to_buffer(
                d.denoiser_buf.raw(),
                plane_u64 * 2,
                d.depth_normal.raw(),
                0,
                copy_u64,
            );
            self.encode_denoise_atrous(
                &mut encoder,
                &d.beauty,
                &d.filtered_beauty,
                &d.depth_normal,
                (width, height),
            )?;
            self.encode_denoise_atrous(
                &mut encoder,
                &d.bg_buf,
                &d.filtered_bg,
                &d.depth_normal,
                (width, height),
            )?;
            let comp_bg = wgpu_util::bind_group(
                device,
                "obj_denoise_composite",
                &state.denoise_composite.layout,
                &[
                    wgpu_util::bg_buf(shader::OUTPUT_SIZE_BINDING, &state.size_buf),
                    wgpu_util::bg_buf(shader::OUTPUT_PIXELS_BINDING, output.raw()),
                    wgpu_util::bg_buf(shader::DENOISED_BEAUTY_BINDING, d.filtered_beauty.raw()),
                    wgpu_util::bg_buf(shader::DENOISED_BACKGROUND_BINDING, d.filtered_bg.raw()),
                    wgpu_util::bg_entry(
                        shader::DENOISER_ALPHA_SOURCE_BINDING,
                        wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: d.denoiser_buf.raw(),
                            offset: 0,
                            size: NonZeroU64::new(copy_u64),
                        }),
                    ),
                ],
            );
            wgpu_util::dispatch_compute(
                &mut encoder,
                None,
                &state.denoise_composite.pipeline,
                &comp_bg,
                [gx, gy, 1],
            );
        }

        let submission = Submission::submit(self.device.clone(), encoder.finish());
        self.reset_uniform_cursor();
        submissions.push(submission);
        Ok(output)
    }
}
