use super::*;
use crate::project::{ItemAddress, ItemKind, ItemRef, TrackAddress};
use crate::timeline_operation::SequenceTimeline;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub enum TimelineContextTarget {
    Header,
    Playhead {
        position: Time,
    },
    Item {
        address: ItemAddress,
        folded: bool,
    },
    Track {
        address: TrackAddress,
        key: Option<TrackKey>,
    },
    Gap,
}

#[derive(Default)]
pub(super) struct Context {
    pub menu: ContextMenu,
    pub touch: bool,
    pub point: Vec2,
    pub item: Option<ItemAddress>,
    pub track: Option<TrackAddress>,
    pub folded_track: Option<TrackAddress>,
    pub file: Option<PathBuf>,
    pub at_top: bool,
    pub selected: Vec<ItemAddress>,
    pub tracks: Vec<TrackAddress>,
    pub focus: Option<ItemAddress>,
    pub scope: project::SequenceScopeId,
    pub split_time: Option<Time>,
    pub playhead_track: Option<TrackAddress>,
    recording_sources: Option<(TrackKind, Vec<Option<String>>)>,
}

#[derive(Default)]
struct MenuSections(Vec<ContextMenuSection>);

impl MenuSections {
    fn actions(&mut self, actions: &[ContextMenuAction]) {
        if !actions.is_empty() {
            self.0.push(
                actions
                    .iter()
                    .map(|&a| ContextMenuEntry::Action(ContextMenuItem::new(a)))
                    .collect(),
            );
        }
    }

    fn enabled(&mut self, actions: &[(ContextMenuAction, bool)]) {
        self.0.push(
            actions
                .iter()
                .map(|&(a, on)| ContextMenuEntry::Action(ContextMenuItem::enabled(a, on)))
                .collect(),
        );
    }

    fn add_tracks(&mut self) {
        use ContextMenuAction as A;
        self.actions(&[
            A::AddCommentTrack,
            A::AddCaptionTrack,
            A::AddVideoTrack,
            A::AddAudioTrack,
        ]);
    }

    fn media_for_kind(
        &mut self,
        kind: TrackKind,
        beat: Option<ContextMenuAction>,
        remove_silences: bool,
    ) {
        use ContextMenuAction as A;
        match kind {
            TrackKind::Comment => {}
            TrackKind::Caption => self.actions(&[A::GenerateSpeech]),
            TrackKind::Video => self.actions(&[A::CopyFrame, A::SaveFrame]),
            TrackKind::Audio => {
                let mut items = Vec::with_capacity(4);
                items.extend(beat);
                items.extend([A::ExportAudio, A::Transcribe]);
                if remove_silences {
                    items.push(A::RemoveSilences);
                }
                self.actions(&items);
            }
        }
    }
}

impl Scene {
    fn refresh_inspector(&self) {
        player_state::refresh_project(
            &self.player,
            ProjectChange {
                inspector: true,
                ..Default::default()
            },
        );
    }

    pub(super) fn capture_context_selection(&mut self) {
        let project = self.project.borrow();
        self.context.selected = selection_state::selected_item_addresses(&self.selection, &project);
        self.context.tracks = selection_state::selected_track_addresses(&self.selection, &project);
        self.context.focus = selection_state::focused_item_address(&self.selection, &project);
        self.context.scope = selection_state::active_scope(&self.selection);
    }

    pub fn context_target(&self, point: Vec2) -> Option<TimelineContextTarget> {
        if !self.pointer_in_viewport(point) || self.scrollbar_at(point).is_some() {
            return None;
        }
        let (x, y) = (f64::from(point.x), f64::from(point.y));
        if y < RULER_HEIGHT && x < self.view.timeline_x() {
            return Some(TimelineContextTarget::Header);
        }
        let position = player_state::current_time(&self.player);
        if crate::math::playhead_handle_contains(self.view, position, x, y) {
            return Some(TimelineContextTarget::Playhead { position });
        }
        if y < RULER_HEIGHT {
            return None;
        }
        let project = self.project.borrow();
        if let Some(hit) = folded_sequence::hit_projected_item(&project, self.view, x, y) {
            return Some(TimelineContextTarget::Item {
                address: hit.key,
                folded: true,
            });
        }
        if let Some(hit) = items::hit_item_at(&project, self.view, x, y)
            && let Some(address) = selection_state::item_address(&project, hit)
        {
            return Some(TimelineContextTarget::Item {
                address,
                folded: false,
            });
        }
        if x < self.view.timeline_x()
            && let Some(row) = crate::math::track_row_at_y(y + self.view.scroll_y)
                .and_then(|r| crate::rows::rows(&project).into_iter().nth(r))
        {
            return Some(TimelineContextTarget::Track {
                address: row.address,
                key: row.root_key,
            });
        }
        Some(TimelineContextTarget::Gap)
    }

    pub fn context_item(&self) -> Option<&ItemAddress> {
        self.context.item.as_ref()
    }

    pub fn context_track(&self) -> Option<&TrackAddress> {
        self.context
            .track
            .as_ref()
            .or(self.context.folded_track.as_ref())
    }

    pub fn context_menu_checked(&self, action: ContextMenuAction) -> Option<bool> {
        match action {
            ContextMenuAction::ShowTools => Some(self.show_tools),
            ContextMenuAction::ShowTrackControls => Some(self.show_track_controls),
            ContextMenuAction::ShowAudioMonitor => Some(self.show_audio_monitor),
            ContextMenuAction::ShowBeats => Some(self.beat_grid_enabled),
            _ => None,
        }
    }

    pub fn prepare_context_menu_for_input(&mut self, point: Vec2, touch: bool) -> ContextMenu {
        self.prepare_context_menu_with_sources(point, touch, |kind| match kind {
            #[cfg(not(target_arch = "wasm32"))]
            TrackKind::Audio => {
                shrimply_audio_engine::recording::input_devices().unwrap_or_else(|error| {
                    tracing::warn!(%error, "Could not list audio inputs");
                    Vec::new()
                })
            }
            _ => Vec::new(),
        })
    }

    pub fn recording_source(&self, kind: TrackKind) -> Option<&str> {
        match kind {
            TrackKind::Audio => self.audio_source.as_deref(),
            TrackKind::Video => self.video_source.as_deref(),
            _ => None,
        }
    }

    pub fn prepare_context_menu_with_sources(
        &mut self,
        point: Vec2,
        touch: bool,
        sources: impl FnOnce(TrackKind) -> Vec<(String, String)>,
    ) -> ContextMenu {
        use ContextMenuAction as A;
        self.pointer_cancelled();
        self.view.selection = None;
        self.context = Context {
            point,
            touch,
            ..Default::default()
        };

        let recording = match track_controls::track_button_at(
            &self.project.borrow(),
            self.view,
            f64::from(point.x),
            f64::from(point.y),
        ) {
            Some((_, TrackLabelAction::AudioRecord)) if self.recording_available.0 => {
                Some((TrackKind::Audio, "Default Audio Input", &self.audio_source))
            }
            Some((_, TrackLabelAction::VideoRecord)) if self.recording_available.1 => Some((
                TrackKind::Video,
                if cfg!(target_arch = "wasm32") {
                    "Default Camera"
                } else {
                    "Screen Recording"
                },
                &self.video_source,
            )),
            _ => None,
        };
        if let Some((kind, default, selected)) = recording {
            let mut names = vec![shrimply_i18n::text(default).into_owned()];
            let mut list = vec![None];
            for (id, name) in sources(kind) {
                list.push(Some(id));
                names.push(name);
            }
            let items = list
                .iter()
                .enumerate()
                .map(|(i, src)| {
                    ContextMenuEntry::Action(ContextMenuItem {
                        action: A::SelectRecordingSource(i),
                        enabled: true,
                        checked: Some(src == selected),
                    })
                })
                .collect();
            self.context.recording_sources = Some((kind, list));
            self.context.menu = ContextMenu {
                sections: vec![items],
                source_names: names,
            };
            return self.context.menu.clone();
        }
        let Some(target) = self.context_target(point) else {
            return ContextMenu::default();
        };
        let project = self.project.borrow();
        let mut sections = MenuSections::default();
        match target {
            TimelineContextTarget::Header => {
                self.context.at_top = true;
                sections.add_tracks();
                sections.0.push(
                    A::VISIBILITY
                        .into_iter()
                        .map(|action| {
                            ContextMenuEntry::Action(ContextMenuItem {
                                action,
                                enabled: true,
                                checked: self.context_menu_checked(action),
                            })
                        })
                        .collect(),
                );
            }
            TimelineContextTarget::Playhead { position } => {
                let scope = SequenceTimeline::new(selection_state::active_scope(&self.selection));
                let selected = selection_state::selected_item_addresses(&self.selection, &project);
                let grouped = items::expand_grouped_item_addresses(&scope, &project, &selected);
                let spanning = |a: &ItemAddress| {
                    scope
                        .timeline_item_times(&project, a)
                        .is_some_and(|(s, e)| s < position && position < e)
                };
                self.context.split_time = Some(position);
                sections.enabled(&[
                    (A::SplitSelected, grouped.iter().any(spanning)),
                    (A::SplitAll, scope.items(&project).iter().any(spanning)),
                ]);
                let mut tracks =
                    selection_state::selected_track_addresses(&self.selection, &project);
                if tracks.is_empty() {
                    for address in &selected {
                        let t = address.track();
                        if !tracks.contains(&t) {
                            tracks.push(t);
                        }
                    }
                    if tracks.is_empty()
                        && let Some(track) =
                            selection_state::focused_track_address(&self.selection, &project)
                    {
                        tracks.push(track);
                    }
                }
                if let [address] = tracks.as_slice()
                    && let Some(key) = selection_state::track_key(&project, address)
                {
                    self.context.playhead_track = Some(address.clone());
                    let mut actions = vec![A::AddToTrack];
                    if key.kind == TrackKind::Audio && self.recording_available.0 {
                        actions.push(A::RecordAudio);
                    }
                    if key.kind == TrackKind::Video && self.recording_available.1 {
                        actions.push(A::RecordVideo);
                    }
                    sections.actions(&actions);
                }
            }
            TimelineContextTarget::Item { address, folded } => {
                let preserve_tracks = !folded
                    && address.kind() == ItemKind::Audio
                    && selection_state::selected_track_addresses(&self.selection, &project)
                        .contains(&address.track());
                if !preserve_tracks {
                    let scope = SequenceTimeline::for_item(&project, &address)
                        .expect("hit item has a valid scope");
                    let mut selected: Vec<_> =
                        selection_state::selected_item_addresses(&self.selection, &project)
                            .into_iter()
                            .filter(|item| scope.contains_item(&project, item))
                            .collect();
                    if !selected.contains(&address) {
                        selected = items::expand_grouped_item_addresses(
                            &scope,
                            &project,
                            std::slice::from_ref(&address),
                        );
                    }
                    selection_state::set_selected_item_addresses(
                        &self.selection,
                        &project,
                        selected,
                        Some(address.clone()),
                    );
                }
                let selected = selection_state::selected_item_addresses(&self.selection, &project);
                let clipboard = self.property_clipboard.borrow();
                let replace = clipboard.can_replace_properties(&project, &selected);
                let modifiers = clipboard.can_append_modifiers(&project, &selected);
                let folder = crate::drop_area::folder_reference(&project, &address).is_some();
                self.context.file = match project.item(&address) {
                    Some(ItemRef::Video(i)) if i.uses_file_asset() => {
                        Some(i.file.path().to_owned())
                    }
                    Some(ItemRef::Audio(i)) if i.uses_file_asset() => {
                        Some(i.file.path().to_owned())
                    }
                    _ => None,
                };
                self.context.item = Some(address.clone());
                if folded {
                    sections.actions(&[A::MoveOutOfSequence]);
                    sections.actions(&[A::InspectProperties]);
                    let mut grouping = Vec::new();
                    if selected.len() >= 2 {
                        grouping.push(A::Group);
                    }
                    if selected
                        .iter()
                        .any(|i| items::item_address_group_id(&project, i).is_some())
                    {
                        grouping.push(A::Ungroup);
                    }
                    sections.actions(&grouping);
                    if folder {
                        sections.actions(&[A::AddFolderTrackTop, A::AddFolderTrackBottom]);
                    }
                    sections.enabled(&[
                        (A::ReplaceProperties, replace),
                        (A::PasteModifiers, modifiers),
                    ]);
                } else {
                    let kind = address.kind();
                    sections.actions(&[A::InspectProperties, A::Copy, A::Cut]);
                    if matches!(kind, ItemKind::Video | ItemKind::Audio) {
                        sections.enabled(&[
                            (A::ReplaceProperties, replace),
                            (A::PasteModifiers, modifiers),
                        ]);
                    }
                    if self.context.file.is_some() {
                        sections.actions(&[A::ShowInFolder]);
                    }
                    let mut seq = Vec::new();
                    if selected.len() >= 2
                        && selected
                            .iter()
                            .all(|i| matches!(i.kind(), ItemKind::Video | ItemKind::Audio))
                    {
                        seq.push(A::FoldSequence);
                    }
                    if folder && items::item_address_group_id(&project, &address).is_some() {
                        seq.push(A::UnlinkFolder);
                    }
                    if folder {
                        seq.extend([A::AddFolderTrackTop, A::AddFolderTrackBottom]);
                    }
                    sections.actions(&seq);
                    if selected
                        .iter()
                        .any(|a| matches!(a.kind(), ItemKind::Audio | ItemKind::Video))
                    {
                        sections.actions(&[A::AdjustClipSpeed]);
                    }
                    let beat = if selected
                        .iter()
                        .any(|a| project.audio_item(a).is_some_and(|i| !i.beat_detection))
                    {
                        A::EnableBeatDetection
                    } else {
                        A::DisableBeatDetection
                    };
                    sections.media_for_kind(kind, Some(beat), kind == ItemKind::Audio);
                }
            }
            TimelineContextTarget::Track { address, key } => {
                if let Some(key) = key {
                    if !selection_state::selected_track_addresses(&self.selection, &project)
                        .contains(&address)
                    {
                        selection_state::set_selected_tracks(&self.selection, vec![key], Some(key));
                    }
                    self.context.track = Some(address);
                    sections.actions(&[A::InspectProperties]);
                    let can_remove = key.kind == TrackKind::Audio
                        && selection_state::selected_tracks(&self.selection)
                            .iter()
                            .any(|k| {
                                k.kind == TrackKind::Audio
                                    && project
                                        .audio_tracks
                                        .get(k.track_index)
                                        .is_some_and(|t| !t.items.is_empty())
                            });
                    sections.media_for_kind(key.kind, None, can_remove);
                    if key.kind == TrackKind::Audio {
                        let db = project.audio_tracks[key.track_index].gain_db;
                        sections.0.push(vec![ContextMenuEntry::Control(
                            ContextMenuControl::AudioTrackGain { db },
                        )]);
                    }
                    sections.add_tracks();
                    sections.actions(&[A::DeleteTrack]);
                } else {
                    self.context.folded_track = Some(address);
                    sections.actions(&[A::InspectProperties]);
                    sections.actions(&[A::DeleteFoldedTrack]);
                }
            }
            TimelineContextTarget::Gap => {
                if f64::from(point.x) < self.view.timeline_x() {
                    selection_state::set_selected_items(&self.selection, Vec::new(), None);
                }
                sections.add_tracks();
            }
        }
        let paste = ContextMenuEntry::Action(ContextMenuItem::new(A::Paste));
        self.context.menu.sections = sections.0;
        if self.context.menu.actions().any(|i| i.action == A::Cut) {
            self.context.menu.sections[0].push(paste);
        } else {
            self.context.menu.sections.insert(0, vec![paste]);
        }
        let menu = self.context.menu.clone();
        drop(project);
        self.capture_context_selection();
        menu
    }

    pub fn context_file_path(&self) -> Option<PathBuf> {
        self.context.file.clone()
    }

    pub(super) fn validate_context(&self) -> Result<(), String> {
        let project = self.project.borrow();
        let missing_item = self
            .context
            .selected
            .iter()
            .chain(&self.context.item)
            .any(|a| project.item(a).is_none());
        let missing_track = self
            .context
            .tracks
            .iter()
            .chain(&self.context.track)
            .chain(&self.context.folded_track)
            .chain(&self.context.playhead_track)
            .any(|a| project.track(a).is_none());
        if missing_item || missing_track {
            return Err("The context-menu selection was removed while the menu was open".into());
        }
        Ok(())
    }

    pub fn activate_context_menu_action(
        &mut self,
        action: ContextMenuAction,
    ) -> Result<Option<ContextMenuRequest>, String> {
        if !self
            .context
            .menu
            .actions()
            .any(|i| i.action == action && i.enabled)
        {
            return Err("Context-menu action is unavailable".into());
        }
        if let ContextMenuAction::SelectRecordingSource(index) = action {
            let (kind, sources) = self
                .context
                .recording_sources
                .take()
                .ok_or("The recording source menu is closed")?;
            let source = sources
                .into_iter()
                .nth(index)
                .ok_or("Invalid recording source")?;
            match kind {
                TrackKind::Audio => self.audio_source = source,
                TrackKind::Video => self.video_source = source,
                _ => unreachable!("recording track kind"),
            }
            return Ok(None);
        }
        if !ContextMenuAction::VISIBILITY.contains(&action) {
            self.validate_context()?;
        }
        self.dispatch_context_action(action)
    }

    pub(super) fn dispatch_context_action(
        &mut self,
        action: ContextMenuAction,
    ) -> Result<Option<ContextMenuRequest>, String> {
        if ContextMenuAction::VISIBILITY.contains(&action) {
            if action == ContextMenuAction::ShowBeats {
                preferences::set_timeline_beat_grid(&self.preferences, !self.beat_grid_enabled);
            } else {
                preferences::update_editor_layout(&self.preferences, |layout| match action {
                    ContextMenuAction::ShowTools => {
                        layout.timeline_tools_visible = !layout.timeline_tools_visible
                    }
                    ContextMenuAction::ShowTrackControls => {
                        layout.timeline_track_controls_visible =
                            !layout.timeline_track_controls_visible
                    }
                    ContextMenuAction::ShowAudioMonitor => {
                        layout.timeline_audio_monitor_visible =
                            !layout.timeline_audio_monitor_visible
                    }
                    _ => unreachable!("timeline layout visibility"),
                })?;
            }
            self.apply_preferences(&preferences::snapshot(&self.preferences));
            self.media_refresh.redraw.set(true);
            return Ok(None);
        }
        if !self.context.tracks.is_empty() {
            selection_state::set_selected_track_addresses(
                &self.selection,
                &self.project.borrow(),
                self.context.tracks.clone(),
                self.context.tracks.first().cloned(),
            );
        } else {
            selection_state::set_selected_item_addresses(
                &self.selection,
                &self.project.borrow(),
                self.context.selected.clone(),
                self.context.focus.clone(),
            );
        }
        use ContextMenuAction as A;
        use ContextMenuRequest as R;
        let request = match action {
            A::AddToTrack | A::RecordAudio | A::RecordVideo => {
                let position = self
                    .context
                    .split_time
                    .ok_or("playhead insertion position is unavailable")?;
                let address = self
                    .context
                    .playhead_track
                    .as_ref()
                    .ok_or("no single track is active")?;
                let key = selection_state::track_key(&self.project.borrow(), address)
                    .ok_or("playhead target track is unavailable")?;
                match action {
                    A::AddToTrack => {
                        self.pending.track_add_menu = Some(TrackAddMenuRequest {
                            key,
                            touch: self.context.touch,
                            point: self.context.point,
                            button_bounds: None,
                            import_targets: vec![key],
                            position,
                        });
                    }
                    A::RecordAudio if self.recording_available.0 => {
                        self.pending.audio_record = Some(TrackRecordingRequest { key, position });
                    }
                    A::RecordVideo if self.recording_available.1 => {
                        self.pending.video_record = Some(TrackRecordingRequest { key, position });
                    }
                    _ => return Err("recording service is unavailable".into()),
                }
                self.media_refresh.redraw.set(true);
                None
            }
            A::SplitSelected | A::SplitAll => {
                self.split_context_items(action == A::SplitAll)?;
                None
            }
            A::InspectProperties => {
                self.refresh_inspector();
                None
            }
            A::DeleteTrack => self.key_action(KeyAction::Delete { ripple: false })?,
            A::Copy | A::Cut => {
                let project = self.project.borrow();
                self.clipboard = items::copy_items(&project, &self.context.selected).map(Rc::new);
                if self.clipboard.is_none() {
                    return Err("No timeline items are selected to copy".into());
                }
                let mut prop_clip = self.property_clipboard.borrow_mut();
                if let Some(focus) = &self.context.focus {
                    prop_clip.copy_item(&project, focus);
                } else {
                    prop_clip.clear();
                }
                drop((prop_clip, project));
                if action == A::Cut {
                    self.delete_context_items()?;
                }
                self.refresh_inspector();
                Some(R::SetTimelineClipboardMarker)
            }
            A::Paste => Some(R::PasteFromClipboard),
            A::AdjustClipSpeed => Some(R::AdjustClipSpeed),
            A::ShowInFolder => Some(R::ShowInFolder),
            A::CopyFrame | A::SaveFrame => {
                let sel = if self.context.track.is_some() {
                    VideoFrameSelection::Tracks
                } else {
                    VideoFrameSelection::Items
                };
                Some(if action == A::CopyFrame {
                    R::CopyFrame(sel)
                } else {
                    R::SaveFrame(sel)
                })
            }
            A::ExportAudio => Some(R::ExportAudio),
            A::Transcribe => Some(R::Transcribe),
            A::RemoveSilences => Some(R::RemoveSilences),
            A::GenerateSpeech => Some(R::GenerateSpeech),
            A::DeleteFoldedTrack => {
                let track = self
                    .context
                    .folded_track
                    .as_ref()
                    .ok_or("No nested track is selected")?;
                let count = self
                    .project
                    .borrow()
                    .track(track)
                    .map(|t| t.items().count())
                    .ok_or("Nested track was removed")?;
                if count == 0 {
                    self.delete_context_folded_track()?;
                    None
                } else {
                    Some(R::DeleteFoldedTrack { clip_count: count })
                }
            }
            _ => {
                self.edit_context(action)?;
                None
            }
        };
        Ok(request)
    }
}
