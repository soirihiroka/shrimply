//! Adapt sampled Ebi scene nodes to Ika's retained layout engine.

use crate::{
    Align, Animation, Direction, Element, Fraction, Geometry, Number, PositionMode, Unit, Vec2,
    list_views::{self, ListViews, Selection},
    math::to_f64,
    timeline_diff,
};
use ika::layout::{
    flow,
    tree::{self, Node},
};
use std::sync::Arc;

impl Animation {
    pub fn layout(
        &self,
        time: Fraction,
        width: Fraction,
        height: Fraction,
    ) -> Result<Vec<Element>, String> {
        self.layout_with(time, width, height, |_, _| Ok(()))
    }

    /// Resolve host-native content after sampling, before its bounds enter flow layout.
    pub fn layout_with(
        &self,
        time: Fraction,
        width: Fraction,
        height: Fraction,
        native: impl FnMut(&mut Element, Fraction) -> Result<(), String>,
    ) -> Result<Vec<Element>, String> {
        self.layout_with_reuse(time, width, height, native, |_, _| None)
    }

    /// Reuse already-resolved mounted roots whose time, viewport and native-content
    /// dependencies the caller has proved equivalent. Misses share one sampler and
    /// the same native measurement/layout path as an ordinary whole-scene sample.
    pub fn layout_with_reuse(
        &self,
        time: Fraction,
        width: Fraction,
        height: Fraction,
        native: impl FnMut(&mut Element, Fraction) -> Result<(), String>,
        reuse: impl FnMut(usize, &crate::Layer) -> Option<Element>,
    ) -> Result<Vec<Element>, String> {
        self.layout_for_render(time, [width, height], false, native, reuse)
    }

    /// Direct shader sources can stay on the GPU when the caller will draw them.
    pub fn layout_for_render(
        &self,
        time: Fraction,
        [width, height]: [Fraction; 2],
        use_shader_images: bool,
        mut native: impl FnMut(&mut Element, Fraction) -> Result<(), String>,
        mut reuse: impl FnMut(usize, &crate::Layer) -> Option<Element>,
    ) -> Result<Vec<Element>, String> {
        timeline_diff::check_sample_time(time, "sample time")?;
        if width <= 0.into() || height <= 0.into() {
            return Err("viewport dimensions must be positive".into());
        }
        let size = [to_f64(width)?, to_f64(height)?];
        let mut sampler = None;
        let mut elements = Vec::new();
        for (index, layer) in self.layers.iter().enumerate() {
            if !layer.visible_at(time)? {
                continue;
            }
            if let Some(el) = reuse(index, layer) {
                elements.push(el);
                continue;
            }
            let frame_sampler = match &mut sampler {
                Some(s) => s,
                None => {
                    let mut s = self.reactive.sampler(time)?;
                    s.use_shader_images = use_shader_images;
                    sampler.insert(s)
                }
            };
            let mut element = layer.element.clone();
            self.sample_in_place(&mut element, time, frame_sampler, &mut |_, _| Ok(()), false)?;
            self.resolve_element_with(&mut element, size, time, &mut native)?;
            elements.push(element);
        }
        Ok(elements)
    }

    pub fn resolve_element_with(
        &self,
        element: &mut Element,
        size: [f64; 2],
        time: Fraction,
        mut native: impl FnMut(&mut Element, Fraction) -> Result<(), String>,
    ) -> Result<(), String> {
        tree::resolve(
            element,
            size,
            &mut EbiLayout {
                lists: Some(&self.list_views),
                native: &mut native,
                time,
            },
        )
    }
}

pub fn resolve(element: &mut Element, parent_width: f64, parent_height: f64) -> Result<(), String> {
    resolve_with(element, [parent_width, parent_height], |_, _| Ok(()))
}

pub fn resolve_with(
    element: &mut Element,
    size: [f64; 2],
    mut native: impl FnMut(&mut Element, Fraction) -> Result<(), String>,
) -> Result<(), String> {
    tree::resolve(
        element,
        size,
        &mut EbiLayout {
            lists: None,
            native: &mut native,
            time: 0.into(),
        },
    )
}

pub fn extent(element: &Element) -> Result<(f64, f64), String> {
    let [w, h] = tree::extent(element, false)?;
    Ok((w, h))
}

type MeasureNative<'a> = dyn FnMut(&mut Element, Fraction) -> Result<(), String> + 'a;

struct EbiLayout<'a> {
    lists: Option<&'a ListViews>,
    native: &'a mut MeasureNative<'a>,
    time: Fraction,
}

impl EbiLayout<'_> {
    fn selection(&self, id: &str) -> Result<Option<Selection<'_>>, String> {
        self.lists
            .map(|l| l.selection(id, self.time))
            .transpose()
            .map(|s| s.flatten().filter(|s| s.active))
    }
}

impl tree::Host<Element> for EbiLayout<'_> {
    fn measure(&mut self, node: &mut Element) -> Result<(), String> {
        (self.native)(node, self.time)
    }
    fn destination_len(&self, id: &str) -> Result<Option<usize>, String> {
        Ok(self.selection(id)?.map(|s| s.to.len()))
    }
    fn list_transition(
        &self,
        id: &str,
    ) -> Result<Option<tree::ListTransition<'_, Element>>, String> {
        self.selection(id)?
            .map(|s| {
                Ok(tree::ListTransition {
                    from: list_views::elements(s.from)?.collect(),
                    to: list_views::elements(s.to)?.collect(),
                    progress: s.progress,
                    appearance: s.appearance,
                })
            })
            .transpose()
    }
}

impl tree::Dimension for Number {
    fn points(value: Fraction) -> Self {
        Self {
            value,
            unit: Unit::Length,
        }
    }
    fn value(self) -> Fraction {
        self.value
    }
    fn is_points(self) -> bool {
        self.unit == Unit::Length
    }
    fn is_percentage(self) -> bool {
        self.unit == Unit::Percent
    }
}

impl From<Align> for flow::Align {
    fn from(align: Align) -> Self {
        match align {
            Align::Start => Self::Start,
            Align::Center => Self::Center,
            Align::End => Self::End,
        }
    }
}

impl Node for Element {
    type Dimension = Number;
    type Text = (
        Option<crate::text::WhiteSpace>,
        Option<crate::text::OverflowWrap>,
    );

    fn id(&self) -> &str {
        &self.id
    }
    fn kind(&self) -> tree::Kind {
        match self.geometry.as_ref() {
            Geometry::Box { .. } => tree::Kind::Box,
            Geometry::Code { .. } => tree::Kind::Code,
            Geometry::Text { .. } => tree::Kind::Text,
            Geometry::Media { .. } => tree::Kind::Media,
            Geometry::Circle { .. } => tree::Kind::Circle,
            _ => tree::Kind::Other,
        }
    }
    fn size(&self) -> [Option<Number>; 2] {
        [self.layout.width, self.layout.height]
    }
    fn set_size(&mut self, [w, h]: [Option<Number>; 2]) {
        self.layout.width = w;
        self.layout.height = h;
    }
    fn child_count(&self) -> Option<usize> {
        self.geometry.children().map(|c| c.len())
    }
    fn children(&self) -> impl Iterator<Item = &Self> {
        self.geometry.children().into_iter().flat_map(|c| c.iter())
    }
    fn children_mut(&mut self) -> impl Iterator<Item = &mut Self> {
        // Keep empty and leaf geometry shared across sampled frames.
        let children = if self.child_count().is_some_and(|n| n > 0) {
            Arc::make_mut(&mut self.geometry).children_mut()
        } else {
            None
        };
        children.into_iter().flat_map(|c| c.iter_mut())
    }
    fn box_style(&self) -> tree::BoxStyle {
        tree::BoxStyle {
            gap: self.layout.gap,
            padding: self.layout.padding,
            direction: self.layout.direction.map(|d| match d {
                Direction::Row => flow::Direction::Row,
                Direction::Column => flow::Direction::Column,
            }),
            justify: self.layout.justify.into(),
            align: self.layout.align.into(),
            wrap: self.layout.wrap,
            flex: self.layout.flex,
        }
    }
    fn child_style(&self) -> tree::ChildStyle<Number> {
        tree::ChildStyle {
            absolute: self.layout.position_mode == PositionMode::Absolute,
            grow: self.layout.flex_grow,
            shrink: self.layout.flex_shrink,
            basis: self.layout.flex_basis,
        }
    }
    fn anchor(&self) -> tree::Anchor<Number> {
        tree::Anchor {
            alignment: [self.layout.x_align.into(), self.layout.y_align.into()],
            offset: self.layout.position_offset,
            projected: self.layout.projected_anchor,
            horizontal_origin: self.horizontal.origin,
            horizontal_offset: self.horizontal.offset,
        }
    }
    fn set_horizontal_origin(&mut self, origin: Fraction) {
        self.horizontal.origin = Number {
            value: origin,
            unit: Unit::Length,
        };
        self.horizontal.offset = 0.into();
    }
    fn position(&mut self) -> (&mut [f64; 2], bool) {
        (
            &mut self.position.values,
            self.position.unit == Unit::Percent,
        )
    }
    fn place(&mut self, position: [f64; 2], in_flow: bool) {
        self.position = Vec2::length(position[0], position[1]);
        if in_flow {
            self.layout.x_align = Align::Start;
            self.layout.y_align = Align::Start;
        }
    }
    fn text(&self) -> Self::Text {
        (self.layout.text.white_space, self.layout.text.overflow_wrap)
    }
    fn inherit_text(&mut self, (ws, ow): Self::Text) {
        self.layout.text.white_space = self.layout.text.white_space.or(ws);
        self.layout.text.overflow_wrap = self.layout.text.overflow_wrap.or(ow);
    }
    fn constrain_text(&mut self, width: Fraction) {
        self.layout.text.width = Some(width);
    }
    fn media_size(&self) -> Option<[Fraction; 2]> {
        match self.geometry.as_ref() {
            Geometry::Media { width, height, .. } => Some([*width, *height]),
            _ => None,
        }
    }
    fn resize_media(&mut self) -> Result<(), String> {
        let Geometry::Media {
            asset,
            width,
            height,
            ..
        } = self.geometry.as_ref()
        else {
            return Ok(());
        };
        let mut next = [
            self.layout.width.map_or(*width, |w| w.value),
            self.layout.height.map_or(*height, |h| h.value),
        ];
        if !matches!(asset.source(), crate::media::Source::Kernel(_)) {
            let aspect = [asset.width, asset.height];
            next = match (self.layout.width, self.layout.height) {
                (Some(_), None) => crate::math::media::aspect_size(aspect, 0, next[0])?,
                (None, Some(_)) => crate::math::media::aspect_size(aspect, 1, next[1])?,
                _ => next,
            };
        }
        if next != [*width, *height] {
            let Geometry::Media { width, height, .. } = Arc::make_mut(&mut self.geometry) else {
                unreachable!()
            };
            [*width, *height] = next;
        }
        Ok(())
    }
    fn scale(&self) -> Fraction {
        self.scale
    }
    fn rotation(&self) -> Fraction {
        self.rotation
    }
    fn stroke_width(&self) -> Option<Fraction> {
        self.stroke.as_ref().map(|s| s.width)
    }
    fn appearance(&mut self) -> (&mut Fraction, &mut Fraction) {
        (&mut self.opacity, &mut self.scale)
    }
    fn bounds_at_origin(
        &self,
        rotation: Fraction,
        scale: f64,
    ) -> Result<([f64; 2], [f64; 2]), String> {
        let b = crate::verify::bounds_at(self, Vec2::zero(Unit::Length), rotation, scale)?;
        Ok((b.min.values, b.max.values))
    }
    fn finish_children(&mut self) -> Result<(), String> {
        if let Some(placement) = self.layout.placement.as_deref() {
            placement.apply(self)?;
        }
        Ok(())
    }
    fn positioned_bounds(&self) -> Result<([f64; 2], [f64; 2]), String> {
        let b = crate::verify::bounds(self)?;
        Ok((b.min.values, b.max.values))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Layout;

    #[test]
    fn absolute_geometry_and_flex_factors_reuse_the_same_flow_plan() {
        let mut children: imbl::Vector<_> = [Element {
            id: "overlay".into(),
            geometry: Arc::new(crate::Geometry::Circle { radius: 10.into() }),
            position: crate::Vec2::zero(crate::Unit::Length),
            rotation: 0.into(),
            scale: 1.into(),
            opacity: 1.into(),
            fill: crate::Color::parse("blue3").unwrap().into(),
            stroke: None,
            reveal: Default::default(),
            horizontal: Default::default(),
            layout: Layout {
                position_mode: crate::PositionMode::Absolute,
                ..Default::default()
            },
        }]
        .into_iter()
        .collect();
        let style = Layout {
            flex: true,
            direction: Some(Direction::Column),
            ..Default::default()
        };
        let width = tree::Constraints {
            width: 100.,
            height: None,
            fit_width: false,
        };
        let style = Element {
            layout: style,
            ..children[0].clone()
        }
        .box_style();
        let positions = |children: &imbl::Vector<Element>| {
            tree::flow_positions(children.iter(), style, width, None).unwrap()
        };
        let first = positions(&children);
        let overlay = children.front_mut().unwrap();
        overlay.geometry = Arc::new(crate::Geometry::Circle { radius: 20.into() });
        overlay.layout.flex_grow = 2.into();
        overlay.layout.flex_shrink = 3.into();
        overlay.layout.flex_basis = Some(crate::Number {
            value: 80.into(),
            unit: crate::Unit::Length,
        });
        let resized = positions(&children);
        assert!(Arc::ptr_eq(&first, &resized));
        children.front_mut().unwrap().layout.position_mode = crate::PositionMode::Relative;
        let flowed = positions(&children);
        assert!(!Arc::ptr_eq(&first, &flowed));
        assert_eq!(first.size[1], 0.);
        assert!(flowed.size[1] > 0.);
    }
}
