use super::{CaptionTrack, FoldedSequence, Project, Time};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// The editor and player operate on one local timeline. Keep the main tracks
// aside while editing a bin sequence, moving (never duplicating) its tracks.
#[derive(Clone, Debug)]
pub struct SequenceView {
    pub(super) main: FoldedSequence,
    captions: Vec<CaptionTrack>,
    path: Vec<Level>,
}

#[derive(Clone, Copy, Debug)]
struct Level {
    id: Uuid,
    original_duration: Time,
    parent_cursor: Option<Time>,
    parent_zoom: Option<Time>,
}

impl Project {
    pub fn active_sequence(&self) -> Option<Uuid> {
        self.sequence_view
            .as_ref()?
            .path
            .last()
            .map(|level| level.id)
    }

    pub fn sequence_name(&self, id: Uuid) -> Option<std::borrow::Cow<'_, str>> {
        let (index, sequence) = self
            .folded_sequences
            .iter()
            .enumerate()
            .find(|(_, s)| s.id == id)?;
        Some(if sequence.name.is_empty() {
            format!("Sequence {}", index + 1).into()
        } else {
            sequence.name.as_ref().into()
        })
    }

    pub fn can_place_sequence(&self, id: Uuid) -> bool {
        self.folded_sequence(id).is_some()
            && self.can_insert_sequence_reference(id, self.active_sequence())
    }

    fn swap_sequence_tracks(&mut self, id: Uuid) {
        let sequence = self
            .folded_sequences
            .iter_mut()
            .find(|s| s.id == id)
            .expect("open sequence must belong to the project");
        std::mem::swap(&mut self.comment_tracks, &mut sequence.comment_tracks);
        std::mem::swap(&mut self.video_tracks, &mut sequence.video_tracks);
        std::mem::swap(&mut self.audio_tracks, &mut sequence.audio_tracks);
    }

    fn store_sequence(&mut self, level: Level) {
        self.swap_sequence_tracks(level.id);
        let duration = self
            .folded_sequence(level.id)
            .expect("stored sequence")
            .duration();
        if duration != level.original_duration {
            self.update_sequence_duration(level.id, duration);
        }
    }

    pub fn open_sequence(&mut self, id: Uuid) -> bool {
        let Some(sequence) = self.folded_sequence(id) else {
            return false;
        };
        let original_duration = sequence.duration();
        if let Some(&active) = self.sequence_view.as_ref().and_then(|v| v.path.last()) {
            if active.id == id {
                return false;
            }
            self.store_sequence(active);
        }
        let view = self.sequence_view.get_or_insert_with(|| {
            Box::new(SequenceView {
                main: FoldedSequence {
                    comment_tracks: std::mem::take(&mut self.comment_tracks),
                    video_tracks: std::mem::take(&mut self.video_tracks),
                    audio_tracks: std::mem::take(&mut self.audio_tracks),
                    ..Default::default()
                },
                captions: std::mem::take(&mut self.caption_tracks),
                path: Vec::new(),
            })
        });
        view.path.push(Level {
            id,
            original_duration,
            parent_cursor: self.cursor_position.take(),
            parent_zoom: self.timeline_zoom.take(),
        });
        self.swap_sequence_tracks(id);
        true
    }

    pub fn leave_sequence(&mut self) -> bool {
        let Some(view) = self.sequence_view.as_mut() else {
            return false;
        };
        let level = view.path.pop().expect("open sequence has a parent");
        let parent = view.path.last().map(|level| level.id);
        self.store_sequence(level);
        self.cursor_position = level.parent_cursor;
        self.timeline_zoom = level.parent_zoom;
        if let Some(parent) = parent {
            self.swap_sequence_tracks(parent);
            // The parent may already have been edited before entering this child.
            let duration = self.duration();
            let view = self.sequence_view.as_mut().expect("open sequence");
            view.path
                .last_mut()
                .expect("parent sequence")
                .original_duration = duration;
        } else {
            let view = self.sequence_view.take().expect("open sequence");
            self.comment_tracks = view.main.comment_tracks;
            self.video_tracks = view.main.video_tracks;
            self.audio_tracks = view.main.audio_tracks;
            self.caption_tracks = view.captions;
        }
        true
    }

    pub(super) fn return_to_main(&mut self) {
        while self.leave_sequence() {}
    }

    pub fn main_snapshot(&self) -> Self {
        let mut snapshot = self.clone();
        snapshot.return_to_main();
        snapshot
    }

    pub(super) fn restore_sequence_view(&mut self, source: &Self) {
        self.return_to_main();
        if let Some(view) = &source.sequence_view {
            for level in &view.path {
                self.cursor_position = level.parent_cursor;
                self.timeline_zoom = level.parent_zoom;
                if !self.open_sequence(level.id) {
                    return;
                }
            }
        }
        self.cursor_position = source.cursor_position;
        self.timeline_zoom = source.timeline_zoom;
    }

    #[cfg(feature = "editor")]
    pub(super) fn main_position(&self) -> (Option<Time>, Option<Time>) {
        self.sequence_view
            .as_ref()
            .and_then(|v| v.path.first())
            .map_or((self.cursor_position, self.timeline_zoom), |l| {
                (l.parent_cursor, l.parent_zoom)
            })
    }
}

// All serializers, including shared project changes and browser saves, see
// the document in main-sequence order, irrespective of the current editor view.
impl Serialize for Project {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.sequence_view.is_some() {
            Self::serialize(&self.main_snapshot(), serializer)
        } else {
            Self::serialize(self, serializer)
        }
    }
}

impl<'de> Deserialize<'de> for Project {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Timeline references serialize only their manifest key, even over local IPC.
        let mut project = Self::deserialize(deserializer)?;
        project.bind_project_files();
        Ok(project)
    }
}
