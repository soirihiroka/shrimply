use shrimply_asset::Asset;
use shrimply_components_nori::presentation::format_bytes;
use shrimply_media_info::{ExactRatio, ExactTime, FileInfo, StreamInfo};
use shrimply_project_document::project::{AudioSource, ItemRef, Project, VideoItemContent};

use crate::InspectorTarget;

pub mod metadata;

pub const ARTWORK_PREVIEW_HEIGHT: u32 = 220;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MediaInfoPresentation {
    pub artwork: Option<MediaInfoArtwork>,
    pub groups: Vec<MediaInfoGroup>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MediaInfoArtwork {
    pub data: Vec<u8>,
    pub mime_type: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MediaInfoGroup {
    pub title: String,
    pub rows: Vec<MediaInfoRow>,
    source: Option<SourceMetadata>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MediaInfoRow {
    pub label: String,
    pub value: String,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum SourceMetadata {
    None,
    Video(u32),
    Audio(u32),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InspectorMedia {
    pub asset: Asset,
    pub fingerprint: Option<String>,
    pub selected: SourceMetadata,
}

macro_rules! info_rows {
    ($g:expr; $($tt:tt)*) => { info_rows!(@step $g; $($tt)*); };
    (@step $g:expr;) => {};
    (@step $g:expr; $lbl:expr => ? $val:expr; $($rest:tt)*) => {
        if let Some(v) = $val { $g.add($lbl, v); }
        info_rows!(@step $g; $($rest)*);
    };
    (@step $g:expr; $lbl:expr => $val:expr; $($rest:tt)*) => {
        $g.add($lbl, $val);
        info_rows!(@step $g; $($rest)*);
    };
}

pub fn media_info_presentation(
    info: &FileInfo,
    format_date: impl Fn(i64) -> Option<String>,
) -> MediaInfoPresentation {
    let mut groups = Vec::new();
    let mut file = MediaInfoGroup::new("File");
    info_rows!(file;
        "Name" => ? info.file.display_name.as_deref().or(info.file.file_name.as_deref());
        "Extension" => ? info.file.extension.as_deref();
        "Size" => format_bytes(info.file.byte_size);
        "Canonical Path" => ? info.file.canonical_path.as_deref().filter(|p| *p != info.file.path);
        "Created" => ? info.file.created_unix_seconds.and_then(&format_date);
        "Modified" => ? info.file.modified_unix_seconds.and_then(&format_date);
    );
    groups.push(file);

    if let Some(fmt) = &info.container {
        let mut g = MediaInfoGroup::new("Media");
        info_rows!(g;
            "Format" => &fmt.description;
            "Format IDs" => fmt.format_names.join(", ");
            "Known Extensions" => ? (!fmt.extensions.is_empty()).then(|| fmt.extensions.join(", "));
            "MIME Type" => ? (!fmt.mime_types.is_empty()).then(|| fmt.mime_types.join(", "));
            "File Start Time" => ? fmt.start_time.as_ref().map(format_time);
            "File Duration" => ? fmt.duration.as_ref().map(format_time);
            "Bit Rate" => ? fmt.bit_rate.map(format_rate);
            "Streams" => info.streams.len().to_string();
        );
        groups.push(g);
    }

    let tags = &info.common_tags;
    let mut tag_group = MediaInfoGroup::new("Tags");
    info_rows!(tag_group;
        "Title" => ? tags.title.as_deref();
        "Artist" => ? tags.artist.as_deref();
        "Album" => ? tags.album.as_deref();
        "Album Artist" => ? tags.album_artist.as_deref();
        "Genre" => ? tags.genre.as_deref();
        "Year" => ? tags.year.map(|y| y.to_string());
        "Track" => ? tags.track.map(|t| number_of(t, tags.track_total));
        "Disc" => ? tags.disc.map(|d| number_of(d, tags.disc_total));
    );
    if !tag_group.rows.is_empty() {
        groups.push(tag_group);
    }

    if !info.artwork.is_empty() {
        let mut g = MediaInfoGroup::new("Embedded Artwork");
        for a in &info.artwork {
            let dims = a
                .width
                .zip(a.height)
                .map_or_else(String::new, |(w, h)| format!("{w} × {h}, "));
            let depth = a
                .color_depth
                .map_or_else(String::new, |d| format!("{d}-bit, "));
            let desc = a
                .description
                .as_deref()
                .filter(|s| !s.is_empty())
                .map_or_else(String::new, |s| format!(" · {s}"));
            let mime = a.mime_type.as_deref().unwrap_or("unknown type");
            g.add(
                format!("Artwork {}", a.index + 1),
                format!(
                    "{}{desc} · {mime} · {dims}{depth}{}",
                    a.picture_type,
                    format_bytes(a.byte_size as u64)
                ),
            );
        }
        groups.push(g);
    }

    let (mut v_ord, mut a_ord) = (0_u32, 0_u32);
    for stream in &info.streams {
        let source = match stream.kind.as_str() {
            "video" => {
                let s = SourceMetadata::Video(v_ord);
                v_ord = v_ord.saturating_add(1);
                s
            }
            "audio" => {
                let s = SourceMetadata::Audio(a_ord);
                a_ord = a_ord.saturating_add(1);
                s
            }
            _ => SourceMetadata::None,
        };
        groups.push(stream_group(stream, source));
    }

    if !info.chapters.is_empty() {
        let mut g = MediaInfoGroup::new("Chapters");
        for (i, ch) in info.chapters.iter().enumerate() {
            g.add(
                format!("Chapter {}", i + 1),
                format!("{} – {}", format_time(&ch.start), format_time(&ch.end)),
            );
            g.add_tags(&ch.tags);
        }
        groups.push(g);
    }

    if let Some(image) = &info.image {
        let mut g = MediaInfoGroup::new("Image");
        g.add("Image Format", &image.image_type);
        g.add(
            "Pixel Dimensions",
            format!("{} × {}", image.width, image.height),
        );
        for field in &image.exif {
            g.add(format!("{} / {}", field.ifd, field.tag), &field.value);
        }
        groups.push(g);
    }

    if let Some(fmt) = &info.container
        && !fmt.tags.is_empty()
    {
        let mut g = MediaInfoGroup::new("Container Tags");
        g.add_tags(&fmt.tags);
        groups.push(g);
    }
    if !info.tags.is_empty() {
        let mut g = MediaInfoGroup::new("Raw Audio Tags");
        for tag in &info.tags {
            g.add(format!("{} · {}", tag.key, tag.source), &tag.value);
        }
        groups.push(g);
    }
    if !info.diagnostics.is_empty() {
        let mut g = MediaInfoGroup::new("Diagnostics");
        for d in &info.diagnostics {
            g.add("Metadata", d);
        }
        groups.push(g);
    }

    let artwork = info
        .artwork
        .iter()
        .find(|a| a.picture_type == "CoverFront")
        .or_else(|| info.artwork.first())
        .map(|a| MediaInfoArtwork {
            data: a.data.clone(),
            mime_type: a.mime_type.clone(),
        });
    MediaInfoPresentation { artwork, groups }
}

impl MediaInfoGroup {
    fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            rows: Vec::new(),
            source: None,
        }
    }

    fn add(&mut self, label: impl Into<String>, value: impl Into<String>) {
        self.rows.push(MediaInfoRow {
            label: label.into(),
            value: value.into(),
        });
    }

    fn add_tags(&mut self, tags: &[shrimply_media_info::TagValue]) {
        for tag in tags {
            self.add(&tag.key, &tag.value);
        }
    }

    pub fn display_title(&self, selected: SourceMetadata) -> String {
        if self.source == Some(selected) && selected != SourceMetadata::None {
            format!("{} · Selected", self.title)
        } else {
            self.title.clone()
        }
    }
}

fn stream_group(stream: &StreamInfo, source: SourceMetadata) -> MediaInfoGroup {
    let mut g = MediaInfoGroup::new(format!("Stream {} ({})", stream.index + 1, stream.kind));
    g.source = Some(source);
    info_rows!(g;
        "Stream Index" => stream.index.to_string();
        "Stream ID" => stream.id.to_string();
        "Codec" => &stream.codec;
        "Codec Description" => ? stream.codec_description.as_deref();
        "Profile" => ? stream.profile.as_deref();
        "Bit Rate" => ? stream.bit_rate.map(format_rate);
        "Time Base" => ? stream.time_base.as_ref().map(format_ratio);
        "Start Time" => ? stream.start_time.as_ref().map(format_time);
        "Duration" => ? stream.duration.as_ref().map(format_time);
        "Frames" => ? stream.frame_count.map(|n| n.to_string());
        "Disposition" => &stream.disposition;
    );
    if let Some(v) = &stream.video {
        info_rows!(g;
            "Dimensions" => format!("{} × {}", v.width, v.height);
            "Pixel Format" => &v.pixel_format;
            "Frame Rate" => ? v.average_frame_rate.as_ref().map(|r| format!("{} FPS", format_ratio(r)));
            "Nominal Frame Rate" => ? v.nominal_frame_rate.as_ref().map(|r| format!("{} FPS", format_ratio(r)));
            "Pixel Aspect Ratio" => ? v.sample_aspect_ratio.as_ref().map(format_ratio);
            "Color Range" => v.color_range.as_str();
            "Color Space" => v.color_space.as_str();
            "Color Primaries" => v.color_primaries.as_str();
            "Color Transfer" => v.color_transfer.as_str();
            "Chroma Location" => v.chroma_location.as_str();
            "B-Frames" => if v.has_b_frames { "Yes" } else { "No" };
        );
    }
    if let Some(a) = &stream.audio {
        info_rows!(g;
            "Sample Rate" => format!("{} Hz", a.sample_rate);
            "Channels" => a.channels.to_string();
            "Channel Layout" => &a.channel_layout;
            "Sample Format" => &a.sample_format;
            "Frame Size" => a.frame_size.to_string();
        );
    }
    g.add_tags(&stream.tags);
    g
}

pub(crate) fn target_media(project: &Project, target: &InspectorTarget) -> Option<InspectorMedia> {
    let InspectorTarget::Item(address) = target else {
        return None;
    };
    let item = project.item(address)?;
    let file = item.asset()?;
    let selected = match item {
        ItemRef::Audio(i) if matches!(i.source, AudioSource::Media | AudioSource::Tts(_)) => {
            SourceMetadata::Audio(i.track_id)
        }
        ItemRef::Video(i) if !matches!(i.content, VideoItemContent::FoldedSequence(_)) => {
            if matches!(
                i.content,
                VideoItemContent::Media | VideoItemContent::Gif | VideoItemContent::AnimatedImage
            ) {
                SourceMetadata::Video(i.track_id)
            } else {
                SourceMetadata::None
            }
        }
        _ => return None,
    };
    Some(InspectorMedia {
        asset: file.clone(),
        fingerprint: file.snapshot().ok().map(|s| s.cache_key()),
        selected,
    })
}

fn number_of(value: u32, total: Option<u32>) -> String {
    total.map_or_else(|| value.to_string(), |t| format!("{value} of {t}"))
}

fn format_ratio(value: &ExactRatio) -> String {
    if value.denominator == 1 {
        value.numerator.to_string()
    } else {
        format!("{}/{}", value.numerator, value.denominator)
    }
}

fn format_time(value: &ExactTime) -> String {
    format!("{} × {} s", value.value, format_ratio(&value.time_base))
}

fn format_rate(bits_per_second: i64) -> String {
    let bits = bits_per_second.max(0) as u64;
    for (unit_val, unit) in [
        (1_000_000_000, "Gb/s"),
        (1_000_000, "Mb/s"),
        (1_000, "kb/s"),
    ] {
        if bits >= unit_val {
            return format!(
                "{}.{} {unit}",
                bits / unit_val,
                bits % unit_val * 10 / unit_val
            );
        }
    }
    format!("{bits} b/s")
}
