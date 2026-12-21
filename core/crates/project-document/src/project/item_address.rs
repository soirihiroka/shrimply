use shrimply_property_model::{InlineStyle, timeline_value::TimelineBase};
use uuid::Uuid;

use super::lifecycle::replace_preserving_readers;
use super::{
    AudioItem, AudioSource, AudioTrack, CaptionItem, CaptionTrack, CommentItem, CommentTrack,
    FoldedSequence, PlaybackSpeed, Project, SequenceReference, SpeedCurve, Time, VideoItem,
    VideoItemContent, VisualTrack, integrate_playback_speed, playback_speed_const,
    playback_speed_is_const_zero, playback_speed_is_zero, safe_add_time, unscaled_time_delta,
};

pub use shrimply_project_types::TrackKind as ItemKind;

pub(super) struct ClipTransitionInfo {
    pub intro: Option<Time>,
    pub outro: Option<Time>,
    pub to_next: Option<(Uuid, Time)>,
}

pub(super) trait TimelineItem {
    fn id(&self) -> Uuid;
    fn id_mut(&mut self) -> &mut Uuid;
    fn start(&self) -> Time;
    fn end(&self) -> Time;
    fn times_mut(&mut self) -> (&mut Time, &mut Time);
}

pub(super) trait TimelineTrack: Default {
    type Item: TimelineItem;
    const KIND_NAME: &'static str;
    fn id(&self) -> Uuid;
    fn id_mut(&mut self) -> &mut Uuid;
    fn enabled(&self) -> bool;
    fn items(&self) -> &[Self::Item];
    fn items_mut(&mut self) -> &mut Vec<Self::Item>;

    fn find_item(&self, matches: impl Fn(&Self::Item) -> bool) -> Option<&Self::Item> {
        self.items().iter().find(|item| matches(item))
    }

    fn find_item_mut(&mut self, matches: impl Fn(&Self::Item) -> bool) -> Option<&mut Self::Item> {
        let index = self.items().iter().position(matches)?;
        self.items_mut().get_mut(index)
    }
}

pub(super) trait SequenceTrack: TimelineTrack {
    fn root_tracks(project: &Project) -> &[Self];
    fn root_tracks_mut(project: &mut Project) -> &mut Vec<Self>;
    fn split_tracks_mut(
        project: &mut Project,
    ) -> (
        &mut Vec<Self>,
        &mut [FoldedSequence],
        Option<&mut FoldedSequence>,
    );
    fn folded_tracks(sequence: &FoldedSequence) -> &[Self];
    fn folded_tracks_mut(sequence: &mut FoldedSequence) -> &mut Vec<Self>;
    fn sequence_reference(item: &Self::Item) -> Option<SequenceReference>;
    fn source_duration_mut(item: &mut Self::Item) -> &mut Time;
    fn host_time(item: &Self::Item) -> SequenceHostTime;
    fn clip_transition_info(item: &Self::Item) -> ClipTransitionInfo;
    fn clear_to_next(item: &mut Self::Item);
    fn set_to_next_duration(item: &mut Self::Item, duration: Time);
}

macro_rules! impl_timeline_item {
    ($($ty:ty),+ $(,)?) => {
        $(impl TimelineItem for $ty {
            fn id(&self) -> Uuid { self.id }
            fn id_mut(&mut self) -> &mut Uuid { &mut self.id }
            fn start(&self) -> Time { self.start }
            fn end(&self) -> Time { self.end }
            fn times_mut(&mut self) -> (&mut Time, &mut Time) { (&mut self.start, &mut self.end) }
        })+
    };
}

macro_rules! impl_timeline_track {
    ($(($track:ty, $item:ty, $name:literal)),+ $(,)?) => {
        $(impl TimelineTrack for $track {
            type Item = $item;
            const KIND_NAME: &'static str = $name;
            fn id(&self) -> Uuid { self.id }
            fn id_mut(&mut self) -> &mut Uuid { &mut self.id }
            fn enabled(&self) -> bool { self.enabled }
            fn items(&self) -> &[Self::Item] { &self.items }
            fn items_mut(&mut self) -> &mut Vec<Self::Item> { &mut self.items }
        })+
    };
}

impl_timeline_item!(CommentItem, CaptionItem, VideoItem, AudioItem);
impl_timeline_track!(
    (CommentTrack, CommentItem, "comment"),
    (CaptionTrack, CaptionItem, "caption"),
    (VisualTrack, VideoItem, "visual"),
    (AudioTrack, AudioItem, "audio"),
);

macro_rules! impl_sequence_track {
    ($track:ty, $field:ident, $kf_origin:expr, $seq_ref:expr) => {
        impl SequenceTrack for $track {
            fn root_tracks(project: &Project) -> &[Self] {
                &project.$field
            }
            fn root_tracks_mut(project: &mut Project) -> &mut Vec<Self> {
                &mut project.$field
            }
            fn split_tracks_mut(
                project: &mut Project,
            ) -> (
                &mut Vec<Self>,
                &mut [FoldedSequence],
                Option<&mut FoldedSequence>,
            ) {
                (
                    &mut project.$field,
                    &mut project.folded_sequences,
                    project.sequence_view.as_mut().map(|v| &mut v.main),
                )
            }
            fn folded_tracks(sequence: &FoldedSequence) -> &[Self] {
                &sequence.$field
            }
            fn folded_tracks_mut(sequence: &mut FoldedSequence) -> &mut Vec<Self> {
                &mut sequence.$field
            }
            fn sequence_reference(item: &Self::Item) -> Option<SequenceReference> {
                ($seq_ref)(item)
            }
            fn source_duration_mut(item: &mut Self::Item) -> &mut Time {
                &mut item.source_duration
            }
            fn host_time(item: &Self::Item) -> SequenceHostTime {
                SequenceHostTime {
                    start: item.start,
                    end: item.end,
                    offset: item.time_offset,
                    keyframe_origin: ($kf_origin)(item),
                    speed: item.playback_speed.clone(),
                }
            }
            fn clip_transition_info(item: &Self::Item) -> ClipTransitionInfo {
                ClipTransitionInfo {
                    intro: item.transitions.intro.as_ref().map(|value| value.duration),
                    outro: item.transitions.outro.as_ref().map(|value| value.duration),
                    to_next: item
                        .transitions
                        .to_next
                        .as_ref()
                        .map(|value| (value.target_item_id, value.duration)),
                }
            }
            fn clear_to_next(item: &mut Self::Item) {
                item.transitions.to_next = None;
            }
            fn set_to_next_duration(item: &mut Self::Item, duration: Time) {
                item.transitions
                    .to_next
                    .as_mut()
                    .expect("existing transition")
                    .duration = duration;
            }
        }
    };
}

impl_sequence_track!(
    VisualTrack,
    video_tracks,
    |item: &VideoItem| item.animation_time_offset,
    |item: &VideoItem| {
        match item.content {
            VideoItemContent::FoldedSequence(reference) => Some(reference),
            _ => None,
        }
    }
);
impl_sequence_track!(
    AudioTrack,
    audio_tracks,
    |_item: &AudioItem| Time::ZERO,
    |item: &AudioItem| {
        match &item.source {
            AudioSource::FoldedSequence(reference) => Some(*reference),
            _ => None,
        }
    }
);

/// The logical nesting of shared folded-sequence instances.
#[derive(Clone, Debug, Default, Eq, Hash, PartialEq)]
pub struct SequenceScopeId(Vec<Uuid>);

impl SequenceScopeId {
    pub fn root() -> Self {
        Self::default()
    }
    pub fn from_instance_ids(instance_ids: Vec<Uuid>) -> Self {
        Self(instance_ids)
    }
    pub fn instance_ids(&self) -> &[Uuid] {
        &self.0
    }
    pub fn is_root(&self) -> bool {
        self.0.is_empty()
    }
    pub fn parent(&self) -> Option<Self> {
        (!self.0.is_empty()).then(|| Self(self.0[..self.0.len() - 1].to_vec()))
    }
    pub fn child(&self, instance_id: Uuid) -> Self {
        let mut instance_ids = self.0.clone();
        instance_ids.push(instance_id);
        Self(instance_ids)
    }
}

#[derive(
    Clone, Debug, Eq, Hash, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TrackAddress {
    #[serde(deserialize_with = "deserialize_root_track")]
    Comment { track_id: Uuid },
    #[serde(deserialize_with = "deserialize_root_track")]
    Caption { track_id: Uuid },
    Video {
        #[serde(default)]
        sequence_path: Vec<Uuid>,
        track_id: Uuid,
    },
    Audio {
        #[serde(default)]
        sequence_path: Vec<Uuid>,
        track_id: Uuid,
    },
}

#[derive(
    Clone, Debug, Eq, Hash, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ItemAddress {
    #[serde(deserialize_with = "deserialize_root_item")]
    Comment { track_id: Uuid, item_id: Uuid },
    #[serde(deserialize_with = "deserialize_root_item")]
    Caption { track_id: Uuid, item_id: Uuid },
    Video {
        #[serde(default)]
        sequence_path: Vec<Uuid>,
        track_id: Uuid,
        item_id: Uuid,
    },
    Audio {
        #[serde(default)]
        sequence_path: Vec<Uuid>,
        track_id: Uuid,
        item_id: Uuid,
    },
}

// Older clients include an empty sequence path on root-only addresses.
#[derive(serde::Deserialize)]
struct RootAddress {
    track_id: Uuid,
    item_id: Option<Uuid>,
    #[serde(default, rename = "sequence_path")]
    _sequence_path: [Uuid; 0],
}

fn deserialize_root_track<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Uuid, D::Error> {
    Ok(<RootAddress as serde::Deserialize>::deserialize(deserializer)?.track_id)
}

fn deserialize_root_item<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<(Uuid, Uuid), D::Error> {
    let address = <RootAddress as serde::Deserialize>::deserialize(deserializer)?;
    Ok((
        address.track_id,
        address
            .item_id
            .ok_or_else(|| serde::de::Error::missing_field("item_id"))?,
    ))
}

#[derive(serde::Serialize)]
#[serde(untagged)]
pub enum TrackRef<'a> {
    Comment(&'a CommentTrack),
    Caption(&'a CaptionTrack),
    Video(&'a VisualTrack),
    Audio(&'a AudioTrack),
}

pub enum TrackMut<'a> {
    Comment(&'a mut CommentTrack),
    Caption(&'a mut CaptionTrack),
    Video(&'a mut VisualTrack),
    Audio(&'a mut AudioTrack),
}

#[derive(Clone, Copy, serde::Serialize)]
#[serde(untagged)]
pub enum ItemRef<'a> {
    Comment(&'a CommentItem),
    Caption(&'a CaptionItem),
    Video(&'a VideoItem),
    Audio(&'a AudioItem),
}

pub enum ItemMut<'a> {
    Comment(&'a mut CommentItem),
    Caption(&'a mut CaptionItem),
    Video(&'a mut VideoItem),
    Audio(&'a mut AudioItem),
}

#[derive(Clone, Debug)]
pub enum ProjectItem {
    Comment(CommentItem),
    Caption(CaptionItem),
    Video(Box<VideoItem>),
    Audio(Box<AudioItem>),
}

macro_rules! match_four {
    ($val:expr, $ident:ident => $body:expr) => {
        match $val {
            Self::Comment($ident) => $body,
            Self::Caption($ident) => $body,
            Self::Video($ident) => $body,
            Self::Audio($ident) => $body,
        }
    };
}

macro_rules! impl_item_kind {
    ($($ty:ty),+ $(,)?) => {
        $(impl $ty {
            pub fn kind(&self) -> ItemKind {
                match self {
                    Self::Comment { .. } => ItemKind::Comment,
                    Self::Caption { .. } => ItemKind::Caption,
                    Self::Video { .. } => ItemKind::Video,
                    Self::Audio { .. } => ItemKind::Audio,
                }
            }
        })+
    };
}

macro_rules! impl_address_common {
    ($($ty:ty),+ $(,)?) => {
        $(impl $ty {
            pub fn sequence_path(&self) -> &[Uuid] {
                match self {
                    Self::Comment { .. } | Self::Caption { .. } => &[],
                    Self::Video { sequence_path, .. } | Self::Audio { sequence_path, .. } => {
                        sequence_path
                    }
                }
            }

            pub fn track_id(&self) -> Uuid {
                match self {
                    Self::Comment { track_id, .. }
                    | Self::Caption { track_id, .. }
                    | Self::Video { track_id, .. }
                    | Self::Audio { track_id, .. } => *track_id,
                }
            }

            pub fn is_root(&self) -> bool {
                self.sequence_path().is_empty()
            }
        })+
    };
}

impl_item_kind!(TrackAddress, ItemAddress, ItemRef<'_>, ProjectItem);
impl_address_common!(TrackAddress, ItemAddress);

impl TrackAddress {
    pub fn item(&self, item_id: Uuid) -> ItemAddress {
        match self {
            Self::Comment { track_id } => ItemAddress::Comment {
                track_id: *track_id,
                item_id,
            },
            Self::Caption { track_id } => ItemAddress::Caption {
                track_id: *track_id,
                item_id,
            },
            Self::Video {
                sequence_path,
                track_id,
            } => ItemAddress::Video {
                sequence_path: sequence_path.clone(),
                track_id: *track_id,
                item_id,
            },
            Self::Audio {
                sequence_path,
                track_id,
            } => ItemAddress::Audio {
                sequence_path: sequence_path.clone(),
                track_id: *track_id,
                item_id,
            },
        }
    }
}

impl ItemAddress {
    pub fn track(&self) -> TrackAddress {
        match self {
            Self::Comment { track_id, .. } => TrackAddress::Comment {
                track_id: *track_id,
            },
            Self::Caption { track_id, .. } => TrackAddress::Caption {
                track_id: *track_id,
            },
            Self::Video {
                sequence_path,
                track_id,
                ..
            } => TrackAddress::Video {
                sequence_path: sequence_path.clone(),
                track_id: *track_id,
            },
            Self::Audio {
                sequence_path,
                track_id,
                ..
            } => TrackAddress::Audio {
                sequence_path: sequence_path.clone(),
                track_id: *track_id,
            },
        }
    }

    pub fn item_id(&self) -> Uuid {
        match self {
            Self::Comment { item_id, .. }
            | Self::Caption { item_id, .. }
            | Self::Video { item_id, .. }
            | Self::Audio { item_id, .. } => *item_id,
        }
    }
}

impl<'a> TrackRef<'a> {
    pub fn enabled(&self) -> bool {
        match_four!(self, track => track.enabled)
    }

    pub fn caption_language(&self) -> Option<String> {
        match self {
            Self::Caption(track) => super::supported_caption_language(&track.language),
            _ => None,
        }
    }

    /// Visit borrowed items once without resolving each stable ID again.
    pub fn items(self) -> impl Iterator<Item = ItemRef<'a>> {
        let (mut comments, mut captions, mut videos, mut audio) = (None, None, None, None);
        match self {
            Self::Comment(track) => comments = Some(track.items.as_slice()),
            Self::Caption(track) => captions = Some(track.items.as_slice()),
            Self::Video(track) => videos = Some(track.items.as_slice()),
            Self::Audio(track) => audio = Some(track.items.as_slice()),
        }
        comments
            .into_iter()
            .flatten()
            .map(ItemRef::Comment)
            .chain(captions.into_iter().flatten().map(ItemRef::Caption))
            .chain(videos.into_iter().flatten().map(ItemRef::Video))
            .chain(audio.into_iter().flatten().map(ItemRef::Audio))
    }
}

impl<'a> TrackMut<'a> {
    pub fn enabled_mut(self) -> &'a mut bool {
        match_four!(self, track => &mut track.enabled)
    }

    pub fn replace_from_json(self, value: serde_json::Value) -> serde_json::Result<()> {
        match self {
            Self::Comment(t) => *t = serde_json::from_value(value)?,
            Self::Caption(t) => *t = serde_json::from_value(value)?,
            Self::Video(t) => {
                replace_preserving_readers(t, value, |t, v| {
                    t.items.iter_mut().for_each(|i| i.visit_assets_mut(v));
                })?;
            }
            Self::Audio(t) => {
                replace_preserving_readers(t, value, |t, v| {
                    t.items.iter_mut().for_each(|i| i.visit_assets_mut(v));
                })?;
            }
        }
        Ok(())
    }
}

impl<'a> ItemRef<'a> {
    pub fn asset(&self) -> Option<&'a shrimply_asset::Asset> {
        let asset = match self {
            Self::Video(item) => &item.file,
            Self::Audio(item) => &item.file,
            Self::Caption(_) | Self::Comment(_) => return None,
        };
        (!asset.path().as_os_str().is_empty()).then_some(asset)
    }

    pub fn id(&self) -> Uuid {
        match_four!(self, item => item.id)
    }

    pub fn times(&self) -> (Time, Time) {
        match_four!(self, item => (item.start, item.end))
    }
}

impl ItemMut<'_> {
    pub fn replace_from_json(self, value: serde_json::Value) -> serde_json::Result<()> {
        match self {
            Self::Comment(item) => *item = serde_json::from_value(value)?,
            Self::Caption(item) => *item = serde_json::from_value(value)?,
            Self::Video(item) => {
                let previous =
                    replace_preserving_readers(item, value, VideoItem::visit_assets_mut)?;
                if let (VideoItemContent::Text(old), VideoItemContent::Text(new)) =
                    (&previous.content, &mut item.content)
                    && !old.inline_styles.is_empty()
                    && old.inline_styles == new.inline_styles
                    && let (TimelineBase::Const(before), TimelineBase::Const(after)) =
                        (&old.text.base, &new.text.base)
                    && before != after
                {
                    InlineStyle::rebase(&mut new.inline_styles, before, after);
                }
            }
            Self::Audio(item) => {
                replace_preserving_readers(item, value, AudioItem::visit_assets_mut)?;
            }
        }
        Ok(())
    }
}

impl ProjectItem {
    pub fn id(&self) -> Uuid {
        match_four!(self, item => item.id)
    }

    pub fn times(&self) -> (Time, Time) {
        match_four!(self, item => (item.start, item.end))
    }

    pub fn set_times(&mut self, start: Time, end: Time) {
        let (start, end) = (start.min(end), start.max(end));
        match_four!(self, item => {
            item.start = start;
            item.end = end;
        });
    }
}

fn insert_sorted<T: TimelineTrack>(track: &mut T, item: T::Item) {
    let start = item.start();
    let index = track.items().partition_point(|c| c.start() <= start);
    track.items_mut().insert(index, item);
}

fn remove_item<T: TimelineTrack>(track: &mut T, item_id: Uuid) -> Option<T::Item> {
    let index = track.items().iter().position(|item| item.id() == item_id)?;
    Some(track.items_mut().remove(index))
}

fn take_sequence_item<T: SequenceTrack>(track: &mut T, item_id: Uuid) -> Option<T::Item> {
    let mut item = remove_item(track, item_id)?;
    T::clear_to_next(&mut item);
    for candidate in track.items_mut() {
        if T::clip_transition_info(candidate)
            .to_next
            .is_some_and(|(target, _)| target == item_id)
        {
            T::clear_to_next(candidate);
        }
    }
    Some(item)
}

fn push_new_track<T: TimelineTrack>(tracks: &mut Vec<T>, item: T::Item, top: bool) -> Uuid {
    let mut track = T::default();
    let track_id = track.id();
    track.items_mut().push(item);
    if top {
        tracks.insert(0, track);
    } else {
        tracks.push(track);
    }
    track_id
}

fn remove_track_by_id<T: TimelineTrack>(tracks: &mut Vec<T>, track_id: Uuid) -> bool {
    let old_len = tracks.len();
    tracks.retain(|track| track.id() != track_id);
    tracks.len() != old_len
}

macro_rules! resolve_item_by_address {
    ($self:expr, $addr:expr, $track_fn:ident, $track_enum:ident, $lookup:ident, $item_enum:ident) => {{
        let id = $addr.item_id();
        match $self.$track_fn($addr.kind(), $addr.sequence_path(), $addr.track_id())? {
            $track_enum::Comment(t) => t.$lookup(|i| i.id == id).map($item_enum::Comment),
            $track_enum::Caption(t) => t.$lookup(|i| i.id == id).map($item_enum::Caption),
            $track_enum::Video(t) => t.$lookup(|i| i.id == id).map($item_enum::Video),
            $track_enum::Audio(t) => t.$lookup(|i| i.id == id).map($item_enum::Audio),
        }
    }};
}

macro_rules! resolve_track_by_parts {
    ($self:expr, $kind:expr, $path:expr, $id:expr, $iter:ident, $tracks_fn:ident, $out:ident) => {
        match $kind {
            ItemKind::Comment => $path
                .is_empty()
                .then(|| $self.comment_tracks.$iter().find(|t| t.id == $id))?
                .map($out::Comment),
            ItemKind::Caption => $path
                .is_empty()
                .then(|| $self.caption_tracks.$iter().find(|t| t.id == $id))?
                .map($out::Caption),
            ItemKind::Video => $self
                .$tracks_fn::<VisualTrack>($path)?
                .$iter()
                .find(|t| t.id == $id)
                .map($out::Video),
            ItemKind::Audio => $self
                .$tracks_fn::<AudioTrack>($path)?
                .$iter()
                .find(|t| t.id == $id)
                .map($out::Audio),
        }
    };
}

macro_rules! item_accessor {
    ($($fn_name:ident, $lookup:ident, $enum:ident::$var:ident -> $ret:ty $(, $mut:tt)?;)+) => {
        $(pub fn $fn_name(&$($mut)? self, address: &ItemAddress) -> Option<$ret> {
            match self.$lookup(address)? {
                $enum::$var(item) => Some(item),
                _ => None,
            }
        })+
    };
}

impl Project {
    fn walk_sequence_path<T: SequenceTrack>(
        &self,
        path: &[Uuid],
        mut visit: impl FnMut(&T::Item, SequenceReference) -> Option<()>,
    ) -> Option<Option<Uuid>> {
        let mut tracks = T::root_tracks(self);
        let mut sequence_id = None;
        for &host_id in path {
            let host = tracks
                .iter()
                .flat_map(TimelineTrack::items)
                .find(|item| item.id() == host_id)?;
            let reference = T::sequence_reference(host)?;
            visit(host, reference)?;
            sequence_id = Some(reference.sequence_id);
            tracks = T::folded_tracks(self.folded_sequence(reference.sequence_id)?);
        }
        Some(sequence_id)
    }

    fn sequence_for_path<T: SequenceTrack>(&self, path: &[Uuid]) -> Option<Option<Uuid>> {
        self.walk_sequence_path::<T>(path, |_, _| Some(()))
    }

    pub(super) fn tracks_for_path<T: SequenceTrack>(&self, path: &[Uuid]) -> Option<&[T]> {
        match self.sequence_for_path::<T>(path)? {
            Some(id) => Some(T::folded_tracks(self.folded_sequence(id)?)),
            None => Some(T::root_tracks(self)),
        }
    }

    fn tracks_for_path_mut<T: SequenceTrack>(&mut self, path: &[Uuid]) -> Option<&mut Vec<T>> {
        match self.sequence_for_path::<T>(path)? {
            Some(id) => Some(T::folded_tracks_mut(self.folded_sequence_mut(id)?)),
            None => Some(T::root_tracks_mut(self)),
        }
    }

    fn tracks_for_scope<T: SequenceTrack>(&self, scope: &SequenceScopeId) -> Option<&[T]> {
        match self.sequence_id_for_scope(scope)? {
            Some(id) => Some(T::folded_tracks(self.folded_sequence(id)?)),
            None => Some(T::root_tracks(self)),
        }
    }

    fn paths_for_scope<T: SequenceTrack>(&self, scope: &SequenceScopeId) -> Vec<Vec<Uuid>> {
        let mut candidates = vec![(T::root_tracks(self), Vec::new())];
        for &instance_id in scope.instance_ids() {
            let mut next = Vec::new();
            for (tracks, path) in candidates {
                for item in tracks.iter().flat_map(TimelineTrack::items) {
                    let Some(reference) = T::sequence_reference(item) else {
                        continue;
                    };
                    if reference.instance_id != instance_id {
                        continue;
                    }
                    let Some(sequence) = self.folded_sequence(reference.sequence_id) else {
                        continue;
                    };
                    let mut child_path = path.clone();
                    child_path.push(item.id());
                    next.push((T::folded_tracks(sequence), child_path));
                }
            }
            candidates = next;
        }
        candidates.into_iter().map(|(_, path)| path).collect()
    }

    fn track_by_parts(
        &self,
        kind: ItemKind,
        sequence_path: &[Uuid],
        track_id: Uuid,
    ) -> Option<TrackRef<'_>> {
        resolve_track_by_parts!(
            self,
            kind,
            sequence_path,
            track_id,
            iter,
            tracks_for_path,
            TrackRef
        )
    }

    fn track_mut_by_parts(
        &mut self,
        kind: ItemKind,
        sequence_path: &[Uuid],
        track_id: Uuid,
    ) -> Option<TrackMut<'_>> {
        resolve_track_by_parts!(
            self,
            kind,
            sequence_path,
            track_id,
            iter_mut,
            tracks_for_path_mut,
            TrackMut
        )
    }

    pub fn root_track_index(&self, kind: ItemKind, id: Uuid) -> Option<usize> {
        match kind {
            ItemKind::Comment => self.comment_tracks.iter().position(|t| t.id == id),
            ItemKind::Caption => self.caption_tracks.iter().position(|t| t.id == id),
            ItemKind::Video => self.video_tracks.iter().position(|t| t.id == id),
            ItemKind::Audio => self.audio_tracks.iter().position(|t| t.id == id),
        }
    }

    pub fn track_scope(&self, address: &TrackAddress) -> Option<SequenceScopeId> {
        self.sequence_scope_for_path(address.kind(), address.sequence_path())
    }

    pub fn item_scope(&self, address: &ItemAddress) -> Option<SequenceScopeId> {
        self.sequence_scope_for_path(address.kind(), address.sequence_path())
    }

    pub fn sequence_scope_for_path(
        &self,
        kind: ItemKind,
        sequence_path: &[Uuid],
    ) -> Option<SequenceScopeId> {
        let mut instance_ids = Vec::with_capacity(sequence_path.len());
        match kind {
            ItemKind::Comment | ItemKind::Caption => {
                return sequence_path.is_empty().then(SequenceScopeId::root);
            }
            ItemKind::Video => self.walk_sequence_path::<VisualTrack>(sequence_path, |_, r| {
                instance_ids.push(r.instance_id);
                Some(())
            })?,
            ItemKind::Audio => self.walk_sequence_path::<AudioTrack>(sequence_path, |_, r| {
                instance_ids.push(r.instance_id);
                Some(())
            })?,
        };
        Some(SequenceScopeId::from_instance_ids(instance_ids))
    }

    pub fn sequence_paths_for_scope(
        &self,
        kind: ItemKind,
        scope: &SequenceScopeId,
    ) -> Vec<Vec<Uuid>> {
        match kind {
            ItemKind::Comment | ItemKind::Caption => {
                scope.is_root().then(Vec::new).into_iter().collect()
            }
            ItemKind::Video => self.paths_for_scope::<VisualTrack>(scope),
            ItemKind::Audio => self.paths_for_scope::<AudioTrack>(scope),
        }
    }

    pub fn sequence_path_for_scope(
        &self,
        kind: ItemKind,
        scope: &SequenceScopeId,
    ) -> Option<Vec<Uuid>> {
        let mut paths = self.sequence_paths_for_scope(kind, scope).into_iter();
        let path = paths.next()?;
        paths.next().is_none().then_some(path)
    }

    pub fn sequence_id_for_scope(&self, scope: &SequenceScopeId) -> Option<Option<Uuid>> {
        let mut sequence_id = None;
        for &instance_id in scope.instance_ids() {
            let (video_tracks, audio_tracks) = match sequence_id {
                Some(id) => {
                    let sequence = self.folded_sequence(id)?;
                    (
                        sequence.video_tracks.as_slice(),
                        sequence.audio_tracks.as_slice(),
                    )
                }
                None => (self.video_tracks.as_slice(), self.audio_tracks.as_slice()),
            };
            let mut references = super::lifecycle::sequence_references(video_tracks, audio_tracks)
                .filter(|reference| reference.instance_id == instance_id);
            let reference = references.next()?;
            if references.any(|candidate| candidate.sequence_id != reference.sequence_id) {
                return None;
            }
            self.folded_sequence(reference.sequence_id)?;
            sequence_id = Some(reference.sequence_id);
        }
        Some(sequence_id)
    }

    pub fn video_tracks_for_scope(&self, scope: &SequenceScopeId) -> Option<&[VisualTrack]> {
        self.tracks_for_scope::<VisualTrack>(scope)
    }

    pub fn audio_tracks_for_scope(&self, scope: &SequenceScopeId) -> Option<&[AudioTrack]> {
        self.tracks_for_scope::<AudioTrack>(scope)
    }

    pub fn track(&self, address: &TrackAddress) -> Option<TrackRef<'_>> {
        self.track_by_parts(address.kind(), address.sequence_path(), address.track_id())
    }

    pub fn track_mut(&mut self, address: &TrackAddress) -> Option<TrackMut<'_>> {
        self.track_mut_by_parts(address.kind(), address.sequence_path(), address.track_id())
    }

    pub fn item(&self, address: &ItemAddress) -> Option<ItemRef<'_>> {
        resolve_item_by_address!(self, address, track_by_parts, TrackRef, find_item, ItemRef)
    }

    pub fn item_mut(&mut self, address: &ItemAddress) -> Option<ItemMut<'_>> {
        resolve_item_by_address!(
            self,
            address,
            track_mut_by_parts,
            TrackMut,
            find_item_mut,
            ItemMut
        )
    }

    item_accessor!(
        caption_item, item, ItemRef::Caption -> &CaptionItem;
        video_item, item, ItemRef::Video -> &VideoItem;
        video_item_mut, item_mut, ItemMut::Video -> &mut VideoItem, mut;
        audio_item, item, ItemRef::Audio -> &AudioItem;
        audio_item_mut, item_mut, ItemMut::Audio -> &mut AudioItem, mut;
    );

    pub fn take_item(&mut self, address: &ItemAddress) -> Option<ProjectItem> {
        let item_id = address.item_id();
        match self.track_mut_by_parts(
            address.kind(),
            address.sequence_path(),
            address.track_id(),
        )? {
            TrackMut::Comment(t) => remove_item(t, item_id).map(ProjectItem::Comment),
            TrackMut::Caption(t) => remove_item(t, item_id).map(ProjectItem::Caption),
            TrackMut::Video(t) => {
                take_sequence_item(t, item_id).map(|i| ProjectItem::Video(Box::new(i)))
            }
            TrackMut::Audio(t) => {
                take_sequence_item(t, item_id).map(|i| ProjectItem::Audio(Box::new(i)))
            }
        }
    }

    pub fn can_insert_item(&self, track: &TrackAddress, kind: ItemKind) -> bool {
        track.kind() == kind && self.track(track).is_some()
    }

    pub fn can_move_item_to_sequence_path(
        &self,
        source: &ItemAddress,
        sequence_path: &[Uuid],
    ) -> bool {
        let reference = match self.item(source) {
            Some(ItemRef::Video(item)) => VisualTrack::sequence_reference(item),
            Some(ItemRef::Audio(item)) => AudioTrack::sequence_reference(item),
            Some(ItemRef::Comment(_) | ItemRef::Caption(_)) => None,
            None => return false,
        };
        let Some(reference) = reference else {
            return true;
        };
        self.sequence_for_kind_path(source.kind(), sequence_path)
            .is_some_and(|destination| {
                self.can_insert_sequence_reference(reference.sequence_id, destination)
            })
    }

    fn sequence_for_kind_path(
        &self,
        kind: ItemKind,
        sequence_path: &[Uuid],
    ) -> Option<Option<Uuid>> {
        match kind {
            ItemKind::Comment | ItemKind::Caption => sequence_path.is_empty().then_some(None),
            ItemKind::Video => self.sequence_for_path::<VisualTrack>(sequence_path),
            ItemKind::Audio => self.sequence_for_path::<AudioTrack>(sequence_path),
        }
    }

    pub fn insert_item(&mut self, track: &TrackAddress, item: ProjectItem) -> Option<ItemAddress> {
        let item_id = item.id();
        match (self.track_mut(track)?, item) {
            (TrackMut::Comment(t), ProjectItem::Comment(i)) => insert_sorted(t, i),
            (TrackMut::Caption(t), ProjectItem::Caption(i)) => insert_sorted(t, i),
            (TrackMut::Video(t), ProjectItem::Video(i)) => insert_sorted(t, *i),
            (TrackMut::Audio(t), ProjectItem::Audio(i)) => insert_sorted(t, *i),
            _ => return None,
        }
        Some(track.item(item_id))
    }

    pub fn insert_item_on_new_track(
        &mut self,
        sequence_path: &[Uuid],
        item: ProjectItem,
    ) -> Option<ItemAddress> {
        self.insert_item_on_new_track_at(sequence_path, item, false)
    }

    fn insert_item_on_new_track_at(
        &mut self,
        sequence_path: &[Uuid],
        item: ProjectItem,
        top: bool,
    ) -> Option<ItemAddress> {
        let item_id = item.id();
        match item {
            ProjectItem::Comment(item) if sequence_path.is_empty() => Some(ItemAddress::Comment {
                track_id: push_new_track(&mut self.comment_tracks, item, false),
                item_id,
            }),
            ProjectItem::Caption(item) if sequence_path.is_empty() => Some(ItemAddress::Caption {
                track_id: push_new_track(&mut self.caption_tracks, item, false),
                item_id,
            }),
            ProjectItem::Video(item) => Some(ItemAddress::Video {
                sequence_path: sequence_path.to_vec(),
                track_id: push_new_track(
                    self.tracks_for_path_mut::<VisualTrack>(sequence_path)?,
                    *item,
                    false,
                ),
                item_id,
            }),
            ProjectItem::Audio(item) => Some(ItemAddress::Audio {
                sequence_path: sequence_path.to_vec(),
                track_id: push_new_track(
                    self.tracks_for_path_mut::<AudioTrack>(sequence_path)?,
                    *item,
                    top,
                ),
                item_id,
            }),
            ProjectItem::Comment(_) | ProjectItem::Caption(_) => None,
        }
    }

    pub fn move_item(
        &mut self,
        source: &ItemAddress,
        target: &TrackAddress,
        start: Time,
        end: Time,
    ) -> Option<ItemAddress> {
        if !self.can_move_item(source, target, start, end) {
            return None;
        }
        let mut item = self.take_item(source)?;
        item.set_times(start, end);
        Some(
            self.insert_item(target, item)
                .expect("a prevalidated item insertion must succeed"),
        )
    }

    pub fn can_move_item(
        &self,
        source: &ItemAddress,
        target: &TrackAddress,
        start: Time,
        end: Time,
    ) -> bool {
        if start >= end
            || !self.can_insert_item(target, source.kind())
            || !self.can_move_item_to_sequence_path(source, target.sequence_path())
        {
            return false;
        }
        let source_id = source.item_id();
        let Some(target) = self.track(target) else {
            return false;
        };
        !target.items().any(|item| {
            let (item_start, item_end) = item.times();
            item.id() != source_id && item_start < end && item_end > start
        })
    }

    pub fn move_item_to_new_track(
        &mut self,
        source: &ItemAddress,
        sequence_path: &[Uuid],
        start: Time,
        end: Time,
    ) -> Option<ItemAddress> {
        self.move_item_to_new_track_at(source, sequence_path, start, end, false)
    }

    pub fn move_item_to_new_top_track(
        &mut self,
        source: &ItemAddress,
        sequence_path: &[Uuid],
        start: Time,
        end: Time,
    ) -> Option<ItemAddress> {
        (start < end)
            .then(|| self.move_item_to_new_track_at(source, sequence_path, start, end, true))?
    }

    fn move_item_to_new_track_at(
        &mut self,
        source: &ItemAddress,
        sequence_path: &[Uuid],
        start: Time,
        end: Time,
        top: bool,
    ) -> Option<ItemAddress> {
        if sequence_path.contains(&source.item_id())
            || !self.can_move_item_to_sequence_path(source, sequence_path)
            || self
                .sequence_for_kind_path(source.kind(), sequence_path)
                .is_none()
        {
            return None;
        }
        let mut item = self.take_item(source)?;
        item.set_times(start, end);
        Some(
            self.insert_item_on_new_track_at(sequence_path, item, top)
                .expect("a prevalidated new-track insertion must succeed"),
        )
    }

    pub fn remove_track(&mut self, address: &TrackAddress) -> bool {
        match address {
            TrackAddress::Comment { track_id } => {
                remove_track_by_id(&mut self.comment_tracks, *track_id)
            }
            TrackAddress::Caption { track_id } => {
                remove_track_by_id(&mut self.caption_tracks, *track_id)
            }
            TrackAddress::Video {
                sequence_path,
                track_id,
            } => self
                .tracks_for_path_mut::<VisualTrack>(sequence_path)
                .is_some_and(|tracks| remove_track_by_id(tracks, *track_id)),
            TrackAddress::Audio {
                sequence_path,
                track_id,
            } => self
                .tracks_for_path_mut::<AudioTrack>(sequence_path)
                .is_some_and(|tracks| remove_track_by_id(tracks, *track_id)),
        }
    }

    pub fn sequence_time_to_timeline(&self, track: &TrackAddress, time: Time) -> Option<Time> {
        self.track(track)?;
        map_sequence_time(
            &self.sequence_hosts_for_path(track.kind(), track.sequence_path())?,
            time,
        )
    }

    pub fn timeline_time_to_sequence(&self, track: &TrackAddress, time: Time) -> Option<Time> {
        self.track(track)?;
        self.timeline_time_to_sequence_path(track.kind(), track.sequence_path(), time)
    }

    pub fn keyframe_time(&self, address: &ItemAddress, timeline_time: Time) -> Option<Time> {
        let timeline_time = timeline_time.snapped(self.frame_step());
        let item = self.item(address)?;
        let sequence_time = self.timeline_time_to_sequence_path(
            address.kind(),
            address.sequence_path(),
            timeline_time,
        )?;
        match item {
            ItemRef::Video(item) => Some(super::generated_item_animation_time(item, sequence_time)),
            ItemRef::Audio(item) => Some(sequence_time.signed_sub(item.start)),
            ItemRef::Comment(_) | ItemRef::Caption(_) => None,
        }
    }

    pub fn keyframe_timeline_time(
        &self,
        address: &ItemAddress,
        keyframe_time: Time,
    ) -> Option<Time> {
        let sequence_time = match self.item(address)? {
            ItemRef::Video(item) => item
                .start
                .saturating_add(keyframe_time.signed_sub(item.animation_time_offset)),
            ItemRef::Audio(item) => item.start.saturating_add(keyframe_time),
            ItemRef::Comment(_) | ItemRef::Caption(_) => return None,
        };
        map_sequence_time(
            &self.sequence_hosts_for_path(address.kind(), address.sequence_path())?,
            sequence_time,
        )
    }

    pub fn keyframe_step(&self, address: &ItemAddress) -> Option<Time> {
        Some(
            self.keyframe_time(address, Time::ZERO)?
                .abs_diff(self.keyframe_time(address, self.frame_step())?),
        )
    }

    pub fn timeline_time_to_sequence_path(
        &self,
        kind: ItemKind,
        sequence_path: &[Uuid],
        mut time: Time,
    ) -> Option<Time> {
        for host in self.sequence_hosts_for_path(kind, sequence_path)? {
            if playback_speed_is_const_zero(&host.speed) {
                return None;
            }
            let k1 = safe_add_time(host.keyframe_origin, time.signed_sub(host.start));
            time = safe_add_time(
                host.offset,
                integrate_playback_speed(&host.speed, host.keyframe_origin, k1),
            );
        }
        Some(time)
    }

    pub fn projected_item_times(&self, address: &ItemAddress) -> Option<(Time, Time)> {
        self.projected_item(address).map(|(_, times)| times)
    }

    pub fn projected_item(&self, address: &ItemAddress) -> Option<(ItemRef<'_>, (Time, Time))> {
        let item = self.item(address)?;
        let project = interval_projection(
            self.sequence_hosts_for_path(address.kind(), address.sequence_path())?,
        )?;
        let times = project(item.times())?;
        Some((item, times))
    }

    /// Resolve a track and its sequence hosts once, preserving track order and
    /// skipping clips outside the visible interval of any parent sequence.
    pub fn projected_track_items(
        &self,
        track: &TrackAddress,
    ) -> Option<impl Iterator<Item = (ItemRef<'_>, (Time, Time))>> {
        let items = self.track(track)?.items();
        let project = interval_projection(
            self.sequence_hosts_for_path(track.kind(), track.sequence_path())?,
        )?;
        Some(items.filter_map(move |item| Some((item, project(item.times())?))))
    }

    pub fn timeline_item_times(&self, address: &ItemAddress) -> Option<(Time, Time)> {
        let times = self.item(address)?.times();
        map_interval(
            &self.sequence_hosts_for_path(address.kind(), address.sequence_path())?,
            times,
        )
    }

    pub fn video_tracks_for_path(&self, path: &[Uuid]) -> Option<&[VisualTrack]> {
        self.tracks_for_path::<VisualTrack>(path)
    }

    pub fn visual_sequence_sample_position(
        &self,
        path: &[Uuid],
        mut position: Time,
    ) -> Option<Time> {
        self.walk_sequence_path::<VisualTrack>(path, |host, _| {
            if position < host.start || position >= host.end {
                return None;
            }
            position = super::video_source_time_at(host, host.playback_sample_time(position))?;
            Some(())
        })?;
        Some(position)
    }

    pub fn audio_tracks_for_path(&self, path: &[Uuid]) -> Option<&[AudioTrack]> {
        self.tracks_for_path::<AudioTrack>(path)
    }

    pub(super) fn collect_hosts<T: SequenceTrack>(
        &self,
        path: &[Uuid],
    ) -> Option<Vec<SequenceHostTime>> {
        let mut hosts = Vec::with_capacity(path.len());
        self.walk_sequence_path::<T>(path, |host, _| {
            hosts.push(T::host_time(host));
            Some(())
        })?;
        Some(hosts)
    }

    fn sequence_hosts_for_path(
        &self,
        kind: ItemKind,
        sequence_path: &[Uuid],
    ) -> Option<Vec<SequenceHostTime>> {
        match kind {
            ItemKind::Comment | ItemKind::Caption => sequence_path.is_empty().then(Vec::new),
            ItemKind::Video => self.collect_hosts::<VisualTrack>(sequence_path),
            ItemKind::Audio => self.collect_hosts::<AudioTrack>(sequence_path),
        }
    }
}

#[derive(Clone)]
pub(super) struct SequenceHostTime {
    start: Time,
    end: Time,
    offset: Time,
    keyframe_origin: Time,
    speed: PlaybackSpeed,
}

// Every clip in a sequence shares the same visible window in timeline time.
pub(super) fn interval_projection(
    hosts: Vec<SequenceHostTime>,
) -> Option<impl Fn((Time, Time)) -> Option<(Time, Time)>> {
    let mut window: Option<(Time, Time)> = None;
    for (index, host) in hosts.iter().enumerate() {
        let (start, end) = map_interval(&hosts[..index], (host.start, host.end))?;
        window = Some(match window {
            Some((first, last)) => (start.max(first), end.min(last)),
            None => (start, end),
        });
    }
    Some(move |times| {
        let (mut start, mut end) = map_interval(&hosts, times)?;
        if let Some((first, last)) = window {
            start = start.max(first);
            end = end.min(last);
        }
        (start < end).then_some((start, end))
    })
}

pub(super) fn map_interval(
    hosts: &[SequenceHostTime],
    (start, end): (Time, Time),
) -> Option<(Time, Time)> {
    let start = map_sequence_time(hosts, start)?;
    let end = map_sequence_time(hosts, end)?;
    Some((start.min(end), start.max(end)))
}

pub(super) fn map_sequence_time(hosts: &[SequenceHostTime], mut time: Time) -> Option<Time> {
    for host in hosts.iter().rev() {
        if let Some(speed) = playback_speed_const(&host.speed) {
            if playback_speed_is_zero(speed) {
                return None;
            }
            time = safe_add_time(
                host.start,
                unscaled_time_delta(time.signed_sub(host.offset), speed),
            );
        } else {
            let k0 = host.keyframe_origin.as_secs_f64();
            let delta = time.as_secs_f64() - host.offset.as_secs_f64();
            let k = SpeedCurve::new(&host.speed).inverse(k0, delta)?;
            time = safe_add_time(host.start, Time::from_seconds_f64(k - k0));
        }
    }
    Some(time)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_edits_preserve_remote_media_readers() {
        let mut item = AudioItem::builder(Time::ZERO, Time::from_seconds(1)).build();
        item.file = shrimply_asset::Asset::new("blobs/audio.aac");
        item.file
            .bind_reader(3, || Ok(Box::new(std::io::Cursor::new(*b"aac"))));
        let mut value = serde_json::to_value(&item).unwrap();
        value["enabled"] = false.into();
        ItemMut::Audio(&mut item).replace_from_json(value).unwrap();
        assert!(!item.enabled);
        assert_eq!(item.file.read().unwrap(), b"aac");

        let mut track = AudioTrack {
            id: Uuid::new_v4(),
            enabled: true,
            gain_db: 0.0,
            items: vec![item].into(),
        };
        let value = serde_json::to_value(&track).unwrap();
        TrackMut::Audio(&mut track)
            .replace_from_json(value)
            .unwrap();
        let mut project = Project::default();
        project.audio_tracks.push(track);
        let value = serde_json::to_value(&project).unwrap();
        project.replace_from_json(value).unwrap();
        let item = &mut project.audio_tracks[0].items[0];
        assert_eq!(item.file.read().unwrap(), b"aac");

        let mut value = serde_json::to_value(&*item).unwrap();
        value["file"] = "different.aac".into();
        ItemMut::Audio(item).replace_from_json(value).unwrap();
        assert!(!item.file.has_bound_reader());
    }
}
