use crate::{
    Buffer, Renderer, Submission,
    device::{Device, buffer_image_copy, checked_rgba_bytes, color_range},
};
use ash::{vk, vk::Handle};
use ffmpeg_next::{self as ffmpeg, format::Pixel, sys};
use shrimply_visual_frame::VideoFrame;
use std::{ptr, rc::Rc, sync::Arc};

fn ff_check(status: i32, context: &str) -> Result<(), String> {
    if status < 0 {
        return Err(format!("{context}: {}", ffmpeg::Error::from(status)));
    }
    Ok(())
}

struct FrameLock {
    context: *mut sys::AVHWFramesContext,
    frame: *mut sys::AVVkFrame,
    unlock: Option<unsafe extern "C" fn(*mut sys::AVHWFramesContext, *mut sys::AVVkFrame)>,
}

impl Drop for FrameLock {
    fn drop(&mut self) {
        if let Some(unlock) = self.unlock {
            unsafe { unlock(self.context, self.frame) };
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
        return Ok(ika_video::DecoderBackend::Hardware(unsafe {
            ika_video::HardwareDevice::retain(device.va)?
        }));
    }
    let operation = match parameters.map(ffmpeg::codec::Parameters::id) {
        Some(ffmpeg::codec::Id::H264) => vk::VideoCodecOperationFlagsKHR::DECODE_H264,
        Some(ffmpeg::codec::Id::HEVC) => vk::VideoCodecOperationFlagsKHR::DECODE_H265,
        Some(ffmpeg::codec::Id::AV1) => vk::VideoCodecOperationFlagsKHR::DECODE_AV1,
        _ => return Ok(ika_video::DecoderBackend::Software),
    };
    let (_, vulkan) = unsafe { device.vulkan_hwctx() };
    if vulkan.qf[..vulkan.nb_qf as usize].iter().any(|queue| {
        queue.num > 0
            && vk::QueueFlags::from_raw(queue.flags).contains(vk::QueueFlags::VIDEO_DECODE_KHR)
            && operation.as_raw() & queue.video_caps as u32 != 0
    }) {
        Ok(ika_video::DecoderBackend::Hardware(unsafe {
            ika_video::HardwareDevice::retain(device.vulkan)?
        }))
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
            raw.linesize[1] = i32::try_from(self.uv_pitch).map_err(|_| "Video pitch is too large")?;
        }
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
    let (width, height) = (raw.width as usize, raw.height as usize);
    let pitch = width
        .checked_mul(component_bytes * if packed { 4 } else { 1 })
        .ok_or("Video pitch overflow")?;
    let y_bytes = pitch.checked_mul(height).ok_or("Video plane size overflow")?;
    let y_size = y_bytes.next_multiple_of(size_of::<u32>());
    let uv_pitch = if packed { 0 } else { width.div_ceil(2) * 2 * component_bytes };
    let uv_size = uv_pitch.checked_mul(height.div_ceil(2)).ok_or("Video chroma size overflow")?;
    let length = y_size.checked_add(uv_size).ok_or("Video frame size overflow")?;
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
    DrmPrime { source: usize, flags: i32 },
    Cuda { format: sys::AVPixelFormat, width: i32, height: i32 },
}

impl Drop for FramesContext {
    fn drop(&mut self) {
        unsafe { sys::av_buffer_unref(&mut self.0) };
    }
}

pub(super) struct MappedVideo {
    frame: ffmpeg::frame::Video,
    // Must follow frame: unmap before releasing the owning context.
    context: Option<Rc<FramesContext>>,
}

unsafe extern "C" fn release_borrowed_context(_: *mut std::ffi::c_void, _: *mut u8) {}

impl Renderer {
    fn map_video(&mut self, source: &ffmpeg::frame::Video, flags: i32) -> Result<MappedVideo, String> {
        let source_context = unsafe { (*source.as_ptr()).hw_frames_ctx };
        let source_data = unsafe { (*source_context).data };
        let source_frames = unsafe { &*source_data.cast::<sys::AVHWFramesContext>() };
        let cuda = source.format() == Pixel::CUDA;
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
        let context = if let Some(index) = self.video_contexts.iter().position(|(k, _)| *k == key) {
            self.video_contexts.remove(index).expect("cached video context").1
        } else if cuda {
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
            ff_check(unsafe { sys::av_hwframe_ctx_init(target) }, "Initialize Vulkan video pool")?;
            Rc::new(context)
        } else {
            let mut derived = ptr::null_mut();
            ff_check(
                unsafe {
                    sys::av_hwframe_ctx_create_derived(
                        &mut derived,
                        sys::AVPixelFormat::AV_PIX_FMT_VULKAN,
                        self.device.vulkan,
                        source_context,
                        flags,
                    )
                },
                "Derive Vulkan video surfaces",
            )?;
            Rc::new(FramesContext(derived))
        };
        self.video_contexts.push_back((key, context.clone()));
        while self.video_contexts.len() > self.video_context_limit {
            self.video_contexts.pop_front();
        }
        if cuda {
            let mut frame = ffmpeg::frame::Video::empty();
            ff_check(
                unsafe { sys::av_hwframe_get_buffer(context.0, frame.as_mut_ptr(), 0) },
                "Acquire Vulkan video planes",
            )?;
            frame.set_width(source.width());
            frame.set_height(source.height());
            if flags & sys::AV_HWFRAME_MAP_WRITE as i32 == 0 {
                ff_check(
                    unsafe { sys::av_hwframe_transfer_data(frame.as_mut_ptr(), source.as_ptr(), 0) },
                    "Copy NVDEC planes to Vulkan",
                )?;
            }
            return Ok(MappedVideo { frame, context: Some(context) });
        }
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
        let mut drm = ffmpeg::frame::Video::empty();
        unsafe {
            (*mapped.as_mut_ptr()).format = sys::AVPixelFormat::AV_PIX_FMT_VULKAN as i32;
            (*mapped.as_mut_ptr()).hw_frames_ctx = borrowed;
            (*drm.as_mut_ptr()).format = sys::AVPixelFormat::AV_PIX_FMT_DRM_PRIME as i32;
        }
        ff_check(
            unsafe { sys::av_hwframe_map(drm.as_mut_ptr(), source.as_ptr(), flags) },
            "Export VA-API video as DMA-BUF",
        )?;
        ff_check(
            unsafe { sys::av_hwframe_map(mapped.as_mut_ptr(), drm.as_ptr(), flags) },
            "Import VA-API DMA-BUF into Vulkan",
        )?;
        Ok(MappedVideo { frame: mapped, context: Some(context) })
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
            let device = unsafe { &*(*frames.device_ctx).hwctx.cast::<sys::AVVulkanDeviceContext>() };
            if device.act_dev as u64 != self.device.raw.handle().as_raw() {
                return Err("Vulkan Video frame belongs to a different device".into());
            }
            let mut frame = ffmpeg::frame::Video::empty();
            ff_check(
                unsafe { sys::av_frame_ref(frame.as_mut_ptr(), source.as_ptr()) },
                "Retain Vulkan Video frame",
            )?;
            return Ok(Some(MappedVideo { frame, context: None }));
        }
        let flags = sys::AV_HWFRAME_MAP_DIRECT as i32
            | if write { sys::AV_HWFRAME_MAP_WRITE as i32 } else { sys::AV_HWFRAME_MAP_READ as i32 };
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
        let Layout { width, height, y_size, plane_count, .. } = layout;
        let (image_layout, access) = if write {
            (vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::AccessFlags2::TRANSFER_WRITE)
        } else {
            (vk::ImageLayout::TRANSFER_SRC_OPTIMAL, vk::AccessFlags2::TRANSFER_READ)
        };
        let native_ptr = unsafe { (*mapped.frame.as_mut_ptr()).data[0].cast::<sys::AVVkFrame>() };
        if native_ptr.is_null() {
            return Err("Missing native Vulkan Video frame".into());
        }
        let frames = unsafe { (*(*mapped.frame.as_ptr()).hw_frames_ctx).data.cast::<sys::AVHWFramesContext>() };
        let vulkan_frames = unsafe { &*(*frames).hwctx.cast::<sys::AVVulkanFramesContext>() };
        if let Some(lock) = vulkan_frames.lock_frame {
            unsafe { lock(frames, native_ptr) };
        }
        let lock = FrameLock {
            context: frames,
            frame: native_ptr,
            unlock: vulkan_frames.unlock_frame,
        };
        let native = unsafe { &mut *native_ptr };
        let image_count = native.img.iter().take_while(|image| **image != 0).count();
        if image_count == 0 || image_count > plane_count {
            return Err(format!("Expected up to {plane_count} Vulkan video images, received {image_count}"));
        }
        let native_decode = mapped.context.is_none();
        let mut barriers = [vk::ImageMemoryBarrier2::default(); 2];
        let mut releases = [vk::ImageMemoryBarrier2::default(); 2];
        let mut waits = [(vk::Semaphore::null(), 0u64); 2];
        let mut signals = [(vk::Semaphore::null(), 0u64); 2];
        let mut sem_count = 0usize;
        for index in 0..image_count {
            let (producer_stage, producer_access) = if native_decode {
                if ![vk::QUEUE_FAMILY_IGNORED, self.device.family].contains(&native.queue_family[index]) {
                    return Err("Vulkan Video frame is owned by a different queue family".into());
                }
                if native.sem[index] == 0 {
                    return Err("Vulkan Video frame has no producer semaphore".into());
                }
                (vk::PipelineStageFlags2::NONE, vk::AccessFlags2::NONE)
            } else {
                (
                    vk::PipelineStageFlags2::ALL_COMMANDS,
                    vk::AccessFlags2::from_raw(native.access[index] as _),
                )
            };
            let ignored = native.queue_family[index] == vk::QUEUE_FAMILY_IGNORED;
            let image = vk::Image::from_raw(native.img[index] as _);
            barriers[index] = vk::ImageMemoryBarrier2::default()
                .src_stage_mask(producer_stage)
                .dst_stage_mask(vk::PipelineStageFlags2::TRANSFER)
                .src_access_mask(producer_access)
                .dst_access_mask(access)
                .old_layout(vk::ImageLayout::from_raw(native.layout[index]))
                .new_layout(image_layout)
                .src_queue_family_index(native.queue_family[index])
                .dst_queue_family_index(if ignored { vk::QUEUE_FAMILY_IGNORED } else { self.device.family })
                .image(image)
                .subresource_range(color_range(1));
            releases[index] = vk::ImageMemoryBarrier2::default()
                .src_stage_mask(vk::PipelineStageFlags2::TRANSFER)
                .dst_stage_mask(vk::PipelineStageFlags2::NONE)
                .src_access_mask(access)
                .old_layout(image_layout)
                .new_layout(vk::ImageLayout::GENERAL)
                .src_queue_family_index(if ignored { vk::QUEUE_FAMILY_IGNORED } else { self.device.family })
                .dst_queue_family_index(if ignored {
                    vk::QUEUE_FAMILY_IGNORED
                } else if native_decode {
                    self.device.family
                } else {
                    vk::QUEUE_FAMILY_EXTERNAL
                })
                .image(image)
                .subresource_range(color_range(1));
            if native.sem[index] != 0 {
                let semaphore = vk::Semaphore::from_raw(native.sem[index] as _);
                waits[sem_count] = (semaphore, native.sem_value[index]);
                signals[sem_count] = (
                    semaphore,
                    native.sem_value[index]
                        .checked_add(1)
                        .expect("Vulkan video semaphore overflow"),
                );
                sem_count += 1;
            }
        }
        let command = self.command()?;
        unsafe {
            self.device.raw.cmd_pipeline_barrier2(
                command,
                &vk::DependencyInfo::default()
                    .image_memory_barriers(&barriers[..image_count])
                    .memory_barriers(&[vk::MemoryBarrier2::default()
                        .src_stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)
                        .dst_stage_mask(vk::PipelineStageFlags2::TRANSFER)
                        .src_access_mask(vk::AccessFlags2::MEMORY_WRITE)
                        .dst_access_mask(
                            vk::AccessFlags2::TRANSFER_READ | vk::AccessFlags2::TRANSFER_WRITE,
                        )]),
            );
            for plane in 0..plane_count {
                let index = if image_count == 1 { 0 } else { plane };
                let aspect = if image_count == 1 && plane_count == 2 {
                    if plane == 0 { vk::ImageAspectFlags::PLANE_0 } else { vk::ImageAspectFlags::PLANE_1 }
                } else {
                    vk::ImageAspectFlags::COLOR
                };
                let (w, h) = if plane == 0 {
                    (width as u32, height as u32)
                } else {
                    (width.div_ceil(2) as u32, height.div_ceil(2) as u32)
                };
                let copy = [buffer_image_copy(w, h, aspect, if plane == 0 { 0 } else { y_size as u64 })];
                let image = vk::Image::from_raw(native.img[index] as _);
                if write {
                    self.device.raw.cmd_copy_buffer_to_image(command, planes.raw(), image, image_layout, &copy);
                } else {
                    self.device.raw.cmd_copy_image_to_buffer(command, image, image_layout, planes.raw(), &copy);
                }
            }
            self.device.raw.cmd_pipeline_barrier2(
                command,
                &vk::DependencyInfo::default().image_memory_barriers(&releases[..image_count]),
            );
        }
        let mut submission = self.submit_with_semaphores(
            command,
            vec![planes],
            &waits[..sem_count],
            &signals[..sem_count],
        )?;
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
    pub(super) fn import_video(&mut self, source: &Arc<VideoFrame>) -> Result<(Buffer, Submission), String> {
        let layout = frame_layout(source.native())?;
        let Layout { width, height, pitch, uv_pitch, y_bytes, y_size, uv_size, component_bytes, .. } = layout;
        let (planes, mut prior) = if let Some(mapped) = self.map_video_for_transfer(source.native(), false)? {
            let planes = self.allocate(layout.length)?;
            let submission = self.transfer_video(mapped, planes.clone(), layout, false)?;
            (planes, Some(submission))
        } else {
            shrimply_profiling::increment("Video decode / VA-API host copies");
            let mut host = ffmpeg::frame::Video::empty();
            host.set_format(layout.format);
            ff_check(
                unsafe {
                    sys::av_hwframe_map(
                        host.as_mut_ptr(),
                        source.native().as_ptr(),
                        sys::AV_HWFRAME_MAP_READ as i32,
                    )
                },
                "Read VA-API video surface",
            )?;
            let mut bytes = vec![0; layout.length];
            layout
                .with_packed_frame(&mut bytes, |packed| unsafe {
                    sys::av_frame_copy(packed.as_mut_ptr(), host.as_ptr())
                })
                .map_err(|e| format!("Pack VA-API video planes: {e}"))?;
            (self.upload(&bytes)?, None)
        };
        if layout.plane_count == 1 {
            let output = self.allocate(checked_rgba_bytes(width as u32, height as u32, "Video RGBA")?)?;
            let mut args = self.arguments("rgba16_to_rgba8")?;
            args.set_val("input", planes.address())?
                .set_val("output", output.address())?
                .set_val("width", width as u32)?
                .set_val("height", height as u32)?;
            let mut converted = unsafe { self.dispatch(args, vec![planes, output.clone()], [width, height, 1]) }?;
            converted._prior.extend(prior);
            return Ok((output, converted));
        }
        let color = shrimply_visual_frame::math::video_color(source.native())?;
        let (planes, pitch, uv_pitch, y_size) = if component_bytes == 2 {
            let output = self.allocate((y_bytes + uv_size) / component_bytes)?;
            let mut args = self.arguments("p010_to_nv12")?;
            args.set_val("input", planes.address())?
                .set_val("output", output.address())?
                .set_val("count", output.len() as u64)?
                .set_val("y_count", (y_bytes / component_bytes) as u64)?
                .set_val("uv_offset", (y_size / component_bytes) as u64)?;
            let mut converted = unsafe { self.dispatch(args, vec![planes, output.clone()], [output.len(), 1, 1]) }?;
            converted._prior.extend(prior);
            prior = Some(converted);
            (output, pitch / 2, uv_pitch / 2, y_bytes / 2)
        } else {
            (planes, pitch, uv_pitch, y_size)
        };
        let count = width.checked_mul(height).ok_or("Video pixel count overflow")?;
        let output = self.allocate(count.checked_mul(4).ok_or("Video RGBA size overflow")?)?;
        let mut args = self.arguments("nv12_to_rgba")?;
        args.set_val("y_plane", planes.address())?
            .set_val("uv_plane", planes.address() + y_size as u64)?
            .set_val("y_pitch", pitch as u64)?
            .set_val("uv_pitch", uv_pitch as u64)?
            .set_val("width", width as u32)?
            .set_val("height", height as u32)?
            .set_val("output", output.address())?
            .set_val("coefficients", color.coefficients)?
            .set_val("chroma_offset", color.chroma_offset)?
            .set_val("full_range", u8::from(color.full_range))?;
        let mut converted = unsafe { self.dispatch(args, vec![planes, output.clone()], [count, 1, 1]) }?;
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
        let Layout { width, height, pitch, uv_pitch, y_size, component_bytes, .. } = layout;
        let count = width.checked_mul(height).ok_or("Encoder dimensions overflow")?;
        if count.checked_mul(size_of::<u32>()) != Some(rgba.len()) {
            return Err("RGBA buffer does not match the hardware encoder surface dimensions".into());
        }
        let planes = self.allocate(layout.length)?;
        let mut prior = Vec::with_capacity(2);
        for chroma in [false, true] {
            let name = match (component_bytes, chroma) {
                (1, false) => "rgba_to_nv12_luma",
                (1, true) => "rgba_to_nv12_chroma",
                (2, false) => "rgba_to_p010_luma",
                (2, true) => "rgba_to_p010_chroma",
                _ => unreachable!("validated VA-API component size"),
            };
            let mut args = self.arguments(name)?;
            args.set_val("rgba", rgba.address())?
                .set_val("width", width as u32)?
                .set_val("height", height as u32)?
                .set_val(
                    if chroma { "uv_plane" } else { "y_plane" },
                    planes.address() + if chroma { y_size as u64 } else { 0 },
                )?
                .set_val(
                    if chroma { "uv_pitch" } else { "y_pitch" },
                    (if chroma { uv_pitch } else { pitch }) as u64,
                )?;
            let dispatch_count = if chroma { width.div_ceil(2) * height.div_ceil(2) } else { count };
            prior.push(unsafe {
                self.dispatch(args, vec![rgba.clone(), planes.clone()], [dispatch_count, 1, 1])
            }?);
        }
        let Some(mapped) = self.map_video_for_transfer(destination, true)? else {
            let mut bytes = self.readback(&planes)?;
            return layout
                .with_packed_frame(&mut bytes, |packed| unsafe {
                    sys::av_hwframe_transfer_data(destination.as_mut_ptr(), packed.as_ptr(), 0)
                })
                .map_err(|e| format!("Write VA-API encoder surface: {e}"));
        };
        let mut submission = self.transfer_video(mapped, planes, layout, true)?;
        submission._prior = prior;
        if destination.format() == Pixel::CUDA {
            let mapped = submission._video.as_ref().expect("Vulkan encoder planes");
            ff_check(
                unsafe {
                    sys::av_hwframe_transfer_data(destination.as_mut_ptr(), mapped.frame.as_ptr(), 0)
                },
                "Copy Vulkan planes to NVENC",
            )?;
            let image = unsafe { &*(*mapped.frame.as_ptr()).data[0].cast::<sys::AVVkFrame>() };
            let (semaphores, values): (Vec<_>, Vec<_>) = image
                .sem
                .iter()
                .zip(image.sem_value)
                .filter(|(s, _)| **s != 0)
                .map(|(&s, v)| (vk::Semaphore::from_raw(s as _), v))
                .unzip();
            let wait = vk::SemaphoreWaitInfo::default()
                .semaphores(&semaphores)
                .values(&values);
            unsafe { self.device.raw.wait_semaphores(&wait, u64::MAX) }
                .map_err(|e| format!("Wait for NVENC surface transfer: {e:?}"))?;
        }
        submission.wait()
    }
}
