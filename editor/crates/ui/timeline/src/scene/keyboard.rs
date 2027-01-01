use super::*;
use crate::project::ItemAddress;
use crate::timeline_operation::SequenceTimeline;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TimelineCommand {
    Context(ContextMenuAction),
    Tool(TimelineTool),
    ToggleTool,
    SplitAtCursor,
    TrimStart,
    TrimEnd,
    Duplicate,
    SelectAll,
    Deselect,
    SelectForward,
    ToggleEnabled,
    AddComment,
    ApplyAudioTransition,
    PreviousEdit,
    NextEdit,
    ClipStart,
    ClipEnd,
    ScrollUp,
    ScrollDown,
    Fit,
    ZoomIn,
    ZoomOut,
    ResetTrackHeight,
    Split,
    SplitLeft,
    RippleTrim,
    RippleTrimEnd,
    Delete,
    RippleCut,
    Zoom,
}

pub struct TrackDeletion {
    tracks: Vec<project::TrackAddress>,
}

impl Scene {
    pub fn key_action(
        &mut self,
        action: TimelineCommand,
    ) -> Result<Option<ContextMenuRequest>, String> {
        let hover = self.pointer.hover_position();
        let keep_seek = self.view.drag_mode == DragMode::Seek
            && !matches!(
                action,
                TimelineCommand::RippleCut
                    | TimelineCommand::RippleTrim
                    | TimelineCommand::RippleTrimEnd
                    | TimelineCommand::PreviousEdit
                    | TimelineCommand::NextEdit
                    | TimelineCommand::ClipStart
                    | TimelineCommand::ClipEnd
                    | TimelineCommand::Context(
                        ContextMenuAction::OpenSequence | ContextMenuAction::FoldSequence
                    )
            );
        if keep_seek {
            if let Some(time) = self.pending.seek.take() {
                playback_state::seek_time(&self.player, time);
            }
        } else {
            self.pointer_cancelled();
        }
        let action = if action == TimelineCommand::ToggleTool {
            TimelineCommand::Tool(match self.app_settings.tools.get().cursor {
                CursorTool::Pointer => TimelineTool::Cut,
                CursorTool::Cut => TimelineTool::Pointer,
            })
        } else {
            action
        };
        match action {
            TimelineCommand::Tool(tool) => {
                tool.activate(
                    &self.app_settings.store,
                    tool.active(self.app_settings.tools.get()),
                );
                return Ok(None);
            }
            TimelineCommand::ResetTrackHeight => {
                if !self.in_roll() {
                    let anchor = hover.map_or(RULER_HEIGHT, |p| f64::from(p.y));
                    self.set_track_height(DEFAULT_TRACK_HEIGHT, anchor, 0.);
                }
                return Ok(None);
            }
            TimelineCommand::ScrollUp | TimelineCommand::ScrollDown => {
                let viewport = self.track_viewport();
                let max = max_scroll_y(viewport.track_content_height, viewport.height);
                let delta = if action == TimelineCommand::ScrollUp {
                    -self.view.track_height
                } else {
                    self.view.track_height
                };
                self.scroll.vertical.cancel_scroll();
                self.scroll.cancel_edges();
                self.view.scroll_y = (self.view.scroll_y + delta).clamp(0., max);
                return Ok(None);
            }
            TimelineCommand::Fit
            | TimelineCommand::Zoom
            | TimelineCommand::ZoomIn
            | TimelineCommand::ZoomOut => {
                self.keyboard_zoom(action);
                return Ok(None);
            }
            _ if self.in_roll() => return self.roll_command(action),
            _ => {}
        }
        self.context = Default::default();
        self.capture_context_selection();
        let scope = SequenceTimeline::new(self.context.scope.clone());
        let position = playback_state::current_time(&self.player);
        self.context.split_time = Some(position);
        match action {
            TimelineCommand::SplitAtCursor
            | TimelineCommand::Split
            | TimelineCommand::SplitLeft => {
                let all =
                    action != TimelineCommand::SplitAtCursor || self.context.selected.is_empty();
                self.split_context_items(all, action == TimelineCommand::SplitLeft)?;
                return Ok(None);
            }
            TimelineCommand::Context(command) => {
                self.context.track = self.context.tracks.first().cloned();
                let request = self.dispatch_context_action(command)?;
                if matches!(
                    request,
                    Some(
                        ContextMenuRequest::CreateSequence
                            | ContextMenuRequest::AdjustClipSpeed
                            | ContextMenuRequest::DeleteTracks { .. }
                    )
                ) {
                    self.pointer_cancelled();
                }
                return Ok(request);
            }
            TimelineCommand::Duplicate => {
                self.duplicate_selection()?;
                return Ok(None);
            }
            TimelineCommand::SelectAll
            | TimelineCommand::Deselect
            | TimelineCommand::SelectForward => {
                let project = self.project.borrow();
                let selected = match action {
                    TimelineCommand::SelectAll => scope.items(&project),
                    TimelineCommand::Deselect => Vec::new(),
                    TimelineCommand::SelectForward => scope
                        .items(&project)
                        .into_iter()
                        .filter(|a| {
                            project
                                .timeline_item_times(a)
                                .is_some_and(|(start, _)| start >= position)
                        })
                        .collect(),
                    _ => unreachable!(),
                };
                let focus = selected.first().cloned();
                selection_state::set_selected_gap(&self.selection, None);
                selection_state::set_selected_item_addresses(
                    &self.selection,
                    &project,
                    selected,
                    focus,
                );
                return Ok(None);
            }
            TimelineCommand::PreviousEdit
            | TimelineCommand::NextEdit
            | TimelineCommand::ClipStart
            | TimelineCommand::ClipEnd => {
                let project = self.project.borrow();
                let next = match action {
                    TimelineCommand::ClipStart | TimelineCommand::ClipEnd => self
                        .context
                        .focus
                        .as_ref()
                        .and_then(|a| scope.timeline_item_times(&project, a))
                        .map(|(start, end)| {
                            if action == TimelineCommand::ClipStart {
                                start
                            } else {
                                end
                            }
                        }),
                    _ => {
                        let edges = scope
                            .items(&project)
                            .into_iter()
                            .filter_map(|a| project.timeline_item_times(&a))
                            .flat_map(|(start, end)| [start, end]);
                        if action == TimelineCommand::PreviousEdit {
                            edges.filter(|&t| t < position).max()
                        } else {
                            edges.filter(|&t| t > position).min()
                        }
                    }
                };
                drop(project);
                if let Some(time) = next {
                    playback_state::seek_time(&self.player, time);
                }
                return Ok(None);
            }
            _ => {}
        }
        let mut edited = self.project.borrow().clone();
        let mut seek = None;
        let (message, selected) = match action {
            TimelineCommand::RippleTrim
            | TimelineCommand::RippleTrimEnd
            | TimelineCommand::TrimStart
            | TimelineCommand::TrimEnd => {
                let ripple = matches!(
                    action,
                    TimelineCommand::RippleTrim | TimelineCommand::RippleTrimEnd
                );
                let Some(result) = items::trim_item_addresses(
                    &scope,
                    &mut edited,
                    &self.context.selected,
                    position,
                    matches!(
                        action,
                        TimelineCommand::RippleTrimEnd | TimelineCommand::TrimEnd
                    ),
                    ripple,
                ) else {
                    return Ok(None);
                };
                seek = Some(result.shifted_position);
                (
                    if ripple {
                        "ripple-trim-timeline-items"
                    } else {
                        "trim-timeline-items"
                    },
                    result.selection,
                )
            }
            TimelineCommand::Delete | TimelineCommand::RippleCut => {
                let ripple = action == TimelineCommand::RippleCut;
                if let Some(gap) = selection_state::selected_gap(&self.selection) {
                    if items::delete_track_gap(&mut edited, gap).is_none() {
                        return Ok(None);
                    }
                } else if !self.context.selected.is_empty() {
                    if ripple {
                        let Some(result) = items::ripple_delete_item_addresses(
                            &scope,
                            &mut edited,
                            &self.context.selected,
                            position,
                        ) else {
                            return Ok(None);
                        };
                        seek = Some(result.shifted_position);
                    } else {
                        self.take_context_items(&mut edited, "Selected item no longer exists")?;
                    }
                } else {
                    let clip_count: usize = self
                        .context
                        .tracks
                        .iter()
                        .filter_map(|t| edited.track(t))
                        .map(|t| t.items().count())
                        .sum();
                    if clip_count > 0 {
                        self.pointer_cancelled();
                        return Ok(Some(ContextMenuRequest::DeleteTracks { clip_count }));
                    }
                    let tracks = self.context.tracks.clone();
                    self.remove_tracks_and_commit(&tracks, "Selected track no longer exists")?;
                    selection_state::set_selected_gap(&self.selection, None);
                    return Ok(None);
                }
                ("delete-timeline-selection", Vec::<ItemAddress>::new())
            }
            TimelineCommand::ToggleEnabled => {
                use shrimply_property_model::timeline_value::{TimelineBase, TimelineBool};
                let mut toggleable = Vec::new();
                let mut any_disabled = false;
                for address in &self.context.selected {
                    match edited.item(address) {
                        Some(project::ItemRef::Audio(item)) => {
                            any_disabled |= !item.enabled;
                            toggleable.push(address.clone());
                        }
                        Some(project::ItemRef::Video(item))
                            if !item
                                .visibility
                                .expression
                                .as_ref()
                                .is_some_and(|e| e.enabled) =>
                        {
                            if let TimelineBase::Const(visible) = item.visibility.base {
                                any_disabled |= !visible.get();
                                toggleable.push(address.clone());
                            }
                        }
                        _ => {}
                    }
                }
                if toggleable.is_empty() {
                    return Ok(None);
                }
                let enable = any_disabled;
                for address in &toggleable {
                    match edited.item_mut(address) {
                        Some(project::ItemMut::Audio(item)) => item.enabled = enable,
                        Some(project::ItemMut::Video(item)) => {
                            item.visibility.base = TimelineBase::Const(TimelineBool::from(enable));
                        }
                        _ => {}
                    }
                }
                (
                    "toggle-timeline-items-enabled",
                    self.context.selected.clone(),
                )
            }
            TimelineCommand::AddComment => {
                let step = edited.frame_step();
                let mut added_clip_marker = false;
                for address in &self.context.selected {
                    let track = address.track();
                    let Some(local_pos) = edited
                        .timeline_time_to_sequence(&track, position)
                        .map(|t| t.snapped(step))
                    else {
                        continue;
                    };
                    match edited.item_mut(address) {
                        Some(project::ItemMut::Video(item))
                            if item.start <= local_pos
                                && local_pos < item.end
                                && !project::playback_speed_is_const_zero(&item.playback_speed) =>
                        {
                            let at = project::video_unwrapped_source_time(item, local_pos);
                            item.markers
                                .push(project::ClipMarker::new(at, String::new()));
                            added_clip_marker = true;
                        }
                        Some(project::ItemMut::Audio(item))
                            if item.start <= local_pos
                                && local_pos < item.end
                                && !project::playback_speed_is_const_zero(&item.playback_speed) =>
                        {
                            let at = project::audio_unwrapped_source_time(item, local_pos);
                            item.markers
                                .push(project::ClipMarker::new(at, String::new()));
                            added_clip_marker = true;
                        }
                        _ => {}
                    }
                }
                if added_clip_marker {
                    ("add-clip-marker", self.context.selected.clone())
                } else {
                    let key = crate::caption_creation::insert_comment_at(
                        &mut edited,
                        position,
                        self.default_visual_duration(),
                    );
                    let address = selection_state::item_address(&edited, key)
                        .expect("new comment item has an address");
                    ("add-timeline-comment", vec![address])
                }
            }
            TimelineCommand::ApplyAudioTransition => {
                let target_dur = self
                    .app_settings
                    .snapshot
                    .with(|p| p.default_audio_transition_duration);
                let step = edited.frame_step();
                let selected_audio: Vec<_> = self
                    .context
                    .selected
                    .iter()
                    .filter(|a| a.kind() == project::ItemKind::Audio)
                    .cloned()
                    .collect();
                let mut pairs = Vec::new();
                for track_addr in scope.tracks(&edited) {
                    if track_addr.kind() != project::ItemKind::Audio {
                        continue;
                    }
                    let local_pos = edited
                        .timeline_time_to_sequence(&track_addr, position)
                        .map(|t| t.snapped(step));
                    if selected_audio.is_empty() && local_pos.is_none() {
                        continue;
                    }
                    let Some(project::TrackRef::Audio(track)) = edited.track(&track_addr) else {
                        continue;
                    };
                    for pair in track.items.windows(2) {
                        let (out_item, in_item) = (&pair[0], &pair[1]);
                        if out_item.end != in_item.start
                            || out_item.transitions.outro.is_some()
                            || in_item.transitions.intro.is_some()
                        {
                            continue;
                        }
                        let out_addr = track_addr.item(out_item.id);
                        let in_addr = track_addr.item(in_item.id);
                        let include = if selected_audio.is_empty() {
                            local_pos == Some(out_item.end)
                        } else {
                            selected_audio.contains(&out_addr) || selected_audio.contains(&in_addr)
                        };
                        if !include {
                            continue;
                        }
                        let max_dur = panko_media::maximum_clip_transition_duration(
                            out_item.end.saturating_sub(out_item.start),
                            in_item.end.saturating_sub(in_item.start),
                            out_item.transitions.intro.as_ref().map(|t| t.duration),
                            in_item.transitions.outro.as_ref().map(|t| t.duration),
                        );
                        let dur = target_dur.min(max_dur).snapped(step).max(step).min(max_dur);
                        let already_same =
                            out_item.transitions.to_next.as_ref().is_some_and(|t| {
                                t.target_item_id == in_item.id && t.duration == dur
                            });
                        if dur > Time::ZERO && !already_same {
                            pairs.push((out_addr, in_addr, dur));
                        }
                    }
                }
                if pairs.is_empty() {
                    return Ok(None);
                }
                let mut applied = false;
                for (out_addr, in_addr, dur) in pairs {
                    applied |=
                        scope.apply_clip_transition(&mut edited, &out_addr, &in_addr, Some(dur));
                }
                if !applied {
                    return Ok(None);
                }
                (
                    "apply-default-audio-transition",
                    self.context.selected.clone(),
                )
            }
            _ => unreachable!("non-editing commands handled above"),
        };
        self.commit_context_edit(edited, message, Some(selected))?;
        selection_state::set_selected_gap(&self.selection, None);
        if let Some(time) = seek {
            playback_state::seek_time(&self.player, time.min(self.project.borrow().duration()));
        }
        Ok(None)
    }

    pub fn track_deletion(&self) -> TrackDeletion {
        TrackDeletion {
            tracks: self.context.tracks.clone(),
        }
    }

    pub fn confirm_delete_selected_tracks(
        &mut self,
        deletion: TrackDeletion,
    ) -> Result<(), String> {
        self.remove_tracks_and_commit(&deletion.tracks, "Selected track no longer exists")
    }

    fn keyboard_zoom(&mut self, action: TimelineCommand) {
        let width = timeline_width(f64::from(self.viewport.width()), self.view);
        if width <= 0.0 {
            return;
        }
        let player = playback_state::snapshot(&self.player);
        let project = self.project.borrow();
        let minimum = min_seconds_per_pixel(frame_step_seconds(&project));
        let (position, duration) = if let Some((item, _, _)) = self.roll_item(&project) {
            (
                player.position.saturating_sub(item.start),
                item.end.saturating_sub(item.start),
            )
        } else {
            (
                player.position,
                timeline_end(&project)
                    .max(player.duration)
                    .max(Time::from_seconds(1)),
            )
        };
        if matches!(action, TimelineCommand::Zoom | TimelineCommand::Fit) {
            crate::math::zoom_timeline(
                &mut self.view,
                duration,
                (action == TimelineCommand::Zoom).then_some(position),
                width,
                minimum,
            );
        } else {
            crate::math::step_timeline_zoom(
                &mut self.view,
                position,
                width,
                minimum,
                action == TimelineCommand::ZoomIn,
            );
        }
        self.scroll.horizontal.cancel_scroll();
        self.scroll.cancel_edges();
        drop(project);
        self.save_zoom();
    }
}
