use shrimply_asset::Asset;
use shrimply_project_document::project::{ItemAddress, VideoItemContent, text_digest};
use shrimply_visual_core::ebi::reflection::ebi_lang::{
    self, Prepared,
    core::{Element, Geometry, plan},
};
use std::{path::Path, sync::Arc};

use crate::{InspectorController, InspectorTarget};

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Embedded { path: String, text: Arc<str> },
    External(Asset),
    Missing(String),
}

impl Source {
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
        original: &str,
        text: &str,
    ) -> Result<(), String> {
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
        if original == text {
            return Ok(());
        }
        match source {
            Source::Embedded { path, .. } => {
                let mut candidate = project.clone();
                candidate.text_files.write(
                    path.clone(),
                    Arc::from(text),
                    Some(&text_digest(original)),
                )?;
                shrimply_project_document::project::commit_edit_checked(
                    &candidate,
                    "Edit Ebi source",
                )?;
                *project = candidate;
            }
            Source::External(asset) => {
                if asset.read_to_string()? != original {
                    return Err("The Ebi file changed on disk while you were editing".into());
                }
                asset.write(text.as_bytes())?;
            }
            Source::Missing(path) => return Err(format!("Project Ebi file {path:?} is missing")),
        }
        drop(project);
        shrimply_editor_state::player_state::refresh_project(
            &self.player_state,
            shrimply_editor_state::player_state::ProjectChange {
                video: true,
                inspector: true,
                ..Default::default()
            },
        );
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Inspection {
    pub source: Source,
    pub tree: Option<Arc<Node>>,
    pub diagnostic: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub tag: String,
    pub detail: Option<String>,
    pub children: Vec<Arc<Node>>,
}

impl Node {
    pub(super) fn from_prepared(prepared: &Prepared) -> Arc<Self> {
        Self::animation(&prepared.plan)
    }

    fn animation(animation: &plan::Animation) -> Arc<Self> {
        let binding = animation
            .origin
            .as_ref()
            .and_then(|origin| origin.binding.as_deref())
            .map(str::to_owned);
        let (tag, detail, children) = match animation.node.as_ref() {
            plan::Node::Hold(duration) => {
                ("Wait", duration.map(|time| format!("{time}s")), Vec::new())
            }
            plan::Node::Element(element) => return Self::element(element),
            plan::Node::Container(children) => (
                "Animation",
                None,
                children
                    .iter()
                    .map(|child| Self::animation(child))
                    .collect(),
            ),
            plan::Node::Effect { effect, children } => (
                "Effect",
                Some(effect.operation.to_string()),
                children
                    .iter()
                    .map(|child| Self::animation(child))
                    .collect(),
            ),
            plan::Node::Scope { elements, children } => (
                "Scope",
                None,
                elements
                    .iter()
                    .map(|element| Self::element(element))
                    .chain(children.iter().map(|child| Self::animation(child)))
                    .collect(),
            ),
            plan::Node::Cell { duration, .. } => {
                ("Animate", Some(format!("{duration}s")), Vec::new())
            }
            plan::Node::Repeat { animation, count } => (
                "Repeat",
                count.map(|count| count.to_string()),
                vec![Self::animation(animation)],
            ),
            plan::Node::Page => ("Page", None, Vec::new()),
        };
        Arc::new(Self {
            tag: tag.into(),
            detail: binding.or(detail),
            children,
        })
    }

    fn element(element: &Element) -> Arc<Self> {
        let (tag, detail) = match element.geometry.as_ref() {
            Geometry::Media { asset, .. } => match asset.kind {
                ebi_lang::core::media::Kind::Video => ("Video", None),
                _ => ("Image", None),
            },
            Geometry::Circle { .. } => ("Circle", None),
            Geometry::Line { .. } => ("Line", None),
            Geometry::Polygon { .. } => ("Polygon", None),
            Geometry::Polyline { .. } => ("Polyline", None),
            Geometry::Outline { .. } => ("Outline", None),
            Geometry::Text { text, .. } => (
                "Text",
                Some(text.lines().next().unwrap_or("").chars().take(96).collect()),
            ),
            Geometry::Box { .. } => ("Box", None),
            Geometry::Code { .. } => ("Code", None),
        };
        Arc::new(Self {
            tag: tag.into(),
            detail: detail.or_else(|| Some(element.id.clone())),
            children: element
                .geometry
                .children()
                .into_iter()
                .flatten()
                .map(Self::element)
                .collect(),
        })
    }
}
