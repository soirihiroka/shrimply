//! Ebi reflection is ordinary typed inspector controls, backed by background observations.
use super::video::ebi_inspection::{Inspection, Node, Source};
use crate::{
    ControlKind, InspectorControl, InspectorController, InspectorSection, InspectorTarget,
    NumberSpec, VideoCard, present,
};
use shrimply_editor_state::player_state;
use shrimply_project_document::project::{
    Color, DynamicControl, ItemAddress, ManimParameterValue, ProjectSources, VideoItem,
    VideoItemContent,
};
use shrimply_visual_core::ebi::{Viewport, reflection as source};
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
use std::sync::{Arc, Weak};

pub const PARAMETER_PATH_PREFIX: &str = "/ebi/parameters/";
const COMMIT: &str = "ebi-parameter";

#[cfg(test)]
#[path = "ebi_parameters/tests.rs"]
mod tests;

#[derive(Default)]
pub(crate) struct Tracker {
    #[cfg(not(target_arch = "wasm32"))]
    selected: Option<(uuid::Uuid, PathBuf)>,
    #[cfg(not(target_arch = "wasm32"))]
    discovery: Option<source::Discovery>,
    #[cfg(not(target_arch = "wasm32"))]
    observed: Weak<source::Observation>,
    #[cfg(not(target_arch = "wasm32"))]
    generation: u64,
    #[cfg(not(target_arch = "wasm32"))]
    prepared: Weak<source::ebi_lang::Prepared>,
    #[cfg(not(target_arch = "wasm32"))]
    diagnostic: Option<source::Diagnostic>,
    #[cfg(not(target_arch = "wasm32"))]
    preparing: bool,
    #[cfg(not(target_arch = "wasm32"))]
    error: Option<String>,
    #[cfg(target_arch = "wasm32")]
    source: shrimply_visual_core::ebi::Preparation,
    tree: Option<(Weak<source::ebi_lang::Prepared>, Arc<Node>)>,
}
impl Tracker {
    #[cfg(target_arch = "wasm32")]
    fn snapshot(
        &mut self,
        item: &VideoItem,
        viewport: Viewport,
        files: &ProjectSources,
    ) -> Result<Option<source::Snapshot>, String> {
        self.source.snapshot(item, viewport, files).map(Some)
    }
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn observation(&self) -> Result<Option<Arc<source::Observation>>, String> {
        if let Some((id, path)) = &self.selected
            && let Some(observation) = source::observation(*id, path)
        {
            return Ok(Some(observation));
        }
        self.discovery
            .as_ref()
            .map_or(Ok(None), source::Discovery::observation)
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn poll(&mut self) -> bool {
        match self.observation() {
            Ok(Some(observation)) => {
                let state = observation.snapshot();
                let next = Arc::downgrade(&observation);
                let observation_changed = !Weak::ptr_eq(&self.observed, &next);
                if !observation_changed
                    && self.generation == state.generation
                    && self.error.is_none()
                {
                    return false;
                }
                let prepared = state
                    .prepared
                    .as_ref()
                    .map(Arc::downgrade)
                    .unwrap_or_default();
                // Progress counters do not change this card; preserve active controls/focus.
                let changed = observation_changed
                    || !Weak::ptr_eq(&self.prepared, &prepared)
                    || self.diagnostic != state.diagnostic
                    || (state.prepared.is_none() && self.preparing != state.preparing)
                    || self.error.is_some();
                self.observed = next;
                self.generation = state.generation;
                self.prepared = prepared;
                self.diagnostic = state.diagnostic;
                self.preparing = state.preparing;
                self.error = None;
                changed
            }
            Ok(None) => {
                let changed = !Weak::ptr_eq(&self.observed, &Weak::new()) || self.error.is_some();
                self.observed = Weak::new();
                self.prepared = Weak::new();
                self.diagnostic = None;
                self.preparing = false;
                self.generation = 0;
                self.error = None;
                changed
            }
            Err(error) => {
                let changed = self.error.as_ref() != Some(&error);
                self.error = Some(error);
                changed
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn snapshot(
        &mut self,
        item: &VideoItem,
        viewport: Viewport,
        files: &ProjectSources,
    ) -> Result<Option<source::Snapshot>, String> {
        let VideoItemContent::Ebi(_) = &item.content else {
            return Ok(None);
        };
        self.selected = Some((item.id, item.source_path().to_owned()));
        if let Some(observation) = source::observation(item.id, item.source_path()) {
            self.discovery = None;
            return Ok(Some(observation.snapshot()));
        }
        if self
            .discovery
            .as_ref()
            .is_none_or(|d| !d.matches_project(item, &viewport, Some(files)))
        {
            self.discovery = Some(source::Discovery::for_project(item, viewport, Some(files))?);
        }
        let discovery = self.discovery.as_ref().expect("Ebi discovery");
        discovery.configure(item)?;
        discovery.snapshot()
    }
}

pub fn parameter_key(path: &str) -> Option<&str> {
    path.strip_prefix(PARAMETER_PATH_PREFIX)
        .filter(|key| !key.is_empty())
}
impl InspectorController {
    /// Poll published preparation state only; dependency watching belongs to the runtime.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn poll_ebi_parameters(&self) -> bool {
        self.ebi_reflection.borrow_mut().poll()
    }

    pub(crate) fn ebi_presentation(&self, item: &VideoItem) -> Option<(VideoCard, Inspection)> {
        if !matches!(item.content, VideoItemContent::Ebi(_)) {
            self.ebi_reflection.borrow_mut().clear();
            return None;
        }
        let project = self.project.borrow();
        let viewport = source::viewport(
            project.canvas_size.width,
            project.canvas_size.height,
            project.fps,
        );
        let mut tracker = self.ebi_reflection.borrow_mut();
        let state = tracker.snapshot(item, viewport, &project.project_sources());
        let file = if let Some(path) = item.project_text_path() {
            project
                .text_files
                .snapshot()
                .get(path)
                .cloned()
                .map_or_else(
                    || Source::Missing(path.to_owned()),
                    |text| Source::Embedded {
                        path: path.to_owned(),
                        text,
                    },
                )
        } else {
            Source::External(item.file.clone())
        };
        let diagnostic = match &state {
            Ok(Some(state)) => state.diagnostic.as_ref().map(ToString::to_string),
            Err(error) => Some(error.clone()),
            Ok(None) => None,
        };
        let tree = state
            .as_ref()
            .ok()
            .and_then(Option::as_ref)
            .and_then(|state| state.prepared.as_ref())
            .map(|prepared| {
                let current = Arc::downgrade(prepared);
                if tracker
                    .tree
                    .as_ref()
                    .is_none_or(|(previous, _)| !Weak::ptr_eq(previous, &current))
                {
                    tracker.tree = Some((current, Node::from_prepared(prepared)));
                }
                tracker.tree.as_ref().expect("ready Ebi tree").1.clone()
            });
        Some((
            card(item, state),
            Inspection {
                source: file,
                tree,
                diagnostic,
            },
        ))
    }
    fn ebi_definition(
        &self,
        target: &InspectorTarget,
        key: &str,
    ) -> Result<(Arc<source::ebi_lang::Prepared>, Arc<source::Declaration>), String> {
        let InspectorTarget::Item(address @ ItemAddress::Video { .. }) = target else {
            return Err("reflection target must be a Ebi video clip".into());
        };
        let project = self.project.borrow();
        let item = project
            .video_item(address)
            .ok_or("Ebi clip is no longer available")?;
        let viewport = source::viewport(
            project.canvas_size.width,
            project.canvas_size.height,
            project.fps,
        );
        let state = self
            .ebi_reflection
            .borrow_mut()
            .snapshot(item, viewport, &project.project_sources())?
            .ok_or(
                "Ebi reflection is still preparing; try again once its controls are available",
            )?;
        let prepared = state.prepared.ok_or_else(|| {
            state
                .diagnostic
                .map_or("Ebi reflection is not ready".into(), |e| e.to_string())
        })?;
        let declaration = source::schema(&prepared)?
            .declaration(key)
            .map_err(|e| e.to_string())?
            .clone();
        Ok((prepared, declaration))
    }
    pub fn set_ebi_parameter(
        &self,
        target: &InspectorTarget,
        key: &str,
        value: Option<serde_json::Value>,
        commit: &str,
    ) -> Result<(), String> {
        if commit.is_empty() {
            return Err("reflection edits require a commit name".into());
        }
        let (prepared, _) = self.ebi_definition(target, key)?;
        self.store_ebi_parameter(target, &prepared, key, value, commit)
    }
    fn store_ebi_parameter(
        &self,
        target: &InspectorTarget,
        prepared: &source::ebi_lang::Prepared,
        key: &str,
        value: Option<serde_json::Value>,
        commit: &str,
    ) -> Result<(), String> {
        if commit.is_empty() {
            return Err("reflection edits require a commit name".into());
        }
        let InspectorTarget::Item(address) = target else {
            return Err("reflection target must be a Ebi clip".into());
        };
        let mut project = self.project.borrow_mut();
        let item = project
            .video_item_mut(address)
            .ok_or("Ebi clip is no longer available")?;
        if !source::set(item, prepared, key, value)? {
            return Ok(());
        }
        shrimply_project_document::project::commit_edit(&project, commit);
        drop(project);
        player_state::refresh_project(
            &self.player_state,
            player_state::ProjectChange {
                video: true,
                inspector: true,
                ..Default::default()
            },
        );
        Ok(())
    }
    pub fn set_ebi_text(
        &self,
        target: &InspectorTarget,
        path: &str,
        text: &str,
        commit: &str,
    ) -> Option<Result<(), String>> {
        let key = parameter_key(path)?;
        Some((|| {
            let (prepared, declaration) = self.ebi_definition(target, key)?;
            let value = if declaration.ty.as_ref() == &source::Type::String
                || (declaration.ty.numeric_unit().is_some()
                    && source::math::Number::parse(text).is_ok())
            {
                serde_json::Value::String(text.into())
            } else {
                serde_json::from_str(text)
                    .unwrap_or_else(|_| serde_json::Value::String(text.into()))
            };
            self.store_ebi_parameter(target, &prepared, key, Some(value), commit)
        })())
    }
    pub fn set_ebi_fraction(
        &self,
        target: &InspectorTarget,
        path: &str,
        value: panko_core::Fraction,
        commit: &str,
    ) -> Option<Result<(), String>> {
        let key = parameter_key(path)?;
        Some((|| {
            let (prepared, declaration) = self.ebi_definition(target, key)?;
            let value = if let Some(unit) = declaration.ty.numeric_unit() {
                let (_, suffix) = source::math::Number {
                    value: 0.into(),
                    unit,
                }
                .display_parts()?;
                source::Value::Number(source::math::Number::parse(&format!("{value}{suffix}"))?)
            } else if declaration.ty.as_ref() == &source::Type::Fraction {
                source::Value::Fraction(value)
            } else {
                return Err(format!(
                    "{} requires {}; it is not a scalar numeric control",
                    declaration.label, declaration.ty
                ));
            };
            self.store_ebi_parameter(
                target,
                &prepared,
                key,
                Some(source::to_json(&value)?),
                commit,
            )
        })())
    }
    pub fn set_ebi_color(
        &self,
        target: &InspectorTarget,
        path: &str,
        value: Color<u8>,
        commit: &str,
    ) -> Option<Result<(), String>> {
        let key = parameter_key(path)?;
        Some(self.set_ebi_parameter(
            target,
            key,
            Some(serde_json::Value::String(format!(
                "#{:02x}{:02x}{:02x}{:02x}",
                value.r, value.g, value.b, value.a
            ))),
            commit,
        ))
    }
}
fn card(item: &VideoItem, state: Result<Option<source::Snapshot>, String>) -> VideoCard {
    let mut section = InspectorSection::default();
    match state {
        Ok(Some(state)) => {
            if let Some(prepared) = state.prepared {
                let VideoItemContent::Ebi(settings) = &item.content else {
                    unreachable!()
                };
                let inputs = source::effective_inputs(&prepared, &settings.parameters);
                let inputs = match inputs {
                    Ok(inputs) => inputs,
                    Err(error) => {
                        section.add(message(&error));
                        prepared.reflected.iter().cloned().collect()
                    }
                };
                for input in inputs {
                    match control(&input) {
                        Ok(control) => section.add(control),
                        Err(error) => section.add(message(&error)),
                    }
                }
                if prepared.reflected.is_empty() {
                    section.add(message("This source declares no reflected inputs."));
                }
            } else if state.preparing {
                section.add(message("Preparing reflected controls…"));
            }
            if let Some(error) = state.diagnostic {
                section.add(message(&error.to_string()));
            }
        }
        Ok(None) => section.add(message("Preparing reflected controls…")),
        Err(error) => section.add(message(&error)),
    }
    VideoCard::new("ebi-parameters", "Ebi parameters", section).reset(
        "/content/parameters",
        serde_json::json!({}),
        "reset-ebi-parameters",
    )
}
fn message(text: &str) -> InspectorControl {
    InspectorControl::new(ControlKind::ReadOnly, "", "").value(text)
}
fn control(input: &source::ReflectedInput) -> Result<InspectorControl, String> {
    let path = format!("{PARAMETER_PATH_PREFIX}{}", input.key);
    let tooltip = format!(
        "{}\n{}\n{}:{}",
        input.key, input.ty, input.source, input.span.line
    );
    let emit = |ctrl: DynamicControl, value: ManimParameterValue| {
        present::dynamic_control(path.clone(), &input.label, &ctrl, &value, COMMIT)
            .expect("matched dynamic control")
            .tooltip(tooltip.clone())
    };
    let text_fallback = |value: &source::Value| -> Result<InspectorControl, String> {
        let json = source::to_json(value)?;
        let text = json
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| json.to_string());
        Ok(emit(
            DynamicControl::Text,
            ManimParameterValue::String(text),
        ))
    };
    if matches!(input.ty.as_ref(), source::Type::Union(_)) {
        return Ok(emit(
            DynamicControl::Text,
            ManimParameterValue::String(
                serde_json::to_string(&source::to_json(&input.value)?)
                    .map_err(|error| error.to_string())?,
            ),
        ));
    }
    Ok(match &input.value {
        source::Value::Color(color) => {
            let [r, g, b, a] = color.0.to_array();
            let ch =
                |v| source::math::to_f64(v).map(|v| (v * 255.).round().clamp(0.0, 255.0) as u8);
            emit(
                DynamicControl::Color { alpha: true },
                ManimParameterValue::Color(Color::new(ch(r)?, ch(g)?, ch(b)?, ch(a)?)),
            )
        }
        source::Value::Bool(value) => emit(
            DynamicControl::Boolean,
            ManimParameterValue::Boolean(*value),
        ),
        source::Value::String(value) => emit(
            DynamicControl::Text,
            ManimParameterValue::String(value.to_string()),
        ),
        source::Value::Number(value) => {
            let (display, suffix) = value.display_parts()?;
            let spec = match input.ty.as_ref() {
                source::Type::RefinedNumeric(domain) => domain.display_controls(),
                _ => None,
            }
            .map_or_else(
                || Some(fraction_spec(suffix)),
                |([min, max], step, _)| {
                    use source::math::domain::editor_magnitude;
                    let fallback = fraction_spec(suffix);
                    let magnitude = |value, default| match value {
                        Some(value) => editor_magnitude(value),
                        None => Some(default),
                    };
                    let minimum = magnitude(min, fallback.minimum)?;
                    let maximum = magnitude(max, fallback.maximum)?;
                    let drag_step = magnitude(step, fallback.drag_step)?;
                    let current = editor_magnitude(display)?;
                    let digits = [minimum, maximum, drag_step, current]
                        .iter()
                        .map(|value| {
                            value
                                .to_string()
                                .split_once('.')
                                .map_or(0, |(_, tail)| tail.len() as i32)
                        })
                        .max()
                        .unwrap_or_default();
                    // The native picker converts GUI values back to fractions with 12 decimal places.
                    (digits <= 12).then_some(NumberSpec {
                        minimum,
                        maximum,
                        drag_step,
                        digits,
                        unit: suffix,
                    })
                },
            );
            numeric_control(&emit, &text_fallback, display, &input.value, spec)?
        }
        source::Value::Fraction(value) => numeric_control(
            &emit,
            &text_fallback,
            *value,
            &input.value,
            Some(fraction_spec("")),
        )?,
        _ => emit(
            DynamicControl::Text,
            ManimParameterValue::String(
                serde_json::to_string(&source::to_json(&input.value)?)
                    .map_err(|e| e.to_string())?,
            ),
        ),
    })
}
fn fraction_spec(unit: &'static str) -> NumberSpec {
    NumberSpec {
        minimum: i64::MIN as f64,
        maximum: i64::MAX as f64,
        drag_step: 0.1,
        digits: 3,
        unit,
    }
}

fn numeric_control(
    emit: &impl Fn(DynamicControl, ManimParameterValue) -> InspectorControl,
    text_fallback: &impl Fn(&source::Value) -> Result<InspectorControl, String>,
    value: panko_core::Fraction,
    original: &source::Value,
    spec: Option<NumberSpec>,
) -> Result<InspectorControl, String> {
    let text = value.to_string();
    let (num_s, den_s) = text.split_once('/').unwrap_or((&text, "1"));
    if let Some(spec) = spec
        && let (Ok(numerator), Ok(denominator)) = (num_s.parse::<i64>(), den_s.parse::<i64>())
    {
        Ok(emit(
            DynamicControl::Fraction,
            ManimParameterValue::Fraction {
                numerator,
                denominator,
            },
        )
        .number(spec))
    } else {
        text_fallback(original)
    }
}
