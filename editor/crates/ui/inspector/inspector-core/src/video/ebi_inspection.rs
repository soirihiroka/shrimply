use ebi_lang::{
    self, Prepared,
    core::{Element, Geometry, plan},
};
use shrimply_asset::Asset;
use shrimply_editor_state::player_state::ProjectChange;
use shrimply_project_document::project::{ItemAddress, VideoItemContent, text_digest};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::Arc,
};

use crate::{InspectorController, InspectorTarget, list::InspectorListState};

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Embedded { path: String, text: Arc<str> },
    External(Asset),
    Missing(String),
}

impl Source {
    pub fn external_revision(&self) -> Option<(u64, Option<usize>)> {
        let Self::External(asset) = self else {
            return None;
        };
        let snapshot = asset.snapshot().ok()?;
        Some((snapshot.revision(), snapshot.bound_reader_identity()))
    }

    pub fn path(&self) -> &Path {
        match self {
            Self::Embedded { path, .. } | Self::Missing(path) => Path::new(path),
            Self::External(asset) => asset.path(),
        }
    }

    pub fn read(&self) -> Result<Arc<str>, String> {
        match self {
            Self::Embedded { text, .. } => Ok(text.clone()),
            Self::External(asset) => asset.read_to_string().map(Arc::from),
            Self::Missing(path) => Err(format!("Project Ebi file {path:?} is missing")),
        }
    }
}

impl InspectorController {
    pub fn read_ebi_source(&self, source: &Source) -> Result<Arc<str>, String> {
        if let Source::Embedded { path, .. } = source {
            return self
                .project
                .borrow()
                .text_files
                .snapshot()
                .get(path)
                .cloned()
                .ok_or_else(|| format!("Project Ebi file {path:?} is missing"));
        }
        source.read()
    }

    pub fn save_ebi_source(
        &self,
        target: &InspectorTarget,
        source: &Source,
        original: &mut Arc<str>,
        text: &str,
    ) -> Result<(), String> {
        if original.as_ref() == text {
            return Ok(());
        }
        let InspectorTarget::Item(address @ ItemAddress::Video { .. }) = target else {
            return Err("Select an Ebi clip to save its source".into());
        };
        let mut project = self.project.borrow_mut();
        let item = project
            .video_item(address)
            .ok_or("Ebi clip is unavailable")?;
        if !matches!(item.content, VideoItemContent::Ebi(_)) || item.source_path() != source.path()
        {
            return Err("The Ebi clip source changed".into());
        }
        *original = match source {
            Source::Embedded { path, .. } => {
                let text: Arc<str> = text.into();
                let mut candidate = project.clone();
                candidate.text_files.write(
                    path.clone(),
                    text.clone(),
                    Some(&text_digest(original)),
                )?;
                shrimply_project_document::project::commit_edit_checked(
                    &candidate,
                    "Edit Ebi source",
                )?;
                *project = candidate;
                text
            }
            Source::External(asset) => {
                if asset.read_to_string()? != original.as_ref() {
                    return Err("The Ebi file changed on disk while you were editing".into());
                }
                asset.write(text.as_bytes())?;
                text.into()
            }
            Source::Missing(path) => return Err(format!("Project Ebi file {path:?} is missing")),
        };
        drop(project);
        self.refresh(ProjectChange {
            video: true,
            inspector: true,
            ..Default::default()
        });
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Inspection {
    pub source: Source,
    pub duration: Option<shrimply_project_document::Time>,
    pub tree: Option<Arc<Node>>,
    pub diagnostic: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub label: String,
    pub detail: Option<String>,
    pub children: Vec<Arc<Node>>,
}

pub struct Row {
    pub node: Arc<Node>,
    key: String,
    pub depth: usize,
    pub expanded: bool,
}

impl Row {
    pub fn label(&self) -> String {
        match &self.node.detail {
            Some(detail) => format!("{}  {detail}", self.node.label),
            None => self.node.label.clone(),
        }
    }

    pub fn rebuild(
        rows: &mut Vec<Self>,
        root: &Arc<Node>,
        state: &InspectorListState,
        target: &InspectorTarget,
    ) {
        fn append(
            rows: &mut Vec<Row>,
            node: &Arc<Node>,
            key: String,
            depth: usize,
            state: &InspectorListState,
            target: &InspectorTarget,
        ) {
            let expanded = !node.children.is_empty()
                && state.expanded_or(target, &key, depth < 2 || key == "ebi-tree/1/0");
            rows.push(Row {
                node: node.clone(),
                key: key.clone(),
                depth,
                expanded,
            });
            if expanded {
                for (i, child) in node.children.iter().enumerate() {
                    append(rows, child, format!("{key}/{i}"), depth + 1, state, target);
                }
            }
        }
        rows.clear();
        append(rows, root, "ebi-tree".into(), 0, state, target);
    }

    pub fn toggle(&self, state: &mut InspectorListState, target: &InspectorTarget) -> bool {
        if self.node.children.is_empty() {
            return false;
        }
        state.set_expanded(target, &self.key, !self.expanded);
        true
    }
}

impl Node {
    pub(crate) fn from_prepared(prepared: &Prepared) -> Arc<Self> {
        let animation = &prepared.animation;
        let mut reachable = HashMap::<&str, Vec<&Element>>::new();
        let mut nested = HashSet::new();
        if !animation.list_views.is_empty() {
            animation.list_views.visit_reachable(
                animation.layers.iter().map(|l| (&l.element, l.birth)),
                |entry| {
                    if let Some(children) = entry.element.geometry.children() {
                        nested.extend(children.iter().map(|c| c.id.as_str()));
                    }
                    if let Some(parent) = entry.parent {
                        reachable
                            .entry(parent.id.as_str())
                            .or_default()
                            .push(entry.element);
                    }
                },
            );
        }
        for children in reachable.values_mut() {
            children.retain(|c| !nested.contains(c.id.as_str()));
        }
        let visuals = animation
            .layers
            .iter()
            .map(|l| Self::visual(&l.element, &mut reachable))
            .collect();
        Self::new(
            "Animation",
            None,
            vec![
                Self::new("Visual elements", None, visuals),
                Self::new("Timeline", None, vec![Self::animation(&prepared.plan)]),
            ],
        )
    }

    fn animation(animation: &plan::Animation) -> Arc<Self> {
        let binding = animation
            .origin
            .as_ref()
            .and_then(|o| o.binding.as_deref())
            .map(str::to_owned);
        fn actions<'a>(
            children: impl IntoIterator<Item = &'a Arc<plan::Animation>>,
        ) -> impl Iterator<Item = Arc<Node>> {
            children.into_iter().map(|c| Node::animation(c))
        }
        let (label, detail, children) = match animation.node.as_ref() {
            plan::Node::Hold(duration) => ("Wait", duration.map(|t| format!("{t}s")), Vec::new()),
            plan::Node::WaitUntil(at) => ("Wait until", Some(format!("{at}s")), Vec::new()),
            plan::Node::Element(el) => return Self::element(el, Vec::new()),
            plan::Node::Container(cs) => ("Sequence", None, actions(cs).collect()),
            plan::Node::Effect { effect, children } => (
                "Effect",
                Some(format!("{} · {}s", effect.operation, effect.duration)),
                effect
                    .elements()
                    .map(|e| Self::element(e, Vec::new()))
                    .chain(actions(children))
                    .collect(),
            ),
            plan::Node::Scope { elements, children } => (
                "Scope",
                None,
                elements
                    .iter()
                    .map(|e| Self::element(e, Vec::new()))
                    .chain(actions(children))
                    .collect(),
            ),
            plan::Node::Cell { duration, .. } => {
                ("Animate", Some(format!("{duration}s")), Vec::new())
            }
            plan::Node::Repeat { animation, count } => (
                "Repeat",
                count.map(|c| c.to_string()),
                vec![Self::animation(animation)],
            ),
            plan::Node::Page => ("Page", None, Vec::new()),
        };
        let detail = match (binding, detail) {
            (Some(b), Some(d)) => Some(format!("{b} · {d}")),
            (b, d) => b.or(d),
        };
        Self::new(label, detail, children)
    }

    fn visual<'a>(
        element: &'a Element,
        reachable: &mut HashMap<&'a str, Vec<&'a Element>>,
    ) -> Arc<Self> {
        let live = reachable.remove(element.id.as_str()).unwrap_or_default();
        let children = element
            .geometry
            .children()
            .into_iter()
            .flatten()
            .chain(live)
            .map(|c| Self::visual(c, reachable))
            .collect();
        Self::element(element, children)
    }

    fn element(element: &Element, children: Vec<Arc<Node>>) -> Arc<Self> {
        let (tag, detail) = match element.geometry.as_ref() {
            Geometry::Media { asset, .. } => match asset.kind {
                ebi_lang::core::media::Kind::Video => ("Video", None),
                _ if matches!(asset.source(), ebi_lang::core::media::Source::Icon(_)) => {
                    ("Icon", None)
                }
                _ => ("Image", None),
            },
            Geometry::Circle { .. } => ("Circle", None),
            Geometry::Line { .. } => ("Line", None),
            Geometry::Polygon { .. } => ("Polygon", None),
            Geometry::Polyline { .. } => ("Polyline", None),
            Geometry::Path { .. } => ("Path", None),
            Geometry::Outline { .. } => ("Outline", None),
            Geometry::Text { text, .. } => (
                "Text",
                Some(text.lines().next().unwrap_or("").chars().take(96).collect()),
            ),
            Geometry::Box { .. } => ("Box", None),
            Geometry::Code { .. } => ("Code", None),
        };
        Self::new(
            format!("<{tag}>"),
            Some(detail.map_or_else(
                || element.id.clone(),
                |t: String| format!("{} · {t}", element.id),
            )),
            children,
        )
    }

    fn new(
        label: impl Into<String>,
        detail: Option<String>,
        children: Vec<Arc<Node>>,
    ) -> Arc<Self> {
        Arc::new(Self {
            label: label.into(),
            detail,
            children,
        })
    }
}
