//! Manually connected Ebi values. A sample only sees clips in the same sequence.
use super::*;
use ebi_lang::{
    Prepared,
    core::{ReflectedInput, Type, Value},
    expression::Bindings,
};
use project::{
    AudioTrack, ProjectSources, VideoItemContent, VideoTrack, generated_source_time_with_extent,
    generated_time_viewport,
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

pub struct Property<'a> {
    pub id: Uuid,
    pub expression: &'a TimelineExpression,
    pub(super) ty: Type,
    pub(super) base: Box<dyn Fn(Time) -> Result<Value, String> + 'a>,
}

pub fn properties(item: &impl VisitTimelines) -> Vec<Property<'_>> {
    struct Collect<'a>(Vec<Property<'a>>);
    impl<'a> TimelineVisitor<'a> for Collect<'a> {
        fn visit<T: TimelineValueType>(&mut self, value: &'a TimelineValue<T>) {
            if let Some(expression) = value.active_expression() {
                self.0.push(Property {
                    id: value.id,
                    expression,
                    ty: T::expression_type(),
                    base: Box::new(move |time| value.value_at(time).expression_input()),
                });
            }
        }
    }
    let mut collector = Collect(Vec::new());
    item.visit_timelines(&mut collector);
    collector.0
}

#[derive(Clone)]
pub(super) struct Context {
    pub position: Time,
    project: Arc<Project>,
}

impl Context {
    pub fn video(project: &Project, item: &VideoItem, position: Time) -> Option<Self> {
        let connected =
            matches!(&item.content, VideoItemContent::Ebi(scene) if !scene.connections.is_empty());
        Self::new(project, item, position, connected)
    }

    pub fn new(
        project: &Project,
        item: &impl VisitTimelines,
        position: Time,
        scene_connected: bool,
    ) -> Option<Self> {
        struct Connected(bool);
        impl<'a> TimelineVisitor<'a> for Connected {
            fn visit<T: TimelineValueType>(&mut self, value: &'a TimelineValue<T>) {
                self.0 |= value
                    .active_expression()
                    .is_some_and(|e| !e.connections.is_empty());
            }
        }
        let mut connected = Connected(scene_connected);
        item.visit_timelines(&mut connected);
        connected.0.then(|| Self {
            position,
            project: Arc::new(project.clone()),
        })
    }
}

pub fn tracks(project: &Project, item: Uuid) -> (&[VideoTrack], &[AudioTrack]) {
    for seq in &project.folded_sequences {
        if seq
            .video_tracks
            .iter()
            .any(|t| t.items.iter().any(|v| v.id == item))
            || seq
                .audio_tracks
                .iter()
                .any(|t| t.items.iter().any(|v| v.id == item))
        {
            return (&seq.video_tracks, &seq.audio_tracks);
        }
    }
    (&project.video_tracks, &project.audio_tracks)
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
    project: &Project,
    item: &VideoItem,
    run: impl FnOnce(&str, &dyn ebi_lang::Sources, &ProjectSources) -> Result<T, String>,
) -> Result<T, String> {
    let files = project.project_sources();
    #[cfg(not(target_arch = "wasm32"))]
    let external;
    #[cfg(target_arch = "wasm32")]
    let text = &shrimply_media_import::BrowserSources(files.clone());
    let (entry, sources): (&str, &dyn ebi_lang::Sources) = if let Some(entry) =
        item.project_text_path()
    {
        #[cfg(not(target_arch = "wasm32"))]
        let text = &files;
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
    run(entry, sources, &files)
}

pub fn scene_ports(
    project: &Project,
    item: &VideoItem,
) -> Result<Arc<ebi_lang::reflection::Ports>, String> {
    with_source(project, item, |entry, sources, _| {
        ebi_lang::Engine::default()
            .lint(entry, sources)
            .map(|report| report.ports)
            .map_err(|e| e.to_string())
    })
}

impl TransformExpressionCache {
    fn scene(&mut self, project: &Project, item: &VideoItem) -> Result<Arc<Prepared>, String> {
        let VideoItemContent::Ebi(settings) = &item.content else {
            return Err("Source is no longer an Ebi clip".into());
        };
        if let Some(scene) = settings.prepared_export::<Prepared>()? {
            return Ok(scene);
        }
        with_source(project, item, |entry, sources, files| {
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
        let (video, audio) = tracks(&context.project, eval.item_id);
        Sample {
            cache: self,
            context,
            video,
            audio,
            analysis: FrameAudioAnalysis {
                volume: eval.volume_mixer.clone(),
                mouth: eval.mouth_mixer.clone(),
            },
            active: BTreeSet::new(),
            values: BTreeMap::new(),
        }
        .inputs(links)
    }
}

struct Sample<'a> {
    cache: &'a mut TransformExpressionCache,
    context: &'a Context,
    video: &'a [VideoTrack],
    audio: &'a [AudioTrack],
    analysis: FrameAudioAnalysis,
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
        let project = &self.context.project;
        let position = self.context.position;
        let (eval, props) = if let Some(item) = self
            .video
            .iter()
            .flat_map(|t| &t.items)
            .find(|v| v.id == id)
        {
            if expression.is_none()
                && let VideoItemContent::Ebi(settings) = &item.content
            {
                let prepared = self.cache.scene(project, item)?;
                let time = sample_time(item, position, &prepared)
                    .ok_or("Ebi source has no sample at this time")?;
                return prepared.sample_outputs(time, &self.inputs(&settings.connections)?);
            }
            (
                VisualEvaluation::video_sample(project, item, position, &self.analysis),
                properties(item),
            )
        } else if let Some(item) = self
            .audio
            .iter()
            .flat_map(|t| &t.items)
            .find(|v| v.id == id)
        {
            (
                VisualEvaluation::audio_sample(project, item, position.signed_sub(item.start)),
                properties(item),
            )
        } else {
            return Err("Signal source is missing from this sequence".into());
        };
        let property = props
            .iter()
            .find(|p| Some(p.expression.id) == expression)
            .ok_or("Signal expression missing or disabled")?;
        let inputs = self.inputs(&property.expression.connections)?;
        Ok(self.cache.evaluate(&eval, property, inputs)?.outputs)
    }
}
