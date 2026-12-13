use super::*;
use crate::project::{ItemAddress, ItemMut, ItemRef, TrackAddress};
use crate::timeline_operation::SequenceTimeline;

pub struct ClipboardPaste {
    clipboard: Option<Rc<TimelineClipboard>>,
    project: std::rc::Weak<RefCell<Project>>,
    pub(crate) placement: crate::import_queue::Placement,
    scope: project::SequenceScopeId,
}

pub struct ClipSpeedAdjustment {
    clips: Vec<ItemAddress>,
    pub percentage: f64,
}

impl ClipSpeedAdjustment {
    pub const MINIMUM: f64 = 25.0;
    pub const MAXIMUM: f64 = 400.0;
    pub const STEP: f64 = 1.0;
    pub const DIGITS: usize = 0;
    pub const UNIT: &str = "%";
}

impl Scene {
    pub(super) fn commit_context_edit(
        &mut self,
        mut edited: Project,
        message: &str,
        selection: Option<Vec<ItemAddress>>,
    ) -> Result<(), String> {
        edited.normalize_clip_transitions();
        self.commit_project_edit(
            edited,
            message,
            ProjectChange {
                video: true,
                audio: true,
                audio_beats: true,
                captions: true,
                inspector: true,
                ..Default::default()
            },
        )?;
        if let Some(selected) = selection {
            let focus = self
                .context
                .focus
                .clone()
                .filter(|f| selected.contains(f))
                .or_else(|| selected.first().cloned());
            selection_state::set_selected_item_addresses(
                &self.selection,
                &self.project.borrow(),
                selected,
                focus,
            );
        }
        Ok(())
    }

    pub(super) fn remove_tracks_and_commit(
        &mut self,
        tracks: &[TrackAddress],
        missing_error: &str,
    ) -> Result<(), String> {
        let mut edited = self.project.borrow().clone();
        for track in tracks {
            if !edited.remove_track(track) {
                return Err(missing_error.into());
            }
        }
        edited.prune_folded_sequences();
        self.commit_context_edit(edited, "delete-selected-tracks", Some(Vec::new()))
    }

    pub(super) fn split_spanning_in(
        scope: &SequenceTimeline,
        edited: &mut Project,
        candidates: Vec<ItemAddress>,
        position: Time,
        select_left: bool,
    ) -> Vec<ItemAddress> {
        let spanning: Vec<_> = candidates
            .into_iter()
            .filter(|a| {
                scope
                    .timeline_item_times(edited, a)
                    .is_some_and(|(s, e)| s < position && position < e)
            })
            .collect();
        if spanning.is_empty() {
            return Vec::new();
        }
        let (left, right) = items::split_item_addresses(scope, edited, &spanning, position);
        if select_left { left } else { right }
    }

    pub(super) fn split_context_items(&mut self, all: bool) -> Result<(), String> {
        let position = self
            .context
            .split_time
            .ok_or("playhead cut position is unavailable")?;
        let scope = SequenceTimeline::new(self.context.scope.clone());
        let mut edited = self.project.borrow().clone();
        let candidates = if all {
            scope.items(&edited)
        } else {
            items::expand_grouped_item_addresses(&scope, &edited, &self.context.selected)
        };
        let selected = Self::split_spanning_in(&scope, &mut edited, candidates, position, false);
        if selected.is_empty() {
            return Ok(());
        }
        self.commit_context_edit(edited, "split-timeline-item", Some(selected))?;
        selection_state::set_selected_gap(&self.selection, None);
        Ok(())
    }

    pub(super) fn delete_context_items(&mut self) -> Result<(), String> {
        let mut edited = self.project.borrow().clone();
        for address in &self.context.selected {
            edited
                .take_item(address)
                .ok_or("Selected item was removed before cutting")?;
        }
        edited.prune_folded_sequences();
        self.commit_context_edit(edited, "cut-timeline-items", Some(Vec::new()))
    }

    pub fn clipboard_paste(&self) -> ClipboardPaste {
        ClipboardPaste {
            clipboard: self.clipboard.clone(),
            project: Rc::downgrade(&self.project),
            placement: self.external_placement(None),
            scope: self.context.scope.clone(),
        }
    }

    pub(crate) fn check_paste(&self, paste: &ClipboardPaste) -> Result<(), String> {
        if !paste.project.ptr_eq(&Rc::downgrade(&self.project)) {
            return Err("The project changed while reading the clipboard".into());
        }
        Ok(())
    }

    pub fn paste_clipboard(&mut self, paste: &ClipboardPaste) -> Result<(), String> {
        self.check_paste(paste)?;
        let clipboard = paste
            .clipboard
            .as_ref()
            .ok_or("Timeline clipboard is empty")?;
        let mut edited = self.project.borrow().clone();
        let result =
            items::paste_items(&mut edited, clipboard, &paste.scope, paste.placement.start);
        if result.selection.is_empty() {
            return Err("Timeline clipboard could not be pasted into this scope".into());
        }
        self.commit_context_edit(edited, "paste-timeline-items", Some(result.selection))
    }

    pub fn delete_context_folded_track(&mut self) -> Result<(), String> {
        let track = self
            .context
            .folded_track
            .clone()
            .ok_or("No nested track is selected")?;
        self.remove_tracks_and_commit(&[track], "Nested track was removed while the menu was open")
    }

    pub(super) fn edit_context(&mut self, action: ContextMenuAction) -> Result<(), String> {
        use ContextMenuAction as A;
        let mut edited = self.project.borrow().clone();
        let mut selection = None;
        let mut selected_track = None;
        let message = match action {
            A::ReplaceProperties | A::PasteModifiers => {
                let result = if action == A::PasteModifiers {
                    self.property_clipboard
                        .borrow()
                        .append_modifiers(&mut edited, &self.context.selected)
                } else {
                    self.property_clipboard
                        .borrow()
                        .replace_properties(&mut edited, &self.context.selected)
                };
                if !result.changed {
                    return Err("Clipboard properties cannot be applied to this selection".into());
                }
                if result.stabilization {
                    return Err("Pasting stabilization requires a stabilization backend".into());
                }
                if action == A::PasteModifiers {
                    "paste-item-modifiers"
                } else {
                    "replace-item-properties"
                }
            }
            A::Group | A::Ungroup | A::UnlinkFolder => {
                let first = self
                    .context
                    .selected
                    .first()
                    .ok_or("No timeline items are selected")?;
                let scope = SequenceTimeline::for_item(&edited, first)
                    .ok_or("Selected item scope no longer exists")?;
                selection = Some(
                    if action == A::Group {
                        items::group_item_addresses(&scope, &mut edited, &self.context.selected)
                    } else {
                        items::ungroup_item_addresses(&scope, &mut edited, &self.context.selected)
                    }
                    .ok_or("Selected items cannot be grouped or ungrouped")?,
                );
                "group-timeline-items"
            }
            A::FoldSequence => {
                let keys = self
                    .context
                    .selected
                    .iter()
                    .map(|a| {
                        selection_state::item_key(&edited, a)
                            .ok_or("Only top-level items can be folded here")
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let folded = items::fold_items(&mut edited, &keys)
                    .ok_or("Selected items cannot be folded into a sequence")?;
                selection = Some(
                    folded
                        .into_iter()
                        .map(|k| {
                            selection_state::item_address(&edited, k)
                                .expect("new folded item has an address")
                        })
                        .collect(),
                );
                "fold-timeline-sequence"
            }
            A::MoveOutOfSequence => {
                let address = self
                    .context
                    .item
                    .as_ref()
                    .ok_or("No nested item is selected")?;
                let scope = SequenceTimeline::for_item(&edited, address)
                    .ok_or("Selected item scope no longer exists")?;
                selection = Some(vec![
                    scope
                        .move_item_out(&mut edited, address)
                        .ok_or("Item cannot be moved out of this sequence")?,
                ]);
                "move-timeline-item-out-of-sequence"
            }
            A::EnableBeatDetection | A::DisableBeatDetection => {
                let enabled = action == A::EnableBeatDetection;
                for address in &self.context.selected {
                    if let Some(item) = edited.audio_item_mut(address) {
                        item.beat_detection = enabled;
                    }
                }
                "toggle-beat-detection"
            }
            A::AddCommentTrack | A::AddCaptionTrack | A::AddVideoTrack | A::AddAudioTrack => {
                let kind = match action {
                    A::AddCommentTrack => TrackKind::Comment,
                    A::AddCaptionTrack => TrackKind::Caption,
                    A::AddVideoTrack => TrackKind::Video,
                    _ => TrackKind::Audio,
                };
                let placement = if self.context.at_top {
                    edit::TrackPlacement::Top
                } else {
                    edit::TrackPlacement::Bottom
                };
                let id = edit::create_track_at(
                    &mut edited,
                    &project::SequenceScopeId::root(),
                    kind,
                    true,
                    placement,
                )?;
                selected_track = edited.root_track_index(kind, id).and_then(|track_index| {
                    selection_state::track_address(&edited, TrackKey { kind, track_index })
                });
                edit::CREATE_TRACK_EDIT
            }
            A::AddFolderTrackTop | A::AddFolderTrackBottom => {
                let folder = self
                    .context
                    .item
                    .as_ref()
                    .ok_or("No folded sequence is selected")?;
                let kind = folder.kind();
                let path: Vec<_> = folder
                    .sequence_path()
                    .iter()
                    .copied()
                    .chain(std::iter::once(folder.item_id()))
                    .collect();
                let scope = edited
                    .sequence_scope_for_path(kind, &path)
                    .ok_or("Selected item is not an available folded sequence")?;
                let placement = if action == A::AddFolderTrackTop {
                    edit::TrackPlacement::Top
                } else {
                    edit::TrackPlacement::Bottom
                };
                edit::create_track_at(&mut edited, &scope, kind, true, placement)?;
                if !edited.expanded_sequence_paths.contains(&path) {
                    edited.expanded_sequence_paths.push(path);
                }
                "create-folded-sequence-track"
            }
            _ => return Err("Action requires a native editor handler".into()),
        };
        self.commit_context_edit(edited, message, selection)?;
        if let Some(track) = selected_track {
            selection_state::set_selected_track_addresses(
                &self.selection,
                &self.project.borrow(),
                vec![track.clone()],
                Some(track),
            );
        }
        Ok(())
    }

    pub fn clip_speed_adjustment(&self) -> Result<ClipSpeedAdjustment, String> {
        let project = self.project.borrow();
        let mut clips = Vec::new();
        let mut first = None;
        for address in &self.context.selected {
            let speed = match project.item(address) {
                Some(ItemRef::Video(i)) => i.playback_speed,
                Some(ItemRef::Audio(i)) => i.playback_speed,
                _ => continue,
            };
            first.get_or_insert(speed);
            clips.push(address.clone());
        }
        let first = first.ok_or("No audio or video clips selected")?;
        let percentage = math::clip_speed_percentage(project::playback_speed_or_default(first))
            .clamp(ClipSpeedAdjustment::MINIMUM, ClipSpeedAdjustment::MAXIMUM);
        Ok(ClipSpeedAdjustment { clips, percentage })
    }

    pub fn apply_clip_speed(
        &mut self,
        adjustment: &ClipSpeedAdjustment,
        percentage: f64,
    ) -> Result<(), String> {
        if !(ClipSpeedAdjustment::MINIMUM..=ClipSpeedAdjustment::MAXIMUM).contains(&percentage) {
            return Err("Clip speed is out of range".into());
        }
        let speed = math::clip_speed_fraction(percentage);
        let mut edited = self.project.borrow().clone();
        let mut changed = false;
        for address in &adjustment.clips {
            let current = match edited.item_mut(address) {
                Some(ItemMut::Video(i)) => &mut i.playback_speed,
                Some(ItemMut::Audio(i)) => &mut i.playback_speed,
                _ => return Err("A clip was removed while the speed dialog was open".into()),
            };
            changed |= *current != speed;
            *current = speed;
        }
        if changed {
            self.commit_context_edit(edited, "selected-item-speed", None)?;
        }
        Ok(())
    }

    pub fn paste_text_at(&mut self, paste: &ClipboardPaste, text: String) -> Result<(), String> {
        if text == crate::TIMELINE_CLIPBOARD_MARKER {
            return self.paste_clipboard(paste);
        }
        self.check_paste(paste)?;
        #[cfg(not(target_arch = "wasm32"))]
        let text = match crate::external_content::classify_external_text(text) {
            crate::external_content::ExternalText::ImageUrl(url) => {
                self.download_at(url, paste.placement);
                return Ok(());
            }
            crate::external_content::ExternalText::Text(text) => text,
        };
        self.insert_text_at_playhead(text, paste.placement.start)
            .then_some(())
            .ok_or_else(|| "Text cannot be inserted at this timeline position".into())
    }

    pub(crate) fn insert_text_at_playhead(&mut self, text: String, start: Time) -> bool {
        let step = self.project.borrow().frame_step();
        let start = start.snapped(step);
        let end = start
            .saturating_add(self.default_visual_duration)
            .snapped(step);
        self.insert_text_range(text, None, start, end)
    }

    pub(crate) fn insert_text_range(
        &mut self,
        text: String,
        target: Option<(TrackKind, usize)>,
        start: Time,
        end: Time,
    ) -> bool {
        if text.is_empty() || end <= start {
            return false;
        }
        let mut project = self.project.borrow_mut();
        let (kind, track_index) = target.unwrap_or_else(|| {
            let idx = project
                .video_tracks
                .iter()
                .position(|t| t.items.iter().all(|i| i.end <= start || i.start >= end))
                .unwrap_or_else(|| {
                    project.video_tracks.push(project::VideoTrack::default());
                    project.video_tracks.len() - 1
                });
            (TrackKind::Video, idx)
        });
        let item_index = match kind {
            TrackKind::Comment => {
                let Some(track) = project.comment_tracks.get_mut(track_index) else {
                    return false;
                };
                items::insert_sorted(
                    &mut track.items,
                    project::CommentItem::new(start, end, text),
                )
            }
            TrackKind::Caption => {
                let Some(track) = project.caption_tracks.get_mut(track_index) else {
                    return false;
                };
                items::insert_sorted(
                    &mut track.items,
                    project::CaptionItem::new(start, end, text),
                )
            }
            TrackKind::Video => {
                let canvas_size = project.canvas_size;
                let Some(track) = project.video_tracks.get_mut(track_index) else {
                    return false;
                };
                let mut item = project::VideoItem::text_item(canvas_size, start, end);
                let project::VideoItemContent::Text(content) = &mut item.content else {
                    unreachable!("text item constructor returned another item type");
                };
                content.text =
                    shrimply_property_model::timeline_value::TimelineValue::new_const(text);
                content.font_families = vec![self.default_text_font_family.clone()];
                items::insert_sorted(&mut track.items, item)
            }
            TrackKind::Audio => return false,
        };
        let selected = ItemKey {
            kind,
            track_index,
            item_index,
        };
        let change = project_change_for_kinds(Some(project.duration()), [kind], true, false);
        project::commit_edit(&project, "insert-external-text");
        drop(project);
        pointer::set_timeline_selection(
            &self.project.borrow(),
            &self.selection,
            vec![selected],
            Some(selected),
        );
        player_state::refresh_project(&self.player, change);
        true
    }
}
