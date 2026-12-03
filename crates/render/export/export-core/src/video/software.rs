use super::{ExportRateControl, ExportSettings, ExportVideoCodec, configure_video_encoder};
use ffmpeg::format::Pixel;
use ffmpeg::software::scaling::{Context, flag::Flags};
use ffmpeg_next as ffmpeg;
use shrimply_project_document::Project;

pub(super) fn pixel_format(settings: &ExportSettings) -> Pixel {
    let codec = settings.video_encoder.codec();
    let alpha = settings.background_alpha < u8::MAX
        && super::settings::transparency(
            settings.container,
            codec,
            settings.format_options.prores_profile,
        );
    match codec {
        ExportVideoCodec::ProRes if settings.format_options.prores_profile.has_alpha() => {
            Pixel::YUVA444P10LE
        }
        ExportVideoCodec::ProRes => Pixel::YUV422P10LE,
        ExportVideoCodec::Png | ExportVideoCodec::Apng => Pixel::RGBA,
        ExportVideoCodec::Animation => Pixel::ARGB,
        ExportVideoCodec::Ffv1 => {
            if alpha {
                Pixel::BGRA
            } else {
                Pixel::BGRZ
            }
        }
        ExportVideoCodec::Vp8 | ExportVideoCodec::Vp9 if alpha => Pixel::YUVA420P,
        _ => Pixel::YUV420P,
    }
}

pub(super) fn open(
    project: &Project,
    settings: &ExportSettings,
    global_header: bool,
) -> Result<ffmpeg::codec::encoder::video::Encoder, String> {
    let video_codec = settings.video_encoder.codec();
    let h264 = video_codec == ExportVideoCodec::H264;
    let name = settings.video_encoder.format().ffmpeg;
    let codec = ffmpeg::codec::encoder::find_by_name(name)
        .ok_or_else(|| format!("Software encoder {name} is unavailable"))?;
    let mut encoder = ffmpeg::codec::Context::new_with_codec(codec)
        .encoder()
        .video()
        .map_err(|error| error.to_string())?;
    configure_video_encoder(
        &mut encoder,
        project,
        settings,
        pixel_format(settings),
        global_header,
    )?;

    let mut options = ffmpeg::Dictionary::new();
    if matches!(
        video_codec,
        ExportVideoCodec::Vp8 | ExportVideoCodec::Vp9 | ExportVideoCodec::Av1
    ) {
        match settings.rate_control {
            ExportRateControl::ConstantQuality
            | ExportRateControl::VariableBitrateTargetQuality => {
                options.set("crf", &settings.crf.to_string());
            }
            ExportRateControl::ConstantBitrate => {
                let bitrate = i32::try_from(u64::from(settings.bitrate_kbps) * 1_000)
                    .map_err(|_| "Encoder bitrate exceeds its supported range")?;
                encoder.set_max_bit_rate(bitrate as usize);
                unsafe {
                    let context = &mut *encoder.as_mut_ptr();
                    context.rc_min_rate = i64::from(bitrate);
                    context.rc_buffer_size = bitrate;
                }
            }
            _ => {}
        }
    }
    match video_codec {
        ExportVideoCodec::ProRes => {
            use super::settings::ProResProfile::*;
            options.set(
                "profile",
                match settings.format_options.prores_profile {
                    Proxy => "proxy",
                    Lt => "lt",
                    Standard => "standard",
                    Hq => "hq",
                    Rgba => "4444",
                    RgbaXq => "4444xq",
                },
            );
        }
        ExportVideoCodec::Vp8 | ExportVideoCodec::Vp9 => {
            options.set("auto-alt-ref", "0");
            options.set("cpu-used", "4");
            if video_codec == ExportVideoCodec::Vp9 {
                options.set("row-mt", "1");
            }
            if encoder.format() == Pixel::YUVA420P {
                // Keep color and alpha keyframes aligned for independent seeking.
                let gop = i32::try_from(super::video_gop(settings))
                    .map_err(|_| "Keyframe interval exceeds the VPx encoder's range")?;
                unsafe { (*encoder.as_mut_ptr()).keyint_min = gop };
            }
        }
        ExportVideoCodec::Av1 => {
            options.set("cpu-used", "6");
            options.set("row-mt", "1");
        }
        _ => {}
    }
    if !matches!(video_codec, ExportVideoCodec::H264 | ExportVideoCodec::H265) {
        return encoder
            .open_as_with(codec, options)
            .map_err(|error| format!("Open software encoder {name}: {error}"));
    }
    options.set("preset", "veryfast");
    let mut x265_params = if h264 {
        String::new()
    } else {
        format!(
            "rc-lookahead={}",
            15_u32.max(settings.b_frames.saturating_add(1))
        )
    };
    let peak_kbps = match settings.rate_control {
        ExportRateControl::ConstantQp => {
            options.set("qp", &settings.constant_qp.to_string());
            0
        }
        ExportRateControl::ConstantBitrate => {
            if h264 {
                options.set("x264-params", "filler=1");
            } else {
                x265_params.push_str(":strict-cbr=1");
            }
            settings.bitrate_kbps
        }
        ExportRateControl::VariableBitrate => settings.max_bitrate_kbps,
        ExportRateControl::ConstantQuality => {
            options.set("crf", &settings.crf.to_string());
            settings.max_bitrate_kbps
        }
        ExportRateControl::VariableBitrateTargetQuality => unreachable!("x264 and x265 use CRF"),
        ExportRateControl::Lossless => {
            if h264 {
                options.set("qp", "0");
            } else {
                x265_params.push_str(":lossless=1");
            }
            0
        }
    };
    if !h264 {
        options.set("x265-params", &x265_params);
    }
    if peak_kbps != 0 {
        let peak = i32::try_from(u64::from(peak_kbps) * 1_000)
            .map_err(|_| "Software encoder bitrate exceeds its supported range")?;
        encoder.set_max_bit_rate(peak as usize);
        unsafe { (*encoder.as_mut_ptr()).rc_buffer_size = peak };
    }
    encoder
        .open_as_with(codec, options)
        .map_err(|error| format!("Open software encoder {name}: {error}"))
}

pub fn rgba_to_yuv(
    scaler: &mut Option<Context>,
    rgba: &ffmpeg::frame::Video,
    pixel: Pixel,
    color: ffmpeg::color::Space,
) -> Result<ffmpeg::frame::Video, String> {
    if pixel == Pixel::RGBA {
        return Ok(rgba.clone());
    }
    const SWS_FIXED_POINT_ONE: i32 = 1 << 16;
    let rgb = matches!(pixel, Pixel::ARGB | Pixel::BGRA | Pixel::BGRZ);
    let width = rgba.width();
    let height = rgba.height();
    if scaler.is_none() {
        let mut context = Context::get(
            Pixel::RGBA,
            width,
            height,
            pixel,
            width,
            height,
            Flags::BILINEAR,
        )
        .map_err(|error| error.to_string())?;
        if rgb {
            *scaler = Some(context);
        } else {
            let matrix = match color {
                ffmpeg::color::Space::BT709 => ffmpeg::sys::SWS_CS_ITU709,
                ffmpeg::color::Space::BT470BG => ffmpeg::sys::SWS_CS_ITU601,
                _ => return Err("Unsupported export color matrix".into()),
            };
            let coefficients = unsafe { ffmpeg::sys::sws_getCoefficients(matrix) };
            super::ffmpeg_check(
                unsafe {
                    ffmpeg::sys::sws_setColorspaceDetails(
                        context.as_mut_ptr(),
                        coefficients,
                        1,
                        coefficients,
                        0,
                        0,
                        SWS_FIXED_POINT_ONE,
                        SWS_FIXED_POINT_ONE,
                    )
                },
                "configure BT.709 video conversion",
            )?;
            *scaler = Some(context);
        }
    }
    let mut frame = ffmpeg::frame::Video::new(pixel, width, height);
    scaler
        .as_mut()
        .expect("initialized scaler")
        .run(rgba, &mut frame)
        .map_err(|error| error.to_string())?;
    if !rgb {
        super::set_bt709_frame_metadata(&mut frame);
        frame.set_color_space(color);
    }
    Ok(frame)
}
