use shrimply_editor_state::player_state::ProjectChange;
use shrimply_project_document::project::{ItemAddress, TrackAddress};

use crate::{InspectorTarget, model::EditKind};

pub(crate) fn target_change(
    target: &InspectorTarget,
    duration: Option<shrimply_project_document::project::Time>,
    inspector: bool,
) -> ProjectChange {
    let base = ProjectChange {
        duration,
        inspector,
        ..Default::default()
    };
    match target {
        InspectorTarget::Item(ItemAddress::Comment { .. })
        | InspectorTarget::Track(TrackAddress::Comment { .. }) => base,
        InspectorTarget::Transition {
            item: ItemAddress::Comment { .. } | ItemAddress::Caption { .. },
            ..
        } => {
            unreachable!("comments and captions do not have transitions")
        }
        InspectorTarget::Project | InspectorTarget::MediaBin | InspectorTarget::Performance => {
            if inspector {
                ProjectChange {
                    audio: true,
                    audio_beats: true,
                    audio_waveforms: true,
                    video: true,
                    live_preview: true,
                    captions: true,
                    ..base
                }
            } else {
                base
            }
        }
        InspectorTarget::Item(ItemAddress::Audio { .. })
        | InspectorTarget::Track(TrackAddress::Audio { .. }) => ProjectChange {
            audio: true,
            audio_beats: true,
            audio_waveforms: true,
            ..base
        },
        InspectorTarget::Item(ItemAddress::Video { .. }) => ProjectChange {
            video: true,
            live_preview: true,
            ..base
        },
        InspectorTarget::Track(TrackAddress::Video { .. })
        | InspectorTarget::Transition {
            item: ItemAddress::Video { .. },
            ..
        } => ProjectChange {
            video: true,
            ..base
        },
        InspectorTarget::Item(ItemAddress::Caption { .. })
        | InspectorTarget::Track(TrackAddress::Caption { .. }) => ProjectChange {
            captions: true,
            ..base
        },
        InspectorTarget::Transition {
            item: ItemAddress::Audio { .. },
            ..
        } => ProjectChange {
            audio: true,
            ..base
        },
    }
}

pub(crate) fn audio_path_change(
    target: &InspectorTarget,
    path: &str,
    kind: EditKind,
) -> Option<ProjectChange> {
    if !audio_target(target) {
        return None;
    }
    let inspector = kind != EditKind::Live;
    let live_preview = kind == EditKind::Live;
    let base = ProjectChange {
        inspector,
        ..Default::default()
    };
    Some(match path {
        "/enabled" | "/speed_method" => ProjectChange {
            audio: true,
            ..base
        },
        "/beat_detection" => ProjectChange {
            audio_beats: true,
            ..base
        },
        "/track_id" => ProjectChange {
            audio: true,
            audio_beats: true,
            audio_waveforms: true,
            ..base
        },
        "/playback_speed"
        | "/repeat_strategy"
        | "/source/waveform"
        | "/source/frequency_hz"
        | "/source/pulse_width"
        | "/source/seed" => ProjectChange {
            audio: true,
            audio_waveforms: true,
            ..base
        },
        "/source" => base,
        p if matches!(p, "/gain" | "/gain/decibels") || p.starts_with("/modifiers/") => {
            ProjectChange {
                audio: true,
                audio_waveforms: !live_preview,
                live_preview,
                ..base
            }
        }
        _ => return None,
    })
}

pub(crate) fn audio_paths_change<'a>(
    target: &InspectorTarget,
    paths: impl IntoIterator<Item = &'a str>,
    kind: EditKind,
) -> Option<ProjectChange> {
    let mut c = ProjectChange::default();
    for path in paths {
        let next = audio_path_change(target, path, kind)?;
        c.audio |= next.audio;
        c.audio_beats |= next.audio_beats;
        c.audio_waveforms |= next.audio_waveforms;
        c.live_preview |= next.live_preview;
        c.inspector |= next.inspector;
    }
    Some(c)
}

pub(crate) fn audio_scalar_expression_change(target: &InspectorTarget) -> Option<ProjectChange> {
    audio_target(target).then_some(ProjectChange {
        audio: true,
        audio_waveforms: true,
        ..Default::default()
    })
}

pub(crate) fn audio_scalar_graph_change(target: &InspectorTarget) -> Option<ProjectChange> {
    match target {
        InspectorTarget::Item(ItemAddress::Audio { .. }) => Some(ProjectChange {
            audio: true,
            audio_waveforms: true,
            live_preview: true,
            ..Default::default()
        }),
        InspectorTarget::Item(ItemAddress::Video { .. }) => Some(ProjectChange {
            video: true,
            live_preview: true,
            ..Default::default()
        }),
        _ => None,
    }
}

fn audio_target(target: &InspectorTarget) -> bool {
    matches!(
        target,
        InspectorTarget::Item(ItemAddress::Audio { .. })
            | InspectorTarget::Track(TrackAddress::Audio { .. })
    )
}
