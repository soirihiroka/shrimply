use super::*;
use shrimply_project_document::project::{ItemAddress, VideoItem, VisualTrack};
use shrimply_visual_core::{
    clip_transition::{ActiveClipTransition, held_item},
    raster_modifiers::{CaptureBranch, capture_branch, capture_item},
    sequence::{Selection, active_tracks, morph_endpoint},
};
use std::borrow::Cow;

pub(super) struct PreparedItem<'a> {
    pub item: Cow<'a, VideoItem>,
    pub motion_blur_source: Option<Cow<'a, VideoItem>>,
    pub address: ItemAddress,
    pub time: Time,
    pub sample_time: Time,
    pub content_time: Time,
    pub capture_branch: CaptureBranch,
    pub scope_positions: Vec<Time>,
    pub audio: Option<FrameAudioAnalysis>,
    pub clip_transition: Option<ActiveClipTransition>,
    pub morph_peer: Option<uuid::Uuid>,
    pub children: Option<Vec<PreparedItem<'a>>>,
    pub lane: usize,
    pub dependencies: Vec<shrimply_visual_core::raster_modifiers::ExternalDependency>,
    pub video_mask: Option<shrimply_project_document::project::CanvasSize>,
}

impl FrameContent {
    pub(super) fn from_items(items: &[PreparedItem<'_>]) -> Self {
        let Some(first) = items.first() else {
            return Self::Composite;
        };
        let track = first.address.track_id();
        if items
            .iter()
            .any(|item| item.address.track_id() != track || item.item.is_live())
        {
            return Self::Composite;
        }
        let single = items.len() == 1
            && first.children.is_none()
            && first.morph_peer.is_none()
            && first.clip_transition.is_none();
        Self::Track {
            track,
            only_item: single.then_some(first.address.item_id()),
        }
    }
}

impl PreparedItem<'_> {
    pub(super) fn uses_live_input(&self) -> bool {
        let source = self.motion_blur_source.as_ref().unwrap_or(&self.item);
        source.uses_live_input()
            || self
                .children
                .as_ref()
                .is_some_and(|children| children.iter().any(Self::uses_live_input))
    }
}

#[derive(Clone, Copy)]
pub(super) enum Target<'a> {
    Items(&'a [uuid::Uuid]),
    Item {
        address: &'a ItemAddress,
        scope_positions: Option<&'a [Time]>,
        modifier_input: Option<bool>,
    },
    Track(&'a TrackAddress),
}

#[derive(Default)]
pub(super) struct Scope {
    pub time: Time,
    pub path: Vec<uuid::Uuid>,
    pub ancestors: Vec<uuid::Uuid>,
    pub positions: Vec<Time>,
    pub before: Option<uuid::Uuid>,
    pub lane: usize,
}

impl Scene {
    /// Delay all non-visibility dependencies until the clip is actually visible.
    /// Failed producers stay local to their consumers, preserving property fallback.
    fn prepare_signals(
        &mut self,
        project: &Project,
        evaluation: &mut VisualEvaluation,
        item: &VideoItem,
        visibility_only: bool,
    ) -> bool {
        let mut waiting = false;
        evaluation.visit_signal_scenes(item, visibility_only, |producer, files| {
            if self.expressions.frame_scenes.contains_key(&producer.id) {
                return;
            }
            let strict = self.strict_sources;
            let revision = self
                .ebi_source_mut(
                    project,
                    producer,
                    (producer.start, producer.end),
                    Some(files),
                )
                .and_then(|source| {
                    source.signal_revision(
                        producer,
                        project.canvas_size,
                        project.fps,
                        strict,
                        files,
                    )
                });
            let prepared = match revision {
                Ok((Some(scene), changed)) => {
                    if changed {
                        self.request_frame();
                    }
                    Ok(scene)
                }
                Ok((None, _)) => {
                    waiting = true;
                    return;
                }
                Err(error) => Err(error),
            };
            self.expressions.frame_scenes.insert(producer.id, prepared);
        });
        self.signal_pending |= waiting;
        !waiting
    }

    pub(super) fn items<'a>(
        &mut self,
        project: &'a Project,
        tracks: &'a [VisualTrack],
        audio: &FrameAudioAnalysis,
        scope: &Scope,
        target: Option<Target<'_>>,
        requests: &mut Vec<media::Request>,
    ) -> Result<Vec<PreparedItem<'a>>, String> {
        let position = match target {
            Some(Target::Item {
                scope_positions: Some(positions),
                ..
            }) => positions
                .get(scope.path.len())
                .copied()
                .unwrap_or(scope.time),
            _ => scope.time,
        };
        let mut scope_positions = scope.positions.clone();
        scope_positions.push(position);
        let selected = match target {
            Some(Target::Items(ids)) if scope.path.is_empty() => Some(ids),
            _ => None,
        };
        let mut active_items = active_tracks(tracks, position, selected);
        if target.is_none() {
            active_items.retain(|active| Some(active.item.id) != self.excluded_item_id);
        }
        let selection = match target {
            Some(Target::Item { address, .. }) => Some(Selection::Item(address)),
            Some(Target::Track(track @ TrackAddress::Video { .. })) => {
                Some(Selection::Track(track))
            }
            Some(Target::Track(_)) => return Err("Frame capture requires a visual track".into()),
            _ => None,
        };
        if let Some(selection) = selection {
            active_items.retain(|active| selection.includes(active, scope.path.len()));
        }
        let mut items = Vec::with_capacity(active_items.len());
        for (active_index, active) in active_items.iter().enumerate() {
            let address = ItemAddress::Video {
                sequence_path: scope.path.clone(),
                track_id: active.track_id,
                item_id: active.item.id,
            };
            let (branch, snap_content) = match target {
                Some(Target::Item {
                    address: target,
                    modifier_input: Some(snap),
                    ..
                }) => (capture_branch(target, &address), snap),
                _ => (CaptureBranch::Normal, false),
            };
            let clip_transition = (branch == CaptureBranch::Normal)
                .then_some(active.clip_transition)
                .flatten();
            let morph = (branch == CaptureBranch::Normal)
                .then(|| morph_endpoint(&active_items, active_index))
                .flatten();
            let endpoint_time = morph.map(|endpoint| endpoint.sample_time);
            let item_time = endpoint_time.unwrap_or(position);
            let sample_time = active.item.playback_sample_time(item_time);
            let mut item_scope_positions = scope_positions.clone();
            *item_scope_positions.last_mut().expect("active scope") = item_time;
            let audio_time = if scope.path.is_empty() && sample_time != item_time {
                Some(sample_time)
            } else {
                endpoint_time
            };
            let sampled_audio = audio_time.map(|time| {
                let audio = self
                    .audio_sampler
                    .sample(project, time, self.audio_revision);
                self.sampled_audio.push(audio.clone());
                audio
            });
            let item_audio = sampled_audio.as_ref().unwrap_or(audio);
            let item = if endpoint_time.is_some()
                || (branch != CaptureBranch::Normal && scope.before.is_none())
            {
                Cow::Borrowed(active.item)
            } else {
                held_item(active.item, position, active.clip_transition.is_some())
            };
            let item = if let Some(before) = scope.before
                && branch == CaptureBranch::Item
            {
                shrimply_visual_core::raster_modifiers::capture_before(item, before)?
            } else {
                capture_item(item, branch)
            };
            let show_capture = self.live_recording_active() && branch == CaptureBranch::Normal;
            let Some(item) = super::live_preview_item(item, show_capture) else {
                continue;
            };
            let (item, motion_blur_source) = if branch == CaptureBranch::Host {
                (item, None)
            } else {
                match shrimply_visual_core::modifier_cache::effective_item_at(
                    &address,
                    &item,
                    project.canvas_size,
                    sample_time,
                )? {
                    Some(cached) => (Cow::Owned(cached), Some(item)),
                    None => (item, None),
                }
            };
            let ignore_visibility = branch != CaptureBranch::Normal
                || matches!(
                    target,
                    Some(Target::Item {
                        modifier_input: None,
                        ..
                    })
                );
            let timing_item = motion_blur_source.as_deref().unwrap_or(&item);
            let mut evaluation = VisualEvaluation::for_item_with_audio(
                project,
                timing_item,
                sample_time,
                item_audio,
            );
            if !ignore_visibility
                && (!self.prepare_signals(project, &mut evaluation, timing_item, true)
                    || !resolve_bool(&item.visibility, &evaluation, &mut self.expressions))
            {
                continue;
            }
            if !self.prepare_signals(project, &mut evaluation, timing_item, false) {
                continue;
            }
            let content_time = if branch == CaptureBranch::Item && snap_content {
                shrimply_visual_core::transparent_fill::snapped_transparent_fill_position(
                    project,
                    &item,
                    sample_time,
                )
            } else {
                shrimply_visual_core::transparent_fill::render_position(project, &item, sample_time)
            };
            let source_time = match item.content {
                VideoItemContent::Media
                | VideoItemContent::Gif
                | VideoItemContent::AnimatedImage
                | VideoItemContent::Asciinema(_)
                | VideoItemContent::Live(_)
                    if !matches!(item.content, VideoItemContent::Live(_))
                        || item.has_recorded_live_media() =>
                {
                    let Some(time) = video_source_time_at(&item, content_time) else {
                        continue;
                    };
                    time
                }
                _ => {
                    if shrimply_project_document::project::generated_item_time(
                        timing_item,
                        sample_time,
                    )
                    .is_none()
                    {
                        continue;
                    }
                    Time::ZERO
                }
            };
            let mut lane = scope.lane;
            let clip_span = project
                .projected_item_times(&address)
                .unwrap_or((item.start, item.end));
            let children = if let VideoItemContent::FoldedSequence(reference) = item.content {
                let Some((sequence, time)) = shrimply_visual_core::sequence::resolve(
                    project,
                    &item,
                    reference,
                    sample_time,
                    &scope.ancestors,
                )?
                else {
                    continue;
                };
                let mut child_scope = Scope {
                    time,
                    path: scope.path.clone(),
                    ancestors: scope.ancestors.clone(),
                    positions: item_scope_positions.clone(),
                    before: scope.before,
                    lane: scope.lane,
                };
                child_scope.path.push(item.id);
                child_scope.ancestors.push(reference.sequence_id);
                let children = self.items(
                    project,
                    &sequence.video_tracks,
                    item_audio,
                    &child_scope,
                    target,
                    requests,
                )?;
                if children.is_empty() {
                    continue;
                }
                Some(children)
            } else {
                if let Some(req) = media::Request::new(
                    &item,
                    address.clone(),
                    source_time,
                    clip_span,
                    self.requested_accuracy,
                    media::Plane::Content(lane),
                ) {
                    if lane != 0
                        && item.alpha_mask_video.is_none()
                        && let Some(shared) = req.shared_content_lane(requests)
                    {
                        lane = shared;
                    } else {
                        requests.push(req);
                    }
                }
                None
            };
            let video_mask = item
                .alpha_mask_video
                .map(|stream| {
                    let (source, size) = shrimply_visual_core::alpha_mask::video_source(
                        &item,
                        stream,
                        project.canvas_size,
                    );
                    let req = media::Request::new(
                        &source,
                        address.clone(),
                        source_time,
                        clip_span,
                        self.requested_accuracy,
                        media::Plane::Alpha(lane),
                    )
                    .ok_or("This source does not provide an alpha video stream")?;
                    requests.push(req);
                    Ok::<_, String>(size)
                })
                .transpose()?;
            let dependencies = shrimply_visual_core::raster_modifiers::external_dependencies(
                shrimply_visual_core::raster_modifiers::ChainRequest {
                    project,
                    address: &address,
                    item: &item,
                    position: sample_time,
                    scope_positions: &item_scope_positions,
                    require_complete_assets: false,
                },
                &evaluation,
                &mut self.expressions,
            )?;
            items.push(PreparedItem {
                lane,
                dependencies,
                item,
                motion_blur_source,
                address,
                time: item_time,
                sample_time,
                content_time,
                capture_branch: branch,
                scope_positions: item_scope_positions,
                audio: sampled_audio,
                clip_transition,
                morph_peer: morph.map(|endpoint| endpoint.peer_id),
                children,
                video_mask,
            });
        }
        if items.iter().any(|p| p.morph_peer.is_some()) {
            let ids: std::collections::HashSet<_> =
                items.iter().map(|p| p.address.item_id()).collect();
            items.retain(|p| p.morph_peer.is_none_or(|peer| ids.contains(&peer)));
        }
        Ok(items)
    }
}
