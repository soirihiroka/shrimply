use crate::items::{fit_audio_transitions, fit_visual_transitions, shifted_media_source_offset};
use crate::project::{
    AudioClipTransition, AudioClipTransitionCurve, AudioTransition, ItemAddress, ItemKind, ItemMut,
    ItemRef, Project, SequenceScopeId, Time, TrackAddress, TrackMut, TransitionSide,
    VideoItemContent, VisualClipTransition, VisualTransition,
};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SequenceTimeline {
    scope: SequenceScopeId,
}

impl SequenceTimeline {
    pub fn root() -> Self {
        Self {
            scope: SequenceScopeId::root(),
        }
    }

    pub fn new(scope: SequenceScopeId) -> Self {
        Self { scope }
    }

    pub fn for_item(project: &Project, address: &ItemAddress) -> Option<Self> {
        project.item_scope(address).map(Self::new)
    }

    pub fn for_track(project: &Project, address: &TrackAddress) -> Option<Self> {
        project.track_scope(address).map(Self::new)
    }

    pub fn scope(&self) -> &SequenceScopeId {
        &self.scope
    }

    pub fn contains_track(&self, project: &Project, address: &TrackAddress) -> bool {
        project
            .track_scope(address)
            .is_some_and(|s| s == self.scope)
    }

    pub fn contains_item(&self, project: &Project, address: &ItemAddress) -> bool {
        project.item_scope(address).is_some_and(|s| s == self.scope)
    }

    pub fn tracks(&self, project: &Project) -> Vec<TrackAddress> {
        let mut addresses = Vec::new();
        if self.scope.is_root() {
            addresses.extend(
                project
                    .comment_tracks
                    .iter()
                    .map(|t| TrackAddress::Comment { track_id: t.id }),
            );
            addresses.extend(
                project
                    .caption_tracks
                    .iter()
                    .map(|t| TrackAddress::Caption { track_id: t.id }),
            );
        }
        if let (Some(path), Some(tracks)) = (
            project.sequence_path_for_scope(ItemKind::Video, &self.scope),
            project.video_tracks_for_scope(&self.scope),
        ) {
            addresses.extend(tracks.iter().map(|t| TrackAddress::Video {
                sequence_path: path.clone(),
                track_id: t.id,
            }));
        }
        if let (Some(path), Some(tracks)) = (
            project.sequence_path_for_scope(ItemKind::Audio, &self.scope),
            project.audio_tracks_for_scope(&self.scope),
        ) {
            addresses.extend(tracks.iter().map(|t| TrackAddress::Audio {
                sequence_path: path.clone(),
                track_id: t.id,
            }));
        }
        addresses
    }

    pub fn items(&self, project: &Project) -> Vec<ItemAddress> {
        let mut addresses = Vec::new();
        for track in self.tracks(project) {
            if let Some(items) = project.track(&track) {
                addresses.extend(items.items().map(|item| track.item(item.id())));
            }
        }
        addresses
    }

    pub fn timeline_item_times(
        &self,
        project: &Project,
        address: &ItemAddress,
    ) -> Option<(Time, Time)> {
        self.contains_item(project, address)
            .then(|| project.timeline_item_times(address))?
    }

    pub fn transition_durations(
        &self,
        project: &Project,
        address: &ItemAddress,
    ) -> Option<(Option<Time>, Option<Time>)> {
        if !self.contains_item(project, address) {
            return None;
        }
        match project.item(address)? {
            ItemRef::Video(item)
                if !matches!(
                    item.content,
                    VideoItemContent::Obj(_) | VideoItemContent::Gaussian(_)
                ) =>
            {
                Some((
                    item.transitions.intro.as_ref().map(|v| v.duration),
                    item.transitions.outro.as_ref().map(|v| v.duration),
                ))
            }
            ItemRef::Audio(item) => Some((
                item.transitions.intro.as_ref().map(|v| v.duration),
                item.transitions.outro.as_ref().map(|v| v.duration),
            )),
            _ => None,
        }
    }

    pub fn timeline_transition_durations(
        &self,
        project: &Project,
        address: &ItemAddress,
    ) -> Option<(Option<Time>, Option<Time>)> {
        let (intro, outro) = self.transition_durations(project, address)?;
        Some((
            intro.and_then(|d| {
                self.timeline_transition_duration(project, address, TransitionSide::Intro, d)
            }),
            outro.and_then(|d| {
                self.timeline_transition_duration(project, address, TransitionSide::Outro, d)
            }),
        ))
    }

    pub fn timeline_transition_duration(
        &self,
        project: &Project,
        address: &ItemAddress,
        side: TransitionSide,
        duration: Time,
    ) -> Option<Time> {
        if !self.contains_item(project, address) {
            return None;
        }
        let (start, end) = project.item(address)?.times();
        let (a, b) = match side {
            TransitionSide::Intro => (start, start.saturating_add(duration)),
            TransitionSide::Outro => (end.saturating_sub(duration), end),
        };
        timeline_span(project, &address.track(), a, b)
    }

    pub fn timeline_clip_transition_duration(
        &self,
        project: &Project,
        address: &ItemAddress,
        duration: Time,
    ) -> Option<Time> {
        if !self.contains_item(project, address) {
            return None;
        }
        let cut = project.item(address)?.times().1;
        let half = crate::math::clip_transition_half_duration(duration);
        timeline_span(
            project,
            &address.track(),
            cut.saturating_sub(half),
            cut.saturating_add(half),
        )
    }

    pub fn apply_transition(
        &self,
        project: &mut Project,
        address: &ItemAddress,
        side: TransitionSide,
        duration: Option<Time>,
    ) -> bool {
        if !self.contains_item(project, address) {
            return false;
        }
        let canvas_size = project.canvas_size;
        macro_rules! set_slot {
            ($tr:expr, $make:expr) => {{
                let slot = match side {
                    TransitionSide::Intro => &mut $tr.intro,
                    TransitionSide::Outro => &mut $tr.outro,
                };
                match duration {
                    None => *slot = None,
                    Some(d) => match slot.as_mut() {
                        Some(existing) => existing.duration = d,
                        None => *slot = Some($make(d)),
                    },
                }
                true
            }};
        }
        match project.item_mut(address) {
            Some(ItemMut::Video(item)) => set_slot!(item.transitions, |d| VisualTransition::new(
                side,
                d,
                canvas_size
            )),
            Some(ItemMut::Audio(item)) => {
                set_slot!(item.transitions, |d| AudioTransition::new(side, d))
            }
            _ => false,
        }
    }

    pub fn apply_clip_transition(
        &self,
        project: &mut Project,
        outgoing: &ItemAddress,
        incoming: &ItemAddress,
        duration: Option<Time>,
    ) -> bool {
        if !self.contains_item(project, outgoing)
            || !self.contains_item(project, incoming)
            || outgoing.track() != incoming.track()
        {
            return false;
        }
        let (track, out_id, in_id) = (outgoing.track(), outgoing.item_id(), incoming.item_id());
        macro_rules! set_to_next {
            ($items:expr, $apply:expr) => {{
                let Some(idx) = $items.iter().position(|i| i.id == out_id) else {
                    return false;
                };
                if $items
                    .get(idx + 1)
                    .is_none_or(|inc| inc.id != in_id || $items[idx].end != inc.start)
                {
                    return false;
                }
                $apply(&mut $items[idx].transitions.to_next);
                true
            }};
        }
        match project.track_mut(&track) {
            Some(TrackMut::Video(t)) => {
                set_to_next!(t.items, |slot: &mut Option<VisualClipTransition>| {
                    match duration {
                        None => *slot = None,
                        Some(d) => match slot.as_mut() {
                            Some(tr) => {
                                tr.target_item_id = in_id;
                                tr.duration = d;
                            }
                            None => *slot = Some(VisualClipTransition::new(in_id, d)),
                        },
                    }
                })
            }
            Some(TrackMut::Audio(t)) => {
                set_to_next!(t.items, |slot: &mut Option<Box<AudioClipTransition>>| {
                    *slot = duration.map(|d| {
                        let curve = slot
                            .as_ref()
                            .map_or(AudioClipTransitionCurve::EqualPower, |v| v.curve);
                        Box::new(AudioClipTransition {
                            target_item_id: in_id,
                            duration: d,
                            curve,
                        })
                    });
                })
            }
            _ => false,
        }
    }

    pub fn apply_clip_transition_cut(
        &self,
        project: &mut Project,
        outgoing: &ItemAddress,
        incoming: &ItemAddress,
        cut: Time,
    ) -> bool {
        if !self.contains_item(project, outgoing)
            || !self.contains_item(project, incoming)
            || outgoing.track() != incoming.track()
        {
            return false;
        }
        let (track, out_id, in_id) = (outgoing.track(), outgoing.item_id(), incoming.item_id());
        macro_rules! roll_cut {
            ($items:expr, $fit:expr, $on_roll:expr) => {{
                let Some(idx) = $items.iter().position(|i| i.id == out_id) else {
                    return false;
                };
                let (left, right) = $items.split_at_mut(idx + 1);
                let out_item = &mut left[idx];
                let Some(in_item) = right.first_mut() else {
                    return false;
                };
                if in_item.id != in_id
                    || out_item.end != in_item.start
                    || out_item
                        .transitions
                        .to_next
                        .as_ref()
                        .is_none_or(|t| t.target_item_id != in_id)
                    || cut <= out_item.start
                    || cut >= in_item.end
                {
                    return false;
                }
                $on_roll(&mut *in_item);
                in_item.time_offset = shifted_media_source_offset(
                    in_item.time_offset,
                    in_item.start,
                    cut,
                    in_item.playback_speed,
                );
                out_item.end = cut;
                in_item.start = cut;
                $fit(out_item);
                $fit(in_item);
                true
            }};
        }
        match project.track_mut(&track) {
            Some(TrackMut::Video(t)) => roll_cut!(
                t.items,
                fit_visual_transitions,
                |inc: &mut crate::project::VideoItem| {
                    inc.animation_time_offset = Time {
                        seconds: inc.animation_time_offset.seconds + cut.seconds
                            - inc.start.seconds,
                    };
                }
            ),
            Some(TrackMut::Audio(t)) => roll_cut!(t.items, fit_audio_transitions, |_| {}),
            _ => false,
        }
    }

    pub fn allows_track_drop(
        &self,
        project: &Project,
        source: &ItemAddress,
        target: &TrackAddress,
    ) -> bool {
        self.contains_item(project, source)
            && source.kind() == target.kind()
            && project.track(target).is_some()
            && project.can_move_item_to_sequence_path(source, target.sequence_path())
    }

    pub fn allows_new_track_drop(
        &self,
        project: &Project,
        source: &ItemAddress,
        path: &[uuid::Uuid],
    ) -> bool {
        self.contains_item(project, source)
            && project
                .sequence_scope_for_path(source.kind(), path)
                .is_some()
            && !path.contains(&source.item_id())
            && project.can_move_item_to_sequence_path(source, path)
    }

    pub fn move_item_out(
        &self,
        project: &mut Project,
        address: &ItemAddress,
    ) -> Option<ItemAddress> {
        if !self.contains_item(project, address) {
            return None;
        }
        let parent_scope = self.scope.parent()?;
        let parent_path = project.sequence_path_for_scope(address.kind(), &parent_scope)?;
        let (tl_start, tl_end) = project.timeline_item_times(address)?;
        let (start, end) =
            crate::items::sequence_range(project, address.kind(), &parent_path, tl_start, tl_end)?;
        project.move_item_to_new_top_track(address, &parent_path, start, end)
    }
}

fn timeline_span(project: &Project, track: &TrackAddress, a: Time, b: Time) -> Option<Time> {
    let first = project.sequence_time_to_timeline(track, a)?;
    let second = project.sequence_time_to_timeline(track, b)?;
    Some(first.max(second).saturating_sub(first.min(second)))
}
