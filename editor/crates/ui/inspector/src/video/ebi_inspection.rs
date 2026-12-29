use ebi_lang::{
    self, Prepared,
    core::{Element, Fraction, Geometry, plan},
};
use shrimply_asset::Asset;
use shrimply_editor_state::playback_state::ProjectChange;
use shrimply_project_document::Time;
use shrimply_project_document::project::{
    AudioSource, ItemRef, Project, VideoItemContent, text_digest,
};
use std::{path::Path, sync::Arc};

use crate::{InspectorController, InspectorTarget, list::InspectorListState};

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Embedded { path: String, text: Arc<str> },
    External(Asset),
    Missing(String),
}

impl Source {
    pub(crate) fn resolve(project: &Project, entry: Option<&str>, file: &Asset) -> Self {
        let Some(path) = entry else {
            return Source::External(file.clone());
        };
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
    }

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
        let InspectorTarget::Item(address) = target else {
            return Err("Select an Ebi clip to save its source".into());
        };
        let mut project = self.project.borrow_mut();
        let (entry, file) = match project.item(address) {
            Some(ItemRef::Video(i)) if matches!(i.content, VideoItemContent::Ebi(_)) => {
                (i.project_text_path(), &i.file)
            }
            Some(ItemRef::Audio(i)) if matches!(i.source, AudioSource::Ebi(_)) => {
                (i.project_text_path(), &i.file)
            }
            _ => return Err("Ebi clip is unavailable".into()),
        };
        if entry.map_or_else(|| file.path(), Path::new) != source.path() {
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
            audio: true,
            inspector: true,
            ..Default::default()
        });
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Inspection {
    pub source: Source,
    pub duration: Option<Time>,
    pub tree: Option<Arc<Node>>,
    pub diagnostic: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub label: String,
    pub detail: Option<String>,
    pub range: Option<[Time; 2]>,
    pub children: Vec<Arc<Node>>,
}

pub struct Row {
    pub node: Arc<Node>,
    key: String,
    pub depth: usize,
    pub expanded: bool,
}

fn format_seconds(time: Time) -> String {
    let raw = format!("{:.2}", time.as_secs_f64());
    let trimmed = raw.trim_end_matches('0').trim_end_matches('.');
    format!("{trimmed}s")
}

impl Node {
    pub fn range_label(&self) -> Option<String> {
        let [start, end] = self.range?;
        Some(if start == end {
            format_seconds(start)
        } else {
            format!("{} – {}", format_seconds(start), format_seconds(end))
        })
    }

    /// Sorted unique keypoint fractions in `[0, 1]` for all animation boundaries in this tree.
    pub fn keypoints(&self, duration: Time) -> Vec<f32> {
        if duration <= Time::ZERO {
            return Vec::new();
        }
        let mut points = Vec::new();
        fn collect(node: &Node, duration: Time, points: &mut Vec<f32>) {
            if let Some([start, end]) = node.range {
                for time in [start, end] {
                    points.push(panko_core::time_ratio_f64(time, duration).clamp(0.0, 1.0) as f32);
                }
            }
            for child in &node.children {
                collect(child, duration, points);
            }
        }
        collect(self, duration, &mut points);
        points.sort_by(f32::total_cmp);
        points.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
        points
    }

    pub(crate) fn from_prepared(prepared: &Prepared) -> Arc<Self> {
        let available = prepared.temporal_layout.first().and_then(|r| r.parent);
        if let Ok(layout) = prepared.plan.layout(available, plan::MAX_PLAN_NODES)
            && !layout.placements.is_empty()
        {
            let horizon = prepared.animation.duration.max(layout.finite_prefix);
            return Self::placed(&layout, horizon, 0);
        }
        Self::animation(&prepared.plan, None)
    }

    fn placed(layout: &plan::Layout, horizon: Fraction, index: usize) -> Arc<Self> {
        let placement = &layout.placements[index];
        let range = layout.receipts[index]
            .active_interval(horizon)
            .ok()
            .flatten()
            .map(|(start, end)| [Time { seconds: start }, Time { seconds: end }]);
        let mut children = Vec::new();
        let mut cursor = index + 1;
        while cursor < placement.end {
            children.push(Self::placed(layout, horizon, cursor));
            cursor = layout.placements[cursor].end;
        }
        Self::describe(&placement.animation, range, children)
    }

    fn animation(animation: &plan::Animation, range: Option<[Time; 2]>) -> Arc<Self> {
        let children = match animation.node.as_ref() {
            plan::Node::Container(cs)
            | plan::Node::Effect { children: cs, .. }
            | plan::Node::Scope { children: cs, .. } => {
                cs.iter().map(|c| Self::animation(c, None)).collect()
            }
            plan::Node::Repeat { animation, .. } => vec![Self::animation(animation, None)],
            _ => Vec::new(),
        };
        Self::describe(animation, range, children)
    }

    fn describe(
        animation: &plan::Animation,
        range: Option<[Time; 2]>,
        children: Vec<Arc<Node>>,
    ) -> Arc<Self> {
        let binding = animation
            .origin
            .as_ref()
            .and_then(|o| o.binding.as_deref())
            .map(str::to_owned);
        let (label, detail) = match animation.node.as_ref() {
            plan::Node::Sound { duration, .. } => ("Audio", Some(format!("{duration}s"))),
            plan::Node::Hold(duration) => ("Wait", duration.map(|t| format!("{t}s"))),
            plan::Node::WaitUntil(at) => ("Wait until", Some(format!("{at}s"))),
            plan::Node::Element(el) => return Self::element(el, range, children),
            plan::Node::Container(_) => (
                match animation.style.flow {
                    plan::Flow::Sequence => "Sequence",
                    plan::Flow::Parallel => "Parallel",
                },
                None,
            ),
            plan::Node::Effect { effect, .. } => ("Effect", Some(effect.operation.to_string())),
            plan::Node::Scope { .. } => ("Scope", None),
            plan::Node::Cell { .. } => ("Animate", None),
            plan::Node::Repeat { count, .. } => (
                "Repeat",
                Some(count.map_or_else(|| "∞".into(), |c| format!("×{c}"))),
            ),
            plan::Node::Page => ("Page", None),
        };
        let detail = match (binding, detail) {
            (Some(b), Some(d)) => Some(format!("{b} · {d}")),
            (b, d) => b.or(d),
        };
        Self::new(label, detail, range, children)
    }

    fn element(element: &Element, range: Option<[Time; 2]>, children: Vec<Arc<Node>>) -> Arc<Self> {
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
            range,
            children,
        )
    }

    fn new(
        label: impl Into<String>,
        detail: Option<String>,
        range: Option<[Time; 2]>,
        children: Vec<Arc<Node>>,
    ) -> Arc<Self> {
        Arc::new(Self {
            label: label.into(),
            detail,
            range,
            children,
        })
    }
}

impl Row {
    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn title(&self) -> String {
        match &self.node.detail {
            Some(detail) => format!("{}  {detail}", self.node.label),
            None => self.node.label.clone(),
        }
    }

    pub fn label(&self) -> String {
        let mut text = self.title();
        if let Some(range) = self.node.range_label() {
            text.push_str("  ");
            text.push_str(&range);
        }
        text
    }

    pub fn normalized_range(&self, duration: Time) -> Option<[f32; 2]> {
        if duration <= Time::ZERO {
            return None;
        }
        let [start, end] = self.node.range?;
        Some([
            panko_core::time_ratio_f64(start, duration).clamp(0.0, 1.0) as f32,
            panko_core::time_ratio_f64(end, duration).clamp(0.0, 1.0) as f32,
        ])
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
            let expanded = !node.children.is_empty() && state.expanded_or(target, &key, depth < 2);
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
