use shrimply_project_document::project::{
    ItemAddress, ItemRef, Project, Time, TrackAddress, TransitionSide,
};
use shrimply_timeline_edit::selection_state::{self, SharedSelectionState};

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum InspectorTarget {
    Project,
    MediaBin,
    Performance,
    Item(ItemAddress),
    Track(TrackAddress),
    Transition {
        item: ItemAddress,
        side: TransitionSide,
    },
}

pub(crate) fn resolve(project: &Project, selection: &SharedSelectionState) -> InspectorTarget {
    let target = if selection_state::performance_inspector(selection) {
        InspectorTarget::Performance
    } else if let Some((item, side)) =
        selection_state::focused_transition_address(selection, project)
    {
        InspectorTarget::Transition { item, side }
    } else if let Some(item) = selection_state::focused_item_address(selection, project) {
        InspectorTarget::Item(item)
    } else if let Some(track) = selection_state::focused_track_address(selection, project) {
        InspectorTarget::Track(track)
    } else {
        InspectorTarget::MediaBin
    };
    if target.available(project) {
        target
    } else {
        InspectorTarget::MediaBin
    }
}

impl InspectorTarget {
    pub fn from_context(item: Option<&ItemAddress>, track: Option<&TrackAddress>) -> Option<Self> {
        item.cloned()
            .map(Self::Item)
            .or_else(|| track.cloned().map(Self::Track))
    }

    pub fn available(&self, project: &Project) -> bool {
        fn has_transition<T, C>(
            side: TransitionSide,
            intro: &Option<T>,
            outro: &Option<T>,
            to_next: &Option<C>,
        ) -> bool {
            match side {
                TransitionSide::Intro => intro.is_some(),
                TransitionSide::Outro => to_next.is_some() || outro.is_some(),
            }
        }
        match self {
            Self::Project | Self::MediaBin | Self::Performance => true,
            Self::Item(address) => project.item(address).is_some(),
            Self::Track(address) => project.track(address).is_some(),
            Self::Transition { item, side } => match project.item(item) {
                Some(ItemRef::Video(i)) => has_transition(
                    *side,
                    &i.transitions.intro,
                    &i.transitions.outro,
                    &i.transitions.to_next,
                ),
                Some(ItemRef::Audio(i)) => has_transition(
                    *side,
                    &i.transitions.intro,
                    &i.transitions.outro,
                    &i.transitions.to_next,
                ),
                _ => false,
            },
        }
    }
}

pub(crate) fn keyframe_range(project: &Project, address: &ItemAddress) -> Option<(Time, Time)> {
    let (start, end) = project.projected_item_times(address)?;
    let track = address.track();
    let local = |time| {
        let time = project.timeline_time_to_sequence(&track, time)?;
        match project.item(address)? {
            ItemRef::Video(item) => {
                Some(shrimply_project_document::project::generated_item_animation_time(item, time))
            }
            ItemRef::Audio(item) => Some(time.signed_sub(item.start)),
            ItemRef::Comment(item) => Some(time.signed_sub(item.start)),
            ItemRef::Caption(item) => Some(time.signed_sub(item.start)),
        }
    };
    let (start, end) = (local(start)?, local(end)?);
    Some(if start <= end {
        (start, end)
    } else {
        (end, start)
    })
}
