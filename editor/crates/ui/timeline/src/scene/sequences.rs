use super::*;
use crate::project::{AudioTrack, FoldedSequence, VisualTrack};
use uuid::Uuid;

impl Scene {
    fn check_sequence_switch(&self) -> Result<(), String> {
        #[cfg(not(target_arch = "wasm32"))]
        if self.recording_track() || !self.external.imports.is_empty() {
            return Err("Finish recording or importing before switching sequences".into());
        }
        #[cfg(target_arch = "wasm32")]
        if self.recording_key.is_some() {
            return Err("Finish recording before switching sequences".into());
        }
        Ok(())
    }

    pub fn navigate_sequence(&mut self, id: Option<Uuid>) -> Result<(), String> {
        self.navigate_sequence_at(id, None)
    }

    pub(super) fn navigate_sequence_at(
        &mut self,
        id: Option<Uuid>,
        target_cursor: Option<Time>,
    ) -> Result<(), String> {
        if id == self.project.borrow().active_sequence() {
            return Ok(());
        }
        self.check_sequence_switch()?;
        playback_state::set_playing(&self.player, false);
        let mut project = self.project.borrow_mut();
        project.cursor_position = Some(playback_state::current_time(&self.player));
        project.timeline_zoom = Some(Time::from_seconds_f64(self.view.seconds_per_pixel));
        let changed = match id {
            Some(id) => project.open_sequence(id),
            None => project.leave_sequence(),
        };
        if !changed {
            return Ok(());
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.external.imports.clear_drop_redo();
        let duration = project.duration();
        let cursor = target_cursor
            .map(|t| t.min(duration))
            .unwrap_or_else(|| project.cursor_position.unwrap_or_default());
        drop(project);
        selection_state::set_selected_items(&self.selection, Vec::new(), None);
        project::finish_coalesced_edit();
        playback_state::refresh_project(
            &self.player,
            ProjectChange {
                duration: Some(duration),
                video: true,
                audio: true,
                captions: true,
                inspector: true,
                ..Default::default()
            },
        );
        playback_state::seek_time(&self.player, cursor);
        Ok(())
    }

    pub fn create_sequence(&mut self, name: &str, from_selection: bool) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() || name.chars().any(char::is_control) {
            return Err("Enter a sequence name".into());
        }
        let mut edited = self.project.borrow().clone();
        if from_selection {
            self.validate_context()?;
            let keys = self
                .context
                .selected
                .iter()
                .map(|a| selection_state::item_key(&edited, a))
                .collect::<Option<Vec<_>>>()
                .ok_or("The selected clips are unavailable")?;
            let keys = items::fold_items(&mut edited, &keys, name)
                .ok_or("Select video or audio clips to create a sequence")?;
            self.commit_sequence_clips(edited, keys, "create-sequence")
        } else {
            self.check_sequence_switch()?;
            let sequence = FoldedSequence {
                name: name.into(),
                video_tracks: vec![VisualTrack::default()],
                audio_tracks: vec![AudioTrack::default()],
                ..Default::default()
            };
            let id = sequence.id;
            edited.folded_sequences.push(sequence);
            self.commit_context_edit(edited, "new-sequence", None)?;
            self.navigate_sequence(Some(id))
        }
    }

    fn commit_sequence_clips(
        &mut self,
        edited: Project,
        keys: Vec<ItemKey>,
        label: &str,
    ) -> Result<(), String> {
        let selection = keys
            .into_iter()
            .map(|k| selection_state::item_address(&edited, k).expect("new sequence clip"))
            .collect();
        self.commit_context_edit(edited, label, Some(selection))
    }

    pub fn remove_bin_item(
        &mut self,
        item: &project::BinItem,
        confirmed: bool,
    ) -> Result<Option<usize>, String> {
        self.check_sequence_switch()?;
        let (edited, count) = self.project.borrow().without_bin_item(item)?;
        if !confirmed {
            return Ok(Some(count));
        }
        let cursor = edited.cursor_position.unwrap_or_default();
        let switched = edited.active_sequence() != self.project.borrow().active_sequence();
        self.commit_context_edit(edited, "remove-bin-item", Some(Vec::new()))?;
        if switched {
            playback_state::seek_time(&self.player, cursor);
        }
        Ok(None)
    }

    pub fn preview_sequence(&mut self, id: Uuid, point: Vec2) -> bool {
        self.clear_drop_preview();
        let Some(placement) = self.external_drop_placement(point) else {
            return false;
        };
        let spec = {
            let project = self.project.borrow();
            let Some(sequence) = project.folded_sequence(id) else {
                return false;
            };
            let duration = sequence.duration();
            if duration == Time::ZERO || !project.can_place_sequence(id) {
                return false;
            }
            placement::PreviewSpec {
                icon: drawing::decoration::Icon("layers-and-objects-symbolic"),
                duration,
                video_streams: usize::from(!sequence.video_tracks.is_empty()),
                audio_streams: usize::from(!sequence.audio_tracks.is_empty()),
            }
        };
        self.set_import_preview(point, placement, [spec])
    }

    pub fn drop_sequence(&mut self, id: Uuid, point: Vec2) -> Result<(), String> {
        if !self.preview_sequence(id, point) {
            return Err("Cannot place this sequence here".into());
        }
        let mut drag = self.import_preview.take().expect("sequence preview");
        let (preview, _) = drag.clips.pop().expect("sequence clip");
        self.drags.move_preview = Default::default();
        let mut edited = self.project.borrow().clone();
        let keys = import::place_sequence(&mut edited, id, &preview);
        self.commit_sequence_clips(edited, keys, "insert-sequence")
    }
}
