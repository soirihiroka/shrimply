use objc2_metal::MTLBuffer;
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
