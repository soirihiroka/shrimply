use objc2::runtime::ProtocolObject;
use objc2_metal::{
    MTLBlitCommandEncoder, MTLBuffer, MTLCommandBuffer, MTLCommandBufferStatus, MTLCommandEncoder,
    MTLCommandQueue, MTLDevice, MTLOrigin, MTLResource, MTLResourceOptions, MTLSize, MTLTexture,
};
use shrimply_preview_render_core::capture::RgbaFrame;

/// Copy tightly packed, straight-alpha RGBA from a completed compositor frame.
pub(super) fn rgba(
    buffer: &shrimply_render_metal::Buffer,
    (width, height): (u32, u32),
) -> Result<RgbaFrame, String> {
    let byte_len = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixel_count| pixel_count.checked_mul(size_of::<u32>()))
        .ok_or("Captured Metal frame size overflow")?;
    if byte_len == 0 || byte_len != buffer.metal().length() {
        return Err("Captured image dimensions do not match the Metal buffer".into());
    }
    RgbaFrame::from_dimensions(width, height, buffer.copy_bytes())
}

/// Explicit capture of a completed GPU preview. The display path shares the texture directly.
pub(super) fn texture(
    texture: &ProtocolObject<dyn MTLTexture>,
    (width, height): (u32, u32),
) -> Result<RgbaFrame, String> {
    let device = texture.device();
    let queue = device
        .newCommandQueue()
        .ok_or("create Metal capture queue")?;
    let row_bytes = width as usize * size_of::<u32>();
    let pitch = row_bytes
        .checked_next_multiple_of(256)
        .ok_or("Metal capture row alignment overflow")?;
    let length = pitch
        .checked_mul(height as usize)
        .ok_or("Metal capture size overflow")?;
    let pixels = device
        .newBufferWithLength_options(length, MTLResourceOptions::StorageModeShared)
        .ok_or("allocate Metal capture buffer")?;
    let command = queue
        .commandBuffer()
        .ok_or("create Metal capture command")?;
    let blit = command
        .blitCommandEncoder()
        .ok_or("create Metal capture encoder")?;
    // The source's full-size mip level is immutable and the destination has
    // one aligned row per source row. This path is only invoked for capture.
    unsafe {
        blit.copyFromTexture_sourceSlice_sourceLevel_sourceOrigin_sourceSize_toBuffer_destinationOffset_destinationBytesPerRow_destinationBytesPerImage(
            texture, 0, 0, MTLOrigin { x: 0, y: 0, z: 0 },
            MTLSize { width: width as usize, height: height as usize, depth: 1 },
            &pixels, 0, pitch, length,
        );
    }
    blit.endEncoding();
    command.commit();
    command.waitUntilCompleted();
    if command.status() != MTLCommandBufferStatus::Completed {
        return Err(command.error().map_or_else(
            || "Metal texture capture failed".into(),
            |error| error.to_string(),
        ));
    }
    let bytes =
        unsafe { std::slice::from_raw_parts(pixels.contents().as_ptr().cast::<u8>(), length) };
    let packed = bytes
        .chunks_exact(pitch)
        .flat_map(|row| row[..row_bytes].iter().copied())
        .collect();
    RgbaFrame::from_dimensions(width, height, packed)
}
