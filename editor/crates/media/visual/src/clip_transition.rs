//! Shared clip-pair selection and transition state, preserving CUDA ordering.
use super::transition::Spatial;
use panko_geometry::Size2D;
use shrimply_project_document::{
    project::{
        CanvasSize, ClipMotion, Time, VideoItem, VisualClipTransition, VisualClipTransitionKind,
    },
    timeline_search,
};
use uuid::Uuid;

pub struct ActiveItem<'a> {
    pub item: &'a VideoItem,
    pub clip_transition: Option<ActiveClipTransition>,
    pub previous: Option<&'a VideoItem>,
}

#[derive(Clone, Copy)]
pub struct ActiveClipTransition {
    pub definition: VisualClipTransition,
    pub progress: f32,
    pub role: ClipTransitionRole,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum ClipTransitionRole {
    Outgoing,
    Incoming,
}

impl ActiveClipTransition {
    pub(super) fn motion(&self) -> ClipMotion {
        match (self.role, self.definition.incoming) {
            (ClipTransitionRole::Incoming, Some(motion)) => motion,
            _ => self.definition.motion(),
        }
    }

    fn at(definition: VisualClipTransition, role: ClipTransitionRole, mut progress: f32) -> Self {
        use VisualClipTransitionKind::{BouncePush, Flip};
        let mut active = Self {
            definition,
            progress,
            role,
        };
        // Two faces share the same edge-on instant, even with independent curves.
        if definition.kind == Flip && definition.incoming.is_none_or(|m| m.kind == Flip) {
            let incoming = role == ClipTransitionRole::Incoming;
            progress = (progress * 2.0 - f32::from(incoming)).clamp(0.0, 1.0);
        }
        let motion = active.motion();
        let eased = motion.interpolation.value(f64::from(progress)) as f32;
        active.progress = if motion.kind == BouncePush {
            eased.max(0.0)
        } else {
            eased.clamp(0.0, 1.0)
        };
        active
    }
}

pub fn active_items<'a>(
    items: &'a [VideoItem],
    position: Time,
    item_ids: Option<&[Uuid]>,
) -> Vec<ActiveItem<'a>> {
    for pair in items.windows(2) {
        let (outgoing, incoming) = (&pair[0], &pair[1]);
        let Some(transition) = outgoing.transitions.to_next.as_ref() else {
            continue;
        };
        if transition.target_item_id != incoming.id || outgoing.end != incoming.start {
            continue;
        }
        let Some(progress) =
            panko_media::clip_transition_progress(outgoing.end, transition.duration, position)
        else {
            continue;
        };
        return [
            (outgoing, ClipTransitionRole::Outgoing),
            (incoming, ClipTransitionRole::Incoming),
        ]
        .into_iter()
        .filter(|(item, _)| item_ids.is_none_or(|ids| ids.contains(&item.id)))
        .map(|(item, role)| ActiveItem {
            item,
            previous: None,
            clip_transition: Some(ActiveClipTransition::at(*transition, role, progress)),
        })
        .collect();
    }
    timeline_search::overlapping(items, position, position)
        .filter(|(_, item)| {
            position >= item.start
                && position < item.end
                && item_ids.is_none_or(|ids| ids.contains(&item.id))
        })
        .map(|(index, item)| ActiveItem {
            item,
            clip_transition: None,
            previous: index.checked_sub(1).map(|i| &items[i]),
        })
        .collect()
}

pub fn spatial(transition: ActiveClipTransition, render_canvas: CanvasSize) -> Spatial {
    use VisualClipTransitionKind::*;
    let mut spatial = Spatial::default();
    let definition = &transition.definition;
    let incoming = transition.role == ClipTransitionRole::Incoming;
    match definition.kind {
        CrossFade if incoming => spatial.opacity *= transition.progress,
        FadeThroughColor if incoming => {
            spatial.opacity *= (transition.progress * 2.0 - 1.0).max(0.0)
        }
        Push | Slide if incoming || definition.kind == Push => {
            let distance = panko_media::clip_transition_travel_distance(
                render_canvas,
                definition.direction_degrees,
            );
            let travel = if incoming {
                distance * (1.0 - transition.progress)
            } else {
                -distance * transition.progress
            };
            spatial.transform = panko::Mat3::from_translation(panko_media::polar_degrees(
                travel,
                definition.direction_degrees,
            ));
        }
        Zoom if incoming => {
            let center = definition.center * render_canvas.size_2d();
            let scale = panko_media::lerp(definition.zoom_start_scale, 1.0, transition.progress);
            spatial.transform =
                panko_media::scale_around_center(panko::Vec2::splat(scale), 0.0, center);
        }
        _ => {}
    }
    if incoming && definition.fade_opacity && matches!(definition.kind, Slide | Push | Zoom) {
        spatial.opacity *= transition.progress;
    }
    spatial
}

/// Transition pairs stay drawable outside each clip's nominal edit interval.
/// Match CUDA's source handling while leaving property evaluation at timeline time.
pub fn held_item(
    item: &VideoItem,
    position: Time,
    active: bool,
) -> std::borrow::Cow<'_, VideoItem> {
    if active && (position < item.start || position >= item.end) {
        let mut held = item.clone();
        held.repeat_strategy = shrimply_project_document::project::RepeatStrategy::Hold;
        std::borrow::Cow::Owned(held)
    } else {
        std::borrow::Cow::Borrowed(item)
    }
}

pub fn color_layer(transition: ActiveClipTransition) -> Option<(panko::Color<u8>, f32)> {
    (transition.role == ClipTransitionRole::Outgoing
        && transition.definition.kind == VisualClipTransitionKind::FadeThroughColor)
        .then_some((
            transition.definition.fade_color,
            (transition.progress * 2.0).min(1.0),
        ))
}
