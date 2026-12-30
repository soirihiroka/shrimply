use super::*;
use crate::project::{ItemAddress, ItemMut, ItemRef, TrackAddress};
use crate::timeline_operation::SequenceTimeline;

pub(super) enum ClipboardContent {
    Clips(TimelineClipboard),
    Notes(Box<[project::KeyboardNote]>),
}

pub struct ClipboardPaste {
    clipboard: Option<Rc<ClipboardContent>>,
    roll: Option<uuid::Uuid>,
    project: std::rc::Weak<RefCell<Project>>,
    placement: crate::import_queue::Placement,
    sequence: Option<uuid::Uuid>,
}

pub struct ClipSpeedAdjustment {
    clips: Vec<ItemAddress>,
    pub percentage: f64,
}

impl ClipSpeedAdjustment {
    pub const MINIMUM: f64 = 0.0;
    pub const MAXIMUM: f64 = 400.0;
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
        self.commit_context_edit(edited, "delete-selected-tracks", Some(Vec::new()))
    }

    fn split_spanning_in(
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

    pub(super) fn split_context_items(
        &mut self,
        all: bool,
        select_left: bool,
    ) -> Result<(), String> {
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
        let selected =
            Self::split_spanning_in(&scope, &mut edited, candidates, position, select_left);
        if selected.is_empty() {
            return Ok(());
        }
        self.commit_context_edit(edited, "split-timeline-item", Some(selected))?;
        selection_state::set_selected_gap(&self.selection, None);
        Ok(())
    }

    pub(super) fn freeze_frame_context_items(&mut self) -> Result<(), String> {
        let position = self
            .context
            .split_time
            .unwrap_or_else(|| playback_state::current_time(&self.player));
        let scope = SequenceTimeline::new(self.context.scope.clone());
        let mut edited = self.project.borrow().clone();
        let (candidates, allow_end) = if self.context.selected.is_empty() {
            (scope.items(&edited), false)
        } else {
            (
                items::expand_grouped_item_addresses(&scope, &edited, &self.context.selected),
                true,
            )
        };
        let inserted = items::freeze_frame_addresses(
            &scope,
            &mut edited,
            &candidates,
            position,
            self.default_visual_duration(),
            allow_end,
        );
        if inserted.is_empty() {
            return Ok(());
        }
        self.commit_context_edit(edited, "insert-freeze-frame", Some(inserted))?;
        selection_state::set_selected_gap(&self.selection, None);
        Ok(())
    }

    pub(super) fn take_context_items(
        &self,
        edited: &mut Project,
        missing_error: &str,
    ) -> Result<(), String> {
        for address in &self.context.selected {
            edited.take_item(address).ok_or(missing_error)?;
        }
        Ok(())
    }

    pub(super) fn delete_context_items(&mut self) -> Result<(), String> {
        let mut edited = self.project.borrow().clone();
        self.take_context_items(&mut edited, "Selected item was removed before cutting")?;
        self.commit_context_edit(edited, "cut-timeline-items", Some(Vec::new()))
    }

    pub fn clipboard_paste(&self) -> ClipboardPaste {
        ClipboardPaste {
            clipboard: self.clipboard.clone(),
            roll: selection_state::piano_roll(&self.selection).map(|roll| roll.clip),
            project: Rc::downgrade(&self.project),
            placement: self.external_placement(None),
            sequence: self.project.borrow().active_sequence(),
        }
    }

    pub fn check_paste(
        &self,
        paste: &ClipboardPaste,
    ) -> Result<crate::import_queue::Placement, String> {
        if paste.roll.is_some() {
            return Err("Paste media and text on the parent timeline".into());
        }
        self.checked_placement(paste)
    }

    fn checked_placement(
        &self,
        paste: &ClipboardPaste,
    ) -> Result<crate::import_queue::Placement, String> {
        if !paste.project.ptr_eq(&Rc::downgrade(&self.project))
            || paste.sequence != self.project.borrow().active_sequence()
            || paste.roll != selection_state::piano_roll(&self.selection).map(|roll| roll.clip)
        {
            return Err("The project changed while reading the clipboard".into());
        }
        Ok(paste.placement)
    }

    pub(super) fn duplicate_selection(&mut self) -> Result<(), String> {
        let mut paste = self.clipboard_paste();
        let project = self.project.borrow();
        let Some(clipboard) = items::copy_items(&project, &self.context.selected) else {
            return Ok(());
        };
        paste.clipboard = Some(Rc::new(ClipboardContent::Clips(clipboard)));
        paste.placement.start = self
            .context
            .selected
            .iter()
            .filter_map(|address| project.projected_item_times(address).map(|(_, end)| end))
            .max()
            .expect("copied selection");
        drop(project);
        self.paste_clipboard(&paste)
    }

    pub fn paste_clipboard(&mut self, paste: &ClipboardPaste) -> Result<(), String> {
        let placement = self.checked_placement(paste)?;
        let clipboard = paste
            .clipboard
            .as_ref()
            .ok_or("Timeline clipboard is empty")?;
        let clipboard = match (clipboard.as_ref(), paste.roll) {
            (ClipboardContent::Clips(clips), None) => clips,
            (ClipboardContent::Notes(notes), Some(_)) => {
                return self.paste_notes(notes, Some(placement.start));
            }
            _ => return Err("Paste notes in a keyboard clip and clips on a timeline".into()),
        };
        let mut edited = self.project.borrow().clone();
        let selection = items::paste_items(&mut edited, clipboard, placement.start);
        if selection.is_empty() {
            return Err("Cannot paste these clips into this sequence".into());
        }
        self.commit_context_edit(edited, "paste-timeline-items", Some(selection))
    }

    fn convert_captions(
        &self,
        project: &mut Project,
        whole_tracks: bool,
    ) -> Vec<project::VideoTrack> {
        let (font_size, background) = self
            .app_settings
            .snapshot
            .with(|p| (p.caption_font_size, p.caption_background_color));
        let selected: std::collections::HashSet<_> = self.context.selected.iter().collect();
        let mut tracks = Vec::new();
        project.caption_tracks.retain_mut(|source| {
            let address = TrackAddress::Caption {
                track_id: source.id,
            };
            if whole_tracks && !self.context.tracks.contains(&address) {
                return true;
            }
            let is_selected = |id| selected.contains(&address.item(id));
            let items = source
                .items
                .iter()
                .filter(|cue| whole_tracks || is_selected(cue.id))
                .map(|cue| cue.text_clip(project.canvas_size, font_size, background))
                .collect::<Vec<_>>();
            if items.is_empty() && !whole_tracks {
                return true;
            }
            tracks.push(project::VideoTrack {
                enabled: source.enabled,
                items: items.into(),
                ..Default::default()
            });
            if !whole_tracks {
                source.items.retain(|cue| !is_selected(cue.id));
            }
            !whole_tracks
        });
        tracks
    }

    pub(super) fn edit_context(&mut self, action: ContextMenuAction) -> Result<(), String> {
        use ContextMenuAction as A;
        let mut edited = self.project.borrow().clone();
        let mut selection = None;
        let mut selected_tracks = Vec::new();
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
            A::Group | A::Ungroup => {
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
            A::ConvertCaptions | A::ConvertCaptionTrack => {
                let whole_tracks = action == A::ConvertCaptionTrack;
                let tracks = self.convert_captions(&mut edited, whole_tracks);
                if tracks.is_empty() {
                    return Err("No captions to convert".into());
                }
                for track in tracks {
                    let address = TrackAddress::Video {
                        sequence_path: Vec::new(),
                        track_id: track.id,
                    };
                    if whole_tracks {
                        selected_tracks.push(address);
                    } else {
                        selection
                            .get_or_insert_default()
                            .extend(track.items.iter().map(|clip| address.item(clip.id)));
                    }
                    edited.video_tracks.push(track);
                }
                "convert-captions-to-text"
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
                if let Some(track_index) = edited.root_track_index(kind, id) {
                    selected_tracks.extend(selection_state::track_address(
                        &edited,
                        TrackKey { kind, track_index },
                    ));
                }
                edit::CREATE_TRACK_EDIT
            }
            _ => return Err("Action requires a native editor handler".into()),
        };
        self.commit_context_edit(edited, message, selection)?;
        if let Some(track) = selected_tracks.first().cloned() {
            selection_state::set_selected_track_addresses(
                &self.selection,
                &self.project.borrow(),
                selected_tracks,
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
                Some(ItemRef::Video(i)) => {
                    project::playback_speed_at(&i.playback_speed, i.animation_time_offset)
                }
                Some(ItemRef::Audio(i)) => {
                    project::playback_speed_at(&i.playback_speed, Time::ZERO)
                }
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
            changed |= current.set_const(
                shrimply_property_model::timeline_value::TimelineFraction(speed),
            );
        }
        if changed {
            self.commit_context_edit(edited, "selected-item-speed", None)?;
        }
        Ok(())
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    pub fn paste_media_at(
        &mut self,
        paste: &ClipboardPaste,
        link: &crate::external_content::MediaLink,
    ) -> Result<(), String> {
        let destination = self.paste_destination(paste)?;
        let binary = self.app_settings.snapshot.with(|p| p.yt_dlp_binary.clone());
        self.external.imports.enqueue_media(
            link,
            binary,
            destination,
            self.default_visual_duration(),
        );
        Ok(())
    }

    pub fn paste_text_at(&mut self, paste: &ClipboardPaste, text: String) -> Result<(), String> {
        if text == crate::TIMELINE_CLIPBOARD_MARKER {
            return self.paste_clipboard(paste);
        }
        let placement = self.check_paste(paste)?;
        self.insert_text_at_playhead(text, placement.start)
            .then_some(())
            .ok_or_else(|| "Text cannot be inserted at this timeline position".into())
    }

    pub(crate) fn insert_text_at_playhead(&mut self, text: String, start: Time) -> bool {
        let mut project = self.project.borrow_mut();
        let step = project.frame_step();
        let start = start.snapped(step);
        let end = start
            .saturating_add(self.default_visual_duration())
            .snapped(step);
        if text.is_empty() || end <= start {
            return false;
        }
        let track_index = project
            .video_tracks
            .iter()
            .position(|t| t.items.iter().all(|i| i.end <= start || i.start >= end))
            .unwrap_or_else(|| {
                project.video_tracks.push(project::VideoTrack::default());
                project.video_tracks.len() - 1
            });
        let mut item = project::VideoItem::text_item(project.canvas_size, start, end);
        let project::VideoItemContent::Text(content) = &mut item.content else {
            unreachable!("text item constructor returned another item type");
        };
        content.text = shrimply_property_model::timeline_value::TimelineValue::new_const(text);
        content.font_families = vec![
            self.app_settings
                .snapshot
                .with(|p| p.default_text_font_family.clone()),
        ];
        let item_index = items::insert_sorted(&mut project.video_tracks[track_index].items, item);
        let selected = ItemKey {
            kind: TrackKind::Video,
            track_index,
            item_index,
        };
        let change =
            project_change_for_kinds(Some(project.duration()), [TrackKind::Video], true, false);
        project::commit_edit(&project, "insert-external-text");
        drop(project);
        pointer::set_timeline_selection(
            &self.project.borrow(),
            &self.selection,
            vec![selected],
            Some(selected),
        );
        playback_state::refresh_project(&self.player, change);
        true
    }
}
