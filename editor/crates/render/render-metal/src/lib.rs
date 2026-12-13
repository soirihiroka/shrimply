#![cfg(target_os = "macos")]

mod video;
mod webgpu;
pub use video::{ImportedFrame, VideoToolboxFrames};

use objc2::{msg_send, rc::Retained, runtime::ProtocolObject};
use objc2_foundation::NSString;
use objc2_metal::{
    MTLBarrierScope, MTLBinding, MTLBindingType, MTLBlitCommandEncoder, MTLBuffer,
    MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue, MTLCompileOptions,
    MTLComputeCommandEncoder, MTLComputePipelineState, MTLDevice, MTLLibrary,
    MTLMathFloatingPointFunctions, MTLMathMode, MTLOrigin, MTLPipelineOption, MTLPixelFormat,
    MTLResource, MTLResourceUsage, MTLSize, MTLStorageMode, MTLTexture, MTLTextureDescriptor,
    MTLTextureUsage,
};
use shrimply_render_core::{Nv12LayerParams, Region};
use std::collections::HashMap;

const MESH_FLOW_THREAD_SIZE: [usize; 3] = [16, 16, 1];

struct Field {
    name: &'static str,
    offset: usize,
    size: usize,
}
struct KernelLayout {
    name: &'static str,
    group: [usize; 3],
    fields: &'static [Field],
    textures: &'static [&'static str],
}
struct Module {
    name: &'static str,
    source: &'static str,
    kernels: &'static [KernelLayout],
}
include!(concat!(env!("OUT_DIR"), "/kernels.rs"));

struct Kernel {
    pipeline: Retained<ProtocolObject<dyn MTLComputePipelineState>>,
    layout: &'static KernelLayout,
    binding: usize,
    argument_size: usize,
    textures: Vec<(&'static str, usize)>,
}

/// Named values are packed using Slang's Metal reflection, never CUDA argument offsets.
pub struct Arguments {
    layout: &'static KernelLayout,
    bytes: Vec<u8>,
}

impl Arguments {
    pub fn set_matrix3(
        &mut self,
        name: &str,
        matrix: shrimply_render_core::math::Mat3,
    ) -> Result<&mut Self, String> {
        // Uniform Mat3 columns use float3's 16-byte alignment on Metal. Pointer
        // pointees, including the motion buffer, use their own packed layout.
        for (axis, column) in [
            ("x_axis", matrix.x_axis),
            ("y_axis", matrix.y_axis),
            ("z_axis", matrix.z_axis),
        ] {
            self.set(
                &format!("{name}.{axis}"),
                column
                    .extend(0.0)
                    .to_array()
                    .map(f32::to_ne_bytes)
                    .as_flattened(),
            )?;
        }
        Ok(self)
    }

    pub fn set(&mut self, name: &str, bytes: &[u8]) -> Result<&mut Self, String> {
        let field = self
            .layout
            .fields
            .iter()
            .find(|field| field.name == name)
            .ok_or_else(|| format!("Unknown {} argument {name}", self.layout.name))?;
        if field.size != bytes.len() {
            return Err(format!(
                "{} argument {name} requires {} bytes, received {}",
                self.layout.name,
                field.size,
                bytes.len()
            ));
        }
        self.bytes[field.offset..field.offset + field.size].copy_from_slice(bytes);
        Ok(self)
    }
}

pub use shrimply_gpu_metal::{Buffer, Submission};

pub struct Frame {
    submission: Submission,
    output: Buffer,
}

impl Frame {
    pub fn into_parts(self) -> (Buffer, Submission) {
        (self.output, self.submission)
    }

    pub fn completed(&self) -> Result<bool, String> {
        self.submission.completed()
    }

    pub fn pixels(&self) -> Result<Option<&[u8]>, String> {
        if !self.submission.completed()? {
            return Ok(None);
        }
        // Shared storage is CPU coherent after the command reports completion.
        Ok(Some(unsafe {
            std::slice::from_raw_parts(
                self.output.metal().contents().as_ptr().cast(),
                self.output.metal().length(),
            )
        }))
    }
}

fn mtl_size([width, height, depth]: [usize; 3]) -> MTLSize {
    MTLSize {
        width,
        height,
        depth,
    }
}

fn use_buffers(
    encoder: &ProtocolObject<dyn MTLComputeCommandEncoder>,
    buffers: &[Buffer],
    usage: MTLResourceUsage,
) {
    for buffer in buffers {
        encoder.useResource_usage(ProtocolObject::from_ref(&**buffer.metal()), usage);
    }
}

pub(crate) fn checked_rgba_bytes(
    width: u32,
    height: u32,
    label: &str,
) -> Result<(usize, usize), String> {
    let count = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| format!("{label} pixel count overflow"))?;
    let bytes = count
        .checked_mul(size_of::<u32>())
        .ok_or_else(|| format!("{label} buffer size overflow"))?;
    Ok((count, bytes))
}

/// Metal resource management and dispatch for the shared Slang rendering modules.
pub struct Renderer {
    compositor: Option<webgpu::Compositor>,
    video_cache: Option<Retained<objc2_core_video::CVMetalTextureCache>>,
    context: shrimply_gpu_metal::Context,
    libraries: HashMap<&'static str, Retained<ProtocolObject<dyn MTLLibrary>>>,
    kernels: HashMap<&'static str, Kernel>,
    direct_kernels: HashMap<&'static str, Retained<ProtocolObject<dyn MTLComputePipelineState>>>,
}

impl Renderer {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            compositor: None,
            video_cache: None,
            context: shrimply_gpu_metal::Context::new()?,
            libraries: HashMap::new(),
            kernels: HashMap::new(),
            direct_kernels: HashMap::new(),
        })
    }

    pub fn device(&self) -> &Retained<ProtocolObject<dyn MTLDevice>> {
        &self.context.device
    }

    pub fn queue(&self) -> &Retained<ProtocolObject<dyn MTLCommandQueue>> {
        &self.context.queue
    }

    pub fn supports_ray_tracing(&self) -> bool {
        self.context.device.supportsRaytracing()
    }

    pub fn upload(&self, bytes: &[u8]) -> Result<Buffer, String> {
        self.context.upload(bytes)
    }

    pub fn allocate(&self, length: usize) -> Result<Buffer, String> {
        self.context.allocate(length)
    }

    /// Compile the common playback kernels on the renderer's owning worker.
    pub fn warmup(&mut self) -> Result<(), String> {
        for kernel in [
            "video_texture_to_rgba",
            "composite_normal_rgba",
            "composite_nv12_layers",
        ] {
            self.kernel(kernel)?;
        }
        Ok(())
    }

    /// Queue a GPU-only copy of a straight RGBA buffer and optionally generate mipmaps.
    /// This renderer's queue orders both operations after the frame's compute work.
    pub fn presentation_texture(
        &self,
        buffer: &Buffer,
        size: (u32, u32),
        mipmapped: bool,
    ) -> Result<(Retained<ProtocolObject<dyn MTLTexture>>, Submission), String> {
        let row_bytes = (size.0 as usize)
            .checked_mul(size_of::<u32>())
            .ok_or("Presentation row size overflow")?;
        let (_, length) = checked_rgba_bytes(size.0, size.1, "Presentation image")?;
        if size.0 == 0 || size.1 == 0 || length != buffer.metal().length() {
            return Err("Presentation dimensions do not match the composite buffer".into());
        }
        let descriptor = unsafe {
            MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                MTLPixelFormat::RGBA8Unorm,
                size.0 as usize,
                size.1 as usize,
                mipmapped,
            )
        };
        descriptor.setStorageMode(MTLStorageMode::Private);
        descriptor.setUsage(MTLTextureUsage::ShaderRead);
        let texture = self
            .context
            .device
            .newTextureWithDescriptor(&descriptor)
            .ok_or("Could not allocate the presentation texture")?;
        let command = self
            .context
            .queue
            .commandBuffer()
            .ok_or("Could not create the presentation command")?;
        let blit = command
            .blitCommandEncoder()
            .ok_or("Could not create the presentation blit encoder")?;
        // The command retains the texture and Submission retains the source
        // buffer. The texture is immutable once this submission completes.
        unsafe {
            blit.copyFromBuffer_sourceOffset_sourceBytesPerRow_sourceBytesPerImage_sourceSize_toTexture_destinationSlice_destinationLevel_destinationOrigin(
                buffer.metal(),
                0,
                row_bytes,
                length,
                mtl_size([size.0 as usize, size.1 as usize, 1]),
                &texture,
                0,
                0,
                MTLOrigin { x: 0, y: 0, z: 0 },
            );
        }
        if texture.mipmapLevelCount() > 1 {
            blit.generateMipmapsForTexture(&texture);
        }
        blit.endEncoding();
        command.commit();
        Ok((texture, Submission::new(command, vec![buffer.clone()])))
    }

    pub fn mesh_flow(
        &mut self,
        input: Buffer,
        width: u32,
        height: u32,
        grid_width: u32,
        grid_height: u32,
        offsets: &[[f32; 2]],
    ) -> Result<(Buffer, Submission), String> {
        let (_, output_bytes) = checked_rgba_bytes(width, height, "MeshFlow")?;
        let grid_count = (grid_width as usize)
            .checked_mul(grid_height as usize)
            .ok_or("MeshFlow grid size overflow")?;
        if width < 2
            || height < 2
            || grid_width < 2
            || grid_height < 2
            || offsets.len() != grid_count
            || offsets.iter().flatten().any(|value| !value.is_finite())
        {
            return Err("Invalid Metal MeshFlow field".into());
        }
        let offset_bytes: Vec<_> = offsets
            .iter()
            .flatten()
            .flat_map(|value| value.to_ne_bytes())
            .collect();
        let offsets = self.upload(&offset_bytes)?;
        let output = self.allocate(output_bytes)?;
        let uniforms = self.upload(
            [width, height, grid_width, grid_height]
                .map(u32::to_ne_bytes)
                .as_flattened(),
        )?;
        self.mesh_flow_pipeline()?;
        let command = self
            .context
            .queue
            .commandBuffer()
            .ok_or("Could not create Metal MeshFlow command")?;
        let encoder = command
            .computeCommandEncoder()
            .ok_or("Could not create Metal MeshFlow encoder")?;
        encoder.setComputePipelineState(&self.direct_kernels["mesh_flow"]);
        let resources = vec![input, offsets, output.clone(), uniforms];
        for (index, buffer) in resources.iter().enumerate() {
            unsafe { encoder.setBuffer_offset_atIndex(Some(buffer.metal()), 0, index) };
        }
        use_buffers(
            &encoder,
            &resources,
            MTLResourceUsage::Read | MTLResourceUsage::Write,
        );
        encoder.dispatchThreads_threadsPerThreadgroup(
            mtl_size([width as usize, height as usize, 1]),
            mtl_size(MESH_FLOW_THREAD_SIZE),
        );
        encoder.endEncoding();
        command.commit();
        Ok((output, Submission::new(command, resources)))
    }

    fn compile_library(
        &mut self,
        module: &Module,
        kernel_name: Option<&str>,
    ) -> Result<(), String> {
        if self.libraries.contains_key(module.name) {
            return Ok(());
        }
        let started = std::time::Instant::now();
        if let Some(kernel) = kernel_name {
            tracing::info!(
                module = module.name,
                kernel,
                "Compiling shared Slang Metal module"
            );
        }
        let options = (module.name == "tracking").then(|| {
            let options = MTLCompileOptions::new();
            options.setMathMode(MTLMathMode::Safe);
            options.setMathFloatingPointFunctions(MTLMathFloatingPointFunctions::Precise);
            options
        });
        let library = self
            .context
            .device
            .newLibraryWithSource_options_error(
                &NSString::from_str(module.source),
                options.as_deref(),
            )
            .map_err(|error| format!("Compile Metal module {}: {error}", module.name))?;
        self.libraries.insert(module.name, library);
        if kernel_name.is_some() {
            tracing::info!(
                module = module.name,
                elapsed_ms = started.elapsed().as_millis(),
                "Compiled shared Slang Metal module"
            );
        }
        Ok(())
    }

    fn mesh_flow_pipeline(&mut self) -> Result<(), String> {
        let module = MODULES
            .iter()
            .find(|module| module.name == "mesh_flow")
            .ok_or("Shared MeshFlow Metal module is missing")?;
        self.compile_library(module, None)?;
        if !self.direct_kernels.contains_key("mesh_flow") {
            let function = self.libraries[module.name]
                .newFunctionWithName(&NSString::from_str("main_0"))
                .ok_or("Shared MeshFlow Metal module has no compute entry")?;
            let pipeline = self
                .context
                .device
                .newComputePipelineStateWithFunction_error(&function)
                .map_err(|error| format!("Create Metal MeshFlow kernel: {error}"))?;
            self.direct_kernels.insert("mesh_flow", pipeline);
        }
        Ok(())
    }

    pub fn background(
        &mut self,
        uniforms: &shrimply_render_core::background_spirv::BackgroundUniforms,
    ) -> Result<(Buffer, Submission), String> {
        let (width, height) = (uniforms.common.width, uniforms.common.height);
        let (_, length) = checked_rgba_bytes(width, height, "Background image")?;
        let output = self.allocate(length)?;
        let mut arguments = self.arguments("render_background")?;
        arguments.set("output", &output.address().to_ne_bytes())?;
        shrimply_render_core::background_arguments(uniforms, |name, bytes| {
            arguments.set(name, bytes).map(|_| ())
        })?;
        // Output allocation matches the kernel bounds and is retained until completion.
        let submission = unsafe {
            self.dispatch(
                arguments,
                vec![output.clone()],
                [width as usize, height as usize, 1],
            )
        }?;
        Ok((output, submission))
    }

    fn kernel(&mut self, name: &str) -> Result<&Kernel, String> {
        if !self.kernels.contains_key(name) {
            let (module, layout) = MODULES
                .iter()
                .find_map(|module| {
                    module
                        .kernels
                        .iter()
                        .find(|kernel| kernel.name == name)
                        .map(|kernel| (module, kernel))
                })
                .ok_or_else(|| format!("Unknown shared Slang kernel {name}"))?;
            self.compile_library(module, Some(name))?;
            let function = self.libraries[module.name]
                .newFunctionWithName(&NSString::from_str(name))
                .ok_or_else(|| format!("Metal module {} has no kernel {name}", module.name))?;
            let mut reflection = None;
            let pipeline_started = std::time::Instant::now();
            tracing::info!(kernel = name, "Creating shared Slang Metal pipeline");
            let pipeline = unsafe {
                self.context
                    .device
                    .newComputePipelineStateWithFunction_options_reflection_error(
                        &function,
                        MTLPipelineOption::BindingInfo,
                        Some(&mut reflection),
                    )
            }
            .map_err(|error| format!("Create Metal kernel {name}: {error}"))?;
            tracing::info!(
                kernel = name,
                elapsed_ms = pipeline_started.elapsed().as_millis(),
                "Created shared Slang Metal pipeline"
            );
            let bindings = reflection
                .ok_or("Metal omitted pipeline reflection")?
                .bindings();
            // Slang reports entry-local texture slots. Its Metal code generator
            // can renumber slots across the linked module, so match the declared
            // resources by name and use the compiled Metal pipeline's indices.
            let textures = bindings
                .iter()
                .filter(|binding| binding.r#type() == MTLBindingType::Texture)
                .map(|binding| {
                    let name_in_metal = binding.name().to_string();
                    let symbol = name_in_metal
                        .strip_prefix("entryPointParams_")
                        .unwrap_or(&name_in_metal);
                    let texture = layout
                        .textures
                        .iter()
                        .copied()
                        .find(|texture| {
                            symbol == *texture
                                || symbol
                                    .strip_prefix(*texture)
                                    .and_then(|tail| tail.strip_prefix('_'))
                                    .is_some_and(|suffix| {
                                        !suffix.is_empty()
                                            && suffix.bytes().all(|byte| byte.is_ascii_digit())
                                    })
                        })
                        .ok_or_else(|| {
                            format!(
                                "Metal texture {name_in_metal} in {name} is absent from Slang reflection"
                            )
                        })?;
                    Ok::<_, String>((texture, binding.index()))
                })
                .collect::<Result<Vec<_>, _>>()?;
            if textures.len() != layout.textures.len() {
                return Err(format!(
                    "Slang and Metal disagree about the texture count for {name}"
                ));
            }
            let buffers: Vec<_> = bindings
                .iter()
                .filter(|binding| binding.r#type() == MTLBindingType::Buffer)
                .collect();
            if buffers.len() != 1 {
                return Err(format!(
                    "Metal kernel {name} requires one reflected argument buffer"
                ));
            }
            let binding = &buffers[0];
            // MTLBindingType::Buffer guarantees the MTLBufferBinding protocol.
            let argument_size: usize = unsafe { msg_send![&**binding, bufferDataSize] };
            if layout
                .fields
                .iter()
                .any(|field| field.offset + field.size > argument_size)
            {
                return Err(format!(
                    "Slang and Metal disagree about {name} argument size"
                ));
            }
            self.kernels.insert(
                layout.name,
                Kernel {
                    pipeline,
                    layout,
                    binding: binding.index(),
                    argument_size,
                    textures,
                },
            );
        }
        Ok(self.kernels.get(name).expect("inserted Metal kernel"))
    }

    pub fn arguments(&mut self, name: &str) -> Result<Arguments, String> {
        let kernel = self.kernel(name)?;
        Ok(Arguments {
            layout: kernel.layout,
            bytes: vec![0; kernel.argument_size],
        })
    }

    /// # Safety
    /// Every GPU pointer in `arguments` must refer to a retained entry in
    /// `resources`, with enough initialized storage for the kernel's accesses.
    pub unsafe fn dispatch(
        &mut self,
        arguments: Arguments,
        resources: Vec<Buffer>,
        extent: [usize; 3],
    ) -> Result<Submission, String> {
        unsafe { self.dispatch_with_textures(arguments, resources, extent, &[]) }
    }

    /// Encode dependent compute stages into a single Metal command buffer.
    ///
    /// # Safety
    /// Every GPU address in `stages` must reference a retained buffer in `resources`.
    pub unsafe fn dispatch_batch<'a>(
        &mut self,
        stages: impl IntoIterator<Item = &'a Arguments>,
        resources: Vec<Buffer>,
        extent: [usize; 3],
    ) -> Result<Submission, String> {
        unsafe {
            self.dispatch_batch_extents(stages.into_iter().map(|stage| (stage, extent)), resources)
        }
    }

    /// Encode dependent compute stages with independent dimensions.
    /// # Safety
    /// Every GPU address in the stages must reference a retained buffer in `resources`.
    pub unsafe fn dispatch_batch_extents<'a>(
        &mut self,
        stages: impl IntoIterator<Item = (&'a Arguments, [usize; 3])>,
        resources: Vec<Buffer>,
    ) -> Result<Submission, String> {
        unsafe { self.dispatch_stages(stages, resources, &[]) }
    }

    unsafe fn dispatch_with_textures(
        &mut self,
        arguments: Arguments,
        resources: Vec<Buffer>,
        extent: [usize; 3],
        textures: &[(&str, &ProtocolObject<dyn MTLTexture>)],
    ) -> Result<Submission, String> {
        unsafe { self.dispatch_stages([(&arguments, extent)], resources, textures) }
    }

    unsafe fn dispatch_stages<'a>(
        &mut self,
        stages: impl IntoIterator<Item = (&'a Arguments, [usize; 3])>,
        mut resources: Vec<Buffer>,
        textures: &[(&str, &ProtocolObject<dyn MTLTexture>)],
    ) -> Result<Submission, String> {
        // Prepare all argument buffers, pipelines, and texture indices before opening
        // the encoder so an early `?` can never drop an unended MTLComputeCommandEncoder.
        let stages = stages.into_iter();
        let mut prepared = Vec::with_capacity(stages.size_hint().0);
        for (stage, extent) in stages {
            if extent.contains(&0) {
                return Err("Metal dispatch dimensions must be nonzero".into());
            }
            let argument_buffer = self.upload(&stage.bytes)?;
            let kernel = self.kernel(stage.layout.name)?;
            let texture_bindings = textures
                .iter()
                .map(|(name, texture)| {
                    kernel
                        .textures
                        .iter()
                        .find(|(field, _)| field == name)
                        .map(|(_, index)| (*index, *texture))
                        .ok_or_else(|| format!("Metal shader has no {name} texture binding"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            prepared.push((
                argument_buffer,
                kernel.pipeline.clone(),
                kernel.binding,
                kernel.layout.group,
                extent,
                texture_bindings,
            ));
        }
        if prepared.is_empty() {
            return Err("Metal compute batch is empty".into());
        }
        let command = self
            .context
            .queue
            .commandBuffer()
            .ok_or("Could not create Metal compute command")?;
        let encoder = command
            .computeCommandEncoder()
            .ok_or("Could not create Metal compute encoder")?;
        use_buffers(
            &encoder,
            &resources,
            MTLResourceUsage::Read | MTLResourceUsage::Write,
        );
        for (index, (argument_buffer, pipeline, binding, group, extent, texture_bindings)) in
            prepared.into_iter().enumerate()
        {
            if index > 0 {
                // Bindless GPU addresses via useResource_usage are not hazard-tracked
                // between dispatches by a serial Metal compute encoder.
                encoder.memoryBarrierWithScope(MTLBarrierScope::Buffers);
            }
            encoder.setComputePipelineState(&pipeline);
            unsafe {
                encoder.setBuffer_offset_atIndex(Some(argument_buffer.metal()), 0, binding);
                for (slot, texture) in texture_bindings {
                    encoder.setTexture_atIndex(Some(texture), slot);
                }
            }
            encoder.useResource_usage(
                ProtocolObject::from_ref(&**argument_buffer.metal()),
                MTLResourceUsage::Read,
            );
            encoder.dispatchThreads_threadsPerThreadgroup(mtl_size(extent), mtl_size(group));
            resources.push(argument_buffer);
        }
        encoder.endEncoding();
        command.commit();
        Ok(Submission::new(command, resources))
    }

    /// Pixel operations are performed by Ika’s preview Slang kernels.
    /// Parameters use the shared device-buffer ABI; this method only installs GPU addresses.
    pub fn composite(
        &mut self,
        layers: &[(Nv12LayerParams, &[u8])],
        width: u32,
        height: u32,
        background: u32,
    ) -> Result<Frame, String> {
        let layers = layers
            .iter()
            .map(|(parameters, pixels)| self.upload(pixels).map(|buffer| (*parameters, buffer)))
            .collect::<Result<Vec<_>, _>>()?;
        self.composite_buffers(&layers, width, height, background)
    }

    /// Dispatch with resident source buffers, preserving cached decoded frames during scrubbing.
    pub fn composite_buffers(
        &mut self,
        layers: &[(Nv12LayerParams, Buffer)],
        width: u32,
        height: u32,
        background: u32,
    ) -> Result<Frame, String> {
        if let Some(frame) = self.composite_aligned(layers, [width, height], background)? {
            return Ok(frame);
        }
        self.composite_buffers_with_transforms(layers, width, height, background, &[])
    }

    pub fn composite_buffers_with_transforms(
        &mut self,
        layers: &[(Nv12LayerParams, Buffer)],
        width: u32,
        height: u32,
        background: u32,
        transforms: &[shrimply_render_core::math::Mat3],
    ) -> Result<Frame, String> {
        self.composite_region_with_transforms(
            layers,
            Region::full([width, height]),
            background,
            transforms,
        )
    }

    pub fn composite_region(
        &mut self,
        layers: &[(Nv12LayerParams, Buffer)],
        region: Region,
        background: u32,
    ) -> Result<Frame, String> {
        if !region.fits([u32::MAX; 2]) {
            return Err("Invalid RGBA composition region".into());
        }
        self.composite_region_with_transforms(layers, region, background, &[])
    }

    unsafe fn upload_pod_slice<T>(
        &self,
        slice: &[T],
        resources: &mut Vec<Buffer>,
    ) -> Result<u64, String> {
        if slice.is_empty() {
            return Ok(0);
        }
        let bytes = unsafe {
            std::slice::from_raw_parts(slice.as_ptr().cast(), std::mem::size_of_val(slice))
        };
        let buffer = self.upload(bytes)?;
        let address = buffer.address();
        resources.push(buffer);
        Ok(address)
    }

    fn composite_region_with_transforms(
        &mut self,
        layers: &[(Nv12LayerParams, Buffer)],
        region: Region,
        background: u32,
        transforms: &[shrimply_render_core::math::Mat3],
    ) -> Result<Frame, String> {
        let [width, height] = region.size;
        u32::try_from(transforms.len())
            .map_err(|_| "Motion transform count exceeds the shared ABI")?;
        if transforms.iter().any(|transform| !transform.is_finite()) {
            return Err("Motion transforms must be finite".into());
        }
        let (count, output_bytes) = checked_rgba_bytes(width, height, "Canvas")?;
        u32::try_from(count).map_err(|_| "Canvas exceeds the shared kernels' pixel index range")?;
        let output = self.allocate(output_bytes)?;
        let mut resources = vec![output.clone()];
        let mut parameters = Vec::with_capacity(layers.len());
        for (params, buffer) in layers {
            if params.opacity.clamp(0.0, 1.0) <= 0.0
                || (params.motion_sample_count > 0 && params.motion_transform_count == 0)
            {
                continue;
            }
            // Reject only when sampling is actually used. Earlier ordered
            // modifiers can replace it, and scrubbing uses the shared fallback.
            if matches!(
                params.sample_method,
                shrimply_render_core::VideoSampleMethod::Anime4k
                    | shrimply_render_core::VideoSampleMethod::Anime4kSrgan
            ) {
                return Err("Anime4K sampling is not yet connected to Metal".into());
            }
            let row_bytes = (params.source_width as usize)
                .checked_mul(size_of::<u32>())
                .ok_or("Source row size overflow")?;
            let required = params
                .rgba_pitch
                .checked_mul(params.source_height as usize)
                .ok_or("Source buffer size overflow")?;
            if params.kind != shrimply_render_core::LayerKind::Rgba
                || params.source_width == 0
                || params.source_height == 0
                || params.rgba_pitch < row_bytes
                || params.rgba_pitch % size_of::<u32>() != 0
                || required > buffer.metal().length()
                || params.motion_transform_count > params.motion_sample_count
                || params
                    .motion_transform_offset
                    .checked_add(params.motion_transform_count)
                    .is_none_or(|end| end as usize > transforms.len())
            {
                return Err("Invalid RGBA layer buffer for Metal composition".into());
            }
            let mut params = *params;
            params.rgba = buffer.address() as usize as *const u32;
            params.y_plane = std::ptr::null();
            params.uv_plane = std::ptr::null();
            params.canvas_width = width;
            parameters.push(params);
            resources.push(buffer.clone());
        }
        // The shared ABI generator emits explicit padding, initialized by the caller.
        let layers_address = unsafe { self.upload_pod_slice(&parameters, &mut resources) }?;
        let normal = !parameters.is_empty()
            && parameters
                .iter()
                .all(shrimply_render_core::normal_rgba_layer);
        if !normal && region.origin != [0; 2] {
            return Err("Offset composition requires normal RGBA sampling".into());
        }
        // Slang's pointer-pointee Mat3 is three packed_float3 columns on Metal,
        // matching the 36-byte column-major host representation.
        let transforms_address = if normal {
            0
        } else {
            unsafe { self.upload_pod_slice(transforms, &mut resources) }?
        };
        let mut arguments = self.arguments(if normal {
            "composite_normal_rgba"
        } else {
            "composite_nv12_layers"
        })?;
        arguments
            .set("layers", &layers_address.to_ne_bytes())?
            .set("layer_count", &(parameters.len() as u64).to_ne_bytes())?
            .set("output", &output.address().to_ne_bytes())?
            .set("background", &background.to_ne_bytes())?;
        let extent = if normal {
            arguments
                .set("width", &width.to_ne_bytes())?
                .set("height", &height.to_ne_bytes())?
                .set("origin_x", &region.origin[0].to_ne_bytes())?
                .set("origin_y", &region.origin[1].to_ne_bytes())?;
            [width as usize, height as usize, 1]
        } else {
            arguments
                .set("transforms", &transforms_address.to_ne_bytes())?
                .set("transform_count", &(transforms.len() as u64).to_ne_bytes())?
                .set("output_count", &(count as u64).to_ne_bytes())?;
            [count, 1, 1]
        };
        // All indirect addresses refer to the validated buffers retained above.
        let submission = unsafe { self.dispatch(arguments, resources, extent)? };
        Ok(Frame { submission, output })
    }
}
