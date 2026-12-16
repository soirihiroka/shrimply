use super::*;
use crate::project::ItemAddress;
use crate::timeline_operation::SequenceTimeline;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TimelineCommand {
    Copy,
    Cut,
    Paste,
    ReplaceProperties,
    Group,
    Ungroup,
    Split,
    SplitLeft,
    RippleTrim,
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
        self.context.folded_track = None;
        self.capture_context_selection();
        let context = match action {
            TimelineCommand::Copy => Some(ContextMenuAction::Copy),
            TimelineCommand::Cut => Some(ContextMenuAction::Cut),
            TimelineCommand::Paste => Some(ContextMenuAction::Paste),
            TimelineCommand::ReplaceProperties => Some(ContextMenuAction::ReplaceProperties),
            TimelineCommand::Group => Some(ContextMenuAction::Group),
            TimelineCommand::Ungroup => Some(ContextMenuAction::Ungroup),
            _ => None,
        };
        if let Some(action) = context {
            return self.dispatch_context_action(action);
        }
        if matches!(action, TimelineCommand::Zoom) {
            self.toggle_zoom();
            return Ok(None);
        }
        let mut edited = self.project.borrow().clone();
        let scope = SequenceTimeline::new(self.context.scope.clone());
        let position = player_state::current_time(&self.player);
        let mut seek = None;
        let (message, selected) = match action {
            TimelineCommand::Split | TimelineCommand::SplitLeft => {
                let select_left = action == TimelineCommand::SplitLeft;
                let candidates = scope.items(&edited);
                let selected =
                    Self::split_spanning_in(&scope, &mut edited, candidates, position, select_left);
                if selected.is_empty() {
                    return Ok(None);
                }
                ("split-timeline-item", selected)
            }
            TimelineCommand::RippleTrim => {
                let Some(result) = items::ripple_trim_item_addresses(
                    &scope,
                    &mut edited,
                    &self.context.selected,
                    position,
                ) else {
                    return Ok(None);
                };
                seek = Some(result.shifted_position);
                ("ripple-trim-timeline-items", result.selection)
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
            _ => unreachable!("context and zoom commands handled above"),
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

    fn toggle_zoom(&mut self) {
        let width = timeline_width(f64::from(self.viewport.width()), self.view);
        if width <= 0.0 {
            return;
        }
        let player = player_state::snapshot(&self.player);
        let project = self.project.borrow();
        let duration = folded_sequence::expanded_timeline_end(&project)
            .max(player.duration)
            .max(Time::from_seconds(1));
        crate::math::toggle_timeline_zoom(
            &mut self.view,
            duration,
            player.position,
            width,
            min_seconds_per_pixel(frame_step_seconds(&project)),
        );
        self.scroll.horizontal.cancel_scroll();
        self.scroll.cancel_edges();
        drop(project);
        self.save_zoom();
    }
}
