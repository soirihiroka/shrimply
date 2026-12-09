use crate::{Color, Value, Vec2, math};
use fraction::Fraction;
use imbl::{OrdMap, OrdSet, Vector};
use num_traits::Zero;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub(crate) fn flow_position_error(id: &str, reactive: &crate::reactive::ReactiveGraph) -> String {
    if reactive.binding(id, Property::PositionMode).is_some() {
        return format!(
            "flow layout controls '{id}.position' because its position_mode signal may become relative; use a constant absolute position_mode for manual position animation, or animate the containing Box or its layout properties instead"
        );
    }
    format!(
        "flow layout controls '{id}.position'; animate the containing Box or change its layout properties instead"
    )
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Geometry {
    Media {
        asset: Arc<crate::media::Asset>,
        width: Fraction,
        height: Fraction,
        #[serde(default)]
        fit: crate::media::Fit,
    },
    Circle {
        radius: Fraction,
    },
    Line {
        end: Vec2,
        width: Fraction,
    },
    Polygon {
        points: Arc<Vec<Vec2>>,
    },
    /// A single open, stroked path; dense plots do not create one element per segment.
    Polyline {
        points: Arc<Vec<Vec2>>,
        width: Fraction,
    },
    Outline {
        outline: Arc<Vec<TextSegment>>,
        bounds: crate::verify::Bounds,
    },
    Text {
        text: Arc<str>,
        font: crate::Font,
        size: Fraction,
        outline: Arc<Vec<TextSegment>>,
        bounds: crate::verify::Bounds,
        /// A sampled text/font/size changed and requires native shaping before layout.
        pending: bool,
        #[serde(skip)]
        edit: Option<Arc<crate::text::EditFrame>>,
    },
    Box {
        #[serde(default)]
        children: Vector<Element>,
        #[serde(default)]
        radius: CornerRadius,
    },
    Code {
        document: Arc<crate::code::Document>,
        options: Arc<crate::code::view::Options>,
        children: Vector<Element>,
        #[serde(default)]
        pending: bool,
        #[serde(default)]
        source_changed: bool,
        #[serde(default)]
        presentation: Option<crate::code::view::Presentation>,
    },
    Path {
        start: Vec2,
        segments: Arc<Vec<math::path::Segment>>,
        closed: bool,
        bounds: crate::verify::Bounds,
        width: Option<Fraction>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CornerRadius {
    Fixed(Fraction),
    Pill,
}
impl Default for CornerRadius {
    fn default() -> Self {
        Self::Fixed(Fraction::from(0))
    }
}
impl From<Fraction> for CornerRadius {
    fn from(radius: Fraction) -> Self {
        Self::Fixed(radius)
    }
}
impl CornerRadius {
    pub fn from_value(value: &Value) -> Result<Self, String> {
        if let Value::String(text) = value {
            return if text.as_ref() == "full" {
                Ok(Self::Pill)
            } else {
                Err("radius accepts a Length or \"full\"".into())
            };
        }
        let number = value.number()?;
        if number.unit != crate::Unit::Length
            || !math::finite(&number.value)
            || number.value < Fraction::zero()
        {
            return Err("radius requires a finite nonnegative Length".into());
        }
        Ok(Self::Fixed(number.value))
    }

    pub fn is_zero(&self) -> bool {
        matches!(self, Self::Fixed(radius) if radius.is_zero())
    }

    pub fn resolve(&self, width: Fraction, height: Fraction) -> Fraction {
        match self {
            Self::Fixed(radius) => *radius,
            Self::Pill => width.min(height) / Fraction::from(2),
        }
    }
}
impl Geometry {
    pub fn children(&self) -> Option<&Vector<Element>> {
        match self {
            Self::Box { children, .. } | Self::Code { children, .. } => Some(children),
            _ => None,
        }
    }
    pub fn children_mut(&mut self) -> Option<&mut Vector<Element>> {
        match self {
            Self::Box { children, .. } | Self::Code { children, .. } => Some(children),
            _ => None,
        }
    }
}

pub use ika::fonts::TextSegment;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Element {
    pub id: String,
    pub geometry: Arc<Geometry>,
    pub position: Vec2,
    pub rotation: Fraction,
    pub scale: Fraction,
    pub opacity: Fraction,
    pub fill: crate::Paint,
    #[serde(default)]
    pub stroke: Option<crate::paint::Stroke>,
    #[serde(default)]
    pub reveal: Reveal,
    #[serde(default)]
    pub horizontal: HorizontalTransform,
    pub layout: Layout,
}

/// Horizontal drawing transform; layout dimensions remain stable while a range expands.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HorizontalTransform {
    pub scale: Fraction,
    pub origin: crate::Number,
    pub offset: Fraction,
}
impl Default for HorizontalTransform {
    fn default() -> Self {
        Self {
            scale: Fraction::from(1),
            origin: crate::Number {
                value: Fraction::from(0),
                unit: crate::Unit::Length,
            },
            offset: Fraction::from(0),
        }
    }
}

/// Vector reveal state; independent of opacity, geometry and layout.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reveal {
    pub progress: Fraction,
    pub kind: RevealKind,
}
impl Default for Reveal {
    fn default() -> Self {
        Self {
            progress: Fraction::from(1),
            kind: RevealKind::Create,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RevealKind {
    Create,
    Write,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    #[serde(default)]
    pub text: crate::text::Layout,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latex: Option<Arc<math::latex::Formula>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plot: Option<Arc<math::projection::Plot>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spatial_depth: Option<[f32; 3]>,
    /// Generated geometry positions are already expressed relative to the chart center.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub projected_anchor: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spatial_normal: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spatial_face: Option<Arc<math::spatial::Face>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spatial_path: Option<Arc<Vec<f32>>>,
    #[serde(skip)]
    pub spatial_stroke: Option<Arc<math::spatial::Stroke>>,
    pub x_align: Align,
    pub y_align: Align,
    /// Absolute children keep their parent-local coordinates instead of entering flow.
    #[serde(default)]
    pub position_mode: PositionMode,
    /// Fixed native-composition translation added after the relative position.
    #[serde(default)]
    pub position_offset: [f64; 2],
    pub direction: Option<Direction>,
    pub gap: Fraction,
    pub width: Option<crate::Number>,
    pub height: Option<crate::Number>,
    pub padding: Fraction,
    #[serde(default, skip_serializing_if = "CornerRadius::is_zero")]
    pub corner_radius: CornerRadius,
    pub justify: Justify,
    pub align: Align,
    pub wrap: bool,
    #[serde(default)]
    pub flex: bool,
    #[serde(default)]
    pub flex_grow: Fraction,
    #[serde(default)]
    pub flex_shrink: Fraction,
    #[serde(default)]
    pub flex_basis: Option<crate::Number>,
    #[serde(default)]
    pub overflow_x: Overflow,
    #[serde(default)]
    pub overflow_y: Overflow,
    /// Content offset inside the element's fixed viewport. Percentages use its overflow range.
    #[serde(default)]
    pub scroll: Option<Vec2>,
    #[serde(skip)]
    pub scroll_range: [f64; 2],
    #[serde(default, skip_serializing_if = "crate::CornerStyle::is_round")]
    pub corner_style: crate::CornerStyle,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<Arc<crate::Material>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ripple: Option<Arc<crate::ripple::Ripple>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effects: Option<Arc<Vec<ika::compositing::PixelEffect>>>,
    #[serde(default, skip_serializing_if = "crate::paint::StrokeStyle::is_default")]
    pub stroke_style: crate::paint::StrokeStyle,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PositionMode {
    #[default]
    Relative,
    Absolute,
}
impl PositionMode {
    pub const VALUES: &'static [(&'static str, Self)] =
        &[("relative", Self::Relative), ("absolute", Self::Absolute)];
    pub fn name(self) -> &'static str {
        Self::VALUES
            .iter()
            .find(|(_, mode)| *mode == self)
            .expect("registered position mode")
            .0
    }
    pub fn ty() -> crate::Type {
        crate::Type::union(
            Self::VALUES
                .iter()
                .map(|(name, _)| crate::Type::StringLiteral((*name).into())),
        )
        .expect("registered position modes")
    }
    pub fn parse(value: &str) -> Result<Self, String> {
        Self::VALUES
            .iter()
            .find(|(name, _)| *name == value)
            .map(|(_, mode)| *mode)
            .ok_or_else(|| format!("unknown position_mode {value:?}; use relative or absolute"))
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Overflow {
    #[default]
    Visible,
    Hidden,
    Auto,
    Scroll,
}
impl Overflow {
    pub const VALUES: &'static [(&'static str, Self)] = &[
        ("visible", Self::Visible),
        ("hidden", Self::Hidden),
        ("auto", Self::Auto),
        ("scroll", Self::Scroll),
    ];
    pub fn ty() -> crate::Type {
        crate::Type::union(
            Self::VALUES
                .iter()
                .map(|(name, _)| crate::Type::StringLiteral((*name).into())),
        )
        .expect("registered overflow choices")
    }
    pub fn name(self) -> &'static str {
        Self::VALUES
            .iter()
            .find(|(_, value)| *value == self)
            .expect("registered overflow value")
            .0
    }
    pub fn parse(value: &str) -> Result<Self, String> {
        Self::VALUES
            .iter()
            .find(|(name, _)| *name == value)
            .map(|(_, mode)| *mode)
            .ok_or_else(|| {
                format!(
                    "unknown overflow {value:?}; use {}",
                    Self::VALUES
                        .iter()
                        .map(|(name, _)| *name)
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })
    }
    pub fn clips(self) -> bool {
        self != Self::Visible
    }
}
impl Layout {
    pub fn clips(&self) -> bool {
        self.overflow_x.clips() || self.overflow_y.clips()
    }
    pub fn configure_overflow(
        &mut self,
        overflow_x: Overflow,
        overflow_y: Overflow,
        scroll: Option<Vec2>,
    ) -> Result<(), String> {
        if !overflow_x.clips() && !overflow_y.clips() && scroll.is_some() {
            return Err(
                "scroll requires overflow=\"auto\", \"scroll\" or \"hidden\" on its container"
                    .into(),
            );
        }
        self.overflow_x = overflow_x;
        self.overflow_y = overflow_y;
        self.scroll = self
            .clips()
            .then(|| scroll.unwrap_or_else(|| Vec2::zero(crate::Unit::Length)));
        Ok(())
    }
    pub fn dimension_type() -> crate::Type {
        crate::Type::union([
            crate::Type::Numeric(crate::Unit::Length),
            crate::Type::Numeric(crate::Unit::Percent),
        ])
        .expect("layout dimension units")
    }
}
macro_rules! native_enum {
    ($name:ident, $documentation:literal, {$($(#[$attribute:meta])* $variant:ident => $description:literal),* $(,)?}) => {
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum $name { $($(#[$attribute])* $variant),* }
        impl crate::NativeEnum for $name {
            const NAME: &'static str = stringify!($name);
            const VARIANTS: &'static [(&'static str, Self)] = &[$((stringify!($variant), Self::$variant)),*];
            const DOCUMENTATION: &'static str = $documentation;
            const VARIANT_DOCUMENTATION: &'static [(&'static str, &'static str)] =
                &[$((stringify!($variant), $description)),*];
        }
    };
}
native_enum! {
    Align, "Alignment of an item within the available space.", {
        Start => "Align the item with the leading edge.",
        #[default]
        Center => "Center the item between the two edges.",
        End => "Align the item with the trailing edge.",
    }
}
native_enum! {
    Justify, "Distribution of children along a layout's main axis.", {
        #[default]
        Start => "Pack children against the leading edge.",
        Center => "Center the children as a group.",
        End => "Pack children against the trailing edge.",
        SpaceBetween => "Put all free space in the gaps between children.",
        SpaceAround => "Distribute free space around every child, with half gaps at the two edges.",
        SpaceEvenly => "Use equal gaps between children and at the two edges.",
    }
}
impl Align {
    pub fn fraction(self) -> Fraction {
        match self {
            Self::Start => Fraction::from(0),
            Self::Center => Fraction::new(1u64, 2u64),
            Self::End => Fraction::from(1),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Direction {
    Row,
    Column,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Property {
    Texture,
    PlotCamera,
    PlotDepth,
    PlotSeries,
    PlotPoints,
    PlotPaint,
    PlotRadius,
    PlotStrokeWidth,
    Position,
    PositionMode,
    Overflow,
    OverflowX,
    OverflowY,
    Scroll,
    Rotation,
    Scale,
    StretchX,
    Opacity,
    Fill,
    Reveal,
    Latex,
    Radius,
    Width,
    Height,
    Text,
    WhiteSpace,
    OverflowWrap,
    Font,
    FontSize,
    XAlign,
    YAlign,
    Code,
    CodeLanguage,
    CodeTheme,
    CodeSpans,
    CodeLineHeight,
    CodeTabSize,
    CodeLineNumbers,
    CodeScopeIndicators,
    FontWeight,
    TextCursors,
    Material,
    Ripple,
    CornerStyle,
    Effects,
    PathStart,
    PathSegments,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Motion {
    pub element: Element,
    pub property: Property,
    pub to: Value,
    pub from: Option<Value>,
    #[serde(default)]
    pub reveal: Option<RevealKind>,
    #[serde(default)]
    pub horizontal: Option<HorizontalTransform>,
    #[serde(default)]
    pub easing: Option<Easing>,
}

pub use ika::animation::Easing;

pub fn easing_type() -> crate::Type {
    crate::Type::string_choices(Easing::names())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    #[serde(default)]
    pub curve: Option<std::sync::Arc<crate::curve::Curve>>,
    /// Original interpolation extent when a temporal viewport clips the writer.
    #[serde(default)]
    pub interpolation: Option<(Fraction, Fraction)>,
    #[serde(default)]
    pub cycle: Option<crate::math::cycle::Cycle>,
    pub start: Fraction,
    pub end: Fraction,
    pub from: Value,
    pub to: Value,
    pub easing: Easing,
    /// Constrained visual properties must not overshoot their valid endpoints.
    #[serde(default)]
    pub bounded: bool,
    #[serde(default)]
    pub reveal: Option<RevealKind>,
    #[serde(default)]
    pub horizontal: Option<HorizontalTransform>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    #[serde(default)]
    pub cycle: Option<crate::math::cycle::Cycle>,
    pub birth: Fraction,
    pub element: Element,
}

impl Layer {
    pub fn visible_at(&self, time: Fraction) -> Result<bool, String> {
        Ok(self.birth <= self.cycle.map_or(Ok(time), |cycle| cycle.time(time))?)
    }
}

/// Host-supplied output settings. Scripts cannot modify these values.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Viewport {
    pub width: u32,
    pub height: u32,
    pub rate: Fraction,
    pub dpi: u32,
}
impl Default for Viewport {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            rate: Fraction::from(30),
            dpi: 96,
        }
    }
}
impl Viewport {
    pub fn validate(&self) -> Result<(), String> {
        if self.width == 0
            || self.height == 0
            || self.dpi == 0
            || !math::finite(&self.rate)
            || self.rate <= Fraction::zero()
        {
            Err(
                "external viewport requires positive width, height, DPI and finite frame rate"
                    .into(),
            )
        } else {
            Ok(())
        }
    }
    pub fn logical_size(&self) -> (Fraction, Fraction) {
        (
            Fraction::new(u64::from(self.width) * 72, u64::from(self.dpi)),
            Fraction::new(u64::from(self.height) * 72, u64::from(self.dpi)),
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Animation {
    pub dpi: u32,
    pub width: u32,
    pub height: u32,
    pub rate: Fraction,
    pub duration: Fraction,
    /// Finite compiled prefix followed by an explicit indefinite hold or cycle.
    #[serde(default)]
    pub indefinite: bool,
    pub background: Color,
    pub layers: Vector<Layer>,
    /// Each property has its own sorted track index; sampling uses binary search.
    pub tracks: OrdMap<String, OrdMap<Property, Vector<Track>>>,
    #[serde(default)]
    pub reactive: crate::reactive::ReactiveGraph,
    #[serde(default)]
    pub list_views: crate::list_views::ListViews,
    /// COW preparation metadata. The actual visual state is in list_views/tracks.
    #[serde(default)]
    pub code_views: OrdMap<String, Arc<crate::code::view::State>>,
    pub(crate) element_index: OrdMap<String, Vector<usize>>,
    #[serde(default)]
    pub(crate) flow_controlled: OrdSet<String>,
}

impl Default for Animation {
    fn default() -> Self {
        Self::for_viewport(&Viewport::default())
    }
}
impl Animation {
    pub fn for_viewport(viewport: &Viewport) -> Self {
        Self {
            dpi: viewport.dpi,
            width: viewport.width,
            height: viewport.height,
            rate: viewport.rate,
            duration: Fraction::zero(),
            indefinite: false,
            background: Color::parse("window_bg_dark").expect("shared Adwaita background color"),
            layers: Vector::new(),
            tracks: OrdMap::new(),
            reactive: crate::reactive::ReactiveGraph::default(),
            list_views: crate::list_views::ListViews::default(),
            code_views: OrdMap::new(),
            element_index: OrdMap::new(),
            flow_controlled: OrdSet::new(),
        }
    }
}

impl Element {
    fn set_image_asset(&mut self, asset: Arc<crate::media::Asset>) -> Result<(), String> {
        let [width, height] = math::media::element_size(
            [asset.width, asset.height],
            self.layout.width,
            self.layout.height,
        )?;
        let Geometry::Media {
            asset: current,
            width: current_width,
            height: current_height,
            ..
        } = Arc::make_mut(&mut self.geometry)
        else {
            return Err(format!("{} is not an Image", self.id));
        };
        if matches!(current.source(), crate::media::Source::Icon(_)) {
            return Err("Icon artwork is set by its name when constructed".into());
        }
        *current = asset;
        *current_width = width;
        *current_height = height;
        Ok(())
    }

    pub fn corner_radius(&self) -> &CornerRadius {
        match self.geometry.as_ref() {
            Geometry::Box { radius, .. } => radius,
            _ => &self.layout.corner_radius,
        }
    }

    pub fn set_corner_radius(&mut self, value: CornerRadius) {
        if matches!(self.geometry.as_ref(), Geometry::Box { .. }) {
            let Geometry::Box { radius, .. } = Arc::make_mut(&mut self.geometry) else {
                unreachable!("checked Box geometry")
            };
            *radius = value;
        } else {
            self.layout.corner_radius = value;
        }
    }

    pub fn resolved_corner_radius(&self) -> Result<Fraction, String> {
        let radius = self.corner_radius();
        if let CornerRadius::Fixed(value) = radius {
            return Ok(*value);
        }
        let dimension = |value: Option<crate::Number>| {
            value
                .filter(|number| number.unit == crate::Unit::Length)
                .map(|number| number.value)
                .ok_or("a pill radius needs resolved dimensions")
        };
        if self
            .layout
            .width
            .into_iter()
            .chain(self.layout.height)
            .any(|number| number.unit == crate::Unit::Percent)
        {
            return Err("a relative pill's radius depends on its parent and is resolved during layout; provide an explicit fixed radius when reading .radius in source".into());
        }
        let (width, height) = match self.geometry.as_ref() {
            Geometry::Media { width, height, .. } => (*width, *height),
            _ => (
                dimension(self.layout.width)?,
                dimension(self.layout.height)?,
            ),
        };
        Ok(radius.resolve(width, height))
    }

    pub fn property(&self, property: Property) -> Result<Value, String> {
        if matches!(self.geometry.as_ref(), Geometry::Code { .. })
            && crate::code::view::input_type(property).is_some()
        {
            return crate::code::view::property(self.geometry.as_ref(), property);
        }
        if let Some(number) = match property {
            Property::Width => self.layout.width,
            Property::Height => self.layout.height,
            _ => None,
        } {
            return Ok(Value::Number(number));
        }
        Ok(match property {
            Property::PlotCamera
            | Property::PlotDepth
            | Property::PlotSeries
            | Property::PlotPoints
            | Property::PlotPaint
            | Property::PlotRadius
            | Property::PlotStrokeWidth => {
                return math::projection::Plot::property(self, property);
            }
            Property::Latex => Value::Element(Arc::new(math::latex::content(self)?.clone())),
            Property::Material => self
                .layout
                .material
                .as_deref()
                .map(crate::Material::value)
                .transpose()?
                .unwrap_or(Value::None),
            Property::Ripple => self
                .layout
                .ripple
                .as_ref()
                .map_or(Value::None, |ripple| ripple.value()),
            Property::CornerStyle => Value::String(self.layout.corner_style.name().into()),
            Property::Effects => crate::effect::list_value(
                self.layout.effects.as_deref().map_or(&[], Vec::as_slice),
            )?,
            Property::TextCursors => Value::List(crate::List::typed(
                crate::text::Cursor::ty(),
                self.layout
                    .text
                    .cursors
                    .iter()
                    .map(crate::text::Cursor::value)
                    .collect(),
            )),
            Property::Position => {
                Value::from_vector(self.position.values.to_vec(), self.position.unit)?
            }
            Property::PositionMode => Value::String(self.layout.position_mode.name().into()),
            Property::WhiteSpace => Value::String(
                self.layout
                    .text
                    .recipe(matches!(self.geometry.as_ref(), Geometry::Code { .. }))
                    .white_space
                    .name()
                    .into(),
            ),
            Property::OverflowWrap => {
                Value::String(self.layout.text.recipe(false).overflow_wrap.name().into())
            }
            Property::Overflow | Property::OverflowX | Property::OverflowY => {
                if property == Property::Overflow
                    && self.layout.overflow_x != self.layout.overflow_y
                {
                    return Err(
                        "overflow axes differ; read overflow_x or overflow_y separately".into(),
                    );
                }
                Value::String(
                    if property == Property::OverflowY {
                        self.layout.overflow_y
                    } else {
                        self.layout.overflow_x
                    }
                    .name()
                    .into(),
                )
            }
            Property::Scroll => {
                let scroll = self
                    .layout
                    .scroll
                    .unwrap_or(Vec2::zero(crate::Unit::Length));
                Value::from_vector(scroll.values.to_vec(), scroll.unit)?
            }
            Property::Rotation => Value::Number(crate::Number {
                value: self.rotation,
                unit: crate::Unit::Angle,
            }),
            Property::PathStart | Property::PathSegments => {
                let Geometry::Path {
                    start, segments, ..
                } = self.geometry.as_ref()
                else {
                    return Err(format!("{} has no path geometry", self.id));
                };
                if property == Property::PathStart {
                    math::path::point_value(*start)?
                } else {
                    math::path::value(segments)?
                }
            }
            Property::Scale => Value::Number(crate::Number {
                value: self.scale,
                unit: crate::Unit::Number,
            }),
            Property::StretchX => Value::Number(crate::Number {
                value: self.horizontal.scale,
                unit: crate::Unit::Number,
            }),
            Property::Opacity => Value::Number(crate::Number {
                value: self.opacity,
                unit: crate::Unit::Number,
            }),
            Property::Reveal => Value::Number(crate::Number {
                value: self.reveal.progress,
                unit: crate::Unit::Number,
            }),
            Property::Fill => self.fill.value(),
            Property::XAlign | Property::YAlign => {
                use crate::NativeEnum;
                let alignment = if property == Property::XAlign {
                    self.layout.x_align
                } else {
                    self.layout.y_align
                };
                Value::Variant {
                    ty: Arc::new(Align::ty()),
                    tag: Align::VARIANTS
                        .iter()
                        .find(|(_, value)| *value == alignment)
                        .expect("registered alignment")
                        .0
                        .into(),
                    fields: vec![].into(),
                }
            }
            Property::Texture => match self.geometry.as_ref() {
                Geometry::Media { asset, .. } => match asset.source() {
                    crate::media::Source::Texture(texture) => Value::Texture(texture.clone()),
                    crate::media::Source::Icon(_) => {
                        return Err("Icon uses bundled vector artwork".into());
                    }
                    _ => return Err(
                        "this Image has an encoded source; read<Texture> to access editable pixels"
                            .into(),
                    ),
                },
                _ => return Err(format!("{} is not an Image", self.id)),
            },
            Property::Text => match self.geometry.as_ref() {
                Geometry::Text { text, .. } => Value::String(text.clone()),
                _ => return Err(format!("{} does not have text content", self.id)),
            },
            Property::Font => match self.geometry.as_ref() {
                Geometry::Text { font, .. } => Value::Font(font.clone()),
                _ => return Err(format!("{} does not have a font", self.id)),
            },
            Property::FontSize => match self.geometry.as_ref() {
                Geometry::Text { size, .. } => Value::Number(crate::Number {
                    value: *size,
                    unit: crate::Unit::Length,
                }),
                _ => return Err(format!("{} does not have a font size", self.id)),
            },
            Property::FontWeight => match self.geometry.as_ref() {
                Geometry::Text { .. } => Value::Number(crate::Number {
                    value: self.layout.text.font_weight(),
                    unit: crate::Unit::Number,
                }),
                _ => return Err(format!("{} does not have a font weight", self.id)),
            },
            Property::Radius | Property::Width | Property::Height => {
                let value = match (property, self.geometry.as_ref()) {
                    (Property::Radius, Geometry::Circle { radius }) => *radius,
                    (Property::Radius, Geometry::Box { .. } | Geometry::Media { .. } | Geometry::Code { .. }) => self.resolved_corner_radius()?,
                    (Property::Width, Geometry::Media { width, .. }) => *width,
                    (Property::Width, Geometry::Line { width, .. } | Geometry::Polyline { width, .. } | Geometry::Path { width: Some(width), .. }) => *width,
                    (Property::Height, Geometry::Media { height, .. }) => *height,
                    (Property::Width, Geometry::Box { .. } | Geometry::Code { .. }) => self.layout.width.map(|number|number.value).ok_or_else(|| format!("{}.width is automatic; provide an explicit width before reading it",self.id))?,
                    (Property::Height, Geometry::Box { .. } | Geometry::Code { .. }) => self.layout.height.map(|number|number.value).ok_or_else(|| format!("{}.height is automatic; provide an explicit height before reading it",self.id))?,
                    _ => {
                        return Err(format!(
                            "{} does not have a {property:?} geometry property",
                            self.id
                        ));
                    }
                };
                Value::Number(crate::Number {
                    value,
                    unit: crate::Unit::Length,
                })
            }
            Property::Code
            | Property::CodeLanguage
            | Property::CodeTheme
            | Property::CodeSpans
            | Property::CodeLineHeight
            | Property::CodeTabSize
            | Property::CodeLineNumbers
            | Property::CodeScopeIndicators => {
                return Err(format!("{} is not a Code", self.id));
            }
        })
    }
    pub fn set(&mut self, property: Property, value: Value) -> Result<(), String> {
        if matches!(self.geometry.as_ref(), Geometry::Code { .. })
            && crate::code::view::input_type(property).is_some()
        {
            return crate::code::view::set(Arc::make_mut(&mut self.geometry), property, value);
        }
        match property {
            Property::Effects => self.layout.effects = crate::effect::list(&value)?,
            Property::Ripple => {
                if !matches!(self.geometry.as_ref(), Geometry::Box { .. }) {
                    return Err(format!("{} is not a Box", self.id));
                }
                self.layout.ripple = if value == Value::None {
                    None
                } else {
                    Some(Arc::new(crate::ripple::Ripple::from_value(&value)?))
                };
            }
            Property::Material | Property::CornerStyle => {
                if !matches!(self.geometry.as_ref(), Geometry::Box { .. }) {
                    return Err(format!("{} is not a Box", self.id));
                }
                if property == Property::Material {
                    self.layout.material = Some(Arc::new(crate::Material::from_value(&value)?));
                } else {
                    self.layout.corner_style = crate::CornerStyle::parse(value.string()?)?;
                }
            }
            Property::PlotCamera
            | Property::PlotDepth
            | Property::PlotSeries
            | Property::PlotPoints
            | Property::PlotPaint
            | Property::PlotRadius
            | Property::PlotStrokeWidth => {
                math::projection::Plot::set(self, property, value)?;
            }
            Property::Latex => {
                math::latex::content(self)?;
                let Value::Element(content) = value else {
                    return Err("LaTeX animation requires typeset formula content".into());
                };
                if content.layout.latex.is_none() {
                    return Err("LaTeX animation requires typeset formula content".into());
                }
                let children = Arc::make_mut(&mut self.geometry)
                    .children_mut()
                    .expect("LaTeX Box");
                children.set(0, content.as_ref().clone());
            }
            Property::TextCursors => {
                self.layout.text.cursors = crate::text::Cursor::list(&value)?;
                self.layout.text.resolved = None;
            }
            Property::XAlign | Property::YAlign => {
                use crate::NativeEnum;
                let Value::Variant { ty, tag, fields } = value else {
                    return Err("alignment requires Align.Start, Align.Center or Align.End".into());
                };
                if *ty != Align::ty() || !fields.is_empty() {
                    return Err("alignment requires an Align enum value".into());
                }
                let alignment = Align::from_name(&tag)?;
                if property == Property::XAlign {
                    self.layout.x_align = alignment;
                } else {
                    self.layout.y_align = alignment;
                }
            }
            Property::Code
            | Property::CodeLanguage
            | Property::CodeTheme
            | Property::CodeSpans
            | Property::CodeLineHeight
            | Property::CodeTabSize
            | Property::CodeLineNumbers
            | Property::CodeScopeIndicators => {
                return Err(format!("{} is not a Code", self.id));
            }
            Property::WhiteSpace => {
                self.layout.text.white_space =
                    Some(crate::text::WhiteSpace::parse(value.string()?)?);
            }
            Property::OverflowWrap => {
                self.layout.text.overflow_wrap =
                    Some(crate::text::OverflowWrap::parse(value.string()?)?);
            }
            Property::Texture => {
                let asset = match value {
                    Value::Shader(kernel) => crate::media::Asset::from_kernel(kernel),
                    Value::Texture(texture) => {
                        if matches!(self.geometry.as_ref(), Geometry::Media { asset, .. } if matches!(asset.source(), crate::media::Source::Texture(current) if Arc::ptr_eq(current, &texture)))
                        {
                            return Ok(());
                        }
                        crate::media::Asset::from_texture(texture)
                    }
                    _ => {
                        return Err(
                            "Image src requires a Texture or Shader during retained playback"
                                .into(),
                        );
                    }
                };
                self.set_image_asset(Arc::new(asset))?;
            }
            Property::Text => {
                let Value::String(text) = value else {
                    return Err("expected a string".into());
                };
                if text.len() > math::format::MAX_OUTPUT_BYTES {
                    return Err("text content exceeds its byte budget".into());
                }
                if matches!(self.geometry.as_ref(), Geometry::Text { text: current, .. } if current == &text)
                {
                    return Ok(());
                }
                let Geometry::Text {
                    text: current,
                    pending,
                    ..
                } = Arc::make_mut(&mut self.geometry)
                else {
                    return Err(format!("{} does not have text content", self.id));
                };
                *current = text;
                *pending = true;
            }
            Property::Font => {
                let Value::Font(font) = value else {
                    return Err("font requires a Font value".into());
                };
                font.validate()?;
                if matches!(self.geometry.as_ref(), Geometry::Text { font: current, .. } if current == &font)
                {
                    return Ok(());
                }
                let Geometry::Text {
                    font: current,
                    pending,
                    ..
                } = Arc::make_mut(&mut self.geometry)
                else {
                    return Err(format!("{} does not have a font", self.id));
                };
                if current != &font {
                    *current = font;
                    *pending = true;
                }
            }
            Property::FontSize => {
                let number = value.number()?;
                if number.unit != crate::Unit::Length
                    || !math::finite(&number.value)
                    || number.value <= Fraction::from(0)
                {
                    return Err("font size requires a finite positive Length".into());
                }
                if matches!(self.geometry.as_ref(), Geometry::Text { size, .. } if *size == number.value)
                {
                    return Ok(());
                }
                let Geometry::Text { size, pending, .. } = Arc::make_mut(&mut self.geometry) else {
                    return Err(format!("{} does not have a font size", self.id));
                };
                if *size != number.value {
                    *size = number.value;
                    *pending = true;
                }
            }
            Property::FontWeight => {
                let weight = crate::text::parse_font_weight(&value)?;
                if self.layout.text.font_weight() == weight
                    && matches!(self.geometry.as_ref(), Geometry::Text { .. })
                {
                    return Ok(());
                }
                let Geometry::Text { pending, .. } = Arc::make_mut(&mut self.geometry) else {
                    return Err(format!("{} does not have a font weight", self.id));
                };
                self.layout.text.font_weight = Some(weight);
                *pending = true;
            }
            Property::PositionMode => {
                self.layout.position_mode = PositionMode::parse(value.string()?)?
            }
            Property::Overflow | Property::OverflowX | Property::OverflowY => {
                let mode = Overflow::parse(value.string()?)?;
                let x = if property == Property::OverflowY {
                    self.layout.overflow_x
                } else {
                    mode
                };
                let y = if property == Property::OverflowX {
                    self.layout.overflow_y
                } else {
                    mode
                };
                let scroll =
                    self.layout
                        .scroll
                        .filter(|_| x.clips() || y.clips())
                        .map(|mut offset| {
                            for (axis, mode) in [x, y].into_iter().enumerate() {
                                if !mode.clips() {
                                    offset.values[axis] = 0.;
                                }
                            }
                            offset
                        });
                self.layout.configure_overflow(x, y, scroll)?;
                for (axis, mode) in [x, y].into_iter().enumerate() {
                    if !mode.clips() {
                        self.layout.scroll_range[axis] = 0.;
                    }
                }
            }
            Property::Scroll => {
                let offset = value.vec2()?;
                crate::scrolling::validate(self, offset)?;
                self.layout.scroll = Some(offset);
            }
            Property::Position => self.position = value.vec2()?,
            Property::PathStart | Property::PathSegments => {
                let Geometry::Path {
                    start,
                    segments,
                    bounds,
                    closed,
                    ..
                } = Arc::make_mut(&mut self.geometry)
                else {
                    return Err(format!("{} has no path geometry", self.id));
                };
                if property == Property::PathStart {
                    let next = value.vec2()?;
                    if next != *start {
                        *bounds = math::path::bounds(&math::path::build(next, segments, *closed)?);
                        *start = next;
                    }
                } else {
                    let next = math::path::parse(&value)?;
                    if next != **segments {
                        *bounds = math::path::bounds(&math::path::build(*start, &next, *closed)?);
                        *segments = Arc::new(next);
                    }
                }
            }
            Property::Rotation => {
                let number = value.number()?;
                if number.unit != crate::Unit::Angle || !math::finite(&number.value) {
                    return Err("rotation requires a finite Angle".into());
                }
                self.rotation = number.value;
            }
            Property::Scale => {
                let number = value.number()?;
                if number.unit != crate::Unit::Number
                    || !math::finite(&number.value)
                    || number.value < Fraction::from(0)
                {
                    return Err("scale requires a finite nonnegative Number".into());
                }
                self.scale = number.value;
            }
            Property::StretchX => {
                let n = value.number()?;
                if n.unit != crate::Unit::Number
                    || !math::finite(&n.value)
                    || n.value < Fraction::from(0)
                {
                    return Err("horizontal scale must be a finite nonnegative Number".into());
                }
                self.horizontal.scale = n.value;
            }
            Property::Opacity => {
                let number = value.number()?;
                if number.unit != crate::Unit::Number
                    || !math::finite(&number.value)
                    || number.value < Fraction::from(0)
                    || number.value > Fraction::from(1)
                {
                    return Err("opacity requires a finite Number in [0,1]".into());
                }
                self.opacity = number.value;
            }
            Property::Reveal => {
                let number = value.number()?;
                if number.unit != crate::Unit::Number
                    || !math::finite(&number.value)
                    || number.value < Fraction::from(0)
                    || number.value > Fraction::from(1)
                {
                    return Err("reveal progress must be a finite Number in [0,1]".into());
                }
                self.reveal.progress = number.value;
            }
            Property::Fill => {
                self.fill = crate::Paint::from_value(&value)?;
            }
            Property::Radius
                if matches!(
                    self.geometry.as_ref(),
                    Geometry::Box { .. } | Geometry::Media { .. } | Geometry::Code { .. }
                ) =>
            {
                self.set_corner_radius(CornerRadius::from_value(&value)?);
            }
            Property::Radius | Property::Width | Property::Height => {
                let number = value.number()?;
                let radial = matches!(self.geometry.as_ref(), Geometry::Circle { .. });
                let positive = !matches!(self.geometry.as_ref(), Geometry::Box { .. })
                    && (property != Property::Radius || radial);
                let stroke_width = property == Property::Width
                    && matches!(
                        self.geometry.as_ref(),
                        Geometry::Line { .. } | Geometry::Polyline { .. } | Geometry::Path { .. }
                    );
                let relative =
                    matches!(property, Property::Width | Property::Height) && !stroke_width;
                if !(number.unit == crate::Unit::Length
                    || relative && number.unit == crate::Unit::Percent)
                    || !math::finite(&number.value)
                    || number.value < Fraction::from(0)
                    || positive && number.value == Fraction::from(0)
                {
                    let requirement = if positive { "positive" } else { "nonnegative" };
                    return Err(format!(
                        "{property:?} requires a finite {requirement} Length"
                    ));
                }
                if property == Property::Radius && !radial {
                    return Err(format!(
                        "{} does not have a Radius geometry property",
                        self.id
                    ));
                }
                if relative {
                    match property {
                        Property::Width => self.layout.width = Some(number),
                        Property::Height => self.layout.height = Some(number),
                        _ => unreachable!("layout dimension"),
                    }
                    if !matches!(self.geometry.as_ref(), Geometry::Media { .. }) {
                        return Ok(());
                    }
                }
                match (property, Arc::make_mut(&mut self.geometry)) {
                    (Property::Radius, Geometry::Circle { radius }) => *radius = number.value,
                    (
                        Property::Width,
                        Geometry::Media {
                            asset,
                            width,
                            height,
                            ..
                        },
                    ) => {
                        *width = number.value;
                        if self.layout.height.is_none() {
                            *height = math::arithmetic(
                                "*",
                                *width,
                                Fraction::new(u64::from(asset.height), u64::from(asset.width)),
                            )?;
                        }
                    }
                    (
                        Property::Width,
                        Geometry::Line { width, .. } | Geometry::Polyline { width, .. },
                    ) => *width = number.value,
                    (Property::Width, Geometry::Path { width, .. }) => *width = Some(number.value),
                    (
                        Property::Height,
                        Geometry::Media {
                            asset,
                            width,
                            height,
                            ..
                        },
                    ) => {
                        *height = number.value;
                        if self.layout.width.is_none() {
                            *width = math::arithmetic(
                                "*",
                                *height,
                                Fraction::new(u64::from(asset.width), u64::from(asset.height)),
                            )?;
                        }
                    }
                    _ => unreachable!("validated geometry property"),
                }
            }
        }
        Ok(())
    }
    pub fn find(&self, id: &str) -> Option<&Element> {
        if self.id == id {
            return Some(self);
        }
        if let Some(children) = self.geometry.children() {
            children.iter().find_map(|v| v.find(id))
        } else {
            None
        }
    }
    pub fn ids(&self, ids: &mut Vec<String>) {
        ids.push(self.id.clone());
        if let Some(children) = self.geometry.children() {
            for child in children {
                child.ids(ids);
            }
        }
    }
}

impl Animation {
    pub fn logical_size(&self) -> (Fraction, Fraction) {
        Viewport {
            width: self.width,
            height: self.height,
            rate: self.rate,
            dpi: self.dpi,
        }
        .logical_size()
    }
    pub fn sample(&self, time: Fraction) -> Result<Vec<Element>, String> {
        self.sample_with(time, |_, _| Ok(()))
    }

    pub fn sample_background(&self, time: Fraction) -> Result<Color, String> {
        let Some(node) = self.reactive.background else {
            return Ok(self.background.clone());
        };
        let Value::Color(color) = self.reactive.sampler(time)?.value(node)? else {
            return Err("retained background must sample a Color".into());
        };
        Ok(color)
    }

    /// Sample the canonical state once, resolving native descriptors in the same traversal.
    pub fn sample_with(
        &self,
        time: Fraction,
        mut native: impl FnMut(&mut Element, Fraction) -> Result<(), String>,
    ) -> Result<Vec<Element>, String> {
        if !math::finite(&time) || time < Fraction::zero() {
            return Err("sample time must be finite and nonnegative".into());
        }
        let mut sampler = self.reactive.sampler(time)?;
        let mut elements = Vec::new();
        for layer in &self.layers {
            if layer.visible_at(time)? {
                let mut element = layer.element.clone();
                self.sample_in_place(&mut element, time, &mut sampler, &mut native)?;
                elements.push(element);
            }
        }
        Ok(elements)
    }
    pub fn sample_element(&self, element: &Element, time: Fraction) -> Result<Element, String> {
        self.sample_element_with(element, time, |_, _| Ok(()))
    }
    pub fn sample_element_with(
        &self,
        element: &Element,
        time: Fraction,
        mut native: impl FnMut(&mut Element, Fraction) -> Result<(), String>,
    ) -> Result<Element, String> {
        let mut out = element.clone();
        let mut sampler = self.reactive.sampler(time)?;
        self.sample_in_place(&mut out, time, &mut sampler, &mut native)?;
        Ok(out)
    }
    pub fn sample_property(
        &self,
        element: &Element,
        property: Property,
        time: Fraction,
    ) -> Result<Value, String> {
        if let Some(node) = self.reactive.binding(&element.id, property) {
            if property == Property::Position && self.flow_controlled.contains(&element.id) {
                return Err(flow_position_error(&element.id, &self.reactive));
            }
            if self
                .tracks
                .get(&element.id)
                .is_some_and(|tracks| tracks.contains_key(&property))
            {
                return Err(format!(
                    "retained property {}.{property:?} also has a motion writer",
                    element.id
                ));
            }
            return self.reactive.sampler(time)?.value(node);
        }
        if matches!(property, Property::Text | Property::Font)
            && matches!(element.geometry.as_ref(), Geometry::Text { .. })
            && let Some(state) = self.code_views.get(&element.id)
            && let Some(presentation) = state.presentation(time)?
        {
            let snapshot = presentation.current();
            return Ok(match property {
                Property::Text => Value::String(snapshot.document.text.clone()),
                _ => Value::Font(snapshot.options.font.clone()),
            });
        }
        self.tracks
            .get(&element.id)
            .and_then(|properties| properties.get(&property))
            .map(|tracks| Track::at(tracks, time))
            .transpose()?
            .flatten()
            .map_or_else(
                || element.property(property),
                |track| track.sample_visual(property, time),
            )
    }
    pub(crate) fn sample_in_place(
        &self,
        out: &mut Element,
        time: Fraction,
        sampler: &mut crate::reactive::Sampler<'_>,
        native: &mut impl FnMut(&mut Element, Fraction) -> Result<(), String>,
    ) -> Result<(), String> {
        if let Some(state) = self.code_views.get(&out.id)
            && let Some(value) = state.presentation(time)?
        {
            if matches!(out.geometry.as_ref(), Geometry::Text { .. }) {
                let snapshot = value.current();
                out.set(
                    Property::Text,
                    Value::String(snapshot.document.text.clone()),
                )?;
                if self.reactive.binding(&out.id, Property::Font).is_none() {
                    out.set(Property::Font, Value::Font(snapshot.options.font.clone()))?;
                }
                if value.raw_progress > 0.into()
                    && value.raw_progress < 1.into()
                    && let Geometry::Text { edit, pending, .. } = Arc::make_mut(&mut out.geometry)
                {
                    *edit = Some(Arc::new(crate::text::EditFrame {
                        presentation: value,
                        fragments: Vector::new(),
                    }));
                    *pending = true;
                }
            } else if let Geometry::Code {
                presentation,
                pending,
                ..
            } = Arc::make_mut(&mut out.geometry)
            {
                *pending = true;
                *presentation = Some(value);
            }
        }
        use math::projection::Plot;
        if let Some(properties) = self.reactive.properties(&out.id) {
            let mut pending_plot = None;
            for (property, node) in properties {
                if *property == Property::Position && self.flow_controlled.contains(&out.id) {
                    return Err(flow_position_error(&out.id, &self.reactive));
                }
                if self
                    .tracks
                    .get(&out.id)
                    .is_some_and(|tracks| tracks.contains_key(property))
                {
                    return Err(format!(
                        "retained property {}.{property:?} also has a motion writer",
                        out.id
                    ));
                }
                if Plot::property_type(*property).is_some() {
                    let plot = out
                        .layout
                        .plot
                        .as_deref()
                        .ok_or("plot property requires projected geometry")?;
                    pending_plot
                        .get_or_insert_with(|| plot.clone())
                        .apply(*property, sampler.value(*node)?)?;
                } else if *property == Property::Texture
                    && let Some(image) = sampler.shader_image(*node)?
                {
                    out.set_image_asset(image)?;
                } else {
                    out.set(*property, sampler.value(*node)?)?;
                }
            }
            if let Some(plot) = pending_plot {
                Plot::update(out, plot)?;
            }
        }
        if let Some(plot) = out
            .layout
            .plot
            .as_ref()
            .filter(|plot| plot.needs_depth(out))
        {
            Plot::update(out, plot.as_ref().clone())?;
        }
        if let Some(properties) = self.tracks.get(&out.id) {
            for (property, tracks) in properties {
                if let Some(track) = Track::at(tracks, time)? {
                    out.set(*property, track.sample_visual(*property, time)?)?;
                    if let Some(horizontal) = track.horizontal {
                        out.horizontal.origin = horizontal.origin;
                        out.horizontal.offset = horizontal.offset;
                    }
                    if let Some(kind) = track.reveal {
                        out.reveal.kind = kind;
                    }
                }
            }
        }
        if let Some(children) = self.list_views.visual_children(&out.id, time)? {
            let Geometry::Box {
                children: current, ..
            } = Arc::make_mut(&mut out.geometry)
            else {
                return Err("list view requires a Box container".into());
            };
            *current = children;
        }
        native(out, time)?;
        if out
            .geometry
            .children()
            .is_some_and(|children| !children.is_empty())
            && let Some(children) = Arc::make_mut(&mut out.geometry).children_mut()
        {
            for child in children {
                self.sample_in_place(child, time, sampler, native)?;
            }
        }
        Ok(())
    }
    pub fn find(&self, id: &str) -> Option<&Element> {
        let Some(path) = self.element_index.get(id) else {
            return self.list_views.find(id);
        };
        if path.is_empty() {
            return self.list_views.find(id);
        }
        let mut element = &self.layers.get(*path.front()?)?.element;
        for index in path.iter().skip(1) {
            let children = element.geometry.children()?;
            element = children.get(*index)?;
        }
        Some(element)
    }
    pub fn element_count(&self) -> usize {
        self.element_index.len()
    }
    pub fn add(&mut self, element: Element, birth: Fraction) -> Result<(), String> {
        let mut flow = OrdSet::new();
        collect_flow_positions(&element, &self.reactive, &mut flow);
        for id in &flow {
            if self.reactive.binding(id, Property::Position).is_some() {
                return Err(flow_position_error(id, &self.reactive));
            }
        }
        let mut ids = vec![];
        element.ids(&mut ids);
        let mut unique = std::collections::BTreeSet::new();
        for id in ids {
            let owned_here = self.list_views.owner(&id).is_some_and(|cell| {
                self.list_views.view_cell(&element.id) == Some(cell)
                    || self.list_views.views_in(&element, cell)
            });
            if !unique.insert(id.clone())
                || self
                    .element_index
                    .get(&id)
                    .is_some_and(|path| !path.is_empty())
                || self.list_views.find(&id).is_some() && !owned_here
            {
                return Err(format!("duplicate element identity '{id}'"));
            }
        }
        fn index(element: &Element, path: Vec<usize>, map: &mut OrdMap<String, Vector<usize>>) {
            map.insert(element.id.clone(), path.iter().copied().collect());
            if let Some(children) = element.geometry.children() {
                for (i, child) in children.iter().enumerate() {
                    let mut path = path.clone();
                    path.push(i);
                    index(child, path, map);
                }
            }
        }
        index(&element, vec![self.layers.len()], &mut self.element_index);
        self.flow_controlled.extend(flow);
        self.layers.push_back(Layer {
            cycle: None,
            birth,
            element,
        });
        Ok(())
    }
    pub fn schedule(
        &mut self,
        motions: &[Motion],
        start: Fraction,
        duration: Fraction,
        easing: Easing,
    ) -> Result<(), String> {
        self.schedule_in_window(motions, start, duration, easing, Default::default())
    }
    /// All writer validation is shared; a matching cycle permits its own successive actions.
    pub fn schedule_in_window(
        &mut self,
        motions: &[Motion],
        natural_start: Fraction,
        duration: Fraction,
        easing: Easing,
        window: crate::math::temporal::Window,
    ) -> Result<(), String> {
        if !math::finite(&duration) || duration < Fraction::zero() {
            return Err("animation duration must be nonnegative".into());
        }
        crate::math::temporal::writer_end(natural_start, duration)?;
        let Some(interval) = window.interval(natural_start, duration)? else {
            return Ok(());
        };
        let start = interval.start;
        let end = interval.end;
        let cycle = interval.cycle;
        // Validate a small write set before committing; do not clone the whole scene.
        let mut additions: Vec<Element> = vec![];
        let mut writes = vec![];
        let mut targets = std::collections::BTreeSet::new();
        let mut new_ids = std::collections::BTreeSet::new();
        let mut pending_flow = OrdSet::new();
        let mut descendants = std::collections::BTreeSet::new();
        for motion in motions {
            collect_flow_positions(&motion.element, &self.reactive, &mut pending_flow);
            if let Some(children) = motion.element.geometry.children() {
                let mut ids = vec![];
                for child in children {
                    child.ids(&mut ids);
                }
                descendants.extend(ids);
            }
        }
        // Insert only ancestor roots, regardless of argument order. Child writers
        // then resolve against the same pending tree as their parent writers.
        for motion in motions {
            if descendants.contains(&motion.element.id)
                || self.find(&motion.element.id).is_some()
                || additions
                    .iter()
                    .any(|element| element.id == motion.element.id)
            {
                continue;
            }
            let mut ids = vec![];
            motion.element.ids(&mut ids);
            for id in ids {
                if self.find(&id).is_some() || !new_ids.insert(id.clone()) {
                    return Err(format!("duplicate element identity '{id}'"));
                }
            }
            additions.push(motion.element.clone());
        }
        for id in &pending_flow {
            if self.reactive.binding(id, Property::Position).is_some() {
                return Err(flow_position_error(id, &self.reactive));
            }
        }
        for motion in motions {
            if self
                .reactive
                .binding(&motion.element.id, motion.property)
                .is_some()
            {
                return Err(format!(
                    "{}.{:?} is controlled by a retained signal; animate its mutable input instead",
                    motion.element.id, motion.property
                ));
            }
            let flow_controlled = self.flow_controlled.contains(&motion.element.id)
                || pending_flow.contains(&motion.element.id);
            if motion.property == Property::Position && flow_controlled {
                return Err(flow_position_error(&motion.element.id, &self.reactive));
            }
            let centered_growth = motion.property == Property::Scale
                && (motion.to.number()?.value == Fraction::from(0)
                    || motion
                        .from
                        .as_ref()
                        .is_some_and(|v| v.number().is_ok_and(|n| n.value == Fraction::from(0))));
            if centered_growth && flow_controlled {
                return Err(format!(
                    "flow layout controls the size of '{}'; grow or shrink the containing Box instead",
                    motion.element.id
                ));
            }
            let existing = self
                .find(&motion.element.id)
                .or_else(|| additions.iter().find_map(|v| v.find(&motion.element.id)));
            if let Some(existing) = existing {
                if existing != &motion.element {
                    return Err(format!(
                        "element id '{}' is used by different element definitions",
                        motion.element.id
                    ));
                }
            } else {
                return Err(format!(
                    "duplicate or cyclic element identity '{}' in pending visual roots",
                    motion.element.id
                ));
            }
            if self
                .tracks
                .get(&motion.element.id)
                .and_then(|properties| properties.get(&motion.property))
                .and_then(Vector::back)
                .is_some_and(|track| {
                    track.cycle.is_some_and(|previous| {
                        Some(previous) != cycle && previous.until().is_none_or(|end| end > start)
                    })
                })
            {
                return Err(format!(
                    "{}.{:?} has a repeating animation that owns this property until its cropped end; end or crop the repeat first, or use a separate element",
                    motion.element.id, motion.property
                ));
            }
            if !targets.insert((motion.element.id.clone(), motion.property)) {
                return Err(format!(
                    "overlapping writers for {}.{:?}",
                    motion.element.id, motion.property
                ));
            }
            if motion.property == Property::Reveal {
                let related = |other: &Element| {
                    other.id != motion.element.id
                        && (motion.element.find(&other.id).is_some()
                            || other.find(&motion.element.id).is_some())
                };
                let pending = motions
                    .iter()
                    .any(|other| other.property == Property::Reveal && related(&other.element));
                let existing = writer_overlap(
                    self.tracks
                        .iter()
                        .filter(|(id, _)| self.find(id).is_some_and(related))
                        .filter_map(|(_, properties)| properties.get(&Property::Reveal))
                        .flatten(),
                    interval,
                )?;
                if pending || existing {
                    return Err(format!(
                        "overlapping ancestor/descendant reveals for '{}'; reveal the containing group, or animate parent and child in separate plays",
                        motion.element.id
                    ));
                }
                for value in std::iter::once(&motion.to).chain(motion.from.iter()) {
                    let n = value.number()?;
                    if n.unit != crate::Unit::Number
                        || !math::finite(&n.value)
                        || n.value < Fraction::from(0)
                        || n.value > Fraction::from(1)
                    {
                        return Err("reveal endpoints must be finite Numbers in [0,1]".into());
                    }
                }
            }
            if motion.property == Property::StretchX {
                for value in std::iter::once(&motion.to).chain(motion.from.iter()) {
                    let n = value.number()?;
                    if n.unit != crate::Unit::Number
                        || !math::finite(&n.value)
                        || n.value < Fraction::from(0)
                    {
                        return Err(
                            "horizontal scale endpoints must be finite nonnegative Numbers".into(),
                        );
                    }
                }
                if let Some(horizontal) = motion.horizontal
                    && (!matches!(
                        horizontal.origin.unit,
                        crate::Unit::Length | crate::Unit::Percent
                    ) || !math::finite(&horizontal.origin.value)
                        || !math::finite(&horizontal.offset))
                {
                    return Err("horizontal stretch origin requires a finite pt or % value and finite pt offset".into());
                }
            }
            let element = self.find(&motion.element.id).unwrap_or(&motion.element);
            let current = self.sample_property(element, motion.property, natural_start)?;
            if motion.property == Property::Rotation
                && motion.to.number()?.value != Fraction::zero()
                && self
                    .tracks
                    .get(&motion.element.id)
                    .and_then(|properties| properties.get(&Property::Scale))
                    .is_some_and(|tracks| {
                        tracks.iter().any(|track| {
                            track
                                .cycle
                                .is_some_and(|clock| clock.until().is_none_or(|end| end > start))
                                && [&track.from, &track.to].iter().any(|value| {
                                    value.number().is_ok_and(|number| number.value.is_zero())
                                })
                        })
                    })
            {
                return Err("rotation must remain zero until the repeating centered growth ends; crop the repeat first or use scale_to without a zero endpoint".into());
            }
            if motion.property == Property::Rotation
                && motion.to.number()?.value != Fraction::zero()
                && writer_overlap(
                    self.tracks
                        .get(&motion.element.id)
                        .and_then(|properties| properties.get(&Property::Scale))
                        .into_iter()
                        .flatten()
                        .filter(|track| {
                            [&track.from, &track.to].iter().any(|value| {
                                value.number().is_ok_and(|number| number.value.is_zero())
                            })
                        }),
                    interval,
                )?
            {
                return Err("GrowFromCenter/ShrinkToCenter require zero rotation throughout the motion; sequence rotation outside the centered growth interval".into());
            }
            if centered_growth
                && (self
                    .sample_property(element, Property::Rotation, start)?
                    .number()?
                    .value
                    != Fraction::from(0)
                    || motions.iter().any(|other| {
                        other.element.id == motion.element.id
                            && other.property == Property::Rotation
                    })
                    || writer_overlap(
                        self.tracks
                            .get(&motion.element.id)
                            .and_then(|properties| properties.get(&Property::Rotation))
                            .into_iter()
                            .flatten(),
                        interval,
                    )?)
            {
                return Err("GrowFromCenter/ShrinkToCenter require zero rotation throughout the motion; use ScaleTo for rotated geometry, or reset rotation in an earlier animation call".into());
            }
            let (mut from, mut to, curve) = match &motion.to {
                Value::Curve(curve) if motion.property == Property::Position => (
                    curve.at(0.into())?,
                    curve.at(1.into())?,
                    Some(curve.clone()),
                ),
                to => (motion.from.clone().unwrap_or(current), to.clone(), None),
            };
            if motion.property == Property::Position || motion.property == Property::Scroll {
                let mut a = from.vec2()?;
                let mut b = to.vec2()?;
                if !matches!(b.unit, crate::Unit::Length | crate::Unit::Percent) {
                    return Err("position motion requires a List of two pt or % components".into());
                }
                if a.unit != b.unit {
                    if a.values.iter().all(|value| *value == 0.) {
                        a.unit = b.unit;
                    } else if b.values.iter().all(|value| *value == 0.) {
                        b.unit = a.unit;
                    } else {
                        return Err(
                            "position track endpoints must use matching pt or % units".into()
                        );
                    }
                    from = Value::from_vector(a.values.to_vec(), a.unit)?;
                    to = Value::from_vector(b.values.to_vec(), b.unit)?;
                }
            }
            let tracks = self
                .tracks
                .get(&motion.element.id)
                .and_then(|v| v.get(&motion.property));
            if tracks
                .and_then(|values| values.back())
                .is_some_and(|last| last.start > start)
            {
                return Err("compiled property writers must be chronological; compose them inside Animation to order them".into());
            }
            if writer_overlap(
                tracks
                    .and_then(|values| values.back())
                    .filter(|last| last.end != last.start || last.start != start),
                interval,
            )? {
                return Err(format!(
                    "overlapping writers for {}.{:?}",
                    motion.element.id, motion.property
                ));
            }
            let easing = motion.easing.unwrap_or(easing);
            if easing == Easing::Overshoot
                && !matches!(
                    motion.property,
                    Property::Position | Property::Scroll | Property::Opacity | Property::Ripple
                )
            {
                return Err("overshoot easing supports position and opacity motions; use smootherstep for bounded scale, reveal, rotation or color motions".into());
            }
            let mut track = Track {
                curve,
                interpolation: interval.interpolation,
                cycle,
                start,
                end,
                from,
                to,
                easing,
                bounded: matches!(
                    motion.property,
                    Property::Opacity
                        | Property::Scale
                        | Property::StretchX
                        | Property::Reveal
                        | Property::Radius
                        | Property::Width
                        | Property::Height
                        | Property::FontSize
                        | Property::FontWeight
                        | Property::Latex
                        | Property::Fill
                ),
                reveal: motion.reveal,
                horizontal: motion.horizontal,
            };
            if track.curve.is_some() && track.interpolation.is_some() {
                track.from = track.sample_visual(motion.property, start)?;
                track.to = track.sample_visual(motion.property, end)?;
            }
            writes.push((motion.element.id.clone(), motion.property, track));
        }
        for element in additions {
            self.add(element, start)?;
        }
        for (id, property, track) in writes {
            self.tracks
                .entry(id)
                .or_default()
                .entry(property)
                .or_default()
                .push_back(track);
        }
        self.duration = self.duration.max(end);
        Ok(())
    }
    pub fn frame_time(&self, index: u64) -> Result<Fraction, String> {
        use num_traits::CheckedDiv;
        Fraction::from(index)
            .checked_div(&self.rate)
            .ok_or("frame time overflow".into())
    }
}

pub(crate) fn flow_controls_position(
    element: &Element,
    reactive: &crate::reactive::ReactiveGraph,
) -> bool {
    element.layout.position_mode != PositionMode::Absolute
        || reactive
            .binding(&element.id, Property::PositionMode)
            .and_then(|node| reactive.node_type(node))
            .is_some_and(|ty| !crate::Type::StringLiteral("absolute".into()).accepts(ty))
}

pub(crate) fn collect_flow_positions(
    element: &Element,
    reactive: &crate::reactive::ReactiveGraph,
    ids: &mut OrdSet<String>,
) {
    if let Some(children) = element.geometry.children() {
        if element.layout.direction.is_some() {
            ids.extend(
                children
                    .iter()
                    .filter(|child| flow_controls_position(child, reactive))
                    .map(|child| child.id.clone()),
            );
        }
        for child in children {
            collect_flow_positions(child, reactive, ids);
        }
    }
}

fn writer_overlap<'a>(
    tracks: impl IntoIterator<Item = &'a Track>,
    interval: crate::math::temporal::Interval,
) -> Result<bool, String> {
    for track in tracks {
        if (crate::math::temporal::Interval {
            start: track.start,
            end: track.end,
            cycle: track.cycle,
            interpolation: track.interpolation,
        })
        .overlaps(interval)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

impl Track {
    /// One conservative comparison serves reactive cell writers and element tracks.
    pub fn changed_from(&self, next: &Self) -> Option<Fraction> {
        if self == next {
            return None;
        }
        let fallback = self.start.min(next.start);
        if self.start == next.start
            && self.end == next.end
            && self.interpolation == next.interpolation
            && self.cycle == next.cycle
            && self.easing == next.easing
            && self.bounded == next.bounded
            && self.reveal == next.reveal
            && self.horizontal == next.horizontal
            && let Some((a, b)) = self.curve.as_ref().zip(next.curve.as_ref())
        {
            let progress = a.changed_progress(b)?;
            let (start, end) = self.interpolation.unwrap_or((self.start, self.end));
            let time = math::lerp(start, end, progress)
                .unwrap_or(fallback)
                .max(self.start);
            return (time <= self.end).then_some(self.cycle.map_or(time, |cycle| cycle.start()));
        }
        Some(fallback)
    }
    pub fn is_changing(&self) -> bool {
        self.from != self.to
            || self
                .curve
                .as_ref()
                .is_some_and(|curve| !curve.is_constant())
    }
    pub fn at(tracks: &Vector<Self>, time: Fraction) -> Result<Option<&Self>, String> {
        let search = |time| {
            tracks
                .binary_search_by(|track| {
                    if track.start <= time {
                        std::cmp::Ordering::Less
                    } else {
                        std::cmp::Ordering::Greater
                    }
                })
                .unwrap_err()
        };
        let Some(candidate) = search(time).checked_sub(1).map(|index| &tracks[index]) else {
            return Ok(None);
        };
        if let Some(cycle) = candidate.cycle {
            let count = search(cycle.time(time)?);
            return Ok(count.checked_sub(1).map(|index| &tracks[index]));
        }
        Ok(Some(candidate))
    }
    pub fn progress(&self, time: Fraction) -> Result<Fraction, String> {
        ika::animation::Timing {
            start: self.start,
            end: self.end,
            interpolation: self.interpolation,
            cycle: self.cycle,
        }
        .progress(time)
    }
    pub fn sample(&self, time: Fraction) -> Result<Value, String> {
        if matches!(&self.from, Value::Number(value) if value.unit == crate::Unit::Number) {
            self.sample_with(time, math::signal_lerp)
        } else {
            self.sample_with(time, math::lerp)
        }
    }

    fn sample_visual(&self, property: Property, time: Fraction) -> Result<Value, String> {
        if property == Property::Ripple {
            return crate::ripple::sample(self, time);
        }
        self.sample_with(time, math::visual_lerp)
    }

    fn sample_with(
        &self,
        time: Fraction,
        lerp: fn(Fraction, Fraction, Fraction) -> Result<Fraction, String>,
    ) -> Result<Value, String> {
        let p = self.progress(time)?;
        if let Some(curve) = &self.curve {
            let p = if curve.duration().is_some() {
                p
            } else {
                math::eased_progress(self.easing, p)?.1
            };
            return curve.at(p);
        }
        if p >= Fraction::from(1) {
            return Ok(self.to.clone());
        }
        let one = Fraction::from(1);
        let p = self.easing.apply(p)?;
        let bounded_progress = p.max(Fraction::zero()).min(one);
        let scalar_progress = if self.bounded || self.easing == Easing::Overshoot {
            bounded_progress
        } else {
            p
        };
        let use_visual_lerp = matches!(
            self.easing,
            Easing::Overshoot | Easing::Spring | Easing::SpringBouncy | Easing::Interpolation(_)
        );
        let numeric_lerp = |from, to, progress| {
            if use_visual_lerp {
                math::visual_lerp(from, to, progress)
            } else {
                lerp(from, to, progress)
            }
        };
        match (&self.from, &self.to) {
            (Value::Element(from), Value::Element(to))
                if from.layout.latex.is_some() && to.layout.latex.is_some() =>
            {
                math::latex::transition(from, to, bounded_progress).map(Value::Element)
            }
            (Value::Number(a), Value::Number(b)) if a.unit == b.unit => {
                Ok(Value::Number(crate::Number {
                    value: numeric_lerp(a.value, b.value, scalar_progress)?,
                    unit: a.unit,
                }))
            }
            (Value::Fraction(a), Value::Fraction(b)) => {
                Ok(Value::Fraction(numeric_lerp(*a, *b, scalar_progress)?))
            }
            (Value::List(a), Value::List(b))
                if a.len() == b.len()
                    && math::operations::scalar_unit(&a.element_type).is_some()
                    && math::operations::scalar_unit(&a.element_type)
                        == math::operations::scalar_unit(&b.element_type) =>
            {
                let fraction = a.element_type.as_ref() == &crate::Type::Fraction
                    && b.element_type.as_ref() == &crate::Type::Fraction;
                let inner = if fraction {
                    crate::Type::Fraction
                } else {
                    crate::Type::Numeric(
                        math::operations::scalar_unit(&a.element_type)
                            .expect("checked numeric List"),
                    )
                };
                let mut values = a.values.clone();
                for (index, (from, to)) in a.values.iter().zip(&b.values).enumerate() {
                    let from = from.number()?;
                    let to = to.number()?;
                    let value = numeric_lerp(from.value, to.value, p)?;
                    let changed = if fraction {
                        Value::Fraction(value)
                    } else {
                        Value::Number(crate::Number {
                            value,
                            unit: from.unit,
                        })
                    };
                    if changed != a[index] {
                        values.set(index, changed);
                    }
                }
                let inner = if inner == *a.element_type {
                    a.element_type.clone()
                } else {
                    std::sync::Arc::new(inner)
                };
                Ok(Value::List(crate::List::from_values(inner, values)))
            }
            (Value::List(a), Value::List(b))
                if a.element_type.accepts(&b.element_type)
                    || b.element_type.accepts(&a.element_type) =>
            {
                // Variable-length data channels commit atomically at their endpoint.
                // Equal-length numeric lists were interpolated by the branch above.
                Ok(self.from.clone())
            }
            (Value::Color(a), Value::Color(b)) => Ok(Value::Color(math::paint::color_lerp(
                a,
                b,
                bounded_progress,
            )?)),
            (from, to) if from.ty().accepts(&to.ty()) || to.ty().accepts(&from.ty()) => {
                Ok(from.clone())
            }
            _ => Err("incompatible track endpoints".into()),
        }
    }
}
