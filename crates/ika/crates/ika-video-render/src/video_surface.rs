use crate::{Buffer, Renderer, Submission, device::Device};
use ash::{vk, vk::Handle};
use ffmpeg_next::{self as ffmpeg, format::Pixel, sys};
use shrimply_visual_frame::VideoFrame;
use std::{ptr, rc::Rc, sync::Arc};

struct FrameLock {
    context: *mut sys::AVHWFramesContext,
    frame: *mut sys::AVVkFrame,
    unlock: Option<unsafe extern "C" fn(*mut sys::AVHWFramesContext, *mut sys::AVVkFrame)>,
}

impl Drop for FrameLock {
    fn drop(&mut self) {
        if let Some(unlock) = self.unlock {
            unsafe {
                unlock(self.context, self.frame);
            }
        }
    }
}

pub fn decoder_backend(
    parameters: Option<&ffmpeg::codec::Parameters>,
) -> Result<ika_video::DecoderBackend, String> {
    let device = Device::get()?;
    if let Some(nvdec) = &device.nvdec {
        return Ok(nvdec.clone());
    }
    if !device.va.is_null() {
        let retained = unsafe { ika_video::HardwareDevice::retain(device.va) }?;
        return Ok(ika_video::DecoderBackend::Hardware(retained));
    }
    let operation = match parameters.map(ffmpeg::codec::Parameters::id) {
        Some(ffmpeg::codec::Id::H264) => vk::VideoCodecOperationFlagsKHR::DECODE_H264,
        Some(ffmpeg::codec::Id::HEVC) => vk::VideoCodecOperationFlagsKHR::DECODE_H265,
        Some(ffmpeg::codec::Id::AV1) => vk::VideoCodecOperationFlagsKHR::DECODE_AV1,
        _ => return Ok(ika_video::DecoderBackend::Software),
    };
    let device_context = unsafe { &*(*device.vulkan).data.cast::<sys::AVHWDeviceContext>() };
    let vulkan = unsafe { &*device_context.hwctx.cast::<sys::AVVulkanDeviceContext>() };
    if vulkan.qf[..vulkan.nb_qf as usize].iter().any(|queue| {
        queue.num > 0
            && vk::QueueFlags::from_raw(queue.flags).contains(vk::QueueFlags::VIDEO_DECODE_KHR)
            && operation.as_raw() & queue.video_caps as u32 != 0
    }) {
        let retained = unsafe { ika_video::HardwareDevice::retain(device.vulkan) }?;
        Ok(ika_video::DecoderBackend::Hardware(retained))
    } else {
        Ok(ika_video::DecoderBackend::Software)
    }
}

#[derive(Clone, Copy)]
struct Layout {
    format: Pixel,
    width: usize,
    height: usize,
    component_bytes: usize,
    pitch: usize,
    uv_pitch: usize,
    y_bytes: usize,
    y_size: usize,
    uv_size: usize,
    length: usize,
    plane_count: usize,
}

impl Layout {
    fn with_packed_frame(
        self,
        bytes: &mut [u8],
        copy: impl FnOnce(&mut ffmpeg::frame::Video) -> i32,
    ) -> Result<(), String> {
        let mut frame = ffmpeg::frame::Video::empty();
        frame.set_format(self.format);
        frame.set_width(self.width as u32);
        frame.set_height(self.height as u32);
        let (luma, chroma) = bytes.split_at_mut(self.y_size);
        let raw = unsafe { &mut *frame.as_mut_ptr() };
        raw.data[0] = luma.as_mut_ptr();
        raw.linesize[0] = i32::try_from(self.pitch).map_err(|_| "Video pitch is too large")?;
        if self.plane_count == 2 {
            raw.data[1] = chroma.as_mut_ptr();
            raw.linesize[1] =
                i32::try_from(self.uv_pitch).map_err(|_| "Video pitch is too large")?;
        }
        // The frame only borrows the packed planes for the synchronous FFmpeg call.
        let status = copy(&mut frame);
        if status < 0 {
            return Err(ffmpeg::Error::from(status).to_string());
        }
        Ok(())
    }
}

fn frame_layout(source: &ffmpeg::frame::Video) -> Result<Layout, String> {
    let raw = unsafe { &*source.as_ptr() };
    if raw.hw_frames_ctx.is_null() {
        return Err("Video source is not a hardware surface".into());
    }
    if raw.width <= 0 || raw.height <= 0 {
        return Err("hardware video surface dimensions must be positive".into());
    }
    let context = unsafe { &*(*raw.hw_frames_ctx).data.cast::<sys::AVHWFramesContext>() };
    let (component_bytes, packed) = match context.sw_format {
        sys::AVPixelFormat::AV_PIX_FMT_NV12 => (1, false),
        sys::AVPixelFormat::AV_PIX_FMT_P010LE => (2, false),
        sys::AVPixelFormat::AV_PIX_FMT_RGBA64LE => (2, true),
        format => return Err(format!("Unsupported hardware video surface {format:?}")),
    };
    let width = raw.width as usize;
    let height = raw.height as usize;
    let pitch = width
        .checked_mul(component_bytes * if packed { 4 } else { 1 })
        .ok_or("Video pitch overflow")?;
    let y_bytes = pitch
        .checked_mul(height)
        .ok_or("Video plane size overflow")?;
    let y_size = y_bytes.next_multiple_of(size_of::<u32>());
    let uv_pitch = if packed {
        0
    } else {
        width.div_ceil(2) * 2 * component_bytes
    };
    let uv_size = uv_pitch
        .checked_mul(height.div_ceil(2))
        .ok_or("Video chroma size overflow")?;
    let length = y_size
        .checked_add(uv_size)
        .ok_or("Video frame size overflow")?;
    Ok(Layout {
        format: context.sw_format.into(),
        width,
        height,
        component_bytes,
        pitch,
        uv_pitch,
        y_bytes,
        y_size,
        uv_size,
        length,
        plane_count: if packed { 1 } else { 2 },
    })
}

pub(super) struct FramesContext(*mut sys::AVBufferRef);

#[derive(PartialEq, Eq)]
pub(super) enum VideoContextKey {
    DrmPrime {
        source: usize,
        flags: i32,
    },
    Cuda {
        format: sys::AVPixelFormat,
        width: i32,
        height: i32,
    },
}

impl Drop for FramesContext {
    fn drop(&mut self) {
        unsafe {
            sys::av_buffer_unref(&mut self.0);
        }
    }
}

pub(super) struct MappedVideo {
    frame: ffmpeg::frame::Video,
    // Must follow frame: unmap before releasing the owning context.
    context: Option<Rc<FramesContext>>,
}

unsafe extern "C" fn release_borrowed_context(_: *mut std::ffi::c_void, _: *mut u8) {}

impl Renderer {
    fn map_video(
        &mut self,
        source: &ffmpeg::frame::Video,
        flags: i32,
    ) -> Result<MappedVideo, String> {
        let source_context = unsafe { (*source.as_ptr()).hw_frames_ctx };
        let source_data = unsafe { (*source_context).data };
        let source_frames = unsafe { &*source_data.cast::<sys::AVHWFramesContext>() };
        let cuda = source.format() == ffmpeg::format::Pixel::CUDA;
        let key = if cuda {
            VideoContextKey::Cuda {
                format: source_frames.sw_format,
                width: source_frames.width,
                height: source_frames.height,
            }
        } else {
            VideoContextKey::DrmPrime {
                source: source_data as usize,
                flags,
            }
        };
        let context = if let Some(index) = self
            .video_contexts
            .iter()
            .position(|(candidate, _)| *candidate == key)
        {
            self.video_contexts
                .remove(index)
                .expect("cached video context")
                .1
        } else if cuda {
            // CUDA transfers need a regular Vulkan pool. A derived pool would
            // allocate in CUDA and try to map the result as a DRM frame.
            let target = unsafe { sys::av_hwframe_ctx_alloc(self.device.vulkan) };
            if target.is_null() {
                return Err("Allocate Vulkan video pool".into());
            }
            let context = FramesContext(target);
            let frames = unsafe { &mut *(*target).data.cast::<sys::AVHWFramesContext>() };
            frames.format = sys::AVPixelFormat::AV_PIX_FMT_VULKAN;
            frames.sw_format = source_frames.sw_format;
            frames.width = source_frames.width;
            frames.height = source_frames.height;
            let status = unsafe { sys::av_hwframe_ctx_init(target) };
            if status < 0 {
                return Err(format!(
                    "Initialize Vulkan video pool: {}",
                    ffmpeg::Error::from(status)
                ));
            }
            Rc::new(context)
        } else {
            let mut derived = ptr::null_mut();
            let result = unsafe {
                sys::av_hwframe_ctx_create_derived(
                    &mut derived,
                    sys::AVPixelFormat::AV_PIX_FMT_VULKAN,
                    self.device.vulkan,
                    source_context,
                    flags,
                )
            };
            if result < 0 {
                return Err(format!(
                    "Derive Vulkan video surfaces: {}",
                    ffmpeg::Error::from(result)
                ));
            }
            Rc::new(FramesContext(derived))
        };
        self.video_contexts.push_back((key, context.clone()));
        while self.video_contexts.len() > self.video_context_limit {
            self.video_contexts.pop_front();
        }
        if cuda {
            let mut frame = ffmpeg::frame::Video::empty();
            // The CUDA hardware context and Vulkan device share the same adapter.
            // FFmpeg imports the output planes into CUDA and copies them device to device.
            let status = unsafe { sys::av_hwframe_get_buffer(context.0, frame.as_mut_ptr(), 0) };
            if status < 0 {
                return Err(format!(
                    "Acquire Vulkan video planes: {}",
                    ffmpeg::Error::from(status)
                ));
            }
            frame.set_width(source.width());
            frame.set_height(source.height());
            if flags & sys::AV_HWFRAME_MAP_WRITE as i32 == 0 {
                let status = unsafe {
                    sys::av_hwframe_transfer_data(frame.as_mut_ptr(), source.as_ptr(), 0)
                };
                if status < 0 {
                    return Err(format!(
                        "Copy NVDEC planes to Vulkan: {}",
                        ffmpeg::Error::from(status)
                    ));
                }
            }
            return Ok(MappedVideo {
                frame,
                context: Some(context),
            });
        }
        // FFmpeg's execution pool retains mapped buffers until its next use. An owning
        // context reference in those buffers would form a cycle. This borrowed handle
        // identifies the native context; MappedVideo separately retains its real owner.
        let borrowed = unsafe {
            sys::av_buffer_create(
                (*context.0).data,
                (*context.0).size,
                Some(release_borrowed_context),
                ptr::null_mut(),
                0,
            )
        };
        if borrowed.is_null() {
            return Err("Retain Vulkan mapping context".into());
        }
        let mut mapped = ffmpeg::frame::Video::empty();
        unsafe {
            (*mapped.as_mut_ptr()).format = sys::AVPixelFormat::AV_PIX_FMT_VULKAN as i32;
            (*mapped.as_mut_ptr()).hw_frames_ctx = borrowed;
        }
        // Export explicitly to DRM PRIME first. With MAP_DIRECT, FFmpeg's
        // VA-API mapper rejects a Vulkan destination before trying its mapper.
        let mut drm = ffmpeg::frame::Video::empty();
        unsafe {
            (*drm.as_mut_ptr()).format = sys::AVPixelFormat::AV_PIX_FMT_DRM_PRIME as i32;
        }
        let result = unsafe { sys::av_hwframe_map(drm.as_mut_ptr(), source.as_ptr(), flags) };
        if result < 0 {
            return Err(format!(
                "Export VA-API video as DMA-BUF: {}",
                ffmpeg::Error::from(result)
            ));
        }
        let result = unsafe { sys::av_hwframe_map(mapped.as_mut_ptr(), drm.as_ptr(), flags) };
        if result < 0 {
            return Err(format!(
                "Import VA-API DMA-BUF into Vulkan: {}",
                ffmpeg::Error::from(result)
            ));
        }
        Ok(MappedVideo {
            frame: mapped,
            context: Some(context),
        })
    }

    fn map_video_for_transfer(
        &mut self,
        source: &ffmpeg::frame::Video,
        write: bool,
    ) -> Result<Option<MappedVideo>, String> {
        if source.format() == Pixel::VULKAN {
            let frames = unsafe {
                &*(*(*source.as_ptr()).hw_frames_ctx)
                    .data
                    .cast::<sys::AVHWFramesContext>()
            };
            let device = unsafe {
                &*(*frames.device_ctx)
                    .hwctx
                    .cast::<sys::AVVulkanDeviceContext>()
            };
            if device.act_dev as u64 != self.device.raw.handle().as_raw() {
                return Err("Vulkan Video frame belongs to a different device".into());
            }
            let mut frame = ffmpeg::frame::Video::empty();
            let status = unsafe { sys::av_frame_ref(frame.as_mut_ptr(), source.as_ptr()) };
            if status < 0 {
                return Err(format!(
                    "Retain Vulkan Video frame: {}",
                    ffmpeg::Error::from(status)
                ));
            }
            return Ok(Some(MappedVideo {
                frame,
                context: None,
            }));
        }
        let flags = sys::AV_HWFRAME_MAP_DIRECT as i32
            | if write {
                sys::AV_HWFRAME_MAP_WRITE as i32
            } else {
                sys::AV_HWFRAME_MAP_READ as i32
            };
        match self.map_video(source, flags) {
            Ok(mapped) => Ok(Some(mapped)),
            Err(error) if source.format() == Pixel::VAAPI => {
                tracing::debug!(%error, write, "Transferring VA-API video through system memory");
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    fn transfer_video(
        &mut self,
        mut mapped: MappedVideo,
        planes: Buffer,
        layout: Layout,
        write: bool,
    ) -> Result<Submission, String> {
        let Layout {
            width,
            height,
            y_size,
            plane_count,
            ..
        } = layout;
        let image_layout = if write {
            vk::ImageLayout::TRANSFER_DST_OPTIMAL
        } else {
            vk::ImageLayout::TRANSFER_SRC_OPTIMAL
        };
        let access = if write {
            vk::AccessFlags2::TRANSFER_WRITE
        } else {
            vk::AccessFlags2::TRANSFER_READ
        };
        let native = unsafe { (*mapped.frame.as_mut_ptr()).data[0].cast::<sys::AVVkFrame>() };
        if native.is_null() {
            return Err("Missing native Vulkan Video frame".into());
        }
        let frames = unsafe { (*mapped.frame.as_ptr()).hw_frames_ctx };
        let frames = unsafe { (*frames).data.cast::<sys::AVHWFramesContext>() };
        let vulkan_frames = unsafe { &*(*frames).hwctx.cast::<sys::AVVulkanFramesContext>() };
        if let Some(lock) = vulkan_frames.lock_frame {
            unsafe {
                lock(frames, native);
            }
        }
        let lock = FrameLock {
            context: frames,
            frame: native,
            unlock: vulkan_frames.unlock_frame,
        };
        let native = unsafe { &mut *native };
        let mut waits = Vec::new();
        let mut signals = Vec::new();
        let image_count = native.img.iter().take_while(|image| **image != 0).count();
        if image_count == 0 || image_count > plane_count {
            return Err(format!(
                "Expected up to {plane_count} Vulkan video images, received {image_count}"
            ));
        }
        let mut barriers = Vec::new();
        let native_decode = mapped.context.is_none();
        for index in 0..image_count {
            let (producer_stage, producer_access) = if native_decode {
                if ![vk::QUEUE_FAMILY_IGNORED, self.device.family]
                    .contains(&native.queue_family[index])
                {
                    return Err("Vulkan Video frame is owned by a different queue family".into());
                }
                if native.sem[index] == 0 {
                    return Err("Vulkan Video frame has no producer semaphore".into());
                }
                // The timeline wait makes decoder writes visible to this queue.
                // Video-decode access masks are not valid on every compositor queue.
                (vk::PipelineStageFlags2::NONE, vk::AccessFlags2::NONE)
            } else {
                (
                    vk::PipelineStageFlags2::ALL_COMMANDS,
                    vk::AccessFlags2::from_raw(native.access[index] as _),
                )
            };
            barriers.push(
                vk::ImageMemoryBarrier2::default()
                    .src_stage_mask(producer_stage)
                    .dst_stage_mask(vk::PipelineStageFlags2::TRANSFER)
                    .src_access_mask(producer_access)
                    .dst_access_mask(access)
                    .old_layout(vk::ImageLayout::from_raw(native.layout[index]))
                    .new_layout(image_layout)
                    .src_queue_family_index(native.queue_family[index])
                    .dst_queue_family_index(
                        if native.queue_family[index] == vk::QUEUE_FAMILY_IGNORED {
                            vk::QUEUE_FAMILY_IGNORED
                        } else {
                            self.device.family
                        },
                    )
                    .image(vk::Image::from_raw(native.img[index] as _))
                    .subresource_range(
                        vk::ImageSubresourceRange::default()
                            .aspect_mask(vk::ImageAspectFlags::COLOR)
                            .level_count(1)
                            .layer_count(1),
                    ),
            );
            if native.sem[index] != 0 {
                let semaphore = vk::Semaphore::from_raw(native.sem[index] as _);
                waits.push((semaphore, native.sem_value[index]));
                signals.push((
                    semaphore,
                    native.sem_value[index]
                        .checked_add(1)
                        .expect("Vulkan video semaphore overflow"),
                ));
            }
        }
        let command = self.command()?;
        unsafe {
            self.device.raw.cmd_pipeline_barrier2(
                command,
                &vk::DependencyInfo::default()
                    .image_memory_barriers(&barriers)
                    .memory_barriers(&[vk::MemoryBarrier2::default()
                        .src_stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)
                        .dst_stage_mask(vk::PipelineStageFlags2::TRANSFER)
                        .src_access_mask(vk::AccessFlags2::MEMORY_WRITE)
                        .dst_access_mask(
                            vk::AccessFlags2::TRANSFER_READ | vk::AccessFlags2::TRANSFER_WRITE,
                        )]),
            );
        }
        for plane in 0..plane_count {
            let index = if image_count == 1 { 0 } else { plane };
            let aspect = if image_count == 1 && plane_count == 2 {
                if plane == 0 {
                    vk::ImageAspectFlags::PLANE_0
                } else {
                    vk::ImageAspectFlags::PLANE_1
                }
            } else {
                vk::ImageAspectFlags::COLOR
            };
            let copy = vk::BufferImageCopy::default()
                .buffer_offset(if plane == 0 { 0 } else { y_size as u64 })
                .image_subresource(
                    vk::ImageSubresourceLayers::default()
                        .aspect_mask(aspect)
                        .layer_count(1),
                )
                .image_extent(vk::Extent3D {
                    width: if plane == 0 { width } else { width.div_ceil(2) } as u32,
                    height: if plane == 0 {
                        height
                    } else {
                        height.div_ceil(2)
                    } as u32,
                    depth: 1,
                });
            unsafe {
                let image = vk::Image::from_raw(native.img[index] as _);
                if write {
                    self.device.raw.cmd_copy_buffer_to_image(
                        command,
                        planes.raw(),
                        image,
                        image_layout,
                        &[copy],
                    );
                } else {
                    self.device.raw.cmd_copy_image_to_buffer(
                        command,
                        image,
                        image_layout,
                        planes.raw(),
                        &[copy],
                    );
                }
            }
        }
        let releases = (0..image_count)
            .map(|index| {
                let ignored = native.queue_family[index] == vk::QUEUE_FAMILY_IGNORED;
                vk::ImageMemoryBarrier2::default()
                    .src_stage_mask(vk::PipelineStageFlags2::TRANSFER)
                    .dst_stage_mask(vk::PipelineStageFlags2::NONE)
                    .src_access_mask(access)
                    .old_layout(image_layout)
                    .new_layout(vk::ImageLayout::GENERAL)
                    .src_queue_family_index(if ignored {
                        vk::QUEUE_FAMILY_IGNORED
                    } else {
                        self.device.family
                    })
                    .dst_queue_family_index(if ignored {
                        vk::QUEUE_FAMILY_IGNORED
                    } else if native_decode {
                        self.device.family
                    } else {
                        vk::QUEUE_FAMILY_EXTERNAL
                    })
                    .image(vk::Image::from_raw(native.img[index] as _))
                    .subresource_range(
                        vk::ImageSubresourceRange::default()
                            .aspect_mask(vk::ImageAspectFlags::COLOR)
                            .level_count(1)
                            .layer_count(1),
                    )
            })
            .collect::<Vec<_>>();
        unsafe {
            self.device.raw.cmd_pipeline_barrier2(
                command,
                &vk::DependencyInfo::default().image_memory_barriers(&releases),
            );
        }
        let mut submission =
            self.submit_with_semaphores(command, vec![planes], &waits, &signals)?;
        for index in 0..image_count {
            native.layout[index] = vk::ImageLayout::GENERAL.as_raw() as _;
            native.access[index] = 0;
            if !native_decode && native.queue_family[index] != vk::QUEUE_FAMILY_IGNORED {
                native.queue_family[index] = vk::QUEUE_FAMILY_EXTERNAL;
            }
            if native.sem[index] != 0 {
                native.sem_value[index] = native.sem_value[index]
                    .checked_add(1)
                    .expect("Vulkan semaphore overflow");
            }
        }
        drop(lock);
        submission._video = Some(mapped);

        Ok(submission)
    }

    /// Import native decoder planes and convert them using the shared video shaders.
    pub(super) fn import_video(
        &mut self,
        source: &Arc<VideoFrame>,
    ) -> Result<(Buffer, Submission), String> {
        let layout = frame_layout(source.native())?;
        let Layout {
            width,
            height,
            pitch,
            uv_pitch,
            y_bytes,
            y_size,
            uv_size,
            component_bytes: bytes_per_component,
            ..
        } = layout;
        let (planes, mut prior) =
            if let Some(mapped) = self.map_video_for_transfer(source.native(), false)? {
                let planes = self.allocate(layout.length)?;
                let submission = self.transfer_video(mapped, planes.clone(), layout, false)?;
                (planes, Some(submission))
            } else {
                shrimply_profiling::increment("Video decode / VA-API host copies");
                let mut host = ffmpeg::frame::Video::empty();
                host.set_format(layout.format);
                // VA-API can copy its surface to a CPU image even when Vulkan rejects the DMA-BUF.
                let status = unsafe {
                    sys::av_hwframe_map(
                        host.as_mut_ptr(),
                        source.native().as_ptr(),
                        sys::AV_HWFRAME_MAP_READ as i32,
                    )
                };
                if status < 0 {
                    return Err(format!(
                        "Read VA-API video surface: {}",
                        ffmpeg::Error::from(status)
                    ));
                }
                let mut bytes = vec![0; layout.length];
                layout
                    .with_packed_frame(&mut bytes, |packed| unsafe {
                        sys::av_frame_copy(packed.as_mut_ptr(), host.as_ptr())
                    })
                    .map_err(|error| format!("Pack VA-API video planes: {error}"))?;
                (self.upload(&bytes)?, None)
            };
        if layout.plane_count == 1 {
            let count = width * height;
            let output = self.allocate(count * 4)?;
            let mut arguments = self.arguments("rgba16_to_rgba8")?;
            arguments
                .set("input", &planes.address().to_ne_bytes())?
                .set("output", &output.address().to_ne_bytes())?
                .set("width", &(width as u32).to_ne_bytes())?
                .set("height", &(height as u32).to_ne_bytes())?;
            let mut converted = unsafe {
                self.dispatch(arguments, vec![planes, output.clone()], [width, height, 1])
            }?;
            converted._prior.extend(prior);
            return Ok((output, converted));
        }
        let color = shrimply_visual_frame::math::video_color(source.native())?;
        let coefficients = color.coefficients.map(i32::to_ne_bytes);
        let chroma_offset = color.chroma_offset.map(f32::to_ne_bytes);
        let (planes, pitch, uv_pitch, y_size) = if bytes_per_component == 2 {
            let output = self.allocate((y_bytes + uv_size) / bytes_per_component)?;
            let mut arguments = self.arguments("p010_to_nv12")?;
            arguments
                .set("input", &planes.address().to_ne_bytes())?
                .set("output", &output.address().to_ne_bytes())?
                .set("count", &(output.len() as u64).to_ne_bytes())?
                .set(
                    "y_count",
                    &((y_bytes / bytes_per_component) as u64).to_ne_bytes(),
                )?
                .set(
                    "uv_offset",
                    &((y_size / bytes_per_component) as u64).to_ne_bytes(),
                )?;
            let mut converted = unsafe {
                self.dispatch(
                    arguments,
                    vec![planes, output.clone()],
                    [output.len(), 1, 1],
                )
            }?;
            converted._prior.extend(prior);
            prior = Some(converted);
            (output, pitch / 2, uv_pitch / 2, y_bytes / 2)
        } else {
            (planes, pitch, uv_pitch, y_size)
        };

        let count = width
            .checked_mul(height)
            .ok_or("Video pixel count overflow")?;
        let output = self.allocate(count.checked_mul(4).ok_or("Video RGBA size overflow")?)?;
        let mut arguments = self.arguments("nv12_to_rgba")?;
        arguments
            .set("y_plane", &planes.address().to_ne_bytes())?
            .set(
                "uv_plane",
                &(planes.address() + y_size as u64).to_ne_bytes(),
            )?
            .set("y_pitch", &(pitch as u64).to_ne_bytes())?
            .set("uv_pitch", &(uv_pitch as u64).to_ne_bytes())?
            .set("width", &(width as u32).to_ne_bytes())?
            .set("height", &(height as u32).to_ne_bytes())?
            .set("output", &output.address().to_ne_bytes())?
            .set("coefficients", coefficients.as_flattened())?
            .set("chroma_offset", chroma_offset.as_flattened())?
            .set("full_range", &[u8::from(color.full_range)])?;
        let mut converted =
            unsafe { self.dispatch(arguments, vec![planes, output.clone()], [count, 1, 1]) }?;
        converted._prior.extend(prior);
        Ok((output, converted))
    }

    /// Convert RGBA on the GPU and finish writing the encoder surface.
    pub fn write_video(
        &mut self,
        rgba: &Buffer,
        destination: &mut ffmpeg::frame::Video,
    ) -> Result<(), String> {
        let layout = frame_layout(destination)?;
        if layout.plane_count != 2 {
            return Err("The encoder requires a two-plane video surface".into());
        }
        let Layout {
            width,
            height,
            pitch,
            uv_pitch,
            y_size,
            component_bytes,
            ..
        } = layout;
        let count = width
            .checked_mul(height)
            .ok_or("Encoder dimensions overflow")?;
        if count.checked_mul(size_of::<u32>()) != Some(rgba.len()) {
            return Err(
                "RGBA buffer does not match the hardware encoder surface dimensions".into(),
            );
        }
        let planes = self.allocate(layout.length)?;
        let mut prior = Vec::new();
        for chroma in [false, true] {
            let name = match (component_bytes, chroma) {
                (1, false) => "rgba_to_nv12_luma",
                (1, true) => "rgba_to_nv12_chroma",
                (2, false) => "rgba_to_p010_luma",
                (2, true) => "rgba_to_p010_chroma",
                _ => unreachable!("validated VA-API component size"),
            };
            let mut arguments = self.arguments(name)?;
            arguments
                .set("rgba", &rgba.address().to_ne_bytes())?
                .set("width", &(width as u32).to_ne_bytes())?
                .set("height", &(height as u32).to_ne_bytes())?
                .set(
                    if chroma { "uv_plane" } else { "y_plane" },
                    &(planes.address() + if chroma { y_size as u64 } else { 0 }).to_ne_bytes(),
                )?
                .set(
                    if chroma { "uv_pitch" } else { "y_pitch" },
                    &((if chroma { uv_pitch } else { pitch }) as u64).to_ne_bytes(),
                )?;
            let count = if chroma {
                width.div_ceil(2) * height.div_ceil(2)
            } else {
                count
            };
            prior.push(unsafe {
                self.dispatch(arguments, vec![rgba.clone(), planes.clone()], [count, 1, 1])
            }?);
        }
        let Some(mapped) = self.map_video_for_transfer(destination, true)? else {
            let mut bytes = self.readback(&planes)?;
            return layout
                .with_packed_frame(&mut bytes, |packed| unsafe {
                    sys::av_hwframe_transfer_data(destination.as_mut_ptr(), packed.as_ptr(), 0)
                })
                .map_err(|error| format!("Write VA-API encoder surface: {error}"));
        };
        let mut submission = self.transfer_video(mapped, planes, layout, true)?;
        submission._prior = prior;
        if destination.format() == Pixel::CUDA {
            let mapped = submission._video.as_ref().expect("Vulkan encoder planes");
            let status = unsafe {
                sys::av_hwframe_transfer_data(destination.as_mut_ptr(), mapped.frame.as_ptr(), 0)
            };
            if status < 0 {
                return Err(format!(
                    "Copy Vulkan planes to NVENC: {}",
                    ffmpeg::Error::from(status)
                ));
            }
            // FFmpeg appends a Vulkan acquire after the CUDA copy's semaphore signal.
            // The encoder can consume the CUDA surface once that signal is complete.
            let image = unsafe { &*(*mapped.frame.as_ptr()).data[0].cast::<sys::AVVkFrame>() };
            let (semaphores, values): (Vec<_>, Vec<_>) = image
                .sem
                .iter()
                .zip(image.sem_value)
                .filter(|(semaphore, _)| **semaphore != 0)
                .map(|(&semaphore, value)| (vk::Semaphore::from_raw(semaphore as _), value))
                .unzip();
            let wait = vk::SemaphoreWaitInfo::default()
                .semaphores(&semaphores)
                .values(&values);
            unsafe { self.device.raw.wait_semaphores(&wait, u64::MAX) }
                .map_err(|error| format!("Wait for NVENC surface transfer: {error:?}"))?;
        }
        submission.wait()
    }
}
