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
    PreviousEdit,
    NextEdit,
    ClipStart,
    ClipEnd,
    ScrollUp,
    ScrollDown,
    Fit,
    ZoomIn,
    ZoomOut,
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
        self.pointer_cancelled();
        let action = if action == TimelineCommand::ToggleTool {
            TimelineCommand::Tool(match self.preferences.tools.get().cursor {
                CursorTool::Pointer => TimelineTool::Cut,
                CursorTool::Cut => TimelineTool::Pointer,
            })
        } else {
            action
        };
        match action {
            TimelineCommand::Tool(tool) => {
                tool.activate(
                    &self.preferences.store,
                    tool.active(self.preferences.tools.get()),
                );
                return Ok(None);
            }
            TimelineCommand::ScrollUp | TimelineCommand::ScrollDown => {
                let viewport = self.track_viewport();
                let max = max_scroll_y(viewport.track_content_height, viewport.height);
                let delta = if action == TimelineCommand::ScrollUp {
                    -TRACK_HEIGHT
                } else {
                    TRACK_HEIGHT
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
            _ => {}
        }
        self.context = Default::default();
        self.capture_context_selection();
        let scope = SequenceTimeline::new(self.context.scope.clone());
        let position = player_state::current_time(&self.player);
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
                return self.dispatch_context_action(command);
            }
            TimelineCommand::Duplicate => {
                self.duplicate_selection()?;
                return Ok(None);
            }
            TimelineCommand::SelectAll | TimelineCommand::Deselect => {
                let project = self.project.borrow();
                let selected = if action == TimelineCommand::SelectAll {
                    scope.items(&project)
                } else {
                    Vec::new()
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
                    player_state::seek_time(&self.player, time);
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
                        return Ok(Some(ContextMenuRequest::DeleteTracks { clip_count }));
                    }
                    let tracks = self.context.tracks.clone();
                    self.remove_tracks_and_commit(&tracks, "Selected track no longer exists")?;
                    selection_state::set_selected_gap(&self.selection, None);
                    return Ok(None);
                }
                edited.prune_folded_sequences();
                ("delete-timeline-selection", Vec::<ItemAddress>::new())
            }
            _ => unreachable!("non-editing commands handled above"),
        };
        self.commit_context_edit(edited, message, Some(selected))?;
        selection_state::set_selected_gap(&self.selection, None);
        if let Some(time) = seek {
            player_state::seek_time(&self.player, time.min(self.project.borrow().duration()));
        }
        Ok(None)
    }

    pub fn track_deletion(&self) -> TrackDeletion {
        TrackDeletion {
            tracks: self
                .context
                .folded_track
                .clone()
                .map(|t| vec![t])
                .unwrap_or_else(|| self.context.tracks.clone()),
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
        let player = player_state::snapshot(&self.player);
        let project = self.project.borrow();
        let minimum = min_seconds_per_pixel(frame_step_seconds(&project));
        if matches!(action, TimelineCommand::Zoom | TimelineCommand::Fit) {
            let duration = folded_sequence::expanded_timeline_end(&project)
                .max(player.duration)
                .max(Time::from_seconds(1));
            crate::math::zoom_timeline(
                &mut self.view,
                duration,
                (action == TimelineCommand::Zoom).then_some(player.position),
                width,
                minimum,
            );
        } else {
            crate::math::step_timeline_zoom(
                &mut self.view,
                player.position,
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
