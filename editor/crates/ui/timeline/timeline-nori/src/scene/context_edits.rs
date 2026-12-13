use super::*;
use crate::project::{ItemAddress, ItemMut, ItemRef, TrackMut};
use crate::timeline_operation::{SequenceTimeline, TimelineOperationContext};

/// Captures the copied items and destination before an asynchronous native clipboard read.
pub struct ClipboardPaste {
    clipboard: Option<Rc<TimelineClipboard>>,
    project: std::rc::Weak<RefCell<Project>>,
    pub(crate) placement: crate::import_queue::Placement,
    scope: project::SequenceScopeId,
}

/// The clips and initial value captured when the speed dialog opens.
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
        project::commit_edit_checked(&edited, message)?;
        let duration = edited.duration();
        *self.project.borrow_mut() = edited;
        if let Some(selected) = selection {
            let focus = self
                .context
                .focus
                .clone()
                .filter(|focus| selected.contains(focus))
                .or_else(|| selected.first().cloned());
            selection_state::set_selected_item_addresses(
                &self.selection,
                &self.project.borrow(),
                selected,
                focus,
            );
        }
        player_state::refresh_project(
            &self.player,
            player_state::ProjectChange {
                duration: Some(duration),
                video: true,
                audio: true,
                audio_beats: true,
                captions: true,
                inspector: true,
                ..Default::default()
            },
        );
        Ok(())
    }

    pub(super) fn split_context_items(&mut self, all: bool) -> Result<(), String> {
        let position = self
            .context
            .split_time
            .ok_or("playhead cut position is unavailable")?;
        let scope = SequenceTimeline::new(self.context.scope.clone());
        let mut edited = self.project.borrow().clone();
        let addresses = if all {
            scope.items(&edited)
        } else {
            items::expand_grouped_item_addresses(&scope, &edited, &self.context.selected)
        }
        .into_iter()
        .filter(|address| {
            scope
                .timeline_item_times(&edited, address)
                .is_some_and(|(start, end)| start < position && position < end)
        })
        .collect::<Vec<_>>();
        if addresses.is_empty() {
            return Ok(());
        }
        let (_, selected) = items::split_item_addresses(&scope, &mut edited, &addresses, position);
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

    pub fn confirm_delete_context_track(&mut self) -> Result<(), String> {
        self.delete_context_folded_track()
    }

    pub fn delete_context_folded_track(&mut self) -> Result<(), String> {
        let track = self
            .context
            .folded_track
            .as_ref()
            .ok_or("No nested track is selected")?;
        let mut edited = self.project.borrow().clone();
        if !edited.remove_track(track) {
            return Err("Nested track was removed while the menu was open".into());
        }
        edited.prune_folded_sequences();
        self.commit_context_edit(edited, "delete-selected-tracks", Some(Vec::new()))
    }

    pub(super) fn edit_context(&mut self, action: ContextMenuAction) -> Result<(), String> {
        use ContextMenuAction as A;
        let mut edited = self.project.borrow().clone();
        let mut selection = None;
        let mut selected_track = None;
        let mut stabilization = Vec::new();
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
                    self.stabilization_handler
                        .ok_or("Pasting stabilization requires a stabilization backend")?;
                    stabilization = self
                        .context
                        .selected
                        .iter()
                        .filter_map(|target| edited.video_item(target))
                        .filter(|item| item.stabilize_video)
                        .cloned()
                        .collect();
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
                    .map(|address| {
                        selection_state::item_key(&edited, address)
                            .ok_or("Only top-level items can be folded here")
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let folded = items::fold_items(&mut edited, &keys)
                    .ok_or("Selected items cannot be folded into a sequence")?;
                selection = Some(
                    folded
                        .into_iter()
                        .map(|key| {
                            selection_state::item_address(&edited, key)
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
                let path = folder
                    .sequence_path()
                    .iter()
                    .copied()
                    .chain(std::iter::once(folder.item_id()))
                    .collect::<Vec<_>>();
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
        for item in stabilization {
            self.stabilization_handler
                .expect("stabilization backend was validated")(&item);
        }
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

    pub fn set_context_menu_control(
        &mut self,
        control: ContextMenuControl,
        value: f64,
    ) -> Result<(), String> {
        if !value.is_finite() || value < control.minimum() || value > control.maximum() {
            return Err("Context-menu value is out of range".into());
        }
        if !self
            .context
            .menu
            .sections
            .iter()
            .flatten()
            .any(|entry| matches!(entry, ContextMenuEntry::Control(_)))
        {
            return Err("Context-menu control is unavailable".into());
        }
        self.validate_context()?;
        let mut edited = self.project.borrow().clone();
        let track = self
            .context
            .track
            .as_ref()
            .ok_or("No audio track is selected")?;
        let Some(TrackMut::Audio(track)) = edited.track_mut(track) else {
            return Err("Audio track no longer exists".into());
        };
        let gain = value as f32;
        if track.gain_db == gain {
            return Ok(());
        }
        track.gain_db = gain;
        self.commit_context_edit(edited, "audio-track-gain", None)
    }

    pub fn clip_speed_adjustment(&self) -> Result<ClipSpeedAdjustment, String> {
        let project = self.project.borrow();
        let mut clips = Vec::new();
        let mut first = None;
        for address in &self.context.selected {
            let speed = match project.item(address) {
                Some(ItemRef::Video(item)) => item.playback_speed,
                Some(ItemRef::Audio(item)) => item.playback_speed,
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
                Some(ItemMut::Video(item)) => &mut item.playback_speed,
                Some(ItemMut::Audio(item)) => &mut item.playback_speed,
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
}

impl Scene {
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
            let track_index = project
                .video_tracks
                .iter()
                .position(|track| {
                    track
                        .items
                        .iter()
                        .all(|item| item.end <= start || item.start >= end)
                })
                .unwrap_or_else(|| {
                    project.video_tracks.push(project::VideoTrack::default());
                    project.video_tracks.len() - 1
                });
            (TrackKind::Video, track_index)
        });
        let item_index = match kind {
            TrackKind::Comment => {
                let Some(track) = project.comment_tracks.get_mut(track_index) else {
                    return false;
                };
                crate::items::insert_sorted(
                    &mut track.items,
                    project::CommentItem::new(start, end, text),
                )
            }
            TrackKind::Caption => {
                let Some(track) = project.caption_tracks.get_mut(track_index) else {
                    return false;
                };
                crate::items::insert_sorted(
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
                crate::items::insert_sorted(&mut track.items, item)
            }
            TrackKind::Audio => return false,
        };
        let selected = crate::items::ItemKey {
            kind,
            track_index,
            item_index,
        };
        let duration = project.duration();
        project::commit_edit(&project, "insert-external-text");
        drop(project);
        crate::scene::pointer::set_timeline_selection(
            &self.project.borrow(),
            &self.selection,
            vec![selected],
            Some(selected),
        );
        player_state::refresh_project(
            &self.player,
            player_state::ProjectChange {
                duration: Some(duration),
                video: kind == TrackKind::Video,
                captions: kind == TrackKind::Caption,
                inspector: true,
                ..Default::default()
            },
        );
        true
    }
}
