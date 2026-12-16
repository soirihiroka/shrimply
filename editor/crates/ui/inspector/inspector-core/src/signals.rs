//! Inspector bindings for both Ebi scene and property inputs.
use crate::{
    ControlKind, InspectorCategory, InspectorCommit, InspectorControl, InspectorController,
    InspectorItem, InspectorSection, InspectorTarget, model::EditKind,
};
use shrimply_project_document::project::{
    ItemAddress, ItemMut, ItemRef, Project, VideoItemContent,
};
use shrimply_project_evaluation::{
    TransformExpressionCache, VisualEvaluation,
    signals::{self, Owner, Property},
};
use shrimply_property_model::timeline_value::{
    SignalLinks, SignalSource, TimelineExpression, VisitTimelines,
};
use shrimply_visual_core::ebi::reflection as ebi;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

pub(crate) const INPUT: &str = "/ebi/expression/";
pub(crate) const LINK: &str = "/ebi/connection/";
const COMMIT: &str = "signal-input";

#[derive(Default)]
struct Sources {
    outputs: Vec<(SignalSource, String, ebi::Type)>,
    dependencies: BTreeMap<Owner, Vec<Owner>>,
}

impl Sources {
    fn add(
        &mut self,
        owner: Owner,
        label: &str,
        links: &SignalLinks,
        outputs: &BTreeMap<String, ebi::Type>,
    ) {
        self.dependencies.insert(
            owner,
            links.values().map(|l| (l.item, l.expression)).collect(),
        );
        for (name, ty) in outputs {
            let label = format!("{label} · {name}");
            self.outputs.push((
                SignalSource {
                    item: owner.0,
                    expression: owner.1,
                    output: name.as_str().into(),
                },
                label,
                ty.clone(),
            ));
        }
    }

    fn collect(project: &Project, target: Uuid, cache: &mut TransformExpressionCache) -> Self {
        let mut sources = Self::default();
        let (video, audio) = signals::tracks(project, target);
        let clips = video
            .iter()
            .enumerate()
            .flat_map(|(track, t)| {
                t.items.iter().enumerate().map(move |(index, item)| {
                    (
                        item.id,
                        format!(
                            "V{}.{} {}",
                            track,
                            index + 1,
                            crate::model::video_title(item)
                        ),
                        signals::properties(item),
                        Some(item),
                    )
                })
            })
            .chain(audio.iter().enumerate().flat_map(|(track, t)| {
                t.items.iter().enumerate().map(move |(index, item)| {
                    (
                        item.id,
                        format!(
                            "A{}.{} {}",
                            track,
                            index + 1,
                            crate::audio_modifiers::audio_title(item)
                        ),
                        signals::properties(item),
                        None,
                    )
                })
            }));
        for (id, label, properties, clip) in clips {
            for (index, property) in properties.iter().enumerate() {
                if let Ok(ports) = cache.property_ports(property) {
                    let label = if properties.len() > 1 {
                        format!("{label} · Expression {}", index + 1)
                    } else {
                        label.clone()
                    };
                    sources.add(
                        (id, Some(property.expression.id)),
                        &label,
                        &property.expression.connections,
                        &ports.outputs,
                    );
                }
            }
            if let Some(item) = clip
                && let VideoItemContent::Ebi(settings) = &item.content
                && let Ok(ports) = signals::scene_ports(project, item)
            {
                sources.add((id, None), &label, &settings.connections, &ports.outputs);
            }
        }
        sources
    }

    fn depends_on(&self, source: Owner, target: Owner) -> bool {
        let mut stack = vec![source];
        let mut seen = BTreeSet::new();
        while let Some(node) = stack.pop() {
            if node == target {
                return true;
            }
            if seen.insert(node)
                && let Some(inputs) = self.dependencies.get(&node)
            {
                stack.extend(inputs)
            }
        }
        false
    }

    fn selector(
        &self,
        owner: Owner,
        key: &str,
        ty: Option<&ebi::Type>,
        links: &SignalLinks,
        label: &str,
    ) -> InspectorControl {
        let mut choices = vec![(String::new(), "Local".to_owned())];
        let selected = links.get(key);
        let encode =
            |link: &SignalSource| serde_json::to_string(link).expect("signal link serializes");
        for (source, title, output) in &self.outputs {
            if ty.is_some_and(|t| t.accepts(output))
                && !self.depends_on((source.item, source.expression), owner)
            {
                choices.push((encode(source), title.clone()));
            }
        }
        let value = selected.map(encode).unwrap_or_default();
        if let Some(link) = selected
            && !choices.iter().any(|(v, _)| *v == value)
        {
            choices.push((value.clone(), format!("Unavailable · {}", link.output)));
        }
        let target = owner.1.map_or_else(|| "scene".into(), |id| id.to_string());
        crate::selector::selector(
            format!("{LINK}{target}/{key}"),
            format!("{label} source"),
            value,
            choices,
        )
        .immediate_commit(COMMIT)
    }
}

fn expression_mut<'a>(item: ItemMut<'a>, id: Uuid) -> Result<&'a mut TimelineExpression, String> {
    match item {
        ItemMut::Video(item) => item.expression_mut(id),
        ItemMut::Audio(item) => item.expression_mut(id),
        _ => None,
    }
    .ok_or_else(|| "Expression no longer available".into())
}

fn properties(item: ItemRef<'_>) -> Vec<Property<'_>> {
    match item {
        ItemRef::Video(item) => signals::properties(item),
        ItemRef::Audio(item) => signals::properties(item),
        _ => Vec::new(),
    }
}

impl InspectorController {
    pub(crate) fn signal_card(
        &self,
        address: &ItemAddress,
        category: &InspectorCategory,
    ) -> Option<InspectorItem> {
        let project = self.project.borrow();
        let item = project.item(address)?;
        let properties = properties(item);
        let scene = match item {
            ItemRef::Video(clip) => match &clip.content {
                VideoItemContent::Ebi(settings) => Some((
                    self.ebi_reflection.borrow().current(),
                    &settings.connections,
                )),
                _ => None,
            },
            _ => None,
        };
        if properties.is_empty() && scene.is_none() {
            return None;
        }
        let mut cache = self.expression_cache.borrow_mut();
        let mut sources = None;
        let mut section = InspectorSection::default();
        let id = address.item_id();
        let mut add_ports = |section: &mut InspectorSection,
                             cache: &mut TransformExpressionCache,
                             expression: Option<Uuid>,
                             ports: Option<&ebi::ebi_lang::reflection::Ports>,
                             links: &SignalLinks,
                             prefix: &str| {
            let mut add = |key: &str, ty: Option<&ebi::Type>, label: &str| {
                let sources = sources.get_or_insert_with(|| Sources::collect(&project, id, cache));
                section.add(sources.selector(
                    (id, expression),
                    key,
                    ty,
                    links,
                    &format!("{prefix}{label}"),
                ));
            };
            for decl in ports
                .into_iter()
                .flat_map(|p| p.inputs.iter())
                .filter(|d| d.signal)
            {
                add(&decl.key, Some(&decl.ty), &decl.label);
            }
            for key in links
                .keys()
                .filter(|k| !ports.is_some_and(|p| p.inputs.declaration(k).is_ok_and(|d| d.signal)))
            {
                add(key, None, &format!("Unavailable input {key}"));
            }
            for (name, ty) in ports.into_iter().flat_map(|p| &p.outputs) {
                section.add(
                    InspectorControl::new(ControlKind::ReadOnly, "", format!("{prefix}{name}"))
                        .value(format!("Export · {ty}")),
                );
            }
        };
        if let Some((scene, links)) = scene {
            add_ports(
                &mut section,
                &mut cache,
                None,
                scene.as_ref().map(|s| s.ports.as_ref()),
                links,
                "",
            );
        }
        let mut reset = Vec::new();
        if !properties.is_empty() {
            let player = crate::model::player_snapshot(&self.player_state);
            let position = project.timeline_time_to_sequence(&address.track(), player.position)?;
            let eval = match item {
                ItemRef::Video(v) => VisualEvaluation::for_item_with_audio(
                    &project,
                    v,
                    position,
                    &self.sample_audio(&project, player.position, player.revision),
                ),
                ItemRef::Audio(a) => VisualEvaluation::for_audio_item_local_time(
                    &project,
                    a,
                    position.signed_sub(a.start),
                ),
                _ => return None,
            };
            for (index, p) in properties.iter().enumerate() {
                let ports = cache.property_ports(p).ok();
                let label = category
                    .controls()
                    .find(|c| c.timeline_id == Some(p.id))
                    .map_or_else(|| format!("Expression {}", index + 1), |c| c.label.clone());
                add_ports(
                    &mut section,
                    &mut cache,
                    Some(p.expression.id),
                    ports.as_deref(),
                    &p.expression.connections,
                    &format!("{label} · "),
                );
                if !p.expression.parameters.is_empty() {
                    reset.push(p.expression.id);
                }
                let Some(ports) = ports else {
                    continue;
                };
                if ports.inputs.iter().next().is_none() {
                    continue;
                }
                match cache.reflected(&eval, p) {
                    Ok(inputs) => {
                        for input in inputs {
                            if p.expression.connections.contains_key(&input.key) {
                                continue;
                            }
                            let control = match crate::ebi_parameters::control(&input) {
                                Ok(mut control) => {
                                    control.path =
                                        format!("{INPUT}{}/{}", p.expression.id, input.key);
                                    control.label = format!("{label} · {}", input.label);
                                    control
                                }
                                Err(error) => {
                                    InspectorControl::new(ControlKind::ReadOnly, "", &input.label)
                                        .value(error)
                                }
                            };
                            section.add(control);
                        }
                    }
                    Err(error) => {
                        section.add(
                            InspectorControl::new(ControlKind::ReadOnly, "", label).value(error),
                        );
                    }
                }
            }
        }
        if section.controls.is_empty() && reset.is_empty() {
            return None;
        }
        let mut card = InspectorItem::new("signals", "Signals", section);
        if !reset.is_empty() {
            card = card.reset(crate::BasicInspectorAction::ResetExpressionInputs(reset));
        }
        Some(card)
    }

    pub(crate) fn reset_expression_inputs(
        &self,
        target: &InspectorTarget,
        ids: &[Uuid],
    ) -> Result<(), String> {
        let address = crate::timeline::scalar_item_address(target)?;
        self.edit_project_if_changed(
            target,
            EditKind::Structural,
            false,
            None,
            InspectorCommit::Immediate(COMMIT),
            |project| {
                for id in ids {
                    expression_mut(project.item_mut(address).ok_or("Missing target")?, *id)?
                        .parameters
                        .clear();
                }
                Ok(true)
            },
        )
    }

    pub(crate) fn connect_signal(
        &self,
        target: &InspectorTarget,
        path: &str,
        value: &str,
    ) -> Result<(), String> {
        let (owner, key) = path.split_once('/').ok_or("Invalid signal address")?;
        let link = if value.is_empty() {
            None
        } else {
            Some(serde_json::from_str::<SignalSource>(value).map_err(|e| e.to_string())?)
        };
        let address = crate::timeline::scalar_item_address(target)?;
        self.edit_project_if_changed(
            target,
            EditKind::Structural,
            false,
            None,
            InspectorCommit::Immediate(COMMIT),
            |project| {
                let item = project
                    .item_mut(address)
                    .ok_or("Signal target no longer available")?;
                let links = if owner == "scene" {
                    let ItemMut::Video(item) = item else {
                        return Err("Expected Ebi clip".into());
                    };
                    let VideoItemContent::Ebi(scene) = &mut item.content else {
                        return Err("Expected Ebi clip".into());
                    };
                    &mut scene.connections
                } else {
                    &mut expression_mut(item, Uuid::parse_str(owner).map_err(|e| e.to_string())?)?
                        .connections
                };
                if links.get(key) == link.as_ref() {
                    return Ok(false);
                }
                if let Some(link) = link {
                    links.insert(key.into(), link);
                } else {
                    links.remove(key);
                }
                Ok(true)
            },
        )
    }

    pub(crate) fn set_expression_input(
        &self,
        target: &InspectorTarget,
        path: &str,
        convert: impl FnOnce(&ebi::Declaration) -> Result<serde_json::Value, String>,
    ) -> Result<(), String> {
        let (owner, key) = path.split_once('/').ok_or("Invalid input address")?;
        let id = Uuid::parse_str(owner).map_err(|e| e.to_string())?;
        let address = crate::timeline::scalar_item_address(target)?;
        self.edit_project_if_changed(
            target,
            EditKind::Structural,
            false,
            None,
            InspectorCommit::Immediate(COMMIT),
            |project| {
                let props = properties(project.item(address).ok_or("Missing expression target")?);
                let property = props
                    .iter()
                    .find(|p| p.expression.id == id)
                    .ok_or("Missing expression")?;
                let ports = self
                    .expression_cache
                    .borrow_mut()
                    .property_ports(property)?;
                let decl = ports.inputs.declaration(key).map_err(|e| e.to_string())?;
                let value = convert(decl)?;
                drop(props);
                let expression = expression_mut(
                    project
                        .item_mut(address)
                        .ok_or("Missing expression target")?,
                    id,
                )?;
                ports.patch(
                    &mut expression.parameters,
                    &BTreeMap::from([(key.into(), value)]),
                    &[],
                )
            },
        )
    }
}
