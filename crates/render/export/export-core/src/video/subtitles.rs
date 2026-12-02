use super::{ExportContainer, check_cancelled, mux::StagedTrack, packets, progress::Count};
use ffmpeg_next as ffmpeg;
use shrimply_dependency_queue::TaskContext;
use shrimply_math_core::time_ticks;
use shrimply_project_document::{Project, caption::markup};
use std::{path::Path, sync::atomic::AtomicBool};

const SUBTITLE_TICKS: u32 = 1_000;

pub(super) struct Track {
    parameters: ffmpeg::codec::Parameters,
    language: Option<String>,
    packets: packets::PacketReader,
}

impl Track {
    pub fn add_to(
        self,
        output: &mut ffmpeg::format::context::Output,
    ) -> Result<StagedTrack, String> {
        let mut stream = output.add_stream(None).map_err(|error| error.to_string())?;
        let time_base = ffmpeg::Rational(1, SUBTITLE_TICKS as i32);
        stream.set_parameters(self.parameters);
        stream.set_time_base(time_base);
        if let Some(language) = &self.language {
            let mut metadata = ffmpeg::Dictionary::new();
            metadata.set("language", language);
            stream.set_metadata(metadata);
        }
        Ok(StagedTrack {
            index: stream.index(),
            time_base,
            packets: self.packets,
        })
    }
}

pub(super) fn stage(
    project: &Project,
    container: ExportContainer,
    directory: &Path,
    cancelled: &AtomicBool,
    context: &TaskContext<'_, Count>,
) -> Result<Vec<Track>, String> {
    use ffmpeg::codec::Id;

    let codec = match container {
        ExportContainer::Mp4 => Id::MOV_TEXT,
        ExportContainer::Mkv => Id::SUBRIP,
        ExportContainer::Webm => Id::WEBVTT,
        ExportContainer::Gif => return Err("GIF cannot contain subtitle tracks".into()),
    };
    let enabled = project.caption_tracks.iter().filter(|track| track.enabled);
    let total = enabled.clone().count() as u64;
    let mut tracks = Vec::new();
    for (index, track) in enabled.enumerate() {
        check_cancelled(cancelled)?;
        context.progress(Count {
            current: index as u64,
            total,
            fps_milli: None,
        })?;
        let mut writer = None;
        let mut previous_end = 0;
        for item in &track.items {
            check_cancelled(cancelled)?;
            let text = markup::plain_text(&item.text);
            if text.trim().is_empty() {
                continue;
            }
            let start = time_ticks(item.start, SUBTITLE_TICKS)
                .and_then(|ticks| i64::try_from(ticks).ok())
                .ok_or("Subtitle start out of range")?
                .max(previous_end);
            let end = time_ticks(item.end, SUBTITLE_TICKS)
                .and_then(|ticks| i64::try_from(ticks).ok())
                .ok_or("Subtitle end out of range")?
                .max(start.checked_add(1).ok_or("Subtitle end out of range")?);
            let mut packet = if codec == Id::MOV_TEXT {
                let length = u16::try_from(text.len())
                    .map_err(|_| "MP4 subtitle text exceeds the sample limit")?;
                let mut sample = length.to_be_bytes().to_vec();
                sample.extend_from_slice(text.as_bytes());
                ffmpeg::Packet::copy(&sample)
            } else {
                ffmpeg::Packet::copy(
                    shrimply_caption_export_core::escape_cue_text(&text).as_bytes(),
                )
            };
            packet.set_pts(Some(start));
            packet.set_dts(Some(start));
            packet.set_duration(end - start);
            packet.set_flags(ffmpeg::packet::Flags::KEY);
            if writer.is_none() {
                writer = Some(packets::PacketWriter::new(directory)?);
            }
            writer
                .as_mut()
                .expect("subtitle packet writer")
                .write(&packet)?;
            previous_end = end;
        }
        let Some(writer) = writer else { continue };
        tracks.push(Track {
            parameters: parameters(codec)?,
            language: track.language.clone(),
            packets: writer.finish()?,
        });
    }
    if tracks.is_empty() {
        return Err("There are no nonempty subtitles on enabled tracks to export.".into());
    }
    Ok(tracks)
}

fn parameters(codec: ffmpeg::codec::Id) -> Result<ffmpeg::codec::Parameters, String> {
    if codec != ffmpeg::codec::Id::MOV_TEXT {
        let mut parameters = ffmpeg::codec::Parameters::new();
        parameters.set_medium(ffmpeg::media::Type::Subtitle);
        parameters.set_id(codec);
        return Ok(parameters);
    }
    // Have FFmpeg construct the tx3g sample description for plain timed text.
    let codec = ffmpeg::encoder::find(codec).ok_or("MP4 timed text encoder is unavailable")?;
    let mut encoder = ffmpeg::codec::Context::new_with_codec(codec)
        .encoder()
        .subtitle()
        .map_err(|error| error.to_string())?;
    encoder.set_time_base(ffmpeg::Rational(1, SUBTITLE_TICKS as i32));
    let header = c"[Script Info]\nScriptType: v4.00+\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Sans-serif,18,&H00FFFFFF,&H00FFFFFF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,2,10,10,10,1\n";
    unsafe {
        let context = &mut *encoder.as_mut_ptr();
        context.subtitle_header = ffmpeg::sys::av_strdup(header.as_ptr()).cast();
        if context.subtitle_header.is_null() {
            return Err("Could not allocate the MP4 subtitle header".into());
        }
        context.subtitle_header_size = header.to_bytes().len() as i32;
    }
    encoder
        .open_as(codec)
        .map(ffmpeg::codec::Parameters::from)
        .map_err(|error| error.to_string())
}
