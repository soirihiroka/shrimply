use super::*;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TrackAddOutcome {
    Import,
    Changed,
    Unchanged,
}

impl Scene {
    pub fn activate_track_add_at(
        &mut self,
        key: TrackKey,
        action: TrackAddAction,
        position: Time,
        input: Option<&str>,
    ) -> Result<TrackAddOutcome, String> {
        if action == TrackAddAction::Import {
            return Ok(TrackAddOutcome::Import);
        }
        let mut edited = self.project.borrow().clone();
        let Some(item) = self.preferences.snapshot.with(|prefs| {
            shrimply_timeline_edit::insert_track_add(
                &mut edited,
                key,
                action,
                position,
                TrackAddSettings {
                    input,
                    default_visual_duration: prefs.default_visual_duration,
                    default_text_font_family: &prefs.default_text_font_family,
                },
            )
        })?
        else {
            return Ok(TrackAddOutcome::Unchanged);
        };
        #[cfg(not(target_arch = "wasm32"))]
        shrimply_project_service::live::bind_new_clip(&mut edited, &item);
        let duration = edited.duration();
        self.commit_project_edit(
            edited,
            "create-generated-item",
            project_change_for_kinds(Some(duration), [key.kind], true, true),
        )?;
        selection_state::select_item_address(&self.selection, &self.project.borrow(), item);
        Ok(TrackAddOutcome::Changed)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn import_track_file_at(
        &mut self,
        path: PathBuf,
        targets: &[TrackKey],
        position: Time,
    ) -> Result<crate::import_queue::ImportStart, String> {
        self.external.imports.enqueue_tracks(
            vec![path],
            &self.project.borrow(),
            targets,
            position,
            self.default_visual_duration(),
        )
    }
}
