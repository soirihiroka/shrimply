//! Manually connected Ebi values. A sample only sees clips in the same sequence.
use super::*;
use ebi_lang::{
    Prepared,
    core::{ReflectedInput, Type, Value},
    expression::Bindings,
};
use project::{
    AudioTrack, EbiItem, ItemRef, ProjectSources, TrackRef, VideoItemContent, VideoTrack,
    generated_source_time_with_extent,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

pub type Values = BTreeMap<String, Value>;
pub struct SceneSample {
    pub position: Time,
    pub inputs: Values,
}

pub type Owner = (Uuid, Option<Uuid>);

pub(super) trait PropertyInput {
    fn sample(&self, time: Time) -> Result<Value, String>;
}

impl<T: TimelineValueType> PropertyInput for TimelineValue<T> {
    fn sample(&self, time: Time) -> Result<Value, String> {
        self.value_at(time).expression_input()
    }
}

impl<T: TimelineValueType> PropertyInput for &T {
    fn sample(&self, _: Time) -> Result<Value, String> {
        self.expression_input()
    }
}

pub struct Property<'a> {
    pub id: Uuid,
    pub expression: &'a TimelineExpression,
    pub(super) ty: fn() -> Type,
    pub(super) base: &'a dyn PropertyInput,
}

fn visit_properties<'a>(item: ItemRef<'a>, visit: impl FnMut(Property<'a>)) {
    struct Visit<F>(F);
    impl<'a, F: FnMut(Property<'a>)> TimelineVisitor<'a> for Visit<F> {
        fn visit<T: TimelineValueType>(&mut self, value: &'a TimelineValue<T>) {
            if let Some(expression) = value.active_expression() {
                (self.0)(Property {
                    id: value.id,
                    expression,
                    ty: T::expression_type,
                    base: value,
                });
            }
        }
    }
    match item {
        ItemRef::Video(v) => v.visit_timelines(&mut Visit(visit)),
        ItemRef::Audio(a) => a.visit_timelines(&mut Visit(visit)),
        _ => {}
    }
}

pub fn scene(item: ItemRef<'_>) -> Option<(&VideoItem, &EbiItem)> {
    if let ItemRef::Video(clip) = item
        && let VideoItemContent::Ebi(settings) = &clip.content
    {
        Some((clip, settings))
    } else {
        None
    }
}

pub fn properties(item: ItemRef<'_>) -> Vec<Property<'_>> {
    let mut result = Vec::new();
    visit_properties(item, |p| result.push(p));
    result
}

pub fn property(item: ItemRef<'_>, id: Uuid) -> Option<Property<'_>> {
    let mut found = None;
    visit_properties(item, |p| {
        if found.is_none() && p.expression.id == id {
            found = Some(p);
        }
    });
    found
}

#[derive(Clone)]
pub(super) struct Context {
    pub position: Time,
    sequence: Arc<Sequence>,
}

#[derive(Clone, Copy)]
enum Clip {
    Video(usize, usize),
    Audio(usize, usize),
}

#[derive(Clone)]
struct Sequence {
    settings: ProjectSettings,
    files: ProjectSources,
    video: Box<[VideoTrack]>,
    audio: Box<[AudioTrack]>,
    sources: BTreeMap<Uuid, Option<Clip>>,
}

impl Sequence {
    // Resolve each dependency level with at most one scan. Keep only referenced
    // slots in this immutable track snapshot, including known missing sources.
    fn index_sources(&mut self, owners: &[Owner]) {
        let mut needed = 0;
        for &(id, _) in owners {
            if let std::collections::btree_map::Entry::Vacant(entry) = self.sources.entry(id) {
                entry.insert(None);
                needed += 1;
            }
        }
        if needed == 0 {
            return;
        }
        for (track, index, item) in clips(&self.video, &self.audio) {
            if let [(id, _)] = owners
                && *id != item.id()
            {
                continue;
            }
            if let Some(slot) = self.sources.get_mut(&item.id())
                && slot.is_none()
            {
                *slot = Some(match item {
                    ItemRef::Video(_) => Clip::Video(track, index),
                    ItemRef::Audio(_) => Clip::Audio(track, index),
                    _ => unreachable!("only video and audio tracks carry signals"),
                });
                needed -= 1;
                if needed == 0 {
                    break;
                }
            }
        }
    }

    fn source(&self, id: Uuid) -> Option<ItemRef<'_>> {
        match self.sources.get(&id) {
            Some(Some(Clip::Video(track, index))) => {
                Some(ItemRef::Video(&self.video[*track].items[*index]))
            }
            Some(Some(Clip::Audio(track, index))) => {
                Some(ItemRef::Audio(&self.audio[*track].items[*index]))
            }
            Some(None) => None,
            // Standalone expression sampling has no preview preparation pass.
            None => clips(&self.video, &self.audio)
                .find(|(_, _, item)| item.id() == id)
                .map(|(_, _, item)| item),
        }
    }
}

impl Context {
    pub fn new(project: &Project, item: ItemRef<'_>, position: Time) -> Option<Self> {
        if scene(item).is_none_or(|(_, settings)| settings.connections.is_empty()) {
            let mut connected = false;
            visit_properties(item, |p| connected |= !p.expression.connections.is_empty());
            if !connected {
                return None;
            }
        }
        let (video, audio) = tracks(project, item.id());
        Some(Self {
            position,
            // TrackItems shares clip storage across snapshots.
            sequence: Arc::new(Sequence {
                settings: project.into(),
                files: project.project_sources(),
                video: video.into(),
                audio: audio.into(),
                sources: BTreeMap::new(),
            }),
        })
    }
}

impl VisualEvaluation {
    /// Visit producers needed before resolving even the visibility expression.
    /// No graph walk or allocation for an unconnected item.
    pub fn visit_signal_scenes(
        &mut self,
        item: &VideoItem,
        visibility_only: bool,
        mut visit: impl FnMut(&VideoItem, &ProjectSources),
    ) {
        let Some(context) = &mut self.signals else {
            return;
        };
        let limit = super::expressions::limits().max_call_depth;
        let mut pending = Vec::new();
        let mut seen = BTreeSet::new();
        let mut enqueue = |pending: &mut Vec<Owner>, links: &SignalLinks, depth: usize| {
            for link in links.values() {
                let owner = (link.item, link.expression);
                // A property at the last level cannot reach another scene.
                if (depth < limit || link.expression.is_none()) && seen.insert(owner) {
                    pending.push(owner);
                }
            }
        };
        if visibility_only {
            if let Some(expression) = item.visibility.active_expression() {
                enqueue(&mut pending, &expression.connections, 1);
            }
        } else {
            let target = ItemRef::Video(item);
            if let Some((_, settings)) = scene(target) {
                enqueue(&mut pending, &settings.connections, 1);
            }
            visit_properties(target, |p| {
                if p.id != item.visibility.id {
                    enqueue(&mut pending, &p.expression.connections, 1);
                }
            });
        }
        if pending.is_empty() {
            return;
        }
        let seq = Arc::make_mut(&mut context.sequence);
        // Breadth first so a shared producer is visited on its shortest path.
        let mut start = 0;
        for depth in 1..=limit {
            let end = pending.len();
            if start == end {
                break;
            }
            seq.index_sources(&pending[start..end]);
            for index in start..end {
                let (id, expression) = pending[index];
                let Some(source) = seq.source(id) else {
                    continue;
                };
                let links = if let Some(expression) = expression {
                    let Some(p) = property(source, expression) else {
                        continue;
                    };
                    &p.expression.connections
                } else {
                    let Some((item, settings)) = scene(source) else {
                        continue;
                    };
                    visit(item, &seq.files);
                    &settings.connections
                };
                if depth < limit {
                    enqueue(&mut pending, links, depth + 1);
                }
            }
            start = end;
        }
    }
}

pub fn tracks(project: &Project, item: Uuid) -> (&[VideoTrack], &[AudioTrack]) {
    for seq in &project.folded_sequences {
        if clips(&seq.video_tracks, &seq.audio_tracks).any(|(_, _, v)| v.id() == item) {
            return (&seq.video_tracks, &seq.audio_tracks);
        }
    }
    (&project.video_tracks, &project.audio_tracks)
}

pub fn clips<'a>(
    video: &'a [VideoTrack],
    audio: &'a [AudioTrack],
) -> impl Iterator<Item = (usize, usize, ItemRef<'a>)> {
    video
        .iter()
        .map(TrackRef::Video)
        .enumerate()
        .chain(audio.iter().map(TrackRef::Audio).enumerate())
        .flat_map(|(track, t)| {
            t.items()
                .enumerate()
                .map(move |(index, item)| (track, index, item))
        })
}

/// The browser visual and signal consumer may arrive in either order. Both
/// share one immutable preparation, while the host decides when to schedule it.
pub struct SceneEntry {
    files: ProjectSources,
    clip: shrimply_project_document::source_events::ClipContext,
    viewport: ebi_lang::core::Viewport,
    prepared: std::sync::OnceLock<Result<Arc<Prepared>, ebi_lang::core::Diagnostic>>,
}

impl SceneEntry {
    pub fn new(
        item: &VideoItem,
        files: &ProjectSources,
        viewport: &ebi_lang::core::Viewport,
    ) -> Result<Self, String> {
        let canvas = CanvasSize {
            width: viewport.width,
            height: viewport.height,
        };
        Ok(Self {
            files: files.clone(),
            clip: shrimply_project_document::source_events::ClipContext::for_item(item, canvas)
                .ok_or("Expected an Ebi clip")?,
            viewport: viewport.clone(),
            prepared: Default::default(),
        })
    }

    pub fn matches(
        &self,
        item: &VideoItem,
        files: &ProjectSources,
        viewport: &ebi_lang::core::Viewport,
    ) -> bool {
        // Asset equality compares paths alone. Rebinding a browser reader can
        // replace an asset at the same path without changing the revision.
        #[cfg(target_arch = "wasm32")]
        if !Arc::ptr_eq(&self.files.assets, &files.assets) {
            return false;
        }
        &self.viewport == viewport
            && &self.files == files
            && self.clip.matches(
                item,
                CanvasSize {
                    width: viewport.width,
                    height: viewport.height,
                },
            )
    }

    fn prepare(
        &self,
        engine: &mut ebi_lang::Engine,
        entry: &str,
        sources: &dyn ebi_lang::Sources,
    ) -> Result<Arc<Prepared>, ebi_lang::core::Diagnostic> {
        self.prepared
            .get_or_init(|| {
                engine.configure_clip(self.viewport.clone(), Some(self.clip.time_extent().seconds));
                engine
                    .prepare_json(entry, sources, self.clip.parameters())
                    .map(Arc::new)
            })
            .clone()
    }

    #[cfg(target_arch = "wasm32")]
    pub fn prepare_browser(
        &self,
        engine: &mut ebi_lang::Engine,
        entry: &str,
    ) -> Result<Arc<Prepared>, ebi_lang::core::Diagnostic> {
        self.prepare(
            engine,
            entry,
            &shrimply_media_import::BrowserSources(self.files.clone()),
        )
    }

    #[cfg(target_arch = "wasm32")]
    pub fn clip(&self) -> &shrimply_project_document::source_events::ClipContext {
        &self.clip
    }
}

pub fn sample_time(item: &VideoItem, position: Time, prepared: &Prepared) -> Option<Fraction> {
    let extent = prepared.source_extent().map(|seconds| Time { seconds });
    generated_source_time_with_extent(item, position, extent).map(|time| time.seconds)
}

fn with_source<T>(
    files: &ProjectSources,
    item: &VideoItem,
    run: impl FnOnce(&str, &dyn ebi_lang::Sources) -> Result<T, String>,
) -> Result<T, String> {
    #[cfg(not(target_arch = "wasm32"))]
    let external;
    #[cfg(target_arch = "wasm32")]
    let text = &shrimply_media_import::BrowserSources(files.clone());
    let (entry, sources): (&str, &dyn ebi_lang::Sources) = if let Some(entry) =
        item.project_text_path()
    {
        #[cfg(not(target_arch = "wasm32"))]
        let text = files;
        (entry, text)
    } else {
        #[cfg(target_arch = "wasm32")]
        return Err("Ebi signal source needs a project file".into());
        #[cfg(not(target_arch = "wasm32"))]
        {
            let path = item.source_path();
            external = ebi_lang::FileSources::new(ebi_lang::FileSources::entry_directory(path))?;
            (
                path.file_name()
                    .and_then(|s| s.to_str())
                    .ok_or("Invalid Ebi source name")?,
                &external,
            )
        }
    };
    run(entry, sources)
}

pub fn scene_ports(
    files: &ProjectSources,
    item: &VideoItem,
) -> Result<Arc<ebi_lang::reflection::Ports>, String> {
    with_source(files, item, |entry, sources| {
        ebi_lang::Engine::default()
            .lint(entry, sources)
            .map(|report| report.ports)
            .map_err(|e| e.to_string())
    })
}

impl TransformExpressionCache {
    #[cfg(target_arch = "wasm32")]
    fn displayed_revision(
        &self,
        item: &VideoItem,
        files: &ProjectSources,
        viewport: &ebi_lang::core::Viewport,
    ) -> Option<Arc<SceneEntry>> {
        self.displayed
            .get(&item.id)?
            .upgrade()
            .filter(|entry| entry.matches(item, files, viewport))
    }

    #[cfg(target_arch = "wasm32")]
    pub fn browser_revision(
        &mut self,
        item: &VideoItem,
        files: &ProjectSources,
        viewport: &ebi_lang::core::Viewport,
    ) -> Result<Arc<SceneEntry>, String> {
        if let Some(active) = self.displayed_revision(item, files, viewport) {
            return Ok(active);
        }
        let revision = match self.scenes.get(&item.id) {
            Some(entry) if entry.matches(item, files, viewport) => entry,
            _ => Arc::new(SceneEntry::new(item, files, viewport)?),
        };
        // Prune dead visual revisions before growing the map.
        if self.displayed.len() == self.displayed.capacity()
            && !self.displayed.contains_key(&item.id)
        {
            self.displayed.retain(|_, entry| entry.strong_count() != 0);
        }
        self.displayed.insert(item.id, Arc::downgrade(&revision));
        Ok(revision)
    }

    fn scene(
        &mut self,
        sequence: &Sequence,
        item: &VideoItem,
        settings: &EbiItem,
    ) -> Result<Arc<Prepared>, String> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(scene) = self.frame_scenes.get(&item.id) {
            return scene.clone();
        }
        if let Some(scene) = settings.prepared_export::<Prepared>()? {
            return Ok(scene);
        }
        let files = &sequence.files;
        let project = sequence.settings;
        with_source(files, item, |entry, sources| {
            let viewport = ebi_lang::core::Viewport {
                width: project.canvas_size.width,
                height: project.canvas_size.height,
                rate: project.fps,
                ..Default::default()
            };
            if let Some(cached) = self.scenes.get(&item.id)
                && cached.matches(item, files, &viewport)
                && let Some(Ok(prepared)) = cached.prepared.get()
                && (item.project_text_path().is_some()
                    || prepared.validate_dependencies(sources).is_ok())
            {
                return Ok(prepared.clone());
            }
            #[cfg(target_arch = "wasm32")]
            let revision = match self.displayed_revision(item, files, &viewport) {
                Some(active) => active,
                None => Arc::new(SceneEntry::new(item, files, &viewport)?),
            };
            #[cfg(not(target_arch = "wasm32"))]
            let revision = Arc::new(SceneEntry::new(item, files, &viewport)?);
            let prepared = revision
                .prepare(&mut ebi_lang::Engine::default(), entry, sources)
                .map_err(|error| error.to_string())?;
            let bytes = prepared
                .statistics
                .checkpoint_bytes
                .saturating_add(
                    prepared
                        .source_texts
                        .values()
                        .map(|s| s.len())
                        .sum::<usize>(),
                )
                .saturating_add(size_of::<SceneEntry>());
            self.scenes.insert(item.id, revision, bytes);
            Ok(prepared)
        })
    }

    pub fn reflected(
        &mut self,
        eval: &VisualEvaluation,
        property: &Property<'_>,
    ) -> Result<Vec<ReflectedInput>, String> {
        Ok(self
            .evaluate_property(eval, property)?
            .reflected
            .into_iter()
            .collect())
    }

    pub fn scene_sample(
        &mut self,
        eval: &VisualEvaluation,
        position: Time,
        links: &SignalLinks,
    ) -> Result<SceneSample, String> {
        Ok(SceneSample {
            position,
            inputs: self.signal_values(eval, links)?,
        })
    }

    pub(super) fn signal_values(
        &mut self,
        eval: &VisualEvaluation,
        links: &SignalLinks,
    ) -> Result<Values, String> {
        if links.is_empty() {
            return Ok(Values::new());
        }
        let context = eval
            .signals
            .as_ref()
            .ok_or("Missing signal evaluation context")?;
        Sample {
            cache: self,
            context,
            analysis: &eval.audio,
            active: BTreeSet::new(),
            values: BTreeMap::new(),
        }
        .inputs(links)
    }
}

struct Sample<'a> {
    cache: &'a mut TransformExpressionCache,
    context: &'a Context,
    analysis: &'a FrameAudioAnalysis,
    active: BTreeSet<Owner>,
    values: BTreeMap<Owner, Bindings>,
}

impl Sample<'_> {
    fn inputs(&mut self, links: &SignalLinks) -> Result<Values, String> {
        links
            .iter()
            .map(|(key, link)| {
                let owner = (link.item, link.expression);
                if !self.values.contains_key(&owner) {
                    if self.active.len() >= super::expressions::limits().max_call_depth {
                        return Err("Signal dependency depth limit exceeded".into());
                    }
                    if !self.active.insert(owner) {
                        return Err(format!("Circular signal connection to '{}'", link.output));
                    }
                    let outputs = self
                        .outputs(owner)
                        .map_err(|e| format!("{} ← {}: {e}", key, link.output))?;
                    self.active.remove(&owner);
                    self.values.insert(owner, outputs);
                }
                let value = self.values[&owner]
                    .get(link.output.as_ref())
                    .ok_or_else(|| format!("Missing export '{}'", link.output))?;
                Ok((key.clone(), value.clone()))
            })
            .collect()
    }

    fn outputs(&mut self, (id, expression): Owner) -> Result<Bindings, String> {
        let sequence = &self.context.sequence;
        let position = self.context.position;
        let source = sequence
            .source(id)
            .ok_or("Signal source is missing from this sequence")?;
        let Some(expression) = expression else {
            let (item, settings) = scene(source).ok_or("Source is no longer an Ebi clip")?;
            let prepared = self.cache.scene(sequence, item, settings)?;
            let time = sample_time(item, position, &prepared)
                .ok_or("Ebi source has no sample at this time")?;
            return prepared.sample_outputs(time, &self.inputs(&settings.connections)?);
        };
        let property =
            property(source, expression).ok_or("Signal expression missing or disabled")?;
        let eval = match source {
            ItemRef::Video(item) => {
                VisualEvaluation::video_sample(sequence.settings, item, position, self.analysis)
            }
            ItemRef::Audio(item) => VisualEvaluation::audio_sample(
                sequence.settings,
                item,
                position.signed_sub(item.start),
            ),
            _ => unreachable!("only video and audio tracks carry signals"),
        };
        let inputs = self.inputs(&property.expression.connections)?;
        Ok(self.cache.evaluate(&eval, &property, inputs)?.outputs)
    }
}
