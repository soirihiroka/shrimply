//! Canonical add-item menus and pure item preparation shared by every frontend.
use crate::{TrackKey, TrackKind, selection_state};
use shrimply_project_document::{
    AudioItem, AudioSource, FontFamily, LiveInput, Project, ProjectItem, Time, TrackAddress,
    VideoItem, VideoItemContent,
};
const DEFAULT_GENERATOR_GAIN_DB: f32 = -12.0;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TrackAddAction {
    Comment,
    Import,
    Text,
    Shape,
    Paint,
    Background,
    Scene3d,
    VideoGeneration,
    LiveVideo,
    Browser,
    WebAnimation,
    TextToSpeech,
    Keyboard,
    AudioGenerator,
    AudioGeneration,
    LiveMicrophone,
}

impl TrackAddAction {
    pub const fn label(self, kind: TrackKind) -> &'static str {
        match self {
            Self::Import if matches!(kind, TrackKind::Caption) => "Import Captions…",
            Self::Import => "Import Media…",
            Self::Comment => "Comment",
            Self::Text => "Text",
            Self::Shape => "Shape",
            Self::Paint => "Paint",
            Self::Background => "Background",
            Self::Scene3d => "3D Scene",
            Self::VideoGeneration => "Video Generation",
            Self::LiveVideo => "Live Video",
            Self::Browser => "Browser…",
            Self::WebAnimation => "Web Animation…",
            Self::TextToSpeech => "Text to Speech",
            Self::Keyboard => "Keyboard",
            Self::AudioGenerator => "Audio Generator",
            Self::AudioGeneration => "Audio Generation",
            Self::LiveMicrophone => "Live Microphone",
        }
    }

    pub const fn icon(self) -> &'static str {
        match self {
            Self::Import => "document-open-symbolic",
            Self::Comment => "rich-text-symbolic",
            Self::Text => "text-large-symbolic",
            Self::Shape => "draw-square-symbolic",
            Self::Paint => "applications-graphics-symbolic",
            Self::Background => "preferences-desktop-wallpaper-symbolic",
            Self::Scene3d => "3d-box-symbolic",
            Self::VideoGeneration => "magic-wand-symbolic",
            Self::LiveVideo => "video-camera-symbolic",
            Self::Browser => "network-server-symbolic",
            Self::WebAnimation => "code-symbolic",
            Self::TextToSpeech => "font-x-generic-symbolic",
            Self::Keyboard | Self::AudioGenerator => "sound-symbolic",
            Self::AudioGeneration => "magic-wand-symbolic",
            Self::LiveMicrophone => "audio-input-microphone-symbolic",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TrackAddMenuEntry {
    Action(TrackAddAction),
    Separator,
}

pub const fn track_add_menu(kind: TrackKind) -> &'static [TrackAddMenuEntry] {
    use TrackAddAction::*;
    use TrackAddMenuEntry::*;
    match kind {
        TrackKind::Comment => &[Action(Comment)],
        TrackKind::Caption => &[Action(Import)],
        TrackKind::Video => &[
            Action(Import),
            Separator,
            Action(LiveVideo),
            #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            Action(Browser),
            #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            Action(WebAnimation),
            Separator,
            Action(Text),
            Action(Shape),
            Action(Paint),
            Action(Background),
            Action(Scene3d),
            Action(VideoGeneration),
        ],
        TrackKind::Audio => &[
            Action(Import),
            Separator,
            Action(LiveMicrophone),
            Separator,
            Action(TextToSpeech),
            Action(Keyboard),
            Action(AudioGenerator),
            Action(AudioGeneration),
        ],
    }
}

pub struct TrackAddSettings<'a> {
    pub default_visual_duration: Time,
    pub default_text_font_family: &'a FontFamily,
    pub input: Option<&'a str>,
}

pub fn prepare_track_add(
    project: &Project,
    key: TrackKey,
    action: TrackAddAction,
    position: Time,
    settings: TrackAddSettings<'_>,
) -> Result<Option<(TrackAddress, ProjectItem)>, String> {
    if !track_add_menu(key.kind)
        .iter()
        .any(|entry| matches!(entry, TrackAddMenuEntry::Action(candidate) if *candidate == action))
    {
        return Err("this add action is not available for the selected track kind".into());
    }
    if action == TrackAddAction::Import {
        return Err("choose a source file before adding imported media".into());
    }
    let Some(track_address) = selection_state::track_address(project, key) else {
        return Ok(None);
    };
    let frame_step = project.frame_step();
    let start = position.snapped(frame_step);
    let Some((occupied, next_start)) = project
        .track(&track_address)
        .map(|track| track_span(track.items().map(|item| item.times()), start))
    else {
        return Ok(None);
    };
    if occupied {
        return Ok(None);
    }
    let mut end = start
        .saturating_add(settings.default_visual_duration)
        .snapped(frame_step);
    if let Some(next_start) = next_start {
        end = end.min(next_start);
    }
    if end <= start {
        return Ok(None);
    }

    let video = |item| ProjectItem::Video(Box::new(item));
    let audio = |item| ProjectItem::Audio(Box::new(item));
    let canvas = project.canvas_size;
    let item = match action {
        TrackAddAction::Comment => {
            ProjectItem::Comment(shrimply_project_document::CommentItem::new(
                start,
                end,
                settings.input.unwrap_or_default().to_owned(),
            ))
        }
        TrackAddAction::Text => {
            let mut item = VideoItem::text_item(canvas, start, end);
            if let VideoItemContent::Text(text) = &mut item.content {
                text.font_families = vec![settings.default_text_font_family.clone()];
            }
            video(item)
        }
        TrackAddAction::Shape => video(VideoItem::shape_item(canvas, start, end)),
        TrackAddAction::Paint => video(VideoItem::paint_item(canvas, start, end)),
        TrackAddAction::Background => video(VideoItem::background_item(canvas, start, end)),
        TrackAddAction::Scene3d => video(VideoItem::obj_scene_item(canvas, start, end)),
        TrackAddAction::VideoGeneration => {
            video(VideoItem::video_generation_item(canvas, start, end))
        }
        TrackAddAction::Browser | TrackAddAction::WebAnimation => {
            let url = settings
                .input
                .ok_or("Enter a webpage URL")?
                .to_owned()
                .try_into()?;
            video(VideoItem::web_item(
                canvas,
                start,
                end,
                url,
                action == TrackAddAction::Browser,
            ))
        }
        TrackAddAction::LiveVideo => video(VideoItem::live_video_item(
            canvas,
            start,
            end,
            LiveInput::screen(),
        )),
        TrackAddAction::TextToSpeech => audio(
            AudioItem::builder(start, end)
                .source(AudioSource::Tts(Box::default()))
                .build(),
        ),
        TrackAddAction::Keyboard => audio(
            AudioItem::builder(start, end)
                .source_duration(end.saturating_sub(start))
                .source(AudioSource::Keyboard(Box::default()))
                .build(),
        ),
        TrackAddAction::AudioGenerator => audio(
            AudioItem::builder(start, end)
                .source(AudioSource::Generator(Box::default()))
                .gain_db(DEFAULT_GENERATOR_GAIN_DB)
                .build(),
        ),
        TrackAddAction::AudioGeneration => audio(AudioItem::audio_generation_item(start, end)),
        TrackAddAction::LiveMicrophone => {
            audio(AudioItem::live_audio_item(start, end, LiveInput::default()))
        }
        TrackAddAction::Import => unreachable!(),
    };
    Ok(Some((track_address, item)))
}

/// Insert a generated item into a candidate document. Callers publish its selection
/// only after their history transaction commits.
pub fn insert_track_add(
    project: &mut Project,
    key: TrackKey,
    action: TrackAddAction,
    position: Time,
    settings: TrackAddSettings<'_>,
) -> Result<Option<shrimply_project_document::ItemAddress>, String> {
    let Some((track, item)) = prepare_track_add(project, key, action, position, settings)? else {
        return Ok(None);
    };
    Ok(project.insert_item(&track, item))
}

pub fn track_span(items: impl Iterator<Item = (Time, Time)>, start: Time) -> (bool, Option<Time>) {
    items.fold((false, None), |(occupied, next), (item_start, item_end)| {
        (
            occupied || (start >= item_start && start < item_end),
            if item_start > start {
                Some(next.map_or(item_start, |cur: Time| cur.min(item_start)))
            } else {
                next
            },
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_native_menu_actions_prepare_real_valid_items() {
        for kind in [
            TrackKind::Comment,
            TrackKind::Caption,
            TrackKind::Video,
            TrackKind::Audio,
        ] {
            for entry in track_add_menu(kind) {
                let TrackAddMenuEntry::Action(action) = entry else {
                    continue;
                };
                let mut project = Project::default();
                match kind {
                    TrackKind::Comment => project.comment_tracks.push(Default::default()),
                    TrackKind::Caption => project.caption_tracks.push(Default::default()),
                    TrackKind::Video => project.video_tracks.push(Default::default()),
                    TrackKind::Audio => project.audio_tracks.push(Default::default()),
                }
                project.ensure_ids();
                let prepared = prepare_track_add(
                    &project,
                    TrackKey {
                        kind,
                        track_index: 0,
                    },
                    *action,
                    Time::ZERO,
                    TrackAddSettings {
                        input: Some("http://localhost:5173/"),
                        default_visual_duration: Time::from_seconds(3),
                        default_text_font_family: &FontFamily::Local {
                            name: shrimply_project_document::DEFAULT_TEXT_FONT_FAMILY.into(),
                        },
                    },
                );
                if *action == TrackAddAction::Import {
                    assert!(prepared.is_err());
                    continue;
                }
                let (address, item) = prepared.unwrap().unwrap();
                assert_eq!(item.times(), (Time::ZERO, Time::from_seconds(3)));
                project.insert_item(&address, item).unwrap();
                project.validate().unwrap();
                assert!(
                    prepare_track_add(
                        &project,
                        TrackKey {
                            kind,
                            track_index: 0
                        },
                        *action,
                        Time::ZERO,
                        TrackAddSettings {
                            input: Some("http://localhost:5173/"),
                            default_visual_duration: Time::from_seconds(3),
                            default_text_font_family: &FontFamily::Local {
                                name: shrimply_project_document::DEFAULT_TEXT_FONT_FAMILY.into()
                            }
                        }
                    )
                    .unwrap()
                    .is_none(),
                    "occupied destination must not be overwritten"
                );
            }
        }
    }
}
