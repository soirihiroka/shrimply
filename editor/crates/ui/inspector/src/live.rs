//! Live-input controls built from schemas reported by the capture providers.
use panko_core::Time;
use shrimply_editor_state::live_state::{self, LiveCommand};
use shrimply_editor_state::playback_state::{self, ProjectChange};
use shrimply_project_document::project::{
    AudioItem, ItemAddress, LiveAutomation, LiveClip, LiveDeviceRef, Project, VideoItem,
    commit_edit,
};
use shrimply_project_types::{
    DeviceFeatureDescriptor, DeviceFeatureKind, DeviceFeatureValue, LiveMediaKind,
};
use shrimply_property_model::timeline_value::{
    TimelineBool, TimelineValue, TimelineValueType, set_expression_enabled, set_keyframes_enabled,
};

use crate::{
    BasicInspectorAction, ControlKind, InspectorControl, InspectorControlAction,
    InspectorController, InspectorItem, InspectorRuntime, InspectorSection, InspectorTarget,
    LayeredState, NumberSpec, item::HeaderAction, selector,
};

const LIVE_PREFIX: &str = "/live/";
const SETTING_PREFIX: &str = "/live/setting/";
const AUTOMATION_SEGMENT: &str = "/source/automation/";

#[derive(Clone, Copy)]
pub(crate) enum AutomationEdit {
    Auto(bool),
    Number(f32),
    Boolean(bool),
    Keyframes(bool),
    Expression(bool),
}

fn edit_curve_mode<T: TimelineValueType>(
    curve: &mut TimelineValue<T>,
    time: Time,
    edit: AutomationEdit,
    default_expression: &str,
) -> bool {
    match edit {
        AutomationEdit::Keyframes(enabled) => {
            let value = curve.value_at(time);
            set_keyframes_enabled(curve, time, value, enabled)
        }
        AutomationEdit::Expression(enabled) => {
            set_expression_enabled(curve, enabled, default_expression)
        }
        _ => false,
    }
}

pub(crate) fn automation_id(path: &str) -> Option<String> {
    path.strip_prefix("/content")
        .or_else(|| path.strip_prefix("/source"))?
        .strip_prefix(AUTOMATION_SEGMENT)
        .map(|id| id.replace("~1", "/").replace("~0", "~"))
}

fn recording_actions(
    address: &ItemAddress,
    live: &LiveClip,
    has_file: bool,
    available: bool,
) -> Vec<HeaderAction<BasicInspectorAction>> {
    use BasicInspectorAction::Live;
    use InspectorControlAction as A;
    let active = live_state::recording(address.item_id());
    let record = |manual, icon, tooltip| {
        let stopping = active
            .as_ref()
            .is_some_and(|r| r.manual == manual && r.sequence_path == address.sequence_path());
        HeaderAction {
            icon: if stopping {
                "media-playback-stop-symbolic"
            } else {
                icon
            },
            tooltip: if stopping { "Stop Recording" } else { tooltip },
            sensitive: stopping || (available && active.is_none()),
            activate: Live(A::ToggleLiveRecord { manual }),
        }
    };
    let mut actions = if has_file && active.is_none() {
        vec![HeaderAction {
            icon: "user-trash-symbolic",
            tooltip: "Delete Recording",
            sensitive: true,
            activate: Live(A::ClearLiveRecording),
        }]
    } else {
        vec![
            record(false, "media-record-symbolic", "Record Clip"),
            record(true, "circle-arrow-symbolic", "Record Until Stopped"),
        ]
    };
    actions.push(HeaderAction {
        icon: "edit-undo-symbolic",
        tooltip: "Reset Live Input",
        sensitive: active.is_none()
            && !(live.source.settings.is_empty()
                && live.source.automation.is_empty()
                && live.source.automatic.is_empty()),
        activate: Live(A::ResetLiveInput),
    });
    actions
}

pub fn video_card(
    address: &ItemAddress,
    item: &VideoItem,
    runtime: InspectorRuntime,
) -> Option<InspectorItem> {
    Some(card(
        address,
        item.live_item()?,
        item.has_recorded_live_media(),
        LiveMediaKind::Video,
        runtime,
    ))
}

pub fn audio_card(
    address: &ItemAddress,
    item: &AudioItem,
    runtime: InspectorRuntime,
) -> Option<InspectorItem> {
    Some(card(
        address,
        item.live_item()?,
        item.has_recorded_live_media(),
        LiveMediaKind::Audio,
        runtime,
    ))
}

fn card(
    address: &ItemAddress,
    live: &LiveClip,
    has_file: bool,
    media: LiveMediaKind,
    runtime: InspectorRuntime,
) -> InspectorItem {
    let item_id = address.item_id();
    let mut section = InspectorSection::default();
    let mesh = shrimply_project_service::live::snapshot();
    let device = &live.source.device;
    let id = device.encode_key();
    let mut choices: Vec<_> = mesh
        .devices(media)
        .map(|(host, descriptor)| {
            let source = LiveDeviceRef::hosted(
                host.map(|h| h.host_id.clone())
                    .or_else(|| mesh.project_id.map(|_| mesh.local_host_id.clone())),
                (!descriptor.id.is_empty()).then(|| descriptor.id.clone()),
            );
            let label = if mesh.project_id.is_some() {
                let owner = host.map_or(mesh.local_host_name.as_str(), |h| h.host_name.as_str());
                format!("{} ({owner})", descriptor.name)
            } else {
                descriptor.name.clone()
            };
            (source.encode_key(), label)
        })
        .collect();
    let descriptor = mesh_device(&mesh, media, device);
    let has_sources = !choices.is_empty();
    if !choices.iter().any(|(v, _)| *v == id) {
        let label = match (has_sources, mesh.project_id.is_some(), &device.host_id) {
            (false, _, _) => "No sources available",
            (true, true, None) => "Choose a source",
            (true, _, _) if descriptor.is_none() => "Source unavailable",
            (true, _, _) => "Default Camera",
        };
        choices.insert(0, (id.clone(), label.into()));
    }
    let mut source = selector::selector("/live/device", "Source", id, choices)
        .sensitive(has_sources && source_change_allowed(item_id, descriptor.is_some()))
        .immediate_commit("live-device");
    if descriptor.is_some()
        && let Some([width, height]) = mesh
            .active_sessions
            .iter()
            .find(|s| {
                s.item_id == item_id
                    && s.host_id == device.host_id.as_deref().unwrap_or(&mesh.local_host_id)
            })
            .and_then(|s| s.capture_size())
    {
        source = source.subtitle(format!("{width} × {height} px"));
    }
    section.add(source);

    let telemetry = live_state::telemetry(item_id);
    if let Some(descriptor) = descriptor {
        for feature in descriptor
            .features
            .iter()
            .filter(|f| !descriptor.is_linked_auto(&f.id))
        {
            if feature.id == "pick_screen" && (has_file || live_state::recording(item_id).is_some())
            {
                continue;
            }
            if let Some(c) = feature_control(
                live,
                media,
                feature,
                telemetry.get(&feature.id),
                None,
                runtime,
            ) {
                section.add(c);
            }
        }
    }
    if has_file {
        for recorded in live.recorded_controls.values() {
            if let Some(c) = feature_control(
                live,
                media,
                &recorded.feature,
                None,
                Some(&recorded.curve),
                runtime,
            ) {
                section.add(c.subtitle("Recorded"));
            }
        }
    }
    if media == LiveMediaKind::Audio && !has_file {
        section.add(
            InspectorControl::new(ControlKind::Boolean, "/live/audio_monitor", "Monitor Input")
                .value(live_state::is_mic_monitored(item_id).to_string()),
        );
    }
    #[cfg(target_os = "android")]
    if !has_file
        && let Some(d) = descriptor
        && d.device_type == "android_camera"
        && device.targets_host(&mesh.local_host_id, mesh.project_id.is_some())
    {
        section.add(
            InspectorControl::new(
                ControlKind::Boolean,
                "/live/camera",
                if mesh.project_id.is_some() {
                    "Share Camera with Project"
                } else {
                    "Enable Camera"
                },
            )
            .value(live_state::camera_enabled(item_id, &d.id).to_string()),
        );
    }
    InspectorItem::new("live-input", "Live Input", section).actions(recording_actions(
        address,
        live,
        has_file,
        descriptor.is_some(),
    ))
}

fn source_change_allowed(item_id: uuid::Uuid, selected_source_available: bool) -> bool {
    live_state::recording(item_id).is_none() || !selected_source_available
}

fn feature_control(
    live: &LiveClip,
    media: LiveMediaKind,
    feature: &DeviceFeatureDescriptor,
    telemetry: Option<&DeviceFeatureValue>,
    recorded: Option<&LiveAutomation>,
    runtime: InspectorRuntime,
) -> Option<InspectorControl> {
    if !feature.is_adjustable() {
        return None;
    }
    let time = runtime.keyframe_playhead.unwrap_or(Time::ZERO);
    let curve = recorded.or_else(|| live.source.manual_curve(&feature.id));
    let value = curve
        .and_then(|c| c.value_at(&feature.kind, time))
        .or_else(|| live.source.settings.get(&feature.id).cloned())
        .or_else(|| telemetry.and_then(|v| v.validated_for(&feature.kind)))
        .unwrap_or_else(|| feature.default_value());
    let path = if feature.supports_automation() {
        let container = if media == LiveMediaKind::Video {
            "content"
        } else {
            "source"
        };
        let id = feature.id.replace('~', "~0").replace('/', "~1");
        if recorded.is_some() {
            format!("/{container}/recorded_controls/{id}/curve")
        } else {
            format!("/{container}{AUTOMATION_SEGMENT}{id}")
        }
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
        DeviceFeatureKind::Bool { .. } => {
            let auto = feature.supports_automation();
            let mut control = InspectorControl::new(
                if auto {
                    ControlKind::LayeredBoolean
                } else {
                    ControlKind::Boolean
                },
                &path,
                label,
            )
            .value(value.as_bool()?.to_string())
            .immediate_commit("live-setting");
            if auto {
                let timeline = match curve {
                    Some(LiveAutomation::Boolean(c)) => Some(c),
                    _ => None,
                };
                control =
                    control.layered(path, timeline.map(LayeredState::from).unwrap_or_default());
                if let Some(timeline) = timeline {
                    control = control.timeline(
                        timeline.id,
                        crate::keyframe_graph::step_graph(timeline, runtime),
                    );
                }
            }
            control
        }
        DeviceFeatureKind::Choice { options, .. } if !feature.keyframeable => selector::selector(
            path,
            label,
            value.as_str()?,
            options.iter().map(|o| (o.value.clone(), o.label.clone())),
        )
        .immediate_commit("live-setting"),
        DeviceFeatureKind::Int { .. }
        | DeviceFeatureKind::Float { .. }
        | DeviceFeatureKind::Choice { .. } => {
            let (minimum, maximum, drag_step, digits, _) = feature.numeric_bounds()?;
            if !(minimum.is_finite()
                && maximum.is_finite()
                && minimum < maximum
                && drag_step.is_finite())
            {
                return None;
            }
            let number = value.as_f64()?;
            let mut control = InspectorControl::new(
                if feature.keyframeable {
                    ControlKind::LayeredNumber
                } else {
                    ControlKind::Number
                },
                &path,
                label,
            )
            .value(format!("{number:.digits$}", digits = digits as usize))
            .number(NumberSpec {
                minimum,
                maximum,
                drag_step,
                digits: digits as i32,
                unit: "",
            })
            .live_commit("live-setting");
            if feature.keyframeable {
                let timeline = match curve {
                    Some(LiveAutomation::Number(c)) => Some(c),
                    _ => None,
                };
                control =
                    control.layered(path, timeline.map(LayeredState::from).unwrap_or_default());
                if recorded.is_none() {
                    control.automatic = Some(timeline.is_none());
                }
                if let Some(curve) = timeline {
                    control = control.timeline(
                        curve.id,
                        crate::keyframe_graph::scalar_graph(curve, runtime, f64::from),
                    );
                }
            }
            control
        }
    };
    Some(control)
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

fn mesh_device<'a>(
    mesh: &'a shrimply_project_service::live::MeshSnapshot,
    media: LiveMediaKind,
    device: &LiveDeviceRef,
) -> Option<&'a shrimply_project_types::LiveDeviceDescriptor> {
    mesh.device(
        media,
        device.host_id.as_deref(),
        device.device_id.as_deref(),
    )
}

fn feature_descriptor(
    live: &LiveClip,
    media: LiveMediaKind,
    id: &str,
) -> Result<DeviceFeatureDescriptor, String> {
    let mesh = shrimply_project_service::live::snapshot();
    mesh_device(&mesh, media, &live.source.device)
        .and_then(|d| d.feature(id))
        .filter(|f| f.is_adjustable())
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
                live_state::set_mic_monitored(
                    address.item_id(),
                    value
                        .parse()
                        .map_err(|e: std::str::ParseBoolError| e.to_string())?,
                );
                return Ok(());
            }
            let mut project = self.project.borrow_mut();
            let (live, media) =
                live_item_mut(&mut project, address).ok_or("Live clip is unavailable")?;
            #[cfg(target_os = "android")]
            if path == "/live/camera" {
                let mesh = shrimply_project_service::live::snapshot();
                let device = &live.source.device;
                let descriptor = mesh_device(&mesh, media, device)
                    .filter(|d| {
                        d.device_type == "android_camera"
                            && device.targets_host(&mesh.local_host_id, mesh.project_id.is_some())
                    })
                    .ok_or("Choose a local camera first")?;
                let enable = value.parse::<bool>().map_err(|e| e.to_string())?;
                live_state::set_camera(enable.then(|| (address.item_id(), descriptor.id.clone())));
                return Ok(());
            }
            if path == "/live/device" {
                let device = LiveDeviceRef::decode_key(value);
                if live.source.device == device {
                    return Ok(());
                }
                let mesh = shrimply_project_service::live::snapshot();
                if !source_change_allowed(
                    address.item_id(),
                    mesh_device(&mesh, media, &live.source.device).is_some(),
                ) {
                    return Err("Stop recording before changing the source".into());
                }
                if (mesh.project_id.is_some() && device.host_id.is_none())
                    || mesh_device(&mesh, media, &device).is_none()
                {
                    return Err("The selected source is unavailable".into());
                }
                live.source = shrimply_project_document::LiveInput::new(device);
                if media == LiveMediaKind::Video {
                    live_state::push_command(LiveCommand::VideoSourceChanged(address.item_id()));
                }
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
                .and_then(|v| v.validated_for(&feature.kind))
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

    pub fn set_control_auto(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        automatic: bool,
    ) -> Result<(), String> {
        self.edit_live_automation(target, control, AutomationEdit::Auto(automatic))
            .ok_or("Device control does not support Auto")?
    }

    pub(crate) fn edit_live_automation(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        edit: AutomationEdit,
    ) -> Option<Result<(), String>> {
        let id = automation_id(&control.path)?;
        let id = id.as_str();
        Some((|| {
            let InspectorTarget::Item(address) = target else {
                return Err("live settings require an item target".into());
            };
            let mut project = self.project.borrow_mut();
            let time = project
                .keyframe_time(address, playback_state::current_time(&self.playback_state))
                .unwrap_or(Time::ZERO)
                .max(Time::ZERO);
            let frame_step = project.frame_step();
            let (live, media) =
                live_item_mut(&mut project, address).ok_or("Live clip is unavailable")?;
            let feature = feature_descriptor(live, media, id)?;
            if !feature.supports_automation() {
                return Err("Device control does not support automation".into());
            }
            let changed = if matches!(edit, AutomationEdit::Auto(true)) {
                live.source.automation.contains_key(id) && live.source.automatic.insert(id.into())
            } else {
                let was_auto = live.source.manual_curve(id).is_none();
                if was_auto
                    && matches!(
                        edit,
                        AutomationEdit::Keyframes(false) | AutomationEdit::Expression(false)
                    )
                {
                    return Ok(());
                }
                if !live.source.automation.contains_key(id) {
                    let current = live
                        .source
                        .settings
                        .get(id)
                        .cloned()
                        .or_else(|| {
                            live_state::telemetry(address.item_id())
                                .get(id)
                                .and_then(|v| v.validated_for(&feature.kind))
                        })
                        .unwrap_or_else(|| feature.default_value());
                    let curve = match current {
                        DeviceFeatureValue::Bool(v) => {
                            LiveAutomation::Boolean(TimelineValue::new_const(TimelineBool::from(v)))
                        }
                        _ => LiveAutomation::Number(TimelineValue::new_const(
                            current
                                .as_f32()
                                .ok_or("Device control value is unavailable")?,
                        )),
                    };
                    live.source.automation.insert(id.to_owned(), curve);
                }
                live.source.automatic.remove(id);
                let timeline = live
                    .source
                    .automation
                    .get_mut(id)
                    .expect("device automation");
                let default_expr = control.kind.default_expression();
                let edited = match (timeline, edit) {
                    (LiveAutomation::Number(c), AutomationEdit::Number(v)) => {
                        crate::keyframe_model::set_scalar_value(c, time, v)
                    }
                    (LiveAutomation::Boolean(c), AutomationEdit::Boolean(v)) => {
                        crate::keyframe_model::set_discrete_value(c, time, v.into(), frame_step)
                    }
                    (LiveAutomation::Number(c), mode) => {
                        edit_curve_mode(c, time, mode, default_expr)
                    }
                    (LiveAutomation::Boolean(c), mode) => {
                        edit_curve_mode(c, time, mode, default_expr)
                    }
                };
                was_auto || edited
            };
            if !changed || matches!(edit, AutomationEdit::Number(_)) {
                return Ok(());
            }
            commit_edit(&project, "edit-live-input");
            drop(project);
            self.refresh_live_input(media);
            Ok(())
        })())
    }

    fn refresh_live_input(&self, media: LiveMediaKind) {
        self.refresh(ProjectChange {
            video: media == LiveMediaKind::Video,
            audio: media == LiveMediaKind::Audio,
            inspector: true,
            ..Default::default()
        });
    }

    pub(crate) fn activate_live_action(
        &self,
        target: &InspectorTarget,
        action: InspectorControlAction,
    ) -> Option<Result<(), String>> {
        use InspectorControlAction as A;
        if !matches!(
            action,
            A::ToggleLiveRecord { .. }
                | A::ResetLiveInput
                | A::ClearLiveRecording
                | A::PickLiveScreen
        ) {
            return None;
        }
        Some((|| {
            let InspectorTarget::Item(address) = target else {
                return Err("Live settings require an item target".into());
            };
            match action {
                A::ToggleLiveRecord { manual } => {
                    live_state::push_command(LiveCommand::ToggleRecord {
                        address: address.clone(),
                        manual,
                    });
                }
                A::PickLiveScreen => {
                    live_state::push_command(LiveCommand::PickScreen(address.item_id()))
                }
                A::ResetLiveInput => {
                    if live_state::recording(address.item_id()).is_some() {
                        return Err("Stop recording before resetting the source".into());
                    }
                    let mut project = self.project.borrow_mut();
                    let (live, media) =
                        live_item_mut(&mut project, address).ok_or("Live clip is unavailable")?;
                    live.source =
                        shrimply_project_document::LiveInput::new(live.source.device.clone());
                    commit_edit(&project, "reset-live-input");
                    drop(project);
                    self.refresh_live_input(media);
                }
                A::ClearLiveRecording => {
                    if live_state::recording(address.item_id()).is_some() {
                        return Err("Stop recording before deleting its media".into());
                    }
                    let mut project = self.project.borrow_mut();
                    let (video, audio) = match address {
                        ItemAddress::Video { .. } => {
                            project
                                .video_item_mut(address)
                                .ok_or("video item is no longer available")?
                                .clear_live_recording();
                            (true, false)
                        }
                        ItemAddress::Audio { .. } => {
                            project
                                .audio_item_mut(address)
                                .ok_or("audio item is no longer available")?
                                .clear_live_recording();
                            (false, true)
                        }
                        _ => return Err("item does not support live recording".into()),
                    };
                    commit_edit(&project, "clear-live-recording");
                    drop(project);
                    self.refresh(ProjectChange {
                        video,
                        audio,
                        audio_waveforms: audio,
                        inspector: true,
                        ..Default::default()
                    });
                }
                _ => unreachable!(),
            }
            Ok(())
        })())
    }
}
