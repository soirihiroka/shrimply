//! CUDA driver access shared by the RAW worker and the Vulkan video path.
use crate::HardwareDevice;
use ash::vk;
use ffmpeg_next::{format::Pixel, frame::Video, sys};
#[cfg(target_os = "linux")]
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
#[cfg(windows)]
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::{
    ffi::c_void,
    sync::{
        Arc, LazyLock,
        atomic::{AtomicBool, Ordering},
    },
};
use wgpu::hal::api::Vulkan;

pub(super) struct Driver {
    push: unsafe extern "system" fn(*mut c_void) -> i32,
    pop: unsafe extern "system" fn(*mut *mut c_void) -> i32,
    device: unsafe extern "system" fn(*mut i32) -> i32,
    uuid: unsafe extern "system" fn(*mut [u8; 16], i32) -> i32,
    #[cfg(target_os = "linux")]
    pub(super) export: unsafe extern "system" fn(
        *mut [u8; shrimply_codec_ipc::CUDA_MEMORY_HANDLE_BYTES],
        u64,
    ) -> i32,
    import: unsafe extern "system" fn(*mut usize, *const MemoryHandle) -> i32,
    map: unsafe extern "system" fn(*mut u64, usize, *const BufferDesc) -> i32,
    copy: unsafe extern "system" fn(*const Copy2d, *mut c_void) -> i32,
    clear: unsafe extern "system" fn(u64, u8, usize, *mut c_void) -> i32,
    sync: unsafe extern "system" fn(*mut c_void) -> i32,
    stream_create: unsafe extern "system" fn(*mut *mut c_void, u32) -> i32,
    stream_destroy: unsafe extern "system" fn(*mut c_void) -> i32,
    free: unsafe extern "system" fn(u64) -> i32,
    destroy: unsafe extern "system" fn(usize) -> i32,
    _library: libloading::Library,
}

static DRIVER: LazyLock<Result<Driver, String>> = LazyLock::new(|| {
    let driver = || unsafe {
        let library = libloading::Library::new(if cfg!(windows) {
            "nvcuda.dll"
        } else {
            "libcuda.so.1"
        })?;
        Ok::<_, libloading::Error>(Driver {
            push: *library.get(b"cuCtxPushCurrent_v2\0")?,
            pop: *library.get(b"cuCtxPopCurrent_v2\0")?,
            device: *library.get(b"cuCtxGetDevice\0")?,
            uuid: *library.get(b"cuDeviceGetUuid_v2\0")?,
            #[cfg(target_os = "linux")]
            export: *library.get(b"cuIpcGetMemHandle\0")?,
            import: *library.get(b"cuImportExternalMemory\0")?,
            map: *library.get(b"cuExternalMemoryGetMappedBuffer\0")?,
            copy: *library.get(b"cuMemcpy2DAsync_v2\0")?,
            clear: *library.get(b"cuMemsetD8Async\0")?,
            sync: *library.get(b"cuStreamSynchronize\0")?,
            stream_create: *library.get(b"cuStreamCreate\0")?,
            stream_destroy: *library.get(b"cuStreamDestroy_v2\0")?,
            free: *library.get(b"cuMemFree_v2\0")?,
            destroy: *library.get(b"cuDestroyExternalMemory\0")?,
            _library: library,
        })
    };
    driver().map_err(|error| error.to_string())
});

pub(super) fn check(status: i32, operation: &str) -> Result<(), String> {
    if status == 0 {
        Ok(())
    } else {
        Err(format!("{operation}: CUDA error {status}"))
    }
}

// The first field of FFmpeg's AVCUDADeviceContext is the CUcontext.
// Callers keep a reference to the device until all CUDA operations have finished.
pub(super) fn context(frames: &sys::AVHWFramesContext) -> usize {
    unsafe { *(*frames.device_ctx).hwctx.cast::<usize>() }
}

pub(super) fn with_context<T>(
    context: usize,
    callback: impl FnOnce(&Driver) -> Result<T, String>,
) -> Result<T, String> {
    let driver = DRIVER.as_ref().map_err(Clone::clone)?;
    check(
        unsafe { (driver.push)(context as *mut c_void) },
        "Enter CUDA context",
    )?;
    let value = callback(driver);
    check(
        unsafe { (driver.pop)(&mut std::ptr::null_mut()) },
        "Leave CUDA context",
    )?;
    value
}

impl Driver {
    pub(super) fn device_uuid(&self) -> Result<[u8; 16], String> {
        let mut device = 0;
        check(
            unsafe { (self.device)(&mut device) },
            "Identify CUDA device",
        )?;
        let mut uuid = [0; 16];
        check(
            unsafe { (self.uuid)(&mut uuid, device) },
            "Read CUDA device UUID",
        )?;
        Ok(uuid)
    }
}

// ABI of CUDA_EXTERNAL_MEMORY_HANDLE_DESC, CUDA_EXTERNAL_MEMORY_BUFFER_DESC
// and CUDA_MEMCPY2D in cuda.h. Both desktop targets use 64-bit device pointers.
#[repr(C)]
#[derive(Default)]
struct MemoryHandle {
    kind: u32,
    handle: [usize; 2],
    size: u64,
    flags: u32,
    reserved: [u32; 16],
}

#[repr(C)]
#[derive(Default)]
struct BufferDesc {
    offset: u64,
    size: u64,
    flags: u32,
    reserved: [u32; 16],
}

#[repr(C)]
#[derive(Default)]
struct Plane {
    x: usize,
    y: usize,
    kind: u32,
    host: usize,
    device: u64,
    array: usize,
    pitch: usize,
}

#[repr(C)]
#[derive(Default)]
struct Copy2d {
    src: Plane,
    dst: Plane,
    width: usize,
    height: usize,
}

const INPUT_RING_SLOTS: usize = 6;
const CU_STREAM_NON_BLOCKING: u32 = 1;

struct InputSlot {
    shared: Shared,
    done: Arc<AtomicBool>,
    in_flight: Option<wgpu::SubmissionIndex>,
}

impl InputSlot {
    fn wait_idle(&mut self) {
        if !self.done.load(Ordering::Acquire)
            && let Some(index) = self.in_flight.take()
        {
            let _ = self.shared.device.poll(wgpu::PollType::Wait {
                submission_index: Some(index),
                timeout: None,
            });
            self.done.store(true, Ordering::Release);
        }
    }
}

impl Drop for InputSlot {
    fn drop(&mut self) {
        self.wait_idle();
    }
}

pub struct InputTransfer {
    pub slot: usize,
    pub buffer: wgpu::Buffer,
    pub storage_capable: bool,
    pub acquire: wgpu::CommandBuffer,
    pub release: wgpu::CommandBuffer,
}

struct CudaStream {
    _device: HardwareDevice,
    context: usize,
    handle: usize,
}

impl Drop for CudaStream {
    fn drop(&mut self) {
        let _ = with_context(self.context, |driver| {
            check(
                unsafe { (driver.stream_destroy)(self.handle as *mut c_void) },
                "Destroy CUDA transfer stream",
            )
        });
    }
}

/// Cached transfer storage for one direction. Device setup can fail on hybrid
/// machines. Remember that outcome instead of trying to import every frame.
#[derive(Default)]
pub struct Transfer {
    stream: Option<CudaStream>,
    shared: Option<Result<Shared, String>>,
    ring: Vec<InputSlot>,
    ring_failed: bool,
    next_slot: usize,
    reported: bool,
}

struct Shared {
    _device: HardwareDevice,
    context: usize,
    memory: usize,
    address: u64,
    buffer: wgpu::Buffer,
    storage_capable: bool,
    device: wgpu::Device,
}

impl Drop for Shared {
    fn drop(&mut self) {
        if let Err(error) = with_context(self.context, |driver| {
            let freed = unsafe { (driver.free)(self.address) };
            let destroyed = unsafe { (driver.destroy)(self.memory) };
            check(freed, "Free shared CUDA address")?;
            check(destroyed, "Release CUDA external memory")
        }) {
            tracing::warn!(%error, "Releasing shared video buffer");
        }
    }
}

fn cuda_frames(frame: &Video) -> Option<&sys::AVHWFramesContext> {
    if frame.format() != Pixel::CUDA {
        return None;
    }
    let frames = unsafe {
        (*frame.as_ptr())
            .hw_frames_ctx
            .as_ref()?
            .data
            .cast::<sys::AVHWFramesContext>()
            .as_ref()?
    };
    matches!(Pixel::from(frames.sw_format), Pixel::NV12 | Pixel::P010LE).then_some(frames)
}

impl Transfer {
    fn ensure_stream(&mut self, frames: &sys::AVHWFramesContext) -> Result<*mut c_void, String> {
        let ctx = context(frames);
        if let Some(existing) = &self.stream {
            if existing.context == ctx {
                return Ok(existing.handle as *mut c_void);
            }
            self.stream = None;
        }
        let retained = unsafe { HardwareDevice::retain(frames.device_ref)? };
        let handle = with_context(ctx, |driver| {
            let mut stream = std::ptr::null_mut();
            check(
                unsafe { (driver.stream_create)(&mut stream, CU_STREAM_NON_BLOCKING) },
                "Create CUDA transfer stream",
            )?;
            Ok(stream as usize)
        })?;
        self.stream = Some(CudaStream {
            _device: retained,
            context: ctx,
            handle,
        });
        Ok(handle as *mut c_void)
    }

    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        frame: &Video,
        size: u64,
    ) -> Option<wgpu::Buffer> {
        let frames = cuda_frames(frame)?;
        if let Some(Ok(shared)) = &self.shared
            && (shared.buffer.size() < size
                || &shared.device != device
                || shared.context != context(frames))
        {
            self.shared = None;
        }
        self.shared
            .get_or_insert_with(|| {
                let shared = Shared::new(device, frames, size, false);
                if let Err(error) = &shared {
                    tracing::warn!(%error, "CUDA/Vulkan sharing unavailable, using host transfer");
                }
                shared
            })
            .as_ref()
            .ok()
            .map(|s| s.buffer.clone())
    }

    /// Acquire a ring slot, copy the CUDA NV12/P010 planes into it on a non-blocking
    /// CUDA stream, and return acquire/release Vulkan barriers for asynchronous use.
    pub fn acquire_input(
        &mut self,
        device: &wgpu::Device,
        frame: &Video,
        pitches: [usize; 2],
        plane_offsets: [u64; 2],
        total_size: u64,
    ) -> Result<Option<InputTransfer>, String> {
        if self.ring_failed {
            return Ok(None);
        }
        let Some(frames) = cuda_frames(frame) else {
            return Ok(None);
        };
        let ctx = context(frames);
        if self
            .ring
            .first()
            .is_some_and(|s| &s.shared.device != device || s.shared.context != ctx)
        {
            self.ring.clear();
            self.next_slot = 0;
        }
        let len = self.ring.len();
        let mut free = (0..len)
            .map(|i| (self.next_slot + i) % len)
            .find(|&idx| self.ring[idx].done.load(Ordering::Acquire));
        if free.is_none() && len > 0 {
            // Drain completed submission callbacks before allocating or waiting.
            let _ = device.poll(wgpu::PollType::Poll);
            free = (0..len)
                .map(|i| (self.next_slot + i) % len)
                .find(|&idx| self.ring[idx].done.load(Ordering::Acquire));
        }
        let slot_index = match free {
            Some(idx) => idx,
            None if len < INPUT_RING_SLOTS => match Shared::new(device, frames, total_size, true) {
                Ok(shared) => {
                    self.ring.push(InputSlot {
                        shared,
                        done: Arc::new(AtomicBool::new(true)),
                        in_flight: None,
                    });
                    len
                }
                Err(error) => {
                    tracing::warn!(%error, "CUDA/Vulkan sharing unavailable, using host transfer");
                    self.ring.clear();
                    self.ring_failed = true;
                    return Ok(None);
                }
            },
            None => {
                let idx = self.next_slot % len;
                self.ring[idx].wait_idle();
                idx
            }
        };
        if self.ring[slot_index].shared.buffer.size() < total_size {
            self.ring[slot_index].wait_idle();
            match Shared::new(device, frames, total_size, true) {
                Ok(shared) => self.ring[slot_index].shared = shared,
                Err(error) => {
                    tracing::warn!(%error, "CUDA/Vulkan sharing resize failed, using host transfer");
                    self.ring.clear();
                    self.ring_failed = true;
                    return Ok(None);
                }
            }
        }
        self.next_slot = (slot_index + 1) % self.ring.len().max(1);
        let stream = self.ensure_stream(frames)?;
        let shared = &self.ring[slot_index].shared;
        {
            let _m = shrimply_profiling::measure("Video transfer / CUDA copy and sync");
            copy_planes(shared, frame, pitches, plane_offsets, false, stream)?;
        }
        if !self.reported {
            tracing::info!(direction = "CUDA to Vulkan", "Shared video transfer");
            self.reported = true;
        }
        let acquire = shared.barrier(true)?;
        let release = shared.barrier(false)?;
        Ok(Some(InputTransfer {
            slot: slot_index,
            buffer: shared.buffer.clone(),
            storage_capable: shared.storage_capable,
            acquire,
            release,
        }))
    }

    pub fn commit_input(
        &mut self,
        slot_index: usize,
        queue: &wgpu::Queue,
        acquire: wgpu::CommandBuffer,
        work: wgpu::CommandBuffer,
        release: wgpu::CommandBuffer,
        on_done: impl FnOnce() + Send + 'static,
    ) -> Result<Option<wgpu::SubmissionIndex>, String> {
        let slot = self
            .ring
            .get_mut(slot_index)
            .ok_or("Invalid CUDA ring slot")?;
        slot.done.store(false, Ordering::Release);
        let index = queue.submit([acquire, work, release]);
        slot.in_flight = index.clone();
        let done = slot.done.clone();
        if index.is_some() {
            queue.on_submitted_work_done(move || {
                done.store(true, Ordering::Release);
                on_done();
            });
        } else {
            done.store(true, Ordering::Release);
            on_done();
        }
        Ok(index)
    }

    pub fn write_encoder(&mut self, frame: &mut Video, pitches: [usize; 2]) -> Result<(), String> {
        let y_len = pitches[0] as u64 * frame.height() as u64;
        let frames = cuda_frames(frame).ok_or("Invalid CUDA frame")?;
        let stream = self.ensure_stream(frames)?;
        let shared = self.active()?;
        copy_planes(shared, frame, pitches, [0, y_len], true, stream)?;
        if !self.reported {
            tracing::info!(direction = "Vulkan to CUDA", "Shared video transfer");
            self.reported = true;
        }
        Ok(())
    }

    fn active(&self) -> Result<&Shared, String> {
        self.shared
            .as_ref()
            .and_then(|s| s.as_ref().ok())
            .ok_or_else(|| "Missing shared video buffer".into())
    }

    /// CUDA has completed its stream before submitting. Transfer ownership in both
    /// directions, then wait for the Vulkan fence before allowing CUDA to reuse it.
    pub fn submit(&self, queue: &wgpu::Queue, encoder: wgpu::CommandEncoder) -> Result<(), String> {
        let shared = self.active()?;
        let index = queue
            .submit([
                shared.barrier(true)?,
                encoder.finish(),
                shared.barrier(false)?,
            ])
            .ok_or("Shared video transfer submission failed")?;
        shared
            .device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(index),
                timeout: None,
            })
            .map(|_| ())
            .map_err(|error| format!("Wait for shared video buffer: {error}"))
    }
}

fn copy_planes(
    shared: &Shared,
    frame: &Video,
    pitches: [usize; 2],
    plane_offsets: [u64; 2],
    encode: bool,
    stream: *mut c_void,
) -> Result<(), String> {
    let frames = cuda_frames(frame).ok_or("Invalid CUDA frame")?;
    let raw = unsafe { &*frame.as_ptr() };
    let mut copies = [Copy2d::default(), Copy2d::default()];
    for (i, (pitch, offset)) in pitches.into_iter().zip(plane_offsets).enumerate() {
        let width = usize::try_from(unsafe {
            sys::av_image_get_linesize(frames.sw_format, raw.width, i as i32)
        })
        .map_err(|_| "Invalid CUDA row size")?;
        let height = if i == 0 {
            frame.height()
        } else {
            frame.height().div_ceil(2)
        } as usize;
        if raw.data[i].is_null()
            || raw.linesize[i] < width as i32
            || pitch < width
            || context(frames) != shared.context
        {
            return Err("Invalid CUDA video plane".into());
        }
        let plane_bytes = pitch
            .checked_mul(height)
            .and_then(|bytes| offset.checked_add(bytes as u64))
            .ok_or("Invalid CUDA plane size")?;
        if plane_bytes > shared.buffer.size() {
            return Err("Shared video buffer too small".into());
        }
        const DEVICE: u32 = 2; // CU_MEMORYTYPE_DEVICE
        let mut src = Plane {
            kind: DEVICE,
            device: raw.data[i] as u64,
            pitch: raw.linesize[i] as usize,
            ..Default::default()
        };
        let mut dst = Plane {
            kind: DEVICE,
            device: shared.address + offset,
            pitch,
            ..Default::default()
        };
        if encode {
            std::mem::swap(&mut src, &mut dst);
        }
        copies[i] = Copy2d {
            src,
            dst,
            width,
            height,
        };
    }
    with_context(shared.context, |driver| {
        let result = copies.iter().try_for_each(|copy| {
            check(
                unsafe { (driver.copy)(copy, stream) },
                "Copy CUDA video plane",
            )
        });
        // Wait only on this dedicated non-blocking stream before Vulkan reads the buffer.
        check(
            unsafe { (driver.sync)(stream) },
            "Wait for CUDA video planes",
        )?;
        result
    })
}

impl Shared {
    // wgpu 31 requires raw Vulkan commands and regular wgpu copies to use
    // separate command encoders. Submit them together on the same queue.
    fn barrier(&self, acquire: bool) -> Result<wgpu::CommandBuffer, String> {
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("CUDA/Vulkan ownership transfer"),
            });
        unsafe {
            let hal = self
                .device
                .as_hal::<Vulkan>()
                .ok_or("Missing Vulkan device")?;
            let buffer = self
                .buffer
                .as_hal::<Vulkan>()
                .ok_or("Missing Vulkan video buffer")?;
            let family = hal.queue_family_index();
            let access = vk::AccessFlags::TRANSFER_READ
                | vk::AccessFlags::TRANSFER_WRITE
                | vk::AccessFlags::SHADER_READ;
            let barrier = vk::BufferMemoryBarrier::default()
                .buffer(buffer.raw_handle())
                .size(vk::WHOLE_SIZE);
            let barrier = if acquire {
                barrier
                    .src_queue_family_index(vk::QUEUE_FAMILY_EXTERNAL)
                    .dst_queue_family_index(family)
                    .dst_access_mask(access)
            } else {
                barrier
                    .src_queue_family_index(family)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_EXTERNAL)
                    .src_access_mask(access)
            };
            encoder.as_hal_mut::<Vulkan, _, _>(|cmd| {
                let cmd = cmd.ok_or("Missing Vulkan transfer command buffer")?;
                hal.raw_device().cmd_pipeline_barrier(
                    cmd.raw_handle(),
                    vk::PipelineStageFlags::ALL_COMMANDS,
                    vk::PipelineStageFlags::ALL_COMMANDS,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[barrier],
                    &[],
                );
                Ok::<_, String>(())
            })?;
        }
        Ok(encoder.finish())
    }

    fn new(
        device: &wgpu::Device,
        frames: &sys::AVHWFramesContext,
        size: u64,
        prefer_storage: bool,
    ) -> Result<Self, String> {
        #[cfg(target_os = "linux")]
        use ash::khr::external_memory_fd as external;
        #[cfg(windows)]
        use ash::khr::external_memory_win32 as external;
        #[cfg(target_os = "linux")]
        let handle_type = vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD;
        #[cfg(windows)]
        let handle_type = vk::ExternalMemoryHandleTypeFlags::OPAQUE_WIN32;

        let hal = unsafe { device.as_hal::<Vulkan>() }.ok_or("Renderer is not Vulkan")?;
        if !hal.enabled_device_extensions().contains(&external::NAME) {
            return Err("Missing Vulkan external memory extension".into());
        }
        let instance = hal.shared_instance().raw_instance();
        let physical = hal.raw_physical_device();
        let vk_device = hal.raw_device();
        let mut id = vk::PhysicalDeviceIDProperties::default();
        let mut properties = vk::PhysicalDeviceProperties2::default().push_next(&mut id);
        unsafe { instance.get_physical_device_properties2(physical, &mut properties) };
        let context = context(frames);
        if id.device_uuid != with_context(context, Driver::device_uuid)? {
            return Err("CUDA and Vulkan selected different GPUs".into());
        }
        let retained = unsafe { HardwareDevice::retain(frames.device_ref)? };
        let base_usage = vk::BufferUsageFlags::TRANSFER_SRC | vk::BufferUsageFlags::TRANSFER_DST;
        let exportable = |u: vk::BufferUsageFlags| {
            let query = vk::PhysicalDeviceExternalBufferInfo::default()
                .handle_type(handle_type)
                .usage(u);
            let mut props = vk::ExternalBufferProperties::default();
            unsafe {
                instance
                    .get_physical_device_external_buffer_properties(physical, &query, &mut props)
            };
            props
                .external_memory_properties
                .external_memory_features
                .contains(vk::ExternalMemoryFeatureFlags::EXPORTABLE)
        };
        let storage_usage = base_usage | vk::BufferUsageFlags::STORAGE_BUFFER;
        let (usage, storage_capable) = if prefer_storage && exportable(storage_usage) {
            (storage_usage, true)
        } else if exportable(base_usage) {
            (base_usage, false)
        } else {
            return Err("Vulkan transfer buffers cannot be exported".into());
        };
        let mut external_info =
            vk::ExternalMemoryBufferCreateInfo::default().handle_types(handle_type);
        let info = vk::BufferCreateInfo::default()
            .size(size)
            .usage(usage)
            .push_next(&mut external_info);
        let raw = unsafe { vk_device.create_buffer(&info, None) }.map_err(|e| e.to_string())?;
        let requirements = unsafe { vk_device.get_buffer_memory_requirements(raw) };
        let properties = unsafe { instance.get_physical_device_memory_properties(physical) };
        let index = (0..properties.memory_type_count).find(|&i| {
            requirements.memory_type_bits & (1 << i) != 0
                && properties.memory_types[i as usize]
                    .property_flags
                    .contains(vk::MemoryPropertyFlags::DEVICE_LOCAL)
        });
        let allocation = index
            .ok_or("No device-local Vulkan video memory".to_owned())
            .and_then(|index| {
                let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().buffer(raw);
                let mut export = vk::ExportMemoryAllocateInfo::default().handle_types(handle_type);
                let info = vk::MemoryAllocateInfo::default()
                    .allocation_size(requirements.size)
                    .memory_type_index(index)
                    .push_next(&mut dedicated)
                    .push_next(&mut export);
                let memory =
                    unsafe { vk_device.allocate_memory(&info, None) }.map_err(|e| e.to_string())?;
                if let Err(error) = unsafe { vk_device.bind_buffer_memory(raw, memory, 0) } {
                    unsafe { vk_device.free_memory(memory, None) };
                    return Err(error.to_string());
                }
                Ok(memory)
            });
        let memory = allocation.inspect_err(|_| unsafe { vk_device.destroy_buffer(raw, None) })?;
        let api = external::Device::new(instance, vk_device);
        let (external, address) = with_context(context, |driver| {
            let mut desc = MemoryHandle {
                size: requirements.size,
                flags: 1,
                ..Default::default()
            }; // CUDA_EXTERNAL_MEMORY_DEDICATED
            #[cfg(target_os = "linux")]
            let fd = unsafe {
                let info = vk::MemoryGetFdInfoKHR::default()
                    .memory(memory)
                    .handle_type(handle_type);
                let fd = OwnedFd::from_raw_fd(api.get_memory_fd(&info).map_err(|e| e.to_string())?);
                desc.kind = 1; // CU_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD
                desc.handle[0] = fd.as_raw_fd() as usize;
                fd
            };
            #[cfg(windows)]
            let _handle = unsafe {
                let info = vk::MemoryGetWin32HandleInfoKHR::default()
                    .memory(memory)
                    .handle_type(handle_type);
                let handle = OwnedHandle::from_raw_handle(
                    api.get_memory_win32_handle(&info)
                        .map_err(|e| e.to_string())? as *mut c_void,
                );
                desc.kind = 2; // CU_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_WIN32
                desc.handle[0] = handle.as_raw_handle() as usize;
                handle
            };
            let mut external = 0;
            check(
                unsafe { (driver.import)(&mut external, &desc) },
                "Import Vulkan video memory",
            )?;
            // Successful import consumes the Linux fd. Windows retains caller ownership.
            #[cfg(target_os = "linux")]
            std::mem::forget(fd);
            let mut address = 0;
            let desc = BufferDesc {
                size,
                ..Default::default()
            };
            check(
                unsafe { (driver.map)(&mut address, external, &desc) },
                "Map Vulkan video buffer",
            )
            .inspect_err(|_| unsafe {
                (driver.destroy)(external);
            })?;
            // wgpu requires every byte initialized, including padding that
            // CUDA leaves untouched on odd-width frames.
            let stream = std::ptr::null_mut();
            check(
                unsafe { (driver.clear)(address, 0, size as usize, stream) },
                "Initialize shared video memory",
            )
            .and_then(|_| {
                check(
                    unsafe { (driver.sync)(stream) },
                    "Wait for shared video memory",
                )
            })
            .inspect_err(|_| unsafe {
                (driver.free)(address);
                (driver.destroy)(external);
            })?;
            Ok((external, address))
        })
        .inspect_err(|_| unsafe {
            vk_device.destroy_buffer(raw, None);
            vk_device.free_memory(memory, None);
        })?;
        drop(hal);
        // wgpu owns the VkBuffer and its dedicated allocation from this point on.
        let wgpu_usage = if storage_capable {
            wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_SRC
                | wgpu::BufferUsages::COPY_DST
        } else {
            wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST
        };
        let buffer = unsafe {
            device.create_buffer_from_hal::<Vulkan>(
                wgpu::hal::vulkan::Buffer::from_raw_managed(raw, memory, 0, requirements.size),
                &wgpu::BufferDescriptor {
                    label: Some("CUDA/Vulkan shared video planes"),
                    size,
                    usage: wgpu_usage,
                    mapped_at_creation: false,
                },
            )
        };
        Ok(Self {
            _device: retained,
            context,
            memory: external,
            address,
            buffer,
            storage_capable,
            device: device.clone(),
        })
    }
}
