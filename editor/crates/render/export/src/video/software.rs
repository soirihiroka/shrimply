use super::{ExportRateControl, ExportSettings, ExportVideoCodec, configure_video_encoder};
use ffmpeg::format::Pixel;
use ffmpeg::software::scaling::{Context, flag::Flags};
use ffmpeg_next as ffmpeg;
use shrimply_project_document::Project;

pub(super) fn pixel_format(settings: &ExportSettings) -> Pixel {
    use ExportVideoCodec::*;
    let codec = settings.video_encoder.codec();
    let prores = settings.format_options.prores_profile;
    let alpha = settings.background_alpha < u8::MAX
        && super::settings::transparency(settings.container, codec, prores);
    match codec {
        ProRes if prores.has_alpha() => Pixel::YUVA444P10LE,
        ProRes => Pixel::YUV422P10LE,
        Png | Apng => Pixel::RGBA,
        Animation => Pixel::ARGB,
        Ffv1 => {
            if alpha {
                Pixel::BGRA
            } else {
                Pixel::BGRZ
            }
        }
        Vp8 | Vp9 if alpha => Pixel::YUVA420P,
        _ => Pixel::YUV420P,
    }
}

fn set_peak_bitrate(
    encoder: &mut ffmpeg::codec::encoder::video::Video,
    kbps: u32,
    cbr_min: bool,
) -> Result<(), String> {
    let bps = i32::try_from(u64::from(kbps) * 1_000)
        .map_err(|_| "Encoder bitrate exceeds its supported range")?;
    encoder.set_max_bit_rate(bps as usize);
    unsafe {
        let ctx = &mut *encoder.as_mut_ptr();
        ctx.rc_buffer_size = bps;
        if cbr_min {
            ctx.rc_min_rate = i64::from(bps);
        }
    }
    Ok(())
}

pub(super) fn open(
    project: &Project,
    settings: &ExportSettings,
    global_header: bool,
) -> Result<super::OpenVideoEncoder, String> {
    use ExportRateControl::*;
    use ExportVideoCodec::*;
    let codec = settings.video_encoder.codec();
    let h264 = codec == H264;
    super::open_video_encoder(
        settings.video_encoder.format().ffmpeg,
        |encoder, options| {
            configure_video_encoder(
                encoder,
                project,
                settings,
                pixel_format(settings),
                global_header,
            )?;
            match codec {
                ProRes => options.set(
                    "profile",
                    settings.format_options.prores_profile.as_ffmpeg(),
                ),
                Vp8 | Vp9 | Av1 => {
                    match settings.rate_control {
                        ConstantQuality | VariableBitrateTargetQuality => {
                            options.set("crf", &settings.crf.to_string());
                        }
                        ConstantBitrate => set_peak_bitrate(encoder, settings.bitrate_kbps, true)?,
                        _ => {}
                    }
                    if codec == Av1 {
                        options.set("cpu-used", "6");
                        options.set("row-mt", "1");
                    } else {
                        options.set("auto-alt-ref", "0");
                        options.set("cpu-used", "4");
                        if codec == Vp9 {
                            options.set("row-mt", "1");
                        }
                        if encoder.format() == Pixel::YUVA420P {
                            let gop = i32::try_from(super::video_gop(settings))
                                .map_err(|_| "Keyframe interval exceeds the VPx encoder's range")?;
                            unsafe { (*encoder.as_mut_ptr()).keyint_min = gop };
                        }
                    }
                }
                H264 | H265 => {
                    options.set("preset", "veryfast");
                    let mut x265 = if h264 {
                        String::new()
                    } else {
                        format!(
                            "rc-lookahead={}",
                            15_u32.max(settings.b_frames.saturating_add(1))
                        )
                    };
                    let peak = match settings.rate_control {
                        ConstantQp => {
                            options.set("qp", &settings.constant_qp.to_string());
                            0
                        }
                        ConstantBitrate => {
                            if h264 {
                                options.set("x264-params", "filler=1");
                            } else {
                                x265.push_str(":strict-cbr=1");
                            }
                            settings.bitrate_kbps
                        }
                        VariableBitrate => settings.max_bitrate_kbps,
                        ConstantQuality => {
                            options.set("crf", &settings.crf.to_string());
                            settings.max_bitrate_kbps
                        }
                        VariableBitrateTargetQuality => unreachable!("x264 and x265 use CRF"),
                        Lossless => {
                            if h264 {
                                options.set("qp", "0");
                            } else {
                                x265.push_str(":lossless=1");
                            }
                            0
                        }
                    };
                    if !h264 {
                        options.set("x265-params", &x265);
                    }
                    if peak != 0 {
                        set_peak_bitrate(encoder, peak, false)?;
                    }
                }
                _ => {}
            }
            Ok(())
        },
    )
}

pub(crate) fn rgba_to_yuv(
    scaler: &mut Option<Context>,
    rgba: &ffmpeg::frame::Video,
    pixel: Pixel,
    color: ffmpeg::color::Space,
) -> Result<ffmpeg::frame::Video, String> {
    const SWS_FIXED_POINT_ONE: i32 = 1 << 16;
    let rgb = matches!(pixel, Pixel::ARGB | Pixel::BGRA | Pixel::BGRZ);
    let (w, h) = (rgba.width(), rgba.height());
    if scaler.is_none() {
        let mut ctx = Context::get(Pixel::RGBA, w, h, pixel, w, h, Flags::BILINEAR)
            .map_err(|e| e.to_string())?;
        if !rgb {
            let matrix = match color {
                ffmpeg::color::Space::BT709 => ffmpeg::sys::SWS_CS_ITU709,
                ffmpeg::color::Space::BT470BG => ffmpeg::sys::SWS_CS_ITU601,
                _ => return Err("Unsupported export color matrix".into()),
            };
            let coeffs = unsafe { ffmpeg::sys::sws_getCoefficients(matrix) };
            super::ffmpeg_check(
                unsafe {
                    ffmpeg::sys::sws_setColorspaceDetails(
                        ctx.as_mut_ptr(),
                        coeffs,
                        1,
                        coeffs,
                        0,
                        0,
                        SWS_FIXED_POINT_ONE,
                        SWS_FIXED_POINT_ONE,
                    )
                },
                "configure BT.709 video conversion",
            )?;
        }
        *scaler = Some(ctx);
    }
    let mut frame = ffmpeg::frame::Video::new(pixel, w, h);
    scaler
        .as_mut()
        .expect("scaler")
        .run(rgba, &mut frame)
        .map_err(|e| e.to_string())?;
    if !rgb {
        super::set_bt709_frame_metadata(&mut frame);
        frame.set_color_space(color);
    }
    Ok(frame)
}
