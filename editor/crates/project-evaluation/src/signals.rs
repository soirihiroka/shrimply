//! Manually connected Ebi values. A sample only sees clips in the same sequence.
use super::*;
use ebi_lang::{
    Prepared,
    core::{ReflectedInput, Type, Value},
    expression::Bindings,
};
use project::{
    AudioTrack, EbiItem, ItemRef, ProjectSources, TrackRef, VideoItemContent, VideoTrack,
    generated_source_time_with_extent, generated_time_viewport,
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

struct Sequence {
    settings: ProjectSettings,
    files: ProjectSources,
    video: Box<[VideoTrack]>,
    audio: Box<[AudioTrack]>,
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
            }),
        })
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

pub(super) struct SceneEntry {
    files: ProjectSources,
    path: std::path::PathBuf,
    parameters: BTreeMap<String, serde_json::Value>,
    viewport: ebi_lang::core::Viewport,
    extent: Time,
    prepared: Arc<Prepared>,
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
            external =
                ebi_lang::FileSources::new(path.parent().ok_or("Missing Ebi source directory")?)?;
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
    fn scene(
        &mut self,
        sequence: &Sequence,
        item: &VideoItem,
        settings: &EbiItem,
    ) -> Result<Arc<Prepared>, String> {
        if let Some(scene) = settings.prepared_export::<Prepared>()? {
            return Ok(scene);
        }
        let files = &sequence.files;
        let project = sequence.settings;
        with_source(files, item, |entry, sources| {
            let path = item.source_path();
            let extent = generated_time_viewport(item);
            let viewport = ebi_lang::core::Viewport {
                width: project.canvas_size.width,
                height: project.canvas_size.height,
                rate: project.fps,
                ..Default::default()
            };
            if let Some(cached) = self.scenes.get(&item.id)
                && cached.files == *files
                && cached.path == path
                && cached.parameters == settings.parameters
                && cached.viewport == viewport
                && cached.extent == extent
                && (item.project_text_path().is_some()
                    || cached.prepared.validate_dependencies(sources).is_ok())
            {
                return Ok(cached.prepared.clone());
            }
            let mut engine = ebi_lang::Engine::new(viewport.clone());
            engine.available_duration = Some(extent.seconds);
            engine.preparation = ebi_lang::Preparation::Demand;
            let prepared = Arc::new(
                engine
                    .prepare_json(entry, sources, &settings.parameters)
                    .map_err(|e| e.to_string())?,
            );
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
            self.scenes.insert(
                item.id,
                Arc::new(SceneEntry {
                    files: files.clone(),
                    path: path.to_owned(),
                    parameters: settings.parameters.clone(),
                    viewport,
                    extent,
                    prepared: prepared.clone(),
                }),
                bytes,
            );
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
        let (_, _, source) = clips(&sequence.video, &sequence.audio)
            .find(|(_, _, item)| item.id() == id)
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
