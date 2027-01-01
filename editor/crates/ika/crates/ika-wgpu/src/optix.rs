//! OptiX denoising and optional 2× upscaling of an exclusively handed-off Vulkan allocation.
use std::{
    ffi::{CStr, c_char},
    os::fd::{IntoRawFd, OwnedFd},
};

#[repr(C)]
pub(crate) struct Layout {
    width: u32,
    height: u32,
    pub(crate) input_pitch: u32,
    pub(crate) output_pitch: u32,
    pub(crate) offset: u64,
    pub(crate) size: u64,
}

fn pitch(width: u32) -> Result<u32, String> {
    width
        .checked_mul(8)
        .and_then(|bytes| bytes.checked_next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT))
        .ok_or_else(|| "OptiX image row exceeds 32-bit stride".into())
}

/// Three RGBA16Float inputs (beauty, world normals, albedo). Native
/// denoising reuses beauty, while upscaling needs a separate fourth plane.
pub(crate) fn layout([width, height]: [u32; 2], upscale: bool) -> Result<Layout, String> {
    if width == 0 || height == 0 {
        return Err("OptiX images must be nonempty".into());
    }
    let input_pitch = pitch(width)?;
    let size = (u64::from(input_pitch) * u64::from(height))
        .checked_mul(3)
        .ok_or("OptiX input allocation overflow")?;
    let mut layout = Layout {
        width,
        height,
        input_pitch,
        output_pitch: input_pitch,
        offset: 0,
        size,
    };
    if upscale {
        let double = |x: u32| x.checked_mul(2).ok_or("OptiX upscaled extent overflow");
        layout.output_pitch = pitch(double(width)?)?;
        layout.offset = size;
        layout.size = size
            .checked_add(u64::from(layout.output_pitch) * u64::from(double(height)?))
            .ok_or("OptiX output allocation overflow")?;
    }
    Ok(layout)
}

/// # Safety
/// The caller must release the Vulkan buffer described by the unmodified
/// layout to external ownership before this call and reacquire it afterwards.
pub(crate) unsafe fn denoise(
    layout: &Layout,
    fd: OwnedFd,
    allocation: u64,
    uuid: [u8; 16],
    blend: f32,
) -> Result<(), String> {
    if layout.size > allocation || !(0.0..=1.0).contains(&blend) {
        return Err("invalid OptiX allocation or blend".into());
    }

    unsafe extern "C" {
        fn ika_optix_denoise(
            layout: *const Layout,
            fd: i32,
            allocation: u64,
            uuid: *const u8,
            blend: f32,
        ) -> *const c_char;
    }
    // The bridge owns the descriptor on every return path, borrows the
    // layout and UUID only for the call, and synchronizes before unmapping.
    let error =
        unsafe { ika_optix_denoise(layout, fd.into_raw_fd(), allocation, uuid.as_ptr(), blend) };
    if !error.is_null() {
        // Errors are static strings from the bridge or driver libraries.
        let message = unsafe { CStr::from_ptr(error) }.to_string_lossy();
        return Err(format!("OptiX denoising failed: {message}"));
    }
    Ok(())
}
