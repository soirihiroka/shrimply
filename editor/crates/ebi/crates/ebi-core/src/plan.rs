//! Immutable animation values. Construction describes work; lowering alone creates tracks.
use crate::{Easing, Element, Fraction, Justify, Overflow, Value};
use ika::animation::schedule;

pub use schedule::{Extent, Flow, MAX_PLAN_DEPTH, MAX_PLAN_NODES, TimeDimension};
pub type LayoutError = schedule::LayoutError<crate::SourceLocation>;
pub type Layout = schedule::Layout<Animation>;
pub type Placement = schedule::Placement<Animation>;
pub type Receipt = schedule::Receipt<Origin>;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Style {
    pub duration: TimeDimension,
    pub flow: Flow,
    pub justify: Justify,
    pub gap: Fraction,
    pub padding_start: Fraction,
    pub padding_end: Fraction,
    pub margin_start: Fraction,
    pub margin_end: Fraction,
    pub offset: Fraction,
    pub position_mode: crate::PositionMode,
    pub overflow: Overflow,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            duration: Default::default(),
            flow: Default::default(),
            justify: Default::default(),
            gap: 0.into(),
            padding_start: 0.into(),
            padding_end: 0.into(),
            margin_start: 0.into(),
            margin_end: 0.into(),
            offset: 0.into(),
            position_mode: crate::PositionMode::Relative,
            overflow: Overflow::Hidden,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Animation {
    pub node: Arc<Node>,
    pub style: Style,
    pub origin: Option<Origin>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    pub location: crate::SourceLocation,
    pub binding: Option<Arc<str>>,
    #[serde(default)]
    pub checkpoint: usize,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Effect {
    /// Canonical element-method registration; no separate motion implementation.
    pub operation: Arc<str>,
    pub arguments: imbl::OrdMap<String, Value>,
    pub duration: Fraction,
    pub easing: Easing,
}

impl Effect {
    pub fn elements(&self) -> impl Iterator<Item = &Arc<Element>> {
        self.arguments
            .iter()
            // A transform destination describes the owner's new shape, not another layer.
            .filter(|(key, _)| {
                self.operation.as_ref() != "Element.transform_to" || key.as_str() != "to"
            })
            .flat_map(|(_, value)| {
                let items = match value {
                    Value::List(items) => Some(items),
                    _ => None,
                };
                std::iter::once(value).chain(items.into_iter().flat_map(|items| items.iter()))
            })
            .filter_map(|value| match value {
                Value::Element(element) => Some(element),
                _ => None,
            })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Node {
    Sound {
        voice: Arc<crate::audio::Voice>,
        duration: Fraction,
    },
    Hold(Option<Fraction>),
    WaitUntil(Fraction),
    Element(Arc<Element>),
    Container(imbl::Vector<Arc<Animation>>),
    Effect {
        effect: Effect,
        children: imbl::Vector<Arc<Animation>>,
    },
    Scope {
        elements: imbl::Vector<Arc<Element>>,
        children: imbl::Vector<Arc<Animation>>,
    },
    Cell {
        cell: u64,
        #[serde(default)]
        curve: Option<Arc<crate::curve::Curve>>,
        to: Value,
        duration: Fraction,
        easing: Easing,
    },
    Repeat {
        animation: Arc<Animation>,
        count: Option<usize>,
    },
    Page,
}
impl Animation {
    pub fn new(node: Node) -> Self {
        let mut style = Style::default();
        if matches!(node, Node::Element(_)) {
            style.overflow = Overflow::Visible;
        }
        Self {
            node: Arc::new(node),
            style,
            origin: None,
        }
    }

    pub fn measure(&self) -> Result<Extent, LayoutError> {
        schedule::measure_extent(self)
    }

    pub fn layout(
        &self,
        available: Option<Fraction>,
        max_nodes: usize,
    ) -> Result<Layout, LayoutError> {
        schedule::layout(self, available, max_nodes)
    }
}

impl schedule::PlanNode for Animation {
    type Element = Element;
    type Location = crate::SourceLocation;
    type Origin = Origin;

    fn style(&self) -> schedule::Style {
        let style = &self.style;
        schedule::Style {
            duration: style.duration,
            flow: style.flow,
            justify: style.justify.into(),
            gap: style.gap,
            padding_start: style.padding_start,
            padding_end: style.padding_end,
            margin_start: style.margin_start,
            margin_end: style.margin_end,
            offset: style.offset,
            absolute: style.position_mode == crate::PositionMode::Absolute,
            clips: style.overflow == Overflow::Hidden,
        }
    }

    fn origin(&self) -> Option<Origin> {
        self.origin.clone()
    }

    fn kind(&self) -> schedule::Kind<'_, Self> {
        match self.node.as_ref() {
            Node::Sound { duration, .. } => schedule::Kind::Hold(Some(*duration)),
            Node::Hold(value) => schedule::Kind::Hold(*value),
            Node::WaitUntil(at) => schedule::Kind::WaitUntil(*at),
            Node::Element(element) => schedule::Kind::Element(element),
            Node::Container(children) => schedule::Kind::Container(children),
            Node::Effect { effect, children } => schedule::Kind::Effect {
                duration: effect.duration,
                children,
            },
            Node::Scope { elements, children } => schedule::Kind::Scope { elements, children },
            Node::Cell { duration, .. } => schedule::Kind::Cell {
                duration: *duration,
            },
            Node::Repeat { animation, count } => schedule::Kind::Repeat {
                animation,
                count: *count,
            },
            Node::Page => schedule::Kind::Page,
        }
    }

    fn element_id(element: &Element) -> &str {
        &element.id
    }
}
