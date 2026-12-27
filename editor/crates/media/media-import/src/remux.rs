//! Lossless stream copy for imported timelines and synchronized media.
use super::{OwnedFile, staging};
use ffmpeg_next::{self as ffmpeg, codec, encoder, format, media, sys};
use shrimply_resource_pipeline::CancelToken;
use std::path::Path;

pub(super) fn check_cancellation(cancellation: &CancelToken) -> Result<(), String> {
    if cancellation.is_cancelled() {
        return Err("Media import was cancelled".into());
    }
    Ok(())
}

/// Choose one container for every track. A packet-only probe may leave the
/// pixel format unknown, so MP4 cannot reliably write its video configuration
/// (for example VP9 vpcC). Matroska can keep the original bitstream intact.
fn container(input: &format::context::Input) -> Result<&'static str, String> {
    for (name, extension) in [(c"mp4", "mp4"), (c"matroska", "mkv")] {
        let muxer =
            unsafe { sys::av_guess_format(name.as_ptr(), std::ptr::null(), std::ptr::null()) };
        if muxer.is_null() {
            continue;
        }
        if input.streams().all(|stream| {
            let params = stream.parameters();
            let raw = unsafe { &*params.as_ptr() };
            if extension == "mp4" && params.medium() == media::Type::Video && raw.format < 0 {
                return false;
            }
            unsafe { sys::avformat_query_codec(muxer, raw.codec_id, sys::FF_COMPLIANCE_NORMAL) > 0 }
        }) {
            return Ok(extension);
        }
    }
    Err("Neither MP4 nor Matroska can preserve all the source codecs".into())
}

pub fn remux(
    input: &Path,
    directory: &Path,
    cancellation: &CancelToken,
) -> Result<OwnedFile, String> {
    check_cancellation(cancellation)?;
    let interrupt = cancellation.clone();
    let mut input_context =
        shrimply_media_info::demux::open_with_interrupt(input, move || interrupt.is_cancelled())
            .map_err(|error| format!("could not open {}: {error}", input.display()))?;
    let extension = container(&input_context)?;
    let name = input.file_name().ok_or("Missing media filename")?;
    let (path, _) = staging::create_unique(directory.join(name).with_extension(extension))?;
    let file = OwnedFile::new(path);
    let output = file.path();
    let mut output_context = format::output(output)
        .map_err(|error| format!("could not create {}: {error}", output.display()))?;
    let mut input_time_bases = Vec::with_capacity(input_context.nb_streams() as usize);

    for input_stream in input_context.streams() {
        let parameters = input_stream.parameters();
        let medium = parameters.medium();
        if !matches!(
            medium,
            media::Type::Audio | media::Type::Video | media::Type::Subtitle
        ) {
            return Err(format!(
                "Cannot preserve the {medium:?} stream in {}",
                input.display()
            ));
        }
        if input_stream.metadata().get("alpha_mode") == Some("1") {
            return Err(format!(
                "Remuxing could discard the alpha channel in {}. Relink a compatible source to import this clip.",
                input.display()
            ));
        }
        input_time_bases.push(input_stream.time_base());

        let mut output_stream = output_context
            .add_stream(encoder::find(codec::Id::None))
            .map_err(|error| format!("could not add output stream: {error}"))?;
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

    let mut packet = ffmpeg::Packet::empty();
    loop {
        check_cancellation(cancellation)?;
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
                "Cannot preserve the supplemental packet data in {}, which can include an alpha channel.",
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

    check_cancellation(cancellation)?;
    output_context
        .write_trailer()
        .map_err(|error| format!("could not write {} trailer: {error}", output.display()))?;
    Ok(file)
}
