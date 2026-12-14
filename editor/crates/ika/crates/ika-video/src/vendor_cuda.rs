use crate::HardwareDevice;
use ffmpeg_next::{self as ffmpeg, sys};
use shrimply_codec_ipc::{CUDA_FRAME_REQUEST_BYTES, CUDA_MEMORY_HANDLE_BYTES};
use std::{collections::HashMap, ffi::c_void, ptr::NonNull, sync::LazyLock};

struct Driver {
    push: unsafe extern "C" fn(*mut c_void) -> i32,
    pop: unsafe extern "C" fn(*mut *mut c_void) -> i32,
    device: unsafe extern "C" fn(*mut i32) -> i32,
    uuid: unsafe extern "C" fn(*mut [u8; 16], i32) -> i32,
    export: unsafe extern "C" fn(*mut [u8; CUDA_MEMORY_HANDLE_BYTES], u64) -> i32,
    _library: libloading::Library,
}

static DRIVER: LazyLock<Result<Driver, String>> = LazyLock::new(|| {
    let driver = || unsafe {
        let library = libloading::Library::new("libcuda.so.1")?;
        Ok::<_, libloading::Error>(Driver {
            push: *library.get(b"cuCtxPushCurrent_v2\0")?,
            pop: *library.get(b"cuCtxPopCurrent_v2\0")?,
            device: *library.get(b"cuCtxGetDevice\0")?,
            uuid: *library.get(b"cuDeviceGetUuid_v2\0")?,
            export: *library.get(b"cuIpcGetMemHandle\0")?,
            _library: library,
        })
    };
    driver().map_err(|error| error.to_string())
});

pub(super) struct CudaFrames {
    pool: NonNull<sys::AVBufferRef>,
    handles: HashMap<u64, [u8; CUDA_MEMORY_HANDLE_BYTES]>,
}

// The retained FFmpeg pool allocates under its CUDA context and uses thread-safe
// buffer references. FFmpeg takes care of making the context current on allocation.
unsafe impl Send for CudaFrames {}

impl Drop for CudaFrames {
    fn drop(&mut self) {
        let mut reference = self.pool.as_ptr();
        unsafe { sys::av_buffer_unref(&mut reference) };
    }
}

impl CudaFrames {
    pub(super) fn new(device: &HardwareDevice, width: u32, height: u32) -> Result<Self, String> {
        let mut device = device.ffmpeg_reference()?;
        let context = unsafe { sys::av_hwframe_ctx_alloc(device) };
        unsafe { sys::av_buffer_unref(&mut device) };
        let context = Self {
            pool: NonNull::new(context).ok_or("Allocate vendor CUDA frame pool")?,
            handles: HashMap::new(),
        };
        let raw = unsafe {
            &mut *(*context.pool.as_ptr())
                .data
                .cast::<sys::AVHWFramesContext>()
        };
        raw.format = sys::AVPixelFormat::AV_PIX_FMT_CUDA;
        raw.sw_format = sys::AVPixelFormat::AV_PIX_FMT_RGBA64LE;
        raw.width = i32::try_from(width).map_err(|error| error.to_string())?;
        raw.height = i32::try_from(height).map_err(|error| error.to_string())?;
        let status = unsafe { sys::av_hwframe_ctx_init(context.pool.as_ptr()) };
        if status < 0 {
            return Err(format!(
                "Initialize vendor CUDA pool: {}",
                ffmpeg::Error::from(status)
            ));
        }
        Ok(context)
    }

    fn with_cuda<T>(
        &self,
        callback: impl FnOnce(&Driver) -> Result<T, String>,
    ) -> Result<T, String> {
        let driver = DRIVER.as_ref().map_err(Clone::clone)?;
        let frames = unsafe { &*(*self.pool.as_ptr()).data.cast::<sys::AVHWFramesContext>() };
        // The first member of FFmpeg's public AVCUDADeviceContext is the CUcontext.
        let context = unsafe { *(*frames.device_ctx).hwctx.cast::<*mut c_void>() };
        check(
            unsafe { (driver.push)(context) },
            "Enter vendor CUDA context",
        )?;
        let value = callback(driver);
        let status = unsafe { (driver.pop)(&mut std::ptr::null_mut()) };
        check(status, "Leave vendor CUDA context")?;
        value
    }

    pub(super) fn device_uuid(&self) -> Result<String, String> {
        self.with_cuda(|driver| {
            let mut device = 0;
            check(
                unsafe { (driver.device)(&mut device) },
                "Identify vendor CUDA device",
            )?;
            let mut uuid = [0; 16];
            check(
                unsafe { (driver.uuid)(&mut uuid, device) },
                "Read vendor CUDA device UUID",
            )?;
            Ok(uuid.iter().map(|byte| format!("{byte:02x}")).collect())
        })
    }

    pub(super) fn frame(
        &mut self,
        index: u64,
    ) -> Result<(ffmpeg::frame::Video, [u8; CUDA_FRAME_REQUEST_BYTES]), String> {
        let mut frame = ffmpeg::frame::Video::empty();
        let status =
            unsafe { sys::av_hwframe_get_buffer(self.pool.as_ptr(), frame.as_mut_ptr(), 0) };
        if status < 0 {
            return Err(format!(
                "Allocate vendor CUDA frame: {}",
                ffmpeg::Error::from(status)
            ));
        }
        let raw = unsafe { &*frame.as_ptr() };
        if raw.data[0].is_null() || raw.buf[0].is_null() || raw.linesize[0] <= 0 {
            return Err("Invalid vendor CUDA allocation".into());
        }
        let device_ptr = raw.data[0] as usize as u64;
        let handle = if let Some(&cached) = self.handles.get(&device_ptr) {
            cached
        } else {
            let mut handle = [0u8; CUDA_MEMORY_HANDLE_BYTES];
            self.with_cuda(|driver| {
                check(
                    unsafe { (driver.export)(&mut handle, device_ptr) },
                    "Export vendor CUDA frame",
                )
            })?;
            self.handles.insert(device_ptr, handle);
            handle
        };
        let mut request = [0; CUDA_FRAME_REQUEST_BYTES];
        request[..8].copy_from_slice(&index.to_le_bytes());
        request[8..12].copy_from_slice(&raw.linesize[0].to_le_bytes());
        request[12..].copy_from_slice(&handle);
        Ok((frame, request))
    }
}

fn check(status: i32, operation: &str) -> Result<(), String> {
    if status != 0 {
        return Err(format!("{operation}: CUDA error {status}"));
    }
    Ok(())
}
