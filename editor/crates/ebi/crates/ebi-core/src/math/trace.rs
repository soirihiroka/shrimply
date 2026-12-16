//! A finite, seekable history of an element's position in parent coordinates.
use super::{arithmetic, chart::plot::MAX_POINTS, lerp};
use crate::{
    Align, Animation, Element, Fraction, Geometry, Layer, Property, Unit, args::Args,
    reactive::Sampler,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trace {
    pub(crate) target: Box<str>,
    pub(crate) window: Fraction,
    samples: usize,
}

impl Trace {
    pub fn read(args: Args<'_>) -> Result<Self, String> {
        let target = args.element("target")?;
        let window = args.opt_number("window")?.map_or(1.into(), |n| n.value);
        super::temporal::viewport(window)?;
        if window == 0.into() {
            return Err("TracedPath window must be positive".into());
        }
        Ok(Self {
            target: target.id.as_str().into(),
            window,
            samples: args.usize_in("samples", 2, super::path::MAX_SEGMENTS, 64)?,
        })
    }

    fn layer<'a>(animation: &'a Animation, id: &str) -> Result<&'a Layer, String> {
        animation
            .element_index
            .get(id)
            .and_then(|p| p.front())
            .and_then(|i| animation.layers.get(*i))
            .ok_or_else(|| format!("TracedPath requires a mounted, fixed element '{id}'"))
    }

    pub(crate) fn sample(
        &self,
        animation: &Animation,
        out: &mut Element,
        time: Fraction,
        frame: &mut Sampler<'_>,
    ) -> Result<(), String> {
        if !(2..=super::path::MAX_SEGMENTS).contains(&self.samples) {
            return Err("TracedPath has an invalid sample count".into());
        }
        let target = animation
            .find(&self.target)
            .ok_or("TracedPath target is not mounted")?;
        let layer = Self::layer(animation, &self.target)?;
        let own = Self::layer(animation, &out.id)?;
        let mut start = arithmetic("-", time, self.window.min(time))?;
        for source in [layer, own] {
            start = start.max(source.birth);
            // A delayed mount disappears on each wrap. Do not join different appearances.
            if let Some(cycle) = source.cycle.filter(|c| source.birth > c.start()) {
                let phase = cycle.time(time)?;
                if phase < source.birth {
                    out.opacity = 0.into();
                    return Ok(());
                }
                let clock = cycle.until().map_or(time, |until| time.min(until));
                start = start.max(arithmetic(
                    "-",
                    clock,
                    arithmetic("-", phase, source.birth)?,
                )?);
            }
        }
        if start >= time {
            out.opacity = 0.into();
            return Ok(());
        }

        let binding = animation.reactive.binding(&target.id, Property::Position);
        let mut points = Vec::with_capacity(self.samples);
        let end = self.samples as u64 - 1;
        for i in 0..=end {
            let t = lerp(start, time, Fraction::new(i, end))?;
            let position = if let Some(node) = binding {
                frame.historical_value(node, t)?
            } else {
                animation.sample_property(target, Property::Position, t)?
            }
            .vec2()?;
            if position.unit != Unit::Length {
                return Err("TracedPath requires positions in pt throughout the animation".into());
            }
            if points.last() != Some(&position) {
                points.push(position);
            }
        }
        if points.len() < 2 {
            out.opacity = 0.into();
        }
        let Geometry::Polyline {
            points: current, ..
        } = Arc::make_mut(&mut out.geometry)
        else {
            return Err("TracedPath requires polyline geometry".into());
        };
        *current = Arc::new(points);
        Ok(())
    }
}

impl Animation {
    /// Check references after all layers have been mounted, including targets drawn over a trace.
    pub fn validate_traces(&self) -> Result<(), String> {
        fn check(
            animation: &Animation,
            element: &Element,
            remaining: &mut usize,
        ) -> Result<(), String> {
            if let Some(trace) = &element.layout.trace {
                *remaining = remaining
                    .checked_sub(trace.samples)
                    .ok_or("TracedPath sample budget exceeded; reduce samples")?;
                let target = animation
                    .find(&trace.target)
                    .ok_or("TracedPath target must also appear in the scene")?;
                let path = |id: &str| {
                    animation
                        .element_index
                        .get(id)
                        .ok_or("TracedPath requires fixed siblings outside live lists")
                };
                let (a, b) = (path(&element.id)?, path(&target.id)?);
                let parent = a.len().saturating_sub(1);
                if a.len() != b.len()
                    || !a.iter().take(parent).eq(b.iter().take(parent))
                    || animation.flow_controlled.contains(&element.id)
                    || animation.flow_controlled.contains(&target.id)
                    || target.layout.trace.is_some()
                {
                    return Err(
                        "TracedPath and target must be fixed siblings outside layout flow".into(),
                    );
                }
                if target.position.unit != Unit::Length
                    || target.layout.placement.is_some()
                    || target.layout.position_offset != [0.; 2]
                    || target.layout.x_align != Align::Center
                    || target.layout.y_align != Align::Center
                    || [Property::XAlign, Property::YAlign].iter().any(|&p| {
                        animation.reactive.binding(&target.id, p).is_some()
                            || animation
                                .tracks
                                .get(&target.id)
                                .is_some_and(|t| t.contains_key(&p))
                    })
                {
                    return Err(
                        "TracedPath target requires fixed center alignment and a position in pt"
                            .into(),
                    );
                }
            }
            if let Some(children) = element.geometry.children() {
                for child in children {
                    check(animation, child, remaining)?;
                }
            }
            Ok(())
        }
        if self.list_views.elements().any(|e| e.layout.trace.is_some()) {
            return Err("TracedPath cannot be mounted in a live list".into());
        }
        let mut remaining = MAX_POINTS;
        for layer in &self.layers {
            check(self, &layer.element, &mut remaining)?;
        }
        Ok(())
    }
}
