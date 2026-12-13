//! FFmpeg media inspection and remuxing.
mod vp9;

use super::*;
use ffmpeg::{codec, encoder, format, media};
use ffmpeg_next as ffmpeg;
use shrimply_resource_pipeline::CancelToken;
use shrimply_video_decoder::VideoDecoderSession;

pub(super) fn inspect(
    source: Asset,
    snapshot: AssetSnapshot,
    file_kind: FileKind,
) -> Result<MediaInfo, String> {
    if source.has_bound_metadata()
        && let Some(info) = inspect_project_media(&source, &snapshot, file_kind)?
    {
        return Ok(info);
    }
    let path = snapshot.path();
    let vendor = VideoDecoderSession::open_vendor(&snapshot, 0, None, None)?;
    let input = match shrimply_media_info::demux::open_asset_with_interrupt(&snapshot, || false) {
        Ok(input) => Some(input),
        Err(_) if vendor.is_some() => None,
        Err(error) => return Err(format!("could not open {}: {error}", path.display())),
    };
    let mut video_streams = 0;
    let mut video_sizes = Vec::new();
    let mut video_fps = vendor.as_ref().map(VideoDecoderSession::frame_rate);
    let mut audio_streams = 0;
    let mut stream_duration = Time::ZERO;

    for stream in input.iter().flat_map(|input| input.streams()) {
        // Cover art is reported as video, but has no playback timestamps.
        if stream
            .disposition()
            .contains(format::stream::Disposition::ATTACHED_PIC)
        {
            continue;
        }
        match stream.parameters().medium() {
            media::Type::Video if file_kind != FileKind::Audio => {
                video_streams += 1;
                if video_fps.is_none() {
                    let mut rate = stream.avg_frame_rate();
                    if rate.numerator() <= 0 || rate.denominator() <= 0 {
                        rate = stream.rate();
                    }
                    if rate.numerator() > 0 && rate.denominator() > 0 {
                        video_fps = Some(Fraction::new_raw(
                            u64::try_from(rate.numerator()).expect("positive video frame rate"),
                            u64::try_from(rate.denominator()).expect("positive video frame rate"),
                        ));
                    }
                }
                let size = if let Some(vendor) = &vendor
                    && video_streams == 1
                {
                    let (width, height) = vendor.dimensions();
                    UVec2::new(width, height)
                } else {
                    track_dimensions(&snapshot, video_streams - 1, &stream)?
                };
                video_sizes.push(size);
            }
            media::Type::Audio => audio_streams += 1,
            _ => {}
        }
        let base = stream.time_base();
        if stream.duration() > 0 && base.numerator() > 0 && base.denominator() > 0 {
            let ticks_per_second =
                Fraction::new_raw(base.denominator() as u64, base.numerator() as u64);
            let duration = panko_core::time_from_signed_frame(stream.duration(), ticks_per_second)
                .ok_or_else(|| {
                    format!(
                        "{} has a stream duration outside the exact timeline range",
                        path.display()
                    )
                })?;
            stream_duration = stream_duration.max(duration);
        }
    }

    if let Some(vendor) = &vendor
        && video_streams == 0
    {
        let (width, height) = vendor.dimensions();
        video_sizes.push(UVec2::new(width, height));
        video_streams = 1;
    }
    if video_streams == 0 && audio_streams == 0 {
        return Err(format!("{} has no audio or video streams", path.display()));
    }

    let duration = Time::from_fraction(
        input.as_ref().map_or(0, |input| input.duration().max(0)),
        i64::from(ffmpeg::sys::AV_TIME_BASE),
    )
    .max(stream_duration)
    .max(
        vendor
            .as_ref()
            .and_then(VideoDecoderSession::duration)
            .unwrap_or(Time::ZERO),
    );
    snapshot.verify_current()?;
    Ok(av_media_info(
        source,
        snapshot,
        duration,
        video_streams,
        video_sizes,
        video_fps,
        audio_streams,
    ))
}

fn av_media_info(
    source: Asset,
    snapshot: AssetSnapshot,
    duration: Time,
    video_streams: usize,
    video_sizes: Vec<UVec2>,
    video_fps: Option<Fraction>,
    audio_streams: usize,
) -> MediaInfo {
    let mut info = MediaInfo::new(source, snapshot, duration);
    info.visual_kind = (video_streams > 0).then_some(VisualMediaKind::Video);
    info.video_streams = video_streams;
    info.video_sizes = video_sizes;
    info.video_fps = video_fps;
    info.audio_streams = audio_streams;
    info
}

fn inspect_project_media(
    source: &Asset,
    snapshot: &AssetSnapshot,
    file_kind: FileKind,
) -> Result<Option<MediaInfo>, String> {
    let info = shrimply_media_info::inspect(source)?;
    let mut video_sizes = Vec::new();
    let mut video_fps = None;
    let mut audio_streams = 0;
    let mut video_streams = 0;
    for stream in &info.streams {
        if stream.disposition.contains("ATTACHED_PIC") {
            continue;
        }
        match stream.kind.as_str() {
            "audio" => audio_streams += 1,
            "video" if file_kind != FileKind::Audio => {
                video_streams += 1;
                if let Some(video) = stream
                    .video
                    .as_ref()
                    .filter(|video| video.width != 0 && video.height != 0)
                {
                    video_sizes.push(UVec2::new(video.width, video.height));
                    if video_fps.is_none() {
                        video_fps = video
                            .average_frame_rate
                            .as_ref()
                            .or(video.nominal_frame_rate.as_ref())
                            .filter(|rate| rate.numerator > 0 && rate.denominator > 0)
                            .map(|rate| panko_core::fraction_new(rate.numerator, rate.denominator));
                    }
                } else {
                    return Ok(None);
                }
            }
            _ => {}
        }
    }
    if video_streams == 0 && audio_streams == 0 {
        return Ok(None);
    }
    Ok(Some(av_media_info(
        source.clone(),
        snapshot.clone(),
        info.playback_duration().unwrap_or(Time::ZERO),
        video_streams,
        video_sizes,
        video_fps,
        audio_streams,
    )))
}

pub fn video_dimensions(path: &Path, track_id: u32) -> Option<UVec2> {
    ffmpeg::init().ok()?;
    let source = Asset::new(path).snapshot().ok()?;
    if let Some(vendor) = VideoDecoderSession::open_vendor(&source, track_id, None, None)
        .ok()
        .flatten()
    {
        let (width, height) = vendor.dimensions();
        return Some(UVec2::new(width, height));
    }
    let input = shrimply_media_info::demux::open(path).ok()?;
    let stream = input
        .streams()
        .filter(|stream| {
            stream.parameters().medium() == media::Type::Video
                && !stream
                    .disposition()
                    .contains(format::stream::Disposition::ATTACHED_PIC)
        })
        .nth(track_id as usize)?;
    track_dimensions(&source, track_id as usize, &stream).ok()
}

fn track_dimensions(
    source: &AssetSnapshot,
    index: usize,
    stream: &format::stream::Stream<'_>,
) -> Result<UVec2, String> {
    let parameters = stream.parameters();
    let raw = unsafe { &*parameters.as_ptr() };
    if raw.width > 0 && raw.height > 0 {
        return Ok(UVec2::new(raw.width as u32, raw.height as u32));
    }
    use shrimply_video_decoder::{DecoderBackend, NextFrame};
    let mut decoder = VideoDecoderSession::open(
        source,
        index.try_into().map_err(|_| "Video track index overflow")?,
        DecoderBackend::hardware_for_readback,
        None,
    )?;
    match decoder.next_frame([None, None])? {
        NextFrame::Frame((_, frame)) => {
            Ok(UVec2::new(frame.native().width(), frame.native().height()))
        }
        _ => Err(format!(
            "Could not determine video dimensions for {}",
            source.path().display()
        )),
    }
}

pub(super) fn check_cancellation(cancellation: &CancelToken) -> Result<(), String> {
    if cancellation.is_cancelled() {
        return Err("Media import was cancelled".into());
    }
    Ok(())
}

pub fn remux_to_mp4(input: &Path, cancellation: CancelToken) -> Result<OwnedFile, String> {
    remux_to(input, input.with_extension("mp4"), cancellation)
}

pub(super) fn remux_to(
    input: &Path,
    destination: PathBuf,
    cancellation: CancelToken,
) -> Result<OwnedFile, String> {
    let (path, _) = super::staging::create_unique(destination)?;
    let output = OwnedFile::new(path);
    remux(input, output.path(), cancellation)?;
    Ok(output)
}

fn remux(input: &Path, output: &Path, cancellation: CancelToken) -> Result<(), String> {
    let interrupt = cancellation.clone();
    let mut input_context =
        shrimply_media_info::demux::open_with_interrupt(input, move || interrupt.is_cancelled())
            .map_err(|error| format!("could not open {}: {error}", input.display()))?;
    let mut output_context = format::output(output)
        .map_err(|error| format!("could not create {}: {error}", output.display()))?;
    let mut input_time_bases = Vec::with_capacity(input_context.nb_streams() as usize);

    for (input_index, input_stream) in input_context.streams().enumerate() {
        let medium = input_stream.parameters().medium();
        if !matches!(
            medium,
            media::Type::Audio | media::Type::Video | media::Type::Subtitle
        ) {
            return Err(format!(
                "MP4 cannot preserve the {medium:?} stream in {}",
                input.display()
            ));
        }
        if input_stream.metadata().get("alpha_mode") == Some("1") {
            return Err(format!(
                "MP4 stream copying would discard the alpha channel in {}. Relink a compatible source to import this clip.",
                input.display()
            ));
        }
        input_time_bases.push(input_stream.time_base());

        let mut output_stream = output_context
            .add_stream(encoder::find(codec::Id::None))
            .map_err(|error| format!("could not add output stream: {error}"))?;
        let mut parameters = input_stream.parameters();
        if parameters.id() == codec::Id::VP9 && unsafe { (*parameters.as_ptr()).format } < 0 {
            // FFmpeg's packet-only VP9 parser leaves the MP4 configuration incomplete.
            parameters = parameters.clone();
            vp9::complete(input, input_index, &mut parameters, &cancellation)?;
        }
        output_stream.set_parameters(parameters);
        output_stream.set_metadata(input_stream.metadata().to_owned());
        output_stream.set_avg_frame_rate(input_stream.avg_frame_rate());
        unsafe {
            (*output_stream.parameters().as_mut_ptr()).codec_tag = 0;
            (*output_stream.as_mut_ptr()).disposition = (*input_stream.as_ptr()).disposition;
        }
    }

    for chapter in input_context.chapters() {
        let metadata = chapter.metadata();
        output_context
            .add_chapter(
                chapter.id(),
                chapter.time_base(),
                chapter.start(),
                chapter.end(),
                metadata.get("title").unwrap_or(""),
            )
            .map_err(|e| e.to_string())?;
    }
    output_context.set_metadata(input_context.metadata().to_owned());
    output_context
        .write_header()
        .map_err(|error| format!("could not write {} header: {error}", output.display()))?;
    let output_time_bases: Vec<_> = output_context.streams().map(|s| s.time_base()).collect();

    loop {
        check_cancellation(&cancellation)?;
        let mut packet = ffmpeg::Packet::empty();
        match packet.read(&mut input_context) {
            Ok(()) => {}
            Err(ffmpeg::Error::Eof) => break,
            Err(error) => {
                return Err(format!(
                    "could not read {} packet: {error}",
                    input.display()
                ));
            }
        }
        let input_index = packet.stream();
        if packet
            .side_data()
            .any(|data| data.kind() == ffmpeg::packet::side_data::Type::MatroskaBlockAdditional)
        {
            return Err(format!(
                "MP4 cannot preserve the supplemental packet data in {}, which can include an alpha channel.",
                input.display()
            ));
        }
        let output_time_base = *output_time_bases
            .get(input_index)
            .ok_or_else(|| "remux output stream disappeared".to_string())?;
        packet.rescale_ts(input_time_bases[input_index], output_time_base);
        packet.set_position(-1);
        packet
            .write_interleaved(&mut output_context)
            .map_err(|error| format!("could not write {} packet: {error}", output.display()))?;
    }

    check_cancellation(&cancellation)?;
    output_context
        .write_trailer()
        .map_err(|error| format!("could not write {} trailer: {error}", output.display()))
}
