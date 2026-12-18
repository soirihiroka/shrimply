use crate::HardwareDevice;
use crate::cuda::{self, Driver, check};
use ffmpeg_next::{self as ffmpeg, sys};
use shrimply_codec_ipc::{CUDA_FRAME_REQUEST_BYTES, CUDA_MEMORY_HANDLE_BYTES};
use std::{collections::HashMap, ptr::NonNull};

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
        let frames = unsafe { &*(*self.pool.as_ptr()).data.cast::<sys::AVHWFramesContext>() };
        cuda::with_context(cuda::context(frames), callback)
    }

    pub(super) fn device_uuid(&self) -> Result<String, String> {
        let uuid = self.with_cuda(Driver::device_uuid)?;
        Ok(uuid.iter().map(|byte| format!("{byte:02x}")).collect())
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
