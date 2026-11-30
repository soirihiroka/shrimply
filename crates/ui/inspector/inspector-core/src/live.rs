//! Live-input controls built from schemas reported by the capture providers.
use shrimply_editor_state::live_state::{self, LiveCommand};
use shrimply_editor_state::player_state::{self, ProjectChange};
use shrimply_math_core::Time;
use shrimply_project_document::project::{
    AudioItem, ItemAddress, LiveClip, LiveClipState, LiveDeviceRef, Project, VideoItem, commit_edit,
};
use shrimply_project_types::{
    DeviceFeatureDescriptor, DeviceFeatureKind, DeviceFeatureValue, LiveMediaKind,
};
use shrimply_property_model::timeline_value::{TimelineValue, set_keyframes_enabled};

use crate::{
    ActionButtonStyle, ControlKind, InspectorControl, InspectorControlAction, InspectorController,
    InspectorRuntime, InspectorSection, InspectorTarget, LayeredState, NumberSpec, selector,
    video::VideoCard,
};

const LIVE_PREFIX: &str = "/live/";
const SETTING_PREFIX: &str = "/live/setting/";
const AUTOMATION_SEGMENT: &str = "/source/automation/";

fn record_button_control(state: LiveClipState, has_recorded_file: bool) -> InspectorControl {
    let recording = live_state::is_recording();
    let (label, style, icon) = if recording {
        (
            "Stop",
            ActionButtonStyle::Destructive,
            "media-playback-stop-symbolic",
        )
    } else if state.needs_recording() {
        (
            "Record",
            ActionButtonStyle::Primary,
            "media-record-symbolic",
        )
    } else {
        ("Record", ActionButtonStyle::Flat, "media-record-symbolic")
    };
    let mut control = InspectorControl::new(ControlKind::Action, "/live/record", label)
        .value(label)
        .action(InspectorControlAction::ToggleLiveRecord)
        .action_style(style);
    control.prefix_icon = icon.into();
    if has_recorded_file && !recording {
        control = control
            .secondary_action(InspectorControlAction::ClearLiveRecording)
            .action_icon("edit-clear-symbolic", "Clear Recording");
    }
    control
}

pub fn video_card(item: &VideoItem, runtime: InspectorRuntime) -> Option<VideoCard> {
    Some(VideoCard::new(
        "live-input",
        "Live Input",
        section(
            item.id,
            item.live_item()?,
            item.live_state()?,
            item.has_recorded_live_media(),
            LiveMediaKind::Video,
            runtime,
            shrimply_project_document::project::video_source_time(item, runtime.position),
        ),
    ))
}

pub fn audio_section(item: &AudioItem, runtime: InspectorRuntime) -> Option<InspectorSection> {
    Some(section(
        item.id,
        item.live_item()?,
        item.live_state()?,
        item.has_recorded_live_media(),
        LiveMediaKind::Audio,
        runtime,
        shrimply_project_document::project::audio_source_time(item, runtime.position),
    ))
}

fn section(
    item_id: uuid::Uuid,
    live: &LiveClip,
    state: LiveClipState,
    has_file: bool,
    media: LiveMediaKind,
    runtime: InspectorRuntime,
    recorded_time: Time,
) -> InspectorSection {
    let mut section = InspectorSection::default();
    let mesh = shrimply_project_service::live::snapshot();
    let device = &live.source.device;
    let id = device.encode_key();
    let mut choices: Vec<_> = mesh
        .devices(media)
        .map(|(host, descriptor)| {
            let source = LiveDeviceRef::hosted(
                host.map(|host| host.host_id.clone())
                    .or_else(|| mesh.project_id.map(|_| mesh.local_host_id.clone())),
                (!descriptor.id.is_empty()).then(|| descriptor.id.clone()),
            );
            let label = host.map_or_else(
                || descriptor.name.clone(),
                |host| format!("{} · {}", host.host_name, descriptor.name),
            );
            (source.encode_key(), label)
        })
        .collect();
    let descriptor = mesh.device(
        media,
        device.host_id.as_deref(),
        device.device_id.as_deref(),
    );
    let has_sources = !choices.is_empty();
    if !choices.iter().any(|(value, _)| *value == id) {
        let label = match (has_sources, mesh.project_id.is_some(), &device.host_id) {
            (false, _, _) => "No sources available",
            (true, true, None) => "Choose a source",
            (true, _, _) if descriptor.is_none() => "Source unavailable",
            (true, _, _) => "Default Camera",
        };
        choices.insert(0, (id.clone(), label.into()));
    }
    section.add(
        selector::selector("/live/device", "Source", id, choices)
            .sensitive(has_sources && !live_state::is_recording())
            .immediate_commit("live-device"),
    );
    section.add(record_button_control(state, has_file));

    let telemetry = live_state::telemetry(item_id);
    if let Some(descriptor) = descriptor {
        for feature in &descriptor.features {
            if let Some(control) =
                feature_control(live, media, feature, telemetry.get(&feature.id), runtime)
            {
                section.add(control);
            }
        }
    }
    if has_file && !live.recorded_telemetry.is_empty() {
        for (id, samples) in &live.recorded_telemetry {
            let index = samples.partition_point(|(time, _)| *time <= recorded_time);
            let Some((_, value)) = samples.get(index.saturating_sub(1)) else {
                continue;
            };
            let label = descriptor
                .and_then(|device| device.feature(id))
                .map_or(id.as_str(), |feature| feature.label.as_str());
            let text = match value {
                DeviceFeatureValue::Bool(flag) => flag.to_string(),
                DeviceFeatureValue::Int(number) => number.to_string(),
                DeviceFeatureValue::Float(number) => format!("{number:.2}"),
                DeviceFeatureValue::Choice(choice) => choice.clone(),
                DeviceFeatureValue::Trigger => continue,
            };
            section.add(
                InspectorControl::new(ControlKind::ReadOnly, format!("/live/recorded/{id}"), label)
                    .value(text)
                    .subtitle("Recorded")
                    .read_only(),
            );
        }
    }
    if media == LiveMediaKind::Audio && !has_file {
        section.add(
            InspectorControl::new(ControlKind::Boolean, "/live/audio_monitor", "Monitor Input")
                .value(live_state::is_mic_monitored(item_id).to_string()),
        );
    }
    section
}

fn feature_control(
    live: &LiveClip,
    media: LiveMediaKind,
    feature: &DeviceFeatureDescriptor,
    telemetry: Option<&DeviceFeatureValue>,
    runtime: InspectorRuntime,
) -> Option<InspectorControl> {
    let time = runtime.keyframe_playhead.unwrap_or(Time::ZERO);
    let curve = live.source.automation.get(&feature.id);
    let value = curve
        .and_then(|curve| {
            DeviceFeatureValue::from_f32_for_kind(&feature.kind, curve.value_at(time))
        })
        .or_else(|| live.source.settings.get(&feature.id).cloned())
        .or_else(|| telemetry.and_then(|value| value.validated_for(&feature.kind)))
        .unwrap_or_else(|| feature.default_value());
    let path = if feature.keyframeable && !feature.read_only && feature.numeric_bounds().is_some() {
        let container = if media == LiveMediaKind::Video {
            "content"
        } else {
            "source"
        };
        let id = feature.id.replace('~', "~0").replace('/', "~1");
        format!("/{container}{AUTOMATION_SEGMENT}{id}")
    } else {
        format!("{SETTING_PREFIX}{}", feature.id)
    };
    let label = &feature.label;
    let control = match &feature.kind {
        DeviceFeatureKind::Action { label: action }
            if live.source.is_screen() && feature.id == "pick_screen" =>
        {
            InspectorControl::new(ControlKind::Action, path, action)
                .value(action)
                .action(InspectorControlAction::PickLiveScreen)
        }
        DeviceFeatureKind::Action { .. } => return None,
        DeviceFeatureKind::Bool { .. } => InspectorControl::new(ControlKind::Boolean, path, label)
            .value(value.as_bool()?.to_string())
            .immediate_commit("live-setting"),
        DeviceFeatureKind::Choice { options, .. } if !feature.keyframeable => selector::selector(
            path,
            label,
            value.as_str()?,
            options
                .iter()
                .map(|option| (option.value.clone(), option.label.clone())),
        )
        .immediate_commit("live-setting"),
        DeviceFeatureKind::Int { .. }
        | DeviceFeatureKind::Float { .. }
        | DeviceFeatureKind::Choice { .. } => {
            let (minimum, maximum, drag_step, digits, unit) = feature.numeric_bounds()?;
            if !(minimum.is_finite()
                && maximum.is_finite()
                && minimum <= maximum
                && drag_step.is_finite())
            {
                return None;
            }
            let kind = if feature.read_only {
                ControlKind::ReadOnly
            } else if feature.keyframeable {
                ControlKind::LayeredNumber
            } else {
                ControlKind::Number
            };
            let number = value.as_f64()?;
            let mut control = InspectorControl::new(kind, &path, label)
                .value(format!("{number:.digits$}", digits = digits as usize))
                .number(NumberSpec {
                    minimum,
                    maximum,
                    drag_step,
                    digits: digits as i32,
                    unit: "",
                })
                .suffix(unit.unwrap_or_default())
                .live_commit("live-setting");
            if feature.keyframeable && !feature.read_only {
                control = control.layered(path, curve.map(LayeredState::from).unwrap_or_default());
                control.keyframes_only = true;
                if let Some(curve) = curve {
                    control = control.timeline(
                        curve.id,
                        crate::keyframe_graph::scalar_graph(curve, runtime, f64::from),
                    );
                } else {
                    control = control.subtitle("Follows device settings");
                }
            }
            control
        }
    };
    Some(if feature.read_only {
        control.read_only()
    } else {
        control
    })
}

fn live_item_mut<'a>(
    project: &'a mut Project,
    address: &ItemAddress,
) -> Option<(&'a mut LiveClip, LiveMediaKind)> {
    match address {
        ItemAddress::Video { .. } => Some((
            project.video_item_mut(address)?.live_item_mut()?,
            LiveMediaKind::Video,
        )),
        ItemAddress::Audio { .. } => Some((
            project.audio_item_mut(address)?.live_item_mut()?,
            LiveMediaKind::Audio,
        )),
        _ => None,
    }
}

fn feature_descriptor(
    live: &LiveClip,
    media: LiveMediaKind,
    id: &str,
) -> Result<DeviceFeatureDescriptor, String> {
    let mesh = shrimply_project_service::live::snapshot();
    let device = &live.source.device;
    mesh.device(
        media,
        device.host_id.as_deref(),
        device.device_id.as_deref(),
    )
    .and_then(|descriptor| descriptor.feature(id))
    .filter(|feature| !feature.read_only)
    .cloned()
    .ok_or_else(|| "The device control is unavailable".into())
}

impl InspectorController {
    pub(crate) fn set_live_field(
        &self,
        target: &InspectorTarget,
        path: &str,
        value: &str,
    ) -> Option<Result<(), String>> {
        if !path.starts_with(LIVE_PREFIX) {
            return None;
        }
        Some((|| {
            let InspectorTarget::Item(address) = target else {
                return Err("live settings require an item target".into());
            };
            if path == "/live/audio_monitor" {
                let enabled = value.parse::<bool>().map_err(|error| error.to_string())?;
                live_state::set_mic_monitored(address.item_id(), enabled);
                return Ok(());
            }
            let mut project = self.project.borrow_mut();
            let (live, media) =
                live_item_mut(&mut project, address).ok_or("Live clip is unavailable")?;
            if path == "/live/device" {
                let device = LiveDeviceRef::decode_key(value);
                if live.source.device == device {
                    return Ok(());
                }
                if live_state::is_recording() {
                    return Err("Stop recording before changing the source".into());
                }
                let mesh = shrimply_project_service::live::snapshot();
                if (mesh.project_id.is_some() && device.host_id.is_none())
                    || mesh
                        .device(
                            media,
                            device.host_id.as_deref(),
                            device.device_id.as_deref(),
                        )
                        .is_none()
                {
                    return Err("The selected source is unavailable".into());
                }
                live.source = shrimply_project_document::LiveInput::new(device);
            } else {
                let id = path
                    .strip_prefix(SETTING_PREFIX)
                    .ok_or("Unknown live setting")?;
                let feature = feature_descriptor(live, media, id)?;
                if feature.keyframeable {
                    return Err("Enable keyframes to override the device setting".into());
                }
                let parsed = match &feature.kind {
                    DeviceFeatureKind::Bool { .. } => {
                        value.parse().ok().map(DeviceFeatureValue::Bool)
                    }
                    DeviceFeatureKind::Int { .. } => {
                        value.parse().ok().map(DeviceFeatureValue::Int)
                    }
                    DeviceFeatureKind::Float { .. } => {
                        value.parse().ok().map(DeviceFeatureValue::Float)
                    }
                    DeviceFeatureKind::Choice { .. } => {
                        Some(DeviceFeatureValue::Choice(value.to_owned()))
                    }
                    DeviceFeatureKind::Action { .. } => None,
                }
                .and_then(|value| value.validated_for(&feature.kind))
                .ok_or("Invalid device control value")?;
                if live.source.settings.get(id) == Some(&parsed) {
                    return Ok(());
                }
                live.source.settings.insert(id.into(), parsed);
            }
            commit_edit(&project, "edit-live-input");
            drop(project);
            self.refresh_live_input(media);
            Ok(())
        })())
    }

    pub(crate) fn set_live_keyframes(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        enabled: bool,
    ) -> Option<Result<(), String>> {
        let path = control
            .path
            .strip_prefix("/content")
            .or_else(|| control.path.strip_prefix("/source"))?;
        let id = path
            .strip_prefix(AUTOMATION_SEGMENT)?
            .replace("~1", "/")
            .replace("~0", "~");
        let id = id.as_str();
        Some((|| {
            let InspectorTarget::Item(address) = target else {
                return Err("live settings require an item target".into());
            };
            let mut project = self.project.borrow_mut();
            let time = project
                .keyframe_time(address, player_state::current_time(&self.player_state))
                .unwrap_or(Time::ZERO)
                .max(Time::ZERO);
            let (live, media) =
                live_item_mut(&mut project, address).ok_or("Live clip is unavailable")?;
            let feature = feature_descriptor(live, media, id)?;
            if !feature.keyframeable {
                return Err("Device control does not support keyframes".into());
            }
            if enabled {
                if live.source.automation.contains_key(id) {
                    return Ok(());
                }
                let value = live_state::telemetry(address.item_id())
                    .get(id)
                    .and_then(DeviceFeatureValue::as_f32)
                    .or_else(|| feature.default_value().as_f32())
                    .ok_or("Device control value is unavailable")?;
                let mut timeline = TimelineValue::new_const(value);
                set_keyframes_enabled(&mut timeline, time, value, true);
                live.source.automation.insert(id.to_owned(), timeline);
            } else if live.source.automation.remove(id).is_none() {
                return Ok(());
            }
            commit_edit(&project, "keyframe-live-input");
            drop(project);
            self.refresh_live_input(media);
            Ok(())
        })())
    }

    fn refresh_live_input(&self, media: LiveMediaKind) {
        player_state::refresh_project(
            &self.player_state,
            ProjectChange {
                video: media == LiveMediaKind::Video,
                audio: media == LiveMediaKind::Audio,
                inspector: true,
                ..Default::default()
            },
        );
    }

    pub(crate) fn activate_live_action(
        &self,
        target: &InspectorTarget,
        action: InspectorControlAction,
    ) -> Option<Result<(), String>> {
        match action {
            InspectorControlAction::ToggleLiveRecord => {
                live_state::push_command(LiveCommand::ToggleRecord);
                Some(Ok(()))
            }
            InspectorControlAction::ClearLiveRecording => {
                let InspectorTarget::Item(address) = target else {
                    return Some(Err("clear recording requires an item".into()));
                };
                let mut project = self.project.borrow_mut();
                let (video, audio) = match address {
                    ItemAddress::Video { .. } => {
                        let Some(item) = project.video_item_mut(address) else {
                            return Some(Err("video item is no longer available".into()));
                        };
                        item.clear_live_recording();
                        (true, false)
                    }
                    ItemAddress::Audio { .. } => {
                        let Some(item) = project.audio_item_mut(address) else {
                            return Some(Err("audio item is no longer available".into()));
                        };
                        item.clear_live_recording();
                        (false, true)
                    }
                    _ => return Some(Err("item does not support live recording".into())),
                };
                commit_edit(&project, "clear-live-recording");
                drop(project);
                player_state::refresh_project(
                    &self.player_state,
                    ProjectChange {
                        video,
                        audio,
                        audio_waveforms: audio,
                        inspector: true,
                        ..Default::default()
                    },
                );
                Some(Ok(()))
            }
            InspectorControlAction::PickLiveScreen => {
                let InspectorTarget::Item(address) = target else {
                    return Some(Err("screen picker requires an item".into()));
                };
                live_state::push_command(LiveCommand::PickScreen(address.item_id()));
                Some(Ok(()))
            }
            _ => None,
        }
    }
}
