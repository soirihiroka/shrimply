use crate::{
    Buffer, Renderer, Submission,
    device::{checked_pixel_bytes, checked_rgba_bytes, pod_bytes as bytes},
};
use shrimply_asset::AssetSnapshot;
use shrimply_render_3d_core::{
    ComputeMaterial, ComputePbr, PreparedFrame, SceneIdentity, SoftwareBvhNode, obj as shader,
};

#[repr(C)]
#[derive(Clone, Copy)]
struct SoftwareTexture {
    pixels: u64,
    width: u32,
    height: u32,
    levels: u32,
    padding: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct OutputSize {
    width: u32,
    height: u32,
    denoising: u32,
    guides: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SoftwareResources {
    scene_data: u64,
    output_size_data: OutputSize,
    positions_data: u64,
    normals_data: u64,
    tangents_data: u64,
    tex_coords_0_data: u64,
    tex_coords_1_data: u64,
    vertex_colors_data: u64,
    materials_data: u64,
    mesh_instances_data: u64,
    bvh_nodes: u64,
    bvh_triangles: u64,
    material_texture_data: SoftwareTexture,
    environment_texture_data: SoftwareTexture,
    composite_texture_data: SoftwareTexture,
    output_pixels_data: u64,
    outline_guide_data: u64,
    outline_distance_data: u64,
    denoiser_beauty_data: u64,
    denoiser_background_data: u64,
    denoiser_alpha_data: u64,
    denoiser_depth_normal_data: u64,
    denoiser_albedo_data: u64,
    denoised_texture_data: u64,
    denoised_background_texture_data: u64,
    denoised_alpha_texture_data: u64,
    transport_work_data: u64,
    sample_work_data: u64,
    accumulation_data: u64,
    wavefront_origin: [u32; 2],
    wavefront_extent: [u32; 2],
}
include!(concat!(env!("OUT_DIR"), "/software_abi.rs"));
include!(concat!(env!("OUT_DIR"), "/software_uniforms.rs"));
include!(concat!(env!("OUT_DIR"), "/software_options.rs"));
include!(concat!(env!("OUT_DIR"), "/software_scratch.rs"));

const MAX_OBJECT_SCRATCH_BYTES: usize = 64 * 1024 * 1024;

pub(crate) struct Uploaded {
    identity: SceneIdentity,
    positions: Buffer,
    normals: Buffer,
    tangents: Buffer,
    tex_coords_0: Buffer,
    tex_coords_1: Buffer,
    colors: Buffer,
    materials: Buffer,
    instances: Buffer,
    nodes: Buffer,
    triangles: Buffer,
    texture: Buffer,
    material_texture: SoftwareTexture,
}

pub(crate) struct Environment {
    identity: AssetSnapshot,
    buffer: Buffer,
    texture: SoftwareTexture,
}

impl Renderer {
    fn dispatch_obj_stage(
        &mut self,
        name: &str,
        specialization: u32,
        state_addr: u64,
        retained: Vec<Buffer>,
        extent: [usize; 3],
        submissions: &mut Vec<Submission>,
    ) -> Result<(), String> {
        let mut args = self.arguments(name)?;
        args.specialization = specialization;
        args.set_val("data", state_addr)?;
        submissions.push(unsafe { self.dispatch(args, retained, extent) }?);
        Ok(())
    }

    pub fn object(
        &mut self,
        plan: &PreparedFrame,
        background: Option<(&Buffer, (u32, u32))>,
        submissions: &mut Vec<Submission>,
    ) -> Result<Buffer, String> {
        self.upload_object(plan)?;
        let pixel_bytes = checked_rgba_bytes(plan.width, plan.height, "3D output")?;
        let float_bytes = checked_pixel_bytes(
            plan.width,
            plan.height,
            size_of::<[f32; 4]>(),
            "3D float output",
        )?;
        let output = self.allocate(pixel_bytes)?;
        let fallback = self.upload(&[0; size_of::<[f32; 4]>()])?;
        let empty_texture = SoftwareTexture {
            pixels: fallback.address(),
            width: 1,
            height: 1,
            levels: 1,
            padding: 0,
        };
        let (environment_texture, environment_buffer) =
            self.object_environment(plan, empty_texture, &fallback, submissions)?;
        let (composite_texture, composite_buffer) = if let Some((background, size)) = background {
            let (texture, buffer) = self.float_texture(size, None)?;
            let pixels = u64::from(size.0) * u64::from(size.1);
            if checked_rgba_bytes(size.0, size.1, "3D background").ok() != Some(background.len()) {
                return Err("3D background dimensions do not match its buffer".into());
            }
            let mut args = self.arguments("packed_rgba_to_float")?;
            args.set_val("input", background.address())?
                .set_val("output", buffer.address())?
                .set_val("count", pixels)?;
            submissions.push(unsafe {
                self.dispatch(
                    args,
                    vec![background.clone(), buffer.clone()],
                    [pixels as usize, 1, 1],
                )
            }?);
            self.float_mips(&buffer, size, submissions)?;
            (texture, buffer)
        } else {
            (empty_texture, fallback.clone())
        };
        let denoising = plan.params.denoising != shrimply_scene_3d::DenoisingMethod::Off
            && plan.params.shading_model == shader::ShadingModel::Pbr;
        let oidn = denoising
            && match plan.params.denoising {
                #[cfg(target_os = "linux")]
                shrimply_scene_3d::DenoisingMethod::Auto => {
                    shrimply_denoise_oidn::vulkan_supported(self.device_uuid())
                }
                #[cfg(target_os = "linux")]
                shrimply_scene_3d::DenoisingMethod::OpenImageDenoise => true,
                #[cfg(target_os = "android")]
                shrimply_scene_3d::DenoisingMethod::Auto => false,
                #[cfg(target_os = "android")]
                shrimply_scene_3d::DenoisingMethod::OpenImageDenoise => {
                    return Err(
                    "Open Image Denoise is unavailable on Android Vulkan; select Auto or À-trous"
                        .into(),
                );
                }
                shrimply_scene_3d::DenoisingMethod::Atrous
                | shrimply_scene_3d::DenoisingMethod::Off => false,
                _ => {
                    return Err(
                    "Selected denoiser is unavailable on this Vulkan device; select Auto or À-trous"
                        .into(),
                );
                }
            };
        let region_outline = plan.params.toon_outline_mode != shader::OutlineMode::Off
            && plan.params.toon_outline_method == shader::OutlineMethod::RegionBoundary;
        let guide = if region_outline {
            self.allocate(float_bytes)?
        } else {
            fallback.clone()
        };
        let distance = if region_outline {
            self.allocate(checked_pixel_bytes(
                plan.width,
                plan.height,
                size_of::<[f32; 2]>(),
                "3D outline",
            )?)?
        } else {
            fallback.clone()
        };
        let mut uniforms = plan.uniforms;
        let denoise_buffer = || {
            if denoising {
                self.buffer(float_bytes, false, oidn)
            } else {
                Ok(fallback.clone())
            }
        };
        let (beauty, denoise_background, alpha, depth_normal, filtered, filtered_background) = (
            denoise_buffer()?,
            denoise_buffer()?,
            denoise_buffer()?,
            denoise_buffer()?,
            denoise_buffer()?,
            denoise_buffer()?,
        );
        let albedo = if oidn {
            denoise_buffer()?
        } else {
            fallback.clone()
        };
        uniforms.pbr.denoising = u32::from(denoising);
        uniforms.transmission_background[1] = u32::from(background.is_some()) as f32;
        let scene = self.upload(&pack_scene_uniforms(&uniforms))?;
        let uploaded = self.object.as_ref().expect("uploaded 3D geometry");
        let data = SoftwareResources {
            scene_data: scene.address(),
            output_size_data: OutputSize {
                width: plan.width,
                height: plan.height,
                denoising: u32::from(denoising),
                guides: u32::from(oidn),
            },
            positions_data: uploaded.positions.address(),
            normals_data: uploaded.normals.address(),
            tangents_data: uploaded.tangents.address(),
            tex_coords_0_data: uploaded.tex_coords_0.address(),
            tex_coords_1_data: uploaded.tex_coords_1.address(),
            vertex_colors_data: uploaded.colors.address(),
            materials_data: uploaded.materials.address(),
            mesh_instances_data: uploaded.instances.address(),
            bvh_nodes: uploaded.nodes.address(),
            bvh_triangles: uploaded.triangles.address(),
            material_texture_data: uploaded.material_texture,
            environment_texture_data: environment_texture,
            composite_texture_data: composite_texture,
            output_pixels_data: output.address(),
            outline_guide_data: guide.address(),
            outline_distance_data: distance.address(),
            denoiser_beauty_data: beauty.address(),
            denoiser_background_data: denoise_background.address(),
            denoiser_alpha_data: alpha.address(),
            denoiser_depth_normal_data: depth_normal.address(),
            denoiser_albedo_data: albedo.address(),
            denoised_texture_data: filtered.address(),
            denoised_background_texture_data: filtered_background.address(),
            denoised_alpha_texture_data: alpha.address(),
            transport_work_data: 0,
            sample_work_data: 0,
            accumulation_data: 0,
            wavefront_origin: [0; 2],
            wavefront_extent: [0; 2],
        };
        let state = self.upload(bytes(std::slice::from_ref(&data)))?;
        let retained = vec![
            uploaded.positions.clone(),
            uploaded.normals.clone(),
            uploaded.tangents.clone(),
            uploaded.tex_coords_0.clone(),
            uploaded.tex_coords_1.clone(),
            uploaded.colors.clone(),
            uploaded.materials.clone(),
            uploaded.instances.clone(),
            uploaded.nodes.clone(),
            uploaded.triangles.clone(),
            uploaded.texture.clone(),
            scene,
            fallback,
            output.clone(),
            guide,
            distance,
            composite_buffer,
            environment_buffer,
            state.clone(),
            beauty.clone(),
            denoise_background.clone(),
            alpha,
            depth_normal.clone(),
            filtered.clone(),
            filtered_background.clone(),
            albedo.clone(),
        ];
        let transport = plan.params.path_tracing != shader::PathTracingMode::Off
            || plan.params.transmission > 0.0
            || plan
                .session
                .materials()
                .iter()
                .any(|m| m.flags[3] != 0 && m.pbr.transmission > 0.0);
        let specialization = plan.params.shading_model as u32
            | if transport { TRANSPORT } else { 0 }
            | if plan.params.grounds.is_empty() {
                0
            } else {
                GROUNDS
            }
            | if plan
                .params
                .grounds
                .iter()
                .any(|g| g.reflection > 0.0 && g.opacity > 0.0)
            {
                GROUND_REFLECTIONS
            } else {
                0
            };
        let extent = [plan.width as usize, plan.height as usize, 1];
        if self.device.word_storage {
            self.object_wavefront(plan, data, &retained, specialization, submissions)?;
        } else {
            self.dispatch_obj_stage(
                "obj_compute",
                specialization,
                state.address(),
                retained.clone(),
                extent,
                submissions,
            )?;
        }
        if region_outline {
            for name in ["obj_outline_distance_compute", "obj_outline_compute"] {
                self.dispatch_obj_stage(
                    name,
                    specialization,
                    state.address(),
                    retained.clone(),
                    extent,
                    submissions,
                )?;
            }
        }
        if denoising {
            #[cfg(target_os = "linux")]
            if oidn {
                self.denoise_oidn(
                    super::oidn::Guides {
                        colors: [
                            (&beauty, &filtered),
                            (&denoise_background, &filtered_background),
                        ],
                        albedo: &albedo,
                        depth_normal: &depth_normal,
                        size: (plan.width, plan.height),
                        quality: match plan.params.render_quality {
                            shader::RenderQuality::Interactive => {
                                shrimply_denoise_oidn::Quality::Interactive
                            }
                            shader::RenderQuality::Final => shrimply_denoise_oidn::Quality::Final,
                        },
                    },
                    submissions,
                )?;
            }
            if !oidn {
                for (input, output) in [
                    (&beauty, &filtered),
                    (&denoise_background, &filtered_background),
                ] {
                    self.denoise_atrous(
                        input,
                        output,
                        &depth_normal,
                        (plan.width, plan.height),
                        submissions,
                    )?;
                }
            }
            self.dispatch_obj_stage(
                "obj_denoise_composite_compute",
                specialization,
                state.address(),
                retained,
                extent,
                submissions,
            )?;
        }
        Ok(output)
    }

    fn object_wavefront(
        &mut self,
        plan: &PreparedFrame,
        mut data: SoftwareResources,
        retained: &[Buffer],
        options: u32,
        submissions: &mut Vec<Submission>,
    ) -> Result<(), String> {
        let budget = &plan.uniforms.sampling;
        let transport_steps = if options & TRANSPORT != 0 {
            budget.transport_bounces as u32 + 1
        } else {
            1
        };
        let bytes_per_ray = TRANSPORT_BYTES
            .checked_add(SAMPLE_BYTES)
            .and_then(|v| v.checked_add(ACCUMULATION_BYTES))
            .ok_or("object scratch size overflow")?;
        let scratch_limit =
            MAX_OBJECT_SCRATCH_BYTES.min(self.device.limits.max_storage_buffer_range as usize);
        let tile = shrimply_render_core::math::bounded_tile_extent(
            (plan.width, plan.height),
            scratch_limit / bytes_per_ray,
        )
        .ok_or("GPU cannot allocate object scratch")?;
        let rays = tile.0 as usize * tile.1 as usize;
        let transport = self.allocate(rays * TRANSPORT_BYTES)?;
        let sample = self.allocate(rays * SAMPLE_BYTES)?;
        let accumulation = self.allocate(rays * ACCUMULATION_BYTES)?;
        data.transport_work_data = transport.address();
        data.sample_work_data = sample.address();
        data.accumulation_data = accumulation.address();
        let mut resources = retained.to_vec();
        resources.extend([transport, sample, accumulation]);
        let mut cycle = vec!["obj_surface_prepare_compute"];
        if plan.params.shading_model != shader::ShadingModel::Depth {
            cycle.extend([
                "obj_surface_direct_compute",
                "obj_surface_environment_compute",
            ]);
            if plan.params.shading_model == shader::ShadingModel::Pbr && options & TRANSPORT != 0 {
                cycle.extend([
                    "obj_surface_reservoir_compute",
                    "obj_surface_visibility_compute",
                ]);
            }
            if plan.params.shading_model == shader::ShadingModel::Toon {
                cycle.push("obj_surface_toon_finish_compute");
            }
        }
        cycle.push("obj_surface_finish_compute");
        if options & TRANSPORT != 0 {
            cycle.extend([
                "obj_transport_scatter_compute",
                "obj_transport_trace_compute",
            ]);
            if options & GROUNDS != 0 {
                cycle.extend([
                    "obj_ground_prepare_compute",
                    "obj_ground_shadow_compute",
                    "obj_ground_push_compute",
                ]);
                if options & GROUND_REFLECTIONS != 0 {
                    cycle.push("obj_transport_trace_compute");
                }
            }
            cycle.extend(["obj_transport_miss_compute", "obj_transport_unwind_compute"]);
        } else {
            cycle.extend([
                "obj_transport_scatter_compute",
                "obj_transport_unwind_compute",
            ]);
        }
        let mut schedule = vec!["obj_sample_init_compute"];
        for _ in 0..budget.maximum_samples {
            schedule.push("obj_sample_begin_compute");
            for _ in 0..transport_steps {
                schedule.extend_from_slice(&cycle);
            }
            schedule.push("obj_sample_primary_finish_compute");
            if options & GROUNDS != 0 {
                schedule.extend([
                    "obj_sample_ground_begin_compute",
                    "obj_ground_shadow_compute",
                    "obj_sample_reflection_begin_compute",
                ]);
                if options & GROUND_REFLECTIONS != 0 {
                    schedule.push("obj_transport_trace_compute");
                    for _ in 0..transport_steps {
                        schedule.extend_from_slice(&cycle);
                    }
                }
                schedule.push("obj_sample_ground_finish_compute");
            }
            schedule.push("obj_sample_accumulate_compute");
        }
        schedule.push("obj_sample_finalize_compute");
        let mut names = schedule.clone();
        names.sort_unstable();
        names.dedup();
        for y in (0..plan.height).step_by(tile.1 as usize) {
            for x in (0..plan.width).step_by(tile.0 as usize) {
                data.wavefront_origin = [x, y];
                data.wavefront_extent = [tile.0.min(plan.width - x), tile.1.min(plan.height - y)];
                let state = self.upload(bytes(std::slice::from_ref(&data)))?;
                let arguments = names
                    .iter()
                    .map(|name| {
                        let mut args = self.arguments(name)?;
                        args.specialization = options;
                        args.set_val("data", state.address())?;
                        Ok(args)
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                let stages = schedule.iter().map(|name| {
                    &arguments[names.binary_search(name).expect("prepared object stage")]
                });
                let mut retained = resources.clone();
                retained.push(state);
                submissions.push(unsafe {
                    self.dispatch_batch(
                        stages,
                        retained,
                        [
                            data.wavefront_extent[0] as usize,
                            data.wavefront_extent[1] as usize,
                            1,
                        ],
                    )
                }?);
            }
        }
        Ok(())
    }

    fn upload_object(&mut self, plan: &PreparedFrame) -> Result<(), String> {
        if self
            .object
            .as_ref()
            .is_some_and(|u| &u.identity == plan.session.identity())
        {
            return Ok(());
        }
        let session = &plan.session;
        let bvh = shrimply_render_3d_core::software_bvh(session)?;
        let materials: Vec<_> = session
            .materials()
            .iter()
            .map(ComputeMaterial::from)
            .collect();
        let colors: Vec<_> = session.colors().iter().map(|c| c.to_array()).collect();
        let atlas = session.texture_atlas();
        let pixels: Vec<_> = atlas
            .pixels
            .iter()
            .map(|c| c.to_array().map(|ch| f32::from(ch) / 255.0))
            .collect();
        let (material_texture, texture) =
            self.float_texture((atlas.width, atlas.height), Some(&pixels))?;
        let mut submissions = Vec::new();
        self.float_mips(&texture, (atlas.width, atlas.height), &mut submissions)?;
        if let Some(last) = submissions.last() {
            last.wait()?;
        }
        self.object = Some(Uploaded {
            identity: session.identity().clone(),
            positions: self.upload(bytes(session.positions()))?,
            normals: self.upload(bytes(session.normals()))?,
            tangents: self.upload(bytes(session.tangents()))?,
            tex_coords_0: self.upload(bytes(session.tex_coords_0()))?,
            tex_coords_1: self.upload(bytes(session.tex_coords_1()))?,
            colors: self.upload(bytes(&colors))?,
            materials: self.upload(bytes(&materials))?,
            instances: self.upload(bytes(session.mesh_instances()))?,
            nodes: self.upload(bytes(&bvh.nodes))?,
            triangles: self.upload(bytes(&bvh.triangles))?,
            texture,
            material_texture,
        });
        Ok(())
    }

    fn object_environment(
        &mut self,
        plan: &PreparedFrame,
        empty: SoftwareTexture,
        fallback: &Buffer,
        submissions: &mut Vec<Submission>,
    ) -> Result<(SoftwareTexture, Buffer), String> {
        let Some(identity) = plan.environment.as_ref() else {
            self.object_environment = None;
            return Ok((empty, fallback.clone()));
        };
        identity.verify_current()?;
        if !self
            .object_environment
            .as_ref()
            .is_some_and(|e| &e.identity == identity)
        {
            let decoded = shrimply_render_3d_core::load_environment(identity.path())
                .map_err(|e| e.to_string())?;
            identity.verify_current()?;
            let pixels: Vec<_> = decoded.pixels.iter().map(|c| c.to_array()).collect();
            let (texture, buffer) =
                self.float_texture((decoded.width, decoded.height), Some(&pixels))?;
            self.float_mips(&buffer, (decoded.width, decoded.height), submissions)?;
            self.object_environment = Some(Environment {
                identity: identity.clone(),
                texture,
                buffer,
            });
        }
        let env = self
            .object_environment
            .as_ref()
            .expect("uploaded 3D environment");
        Ok((env.texture, env.buffer.clone()))
    }

    fn float_texture(
        &self,
        size: (u32, u32),
        pixels: Option<&[[f32; 4]]>,
    ) -> Result<(SoftwareTexture, Buffer), String> {
        let (mut width, mut height) = size;
        if width == 0 || height == 0 {
            return Err("3D texture dimensions must be nonzero".into());
        }
        let (mut count, mut levels) = (0_usize, 0);
        loop {
            count = count
                .checked_add(
                    (width as usize)
                        .checked_mul(height as usize)
                        .ok_or("3D mip size overflow")?,
                )
                .ok_or("3D texture size overflow")?;
            levels += 1;
            if width == 1 && height == 1 {
                break;
            }
            width = (width / 2).max(1);
            height = (height / 2).max(1);
        }
        let length = count
            .checked_mul(size_of::<[f32; 4]>())
            .ok_or("3D texture size overflow")?;
        let buffer = if let Some(pixels) = pixels {
            if (size.0 as usize).checked_mul(size.1 as usize) != Some(pixels.len()) {
                return Err("3D texture pixels do not match its dimensions".into());
            }
            let mut data = vec![0; length];
            data[..size_of_val(pixels)].copy_from_slice(bytes(pixels));
            self.upload(&data)?
        } else {
            self.allocate(length)?
        };
        Ok((
            SoftwareTexture {
                pixels: buffer.address(),
                width: size.0,
                height: size.1,
                levels,
                padding: 0,
            },
            buffer,
        ))
    }

    fn float_mips(
        &mut self,
        buffer: &Buffer,
        size: (u32, u32),
        submissions: &mut Vec<Submission>,
    ) -> Result<(), String> {
        let (mut width, mut height) = size;
        let mut offset = 0_usize;
        while width > 1 || height > 1 {
            let (out_w, out_h) = ((width / 2).max(1), (height / 2).max(1));
            let next = offset + width as usize * height as usize * size_of::<[f32; 4]>();
            let mut args = self.arguments("float_mip")?;
            args.set_val("input", buffer.address() + offset as u64)?
                .set_val("output", buffer.address() + next as u64)?
                .set_val("width", width)?
                .set_val("height", height)?
                .set_val("output_width", out_w)?
                .set_val("output_height", out_h)?;
            submissions.push(unsafe {
                self.dispatch(
                    args,
                    vec![buffer.clone()],
                    [out_w as usize * out_h as usize, 1, 1],
                )
            }?);
            (offset, width, height) = (next, out_w, out_h);
        }
        Ok(())
    }
}
