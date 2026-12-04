//! Animated geometry shared by native canvas and WebGPU loading indicators.

use lyon_path::{
    Path, Winding,
    geom::Arc,
    math::{Angle, point, vector},
};
use lyon_tessellation::{LineCap, StrokeOptions};
use std::time::Duration;

use super::{Mesh, Rect, rect, tessellate_path};

const MAX_RADIUS: f32 = 32.0;

#[derive(Clone, Copy, Debug)]
pub struct LoadingCircle {
    pub center: [f32; 2],
    pub path_radius: f32,
    pub stroke_width: f32,
    pub start_angle: f32,
    pub sweep_angle: f32,
}

impl LoadingCircle {
    pub const TRACK_OPACITY: f32 = 0.15;

    /// Sample the rounded track and clockwise sweep, with angles in radians.
    pub fn sample(bounds: Rect, elapsed: Duration) -> Option<Self> {
        let diameter = bounds.width().min(bounds.height());
        let center = bounds.center();
        if !diameter.is_finite() || !center.is_finite() {
            return None;
        }
        let radius = (diameter * 0.5).floor().min(MAX_RADIUS);
        if radius <= 0.0 {
            return None;
        }
        let stroke_width = radius / 4.0;
        let [start_angle, sweep_angle] = math::angles(elapsed);
        Some(Self {
            center: [center.x.round(), center.y.round()],
            path_radius: radius - stroke_width * 0.5,
            stroke_width,
            start_angle,
            sweep_angle,
        })
    }

    pub fn bounds(&self) -> Rect {
        let [x, y] = self.center;
        let radius = self.path_radius + self.stroke_width * 0.5;
        rect([x - radius, y - radius, x + radius, y + radius])
    }

    /// The track and sweep centerlines in painting order.
    pub fn paths(&self) -> [Path; 2] {
        let [x, y] = self.center;
        let center = point(x, y);
        let mut track = Path::builder();
        track.add_circle(center, self.path_radius, Winding::Positive);
        let arc = Arc {
            center,
            radii: vector(self.path_radius, self.path_radius),
            start_angle: Angle::radians(self.start_angle),
            sweep_angle: Angle::radians(self.sweep_angle),
            x_rotation: Angle::radians(0.0),
        };
        let mut sweep = Path::builder();
        sweep.begin(arc.from());
        arc.for_each_quadratic_bezier(&mut |segment| {
            sweep.quadratic_bezier_to(segment.ctrl, segment.to);
        });
        sweep.end(false);

        [track.build(), sweep.build()]
    }

    /// Tessellate the track first and the rounded sweep second.
    pub fn meshes(&self, work: &mut usize) -> Result<[Mesh; 2], String> {
        let [track, sweep] = self.paths();
        let stroke = StrokeOptions::default()
            .with_line_width(self.stroke_width)
            .with_line_cap(LineCap::Round);
        let mut mesh =
            |path: Path| tessellate_path(&path, Some(stroke), super::FillRule::NonZero, 0.25, work);
        Ok([mesh(track)?, mesh(sweep)?])
    }
}

mod math {
    use panko_interpolation::ease_in_out_sine;
    use std::{
        f32::consts::{PI, TAU},
        time::Duration,
    };

    const SPIN_DURATION: Duration = Duration::from_millis(1_200);
    const SPIN_CYCLES: u32 = 53;
    const START_ANGLE: f32 = PI * 0.35;
    const MIN_ARC_LENGTH: f32 = PI * 0.015;
    const MAX_ARC_LENGTH: f32 = PI * 0.9;
    const ARC_RANGE: f32 = MAX_ARC_LENGTH - MIN_ARC_LENGTH;
    const IDLE_DISTANCE: f32 = PI * 0.9;
    const OVERLAP_DISTANCE: f32 = PI * 0.7;
    const EXTEND_DISTANCE: f32 = PI * 1.1;
    const CONTRACT_DISTANCE: f32 = PI * 1.35;
    const ARC_CYCLE: f32 = IDLE_DISTANCE + EXTEND_DISTANCE + CONTRACT_DISTANCE - OVERLAP_DISTANCE;

    pub(super) fn angles(elapsed: Duration) -> [f32; 2] {
        let spin = SPIN_DURATION.as_nanos();
        let elapsed_nanos = elapsed.as_nanos() % (spin * u128::from(SPIN_CYCLES));
        let rotation = elapsed_nanos as f32 / spin as f32 * TAU;
        let phase = rotation.rem_euclid(ARC_CYCLE);
        let travel = phase * MAX_ARC_LENGTH / ARC_CYCLE;
        let extend = ease_in_out_sine(phase / EXTEND_DISTANCE);
        let contract = if phase < EXTEND_DISTANCE - OVERLAP_DISTANCE {
            0.0
        } else if phase > ARC_CYCLE - IDLE_DISTANCE {
            1.0
        } else {
            ease_in_out_sine((phase - EXTEND_DISTANCE + OVERLAP_DISTANCE) / CONTRACT_DISTANCE)
        };
        let leading = rotation + (MIN_ARC_LENGTH + ARC_RANGE * extend - travel) + START_ANGLE;
        let trailing = rotation + (ARC_RANGE * contract - travel) + START_ANGLE;
        [trailing, (leading - trailing).rem_euclid(TAU)]
    }
}
