//! Ebi reflection is ordinary typed inspector controls, backed by background observations.
use super::video::ebi_inspection::{Inspection, Node, Source};
use crate::{
    ControlKind, InspectorControl, InspectorController, InspectorItem, InspectorSection,
    InspectorTarget, NumberSpec,
};
use shrimply_project_document::project::{
    Color, ItemAddress, ProjectSources, VideoItem, VideoItemContent,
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

    pub(crate) fn current(&self) -> Option<Arc<source::ebi_lang::Prepared>> {
        self.tree.as_ref()?.0.upgrade()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn observation(&self) -> Result<Option<Arc<source::Observation>>, String> {
        if let Some((id, path)) = &self.selected
            && let Some(obs) = source::observation(*id, path)
        {
            return Ok(Some(obs));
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
                let obs_changed = !Weak::ptr_eq(&self.observed, &next);
                if !obs_changed && self.generation == state.generation && self.error.is_none() {
                    return false;
                }
                let prepared = state
                    .prepared
                    .as_ref()
                    .map(Arc::downgrade)
                    .unwrap_or_default();
                let changed = obs_changed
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
        if let Some(obs) = source::observation(item.id, item.source_path()) {
            self.discovery = None;
            return Ok(Some(obs.snapshot()));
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
    pub fn poll_ebi_parameters(&self) -> bool {
        #[cfg(target_arch = "wasm32")]
        return self.ebi_reflection.borrow_mut().source.poll();
        #[cfg(not(target_arch = "wasm32"))]
        self.ebi_reflection.borrow_mut().poll()
    }

    pub(crate) fn ebi_presentation(&self, item: &VideoItem) -> Option<(InspectorItem, Inspection)> {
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
            Ok(Some(s)) => s.diagnostic.as_ref().map(ToString::to_string),
            Err(e) => Some(e.clone()),
            Ok(None) => None,
        };
        let prepared = state
            .as_ref()
            .ok()
            .and_then(Option::as_ref)
            .and_then(|s| s.prepared.as_ref());
        let duration = prepared
            .and_then(|p| p.natural_duration())
            .map(|seconds| shrimply_project_document::Time { seconds });
        let tree = prepared.map(|prepared| {
            let current = Arc::downgrade(prepared);
            if tracker
                .tree
                .as_ref()
                .is_none_or(|(prev, _)| !Weak::ptr_eq(prev, &current))
            {
                tracker.tree = Some((current, Node::from_prepared(prepared)));
            }
            tracker.tree.as_ref().expect("ready Ebi tree").1.clone()
        });
        if tree.is_none() {
            tracker.tree = None;
        }
        Some((
            card(item, state),
            Inspection {
                source: file,
                duration,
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
        let declaration = prepared
            .ports
            .inputs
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
        self.edit_video_item(target, commit, true, |item| {
            source::set(item, prepared, key, value)
        })
    }

    pub fn set_ebi_text(
        &self,
        target: &InspectorTarget,
        path: &str,
        text: &str,
        commit: &str,
    ) -> Option<Result<(), String>> {
        self.edit_input(target, path, commit, |decl| {
            Ok(
                if decl.ty.as_ref() == &source::Type::String
                    || (decl.ty.numeric_unit().is_some()
                        && source::math::Number::parse(text).is_ok())
                {
                    serde_json::Value::String(text.into())
                } else {
                    serde_json::from_str(text)
                        .unwrap_or_else(|_| serde_json::Value::String(text.into()))
                },
            )
        })
    }

    pub fn set_ebi_fraction(
        &self,
        target: &InspectorTarget,
        path: &str,
        value: panko_core::Fraction,
        commit: &str,
    ) -> Option<Result<(), String>> {
        self.edit_input(target, path, commit, |decl| {
            let value = if let Some(unit) = decl.ty.numeric_unit() {
                let (_, suffix) = source::math::Number {
                    value: 0.into(),
                    unit,
                }
                .display_parts()?;
                source::Value::Number(source::math::Number::parse(&format!("{value}{suffix}"))?)
            } else if decl.ty.as_ref() == &source::Type::Fraction {
                source::Value::Fraction(value)
            } else {
                return Err(format!(
                    "{} requires {}; it is not a scalar numeric control",
                    decl.label, decl.ty
                ));
            };
            source::to_json(&value)
        })
    }

    pub fn set_ebi_color(
        &self,
        target: &InspectorTarget,
        path: &str,
        value: Color<u8>,
        commit: &str,
    ) -> Option<Result<(), String>> {
        self.edit_input(target, path, commit, |_| {
            Ok(serde_json::Value::String(format!(
                "#{:02x}{:02x}{:02x}{:02x}",
                value.r, value.g, value.b, value.a
            )))
        })
    }

    fn edit_input(
        &self,
        target: &InspectorTarget,
        path: &str,
        commit: &str,
        convert: impl FnOnce(&source::Declaration) -> Result<serde_json::Value, String>,
    ) -> Option<Result<(), String>> {
        if let Some(path) = path.strip_prefix(crate::signals::INPUT) {
            return Some(self.set_expression_input(target, path, convert));
        }
        let key = parameter_key(path)?;
        Some((|| {
            let (prepared, decl) = self.ebi_definition(target, key)?;
            self.store_ebi_parameter(target, &prepared, key, Some(convert(&decl)?), commit)
        })())
    }
}

fn card(item: &VideoItem, state: Result<Option<source::Snapshot>, String>) -> InspectorItem {
    let mut section = InspectorSection::default();
    let msg = |text: &str| InspectorControl::new(ControlKind::ReadOnly, "", "").value(text);
    match state {
        Ok(Some(state)) => {
            if let Some(prepared) = state.prepared {
                let VideoItemContent::Ebi(settings) = &item.content else {
                    unreachable!()
                };
                let inputs = match source::effective_inputs(&prepared, &settings.parameters) {
                    Ok(inputs) => inputs,
                    Err(error) => {
                        section.add(msg(&error));
                        prepared.reflected.iter().cloned().collect()
                    }
                };
                for input in inputs
                    .into_iter()
                    .filter(|i| !settings.connections.contains_key(&i.key))
                {
                    section.add(control(&input).unwrap_or_else(|e| msg(&e)));
                }
                if prepared.reflected.is_empty() {
                    section.add(msg("This source declares no reflected inputs."));
                }
            } else if state.preparing {
                section.add(msg("Preparing reflected controls…"));
            }
            if let Some(error) = state.diagnostic {
                section.add(msg(&error.to_string()));
            }
        }
        Ok(None) => section.add(msg("Preparing reflected controls…")),
        Err(error) => section.add(msg(&error)),
    }
    InspectorItem::new("ebi-parameters", "Ebi parameters", section).reset_video_field(
        "/content/parameters",
        serde_json::json!({}),
        "reset-ebi-parameters",
    )
}

pub(crate) fn control(input: &source::ReflectedInput) -> Result<InspectorControl, String> {
    let path = format!("{PARAMETER_PATH_PREFIX}{}", input.key);
    let tooltip = format!(
        "{}\n{}\n{}:{}",
        input.key, input.ty, input.source, input.span.line
    );
    let finish = |c: InspectorControl| c.immediate_commit(COMMIT).tooltip(tooltip.clone());
    let text =
        |s: String| finish(InspectorControl::new(ControlKind::Text, &path, &input.label).value(s));
    let json_text = |v: &source::Value| -> Result<InspectorControl, String> {
        Ok(text(
            serde_json::to_string(&source::to_json(v)?).map_err(|e| e.to_string())?,
        ))
    };
    if matches!(input.ty.as_ref(), source::Type::Union(_)) {
        return json_text(&input.value);
    }
    let numeric =
        |val: panko_core::Fraction, spec: Option<NumberSpec>| -> Result<InspectorControl, String> {
            let s = val.to_string();
            let (num_s, den_s) = s.split_once('/').unwrap_or((&s, "1"));
            if let Some(spec) = spec
                && let (Ok(n), Ok(d)) = (num_s.parse::<i64>(), den_s.parse::<i64>())
            {
                Ok(finish(
                    InspectorControl::new(ControlKind::Fraction, &path, &input.label)
                        .components(vec![n.to_string(), d.to_string()])
                        .number(spec),
                ))
            } else {
                let j = source::to_json(&input.value)?;
                Ok(text(
                    j.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| j.to_string()),
                ))
            }
        };
    Ok(match &input.value {
        source::Value::Color(color) => {
            let ch =
                |v| source::math::to_f64(v).map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8);
            let [r, g, b, a] = color.0.to_array();
            finish(
                InspectorControl::new(ControlKind::Color, &path, &input.label).components(
                    [ch(r)?, ch(g)?, ch(b)?, ch(a)?]
                        .map(|v| v.to_string())
                        .to_vec(),
                ),
            )
        }
        source::Value::Bool(v) => finish(
            InspectorControl::new(ControlKind::Boolean, &path, &input.label).value(v.to_string()),
        ),
        source::Value::String(v) => text(v.to_string()),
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
                    let fb = fraction_spec(suffix);
                    let mag = |v: Option<panko_core::Fraction>, def| {
                        v.map_or(Some(def), editor_magnitude)
                    };
                    let (minimum, maximum, drag_step, cur) = (
                        mag(min, fb.minimum)?,
                        mag(max, fb.maximum)?,
                        mag(step, fb.drag_step)?,
                        editor_magnitude(display)?,
                    );
                    let digits = [minimum, maximum, drag_step, cur]
                        .iter()
                        .map(|v| {
                            v.to_string()
                                .split_once('.')
                                .map_or(0, |(_, t)| t.len() as i32)
                        })
                        .max()
                        .unwrap_or_default();
                    (digits <= 12).then_some(NumberSpec {
                        minimum,
                        maximum,
                        drag_step,
                        digits,
                        unit: suffix,
                    })
                },
            );
            numeric(display, spec)?
        }
        source::Value::Fraction(value) => numeric(*value, Some(fraction_spec("")))?,
        _ => json_text(&input.value)?,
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
