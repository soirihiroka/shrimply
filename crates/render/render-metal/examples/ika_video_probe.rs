use ffmpeg_next as ffmpeg;
use shrimply_render_core::{LayerBlendMode, LayerKind, Nv12LayerParams, TextureAddressMode, VideoSampleMethod, math::Mat3};
use shrimply_render_metal::{Renderer, VideoToolboxFrames};

fn main() -> Result<(), String> {
    ffmpeg::init().map_err(|error| error.to_string())?;
    let size = [256, 128];
    let mut renderer = Renderer::new()?;
    let mut rgba = Vec::new();
    for row in 0..size[1] {
        for _ in 0..size[0] {
            rgba.extend(if row < size[1] / 2 { [255, 0, 0, 255] } else { [0, 0, 255, 255] });
        }
    }
    let foreground = renderer.upload(&rgba)?;
    let mut overlay = vec![0; rgba.len()];
    for pixel in overlay.chunks_exact_mut(4) { pixel.copy_from_slice(&[0, 64, 0, 128]); }
    let overlay = renderer.upload(&overlay)?;
    let params = Nv12LayerParams {
        crop: [0.; 4], padding: [0.; 4], y_plane: std::ptr::null(), uv_plane: std::ptr::null(),
        rgba: std::ptr::null(), y_pitch: 0, uv_pitch: 0, rgba_pitch: size[0] as usize * 4,
        source_width: size[0], source_height: size[1], canvas_width: size[0], inverse: Mat3::IDENTITY,
        motion_transform_offset: 0, motion_transform_count: 0, motion_sample_count: 0,
        opacity: 1., blend_mode: LayerBlendMode::Normal, sample_method: VideoSampleMethod::Bilinear,
        address_mode: TextureAddressMode::Transparent, kind: LayerKind::Rgba, _padding_0: [0; 4],
    };
    let layers = [(params, foreground), (params, overlay)];
    let (gpu_pixels, submitted) = renderer.composite_buffers(&layers, size[0], size[1], 0)?.into_parts();
    let (reference, submitted_reference) = renderer.composite_buffers_with_transforms(&layers, size[0], size[1], 0, &[])?.into_parts();
    submitted.wait()?;
    submitted_reference.wait()?;
    let expected = reference.copy_bytes();
    let actual = gpu_pixels.copy_bytes();
    assert_eq!(Some(expected.len()), Some(actual.len()));
    for (index, (expected, actual)) in expected.iter().zip(&actual).enumerate() {
        assert!(expected.abs_diff(*actual) <= 1, "pixel byte {index} differs: {actual} != {expected}");
    }
    println!("Slang WGSL and native Metal composites agree");
    let frames = VideoToolboxFrames::new(size, ffmpeg::format::Pixel::NV12)?;
    let mut frame = frames.allocate()?;
    renderer.write_video(&gpu_pixels, &frame)?;
    let mut test_readback = ffmpeg::frame::Video::empty();
    let transfer = unsafe { ffmpeg::sys::av_hwframe_transfer_data(test_readback.as_mut_ptr(), frame.as_ptr(), 0) };
    if transfer < 0 { return Err(ffmpeg::Error::from(transfer).to_string()); }
    let start = test_readback.data(0)[0];
    let end = test_readback.data(0)[test_readback.stride(0) * (size[1] as usize - 1)];
    assert!(start > end, "Y-plane row order or conversion failed: first {start}, last {end}");
    println!("Metal wrote the correct orientation into the VideoToolbox IOSurface");
    let codec = ffmpeg::codec::encoder::find_by_name("h264_videotoolbox").ok_or("missing VideoToolbox encoder")?;
    let mut encoder = ffmpeg::codec::Context::new_with_codec(codec).encoder().video().map_err(|error| error.to_string())?;
    encoder.set_width(size[0]);
    encoder.set_height(size[1]);
    encoder.set_format(ffmpeg::format::Pixel::VIDEOTOOLBOX);
    encoder.set_time_base(ffmpeg::Rational(1, 30));
    encoder.set_frame_rate(Some(ffmpeg::Rational(30, 1)));
    encoder.set_flags(ffmpeg::codec::Flags::GLOBAL_HEADER);
    encoder.set_bit_rate(1_000_000);
    frames.attach(&mut encoder)?;
    let mut options = ffmpeg::Dictionary::new();
    options.set("allow_sw", "0");
    let mut encoder = encoder.open_as_with(codec, options).map_err(|error| format!("open hardware H.264 with MP4 headers: {error}"))?;
    frame.set_pts(Some(0));
    encoder.send_frame(&frame).map_err(|error| error.to_string())?;
    encoder.send_eof().map_err(|error| error.to_string())?;
    let mut packet = ffmpeg::Packet::empty();
    encoder.receive_packet(&mut packet).map_err(|error| error.to_string())?;
    assert!(packet.size() > 0);
    println!("VideoToolbox encoded the GPU-produced frame");
    Ok(())
}
