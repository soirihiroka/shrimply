use crate::{clip_bounds, mask_alpha, text};
use ika::{
    draw::{self, FillRule, LineCap, Path, Point, StrokeOptions},
    gpu::{
        canvas::{Bitmap, Canvas, GlyphBlend, GlyphMask},
        scene::{Brush, Spread},
    },
};
use libsai::{
    LineworkStroke, TextLayerData, VectorChunkData,
    pixel::{PixelBounds, bgra14_premul_to_rgba8_straight},
};
use panko::{Affine2, Color, Vec2};

pub struct Artwork {
    pub(crate) drawing: Drawing,
    pub(crate) floating: Option<libsai::TileGrid>,
    pub(crate) mask: Option<Box<libsai::LayerMask>>,
}

pub(crate) struct Drawing {
    marks: Vec<Mark>,
    text: Option<TextLayerData>,
}

enum Mark {
    Fill(Path, Color),
    Stroke(Path, Brush, StrokeOptions, f32),
    Dot(Vec2, f32, Color, f32),
}

impl Artwork {
    pub fn font_epoch(&self) -> Option<ika::fonts::FontEpoch> {
        self.drawing
            .text
            .as_ref()
            .map(|_| ika::fonts::portable::epoch())
    }

    pub fn draw(&self, canvas: &Canvas) -> Result<(), String> {
        let [width, height] = canvas.size();
        let paint = || {
            for mark in &self.drawing.marks {
                match mark {
                    Mark::Fill(path, color) => canvas.fill(path, *color, FillRule::EvenOdd),
                    Mark::Stroke(path, ink, options, sigma) => {
                        canvas.blur(*sigma, || canvas.stroke_brush(path, ink.clone(), *options))
                    }
                    Mark::Dot(pos, radius, color, sigma) => {
                        canvas.blur(*sigma, || canvas.circle(*pos, *radius, *color))
                    }
                }
            }
            if let Some(t) = &self.drawing.text {
                text::draw(canvas, t)?;
            }
            if let Some(grid) = &self.floating {
                let b = clip_bounds(grid.pixel_bounds(), width, height);
                if b.width > 0 && b.height > 0 {
                    let pixels = grid.render_region(b, bgra14_premul_to_rgba8_straight);
                    let image = Bitmap::new([b.width, b.height], pixels.data)?;
                    let (x, y) = (b.x as f32, b.y as f32);
                    canvas.image(
                        draw::rect([x, y, x + b.width as f32, y + b.height as f32]),
                        &image,
                        1.,
                    );
                }
            }
            Ok(())
        };
        let Some(mask) = &self.mask else {
            return paint();
        };
        let alpha = mask_alpha(
            mask,
            PixelBounds {
                x: 0,
                y: 0,
                width,
                height,
            },
        );
        let coverage = GlyphMask::new([width, height], alpha)?;
        canvas.mask(paint, || {
            canvas.glyph_mask(
                draw::rect([0., 0., width as f32, height as f32]),
                &coverage,
                Color::WHITE,
                GlyphBlend::Normal,
            )
        })
    }
}

fn color(bgra: [u16; 4]) -> Color {
    let [r, g, b, a] = bgra14_premul_to_rgba8_straight(bgra);
    Color::from_rgba8(r, g, b, a)
}

#[derive(Clone, Copy)]
struct Knot {
    at: Vec2,
    incoming: Vec2,
    outgoing: Vec2,
    pressure: f32,
    density: f32,
}

fn point(p: Vec2) -> Point {
    Point::new(p.x, p.y)
}

impl Drawing {
    pub fn from_layer(
        legacy: Option<Vec<LineworkStroke>>,
        vector: Option<VectorChunkData>,
        text: Option<TextLayerData>,
        origin: [i32; 2],
    ) -> Result<Option<Self>, String> {
        let text = text.filter(|t| !t.plain_text.is_empty()).map(|mut text| {
            text.extra_records = Vec::new();
            text
        });
        let mut marks = Vec::new();
        let offset = Vec2::from_array(origin.map(|n| n as f32));
        for stroke in legacy.into_iter().flatten() {
            let position = |i: usize| {
                let p = stroke.points[i];
                offset + Vec2::new(p.x as f32, p.y as f32)
            };
            // SAI 1 stores interpolating knots. Keep marked corners sharp.
            let knots: Vec<_> = stroke
                .points
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let at = position(i);
                    let tangent = if p.sharp_corner {
                        Vec2::ZERO
                    } else {
                        (position((i + 1).min(stroke.points.len() - 1))
                            - position(i.saturating_sub(1)))
                            / 6.
                    };
                    Knot {
                        at,
                        incoming: at - tangent,
                        outgoing: at + tangent,
                        pressure: p.pressure as f32,
                        density: 1.,
                    }
                })
                .collect();
            stroke_path(
                &mut marks,
                &knots,
                // SAI 1 stores the outer brush diameter. The hard edge reaches
                // half coverage at about 95% of it in the reference linework.
                stroke.width * 0.95,
                stroke.kind as f32 / 4.,
                color(stroke.color_bgra14).alpha_multiply(stroke.density.clamp(0., 1.)),
            )?;
        }
        for object in vector.into_iter().flat_map(|v| v.objects) {
            let paint = color(object.color_bgra14);
            let mut shape = Path::builder();
            for path in object.paths {
                let mut knots = Vec::with_capacity(path.control_points.len());
                for cp in path.control_points {
                    let at = coord(cp.position)? + offset;
                    let handle = |p| {
                        if p == [0.; 2] {
                            Ok(at)
                        } else {
                            coord(p).map(|v| v + offset)
                        }
                    };
                    if !cp.pressure.is_finite() || !cp.density.is_finite() {
                        return Err("invalid stroke pressure or density".into());
                    }
                    knots.push(Knot {
                        at,
                        incoming: handle(cp.handle_in)?,
                        outgoing: handle(cp.handle_out)?,
                        pressure: cp.pressure.clamp(0., 2.),
                        density: cp.density.clamp(0., 1.),
                    });
                }
                let Some(&first) = knots.first() else {
                    continue;
                };
                if let Some(ink) = &object.ink {
                    if !ink.density.is_finite() {
                        return Err("invalid ink density".into());
                    }
                    if path.flags & 1 != 0 && knots.len() > 1 {
                        knots.push(first);
                    }
                    stroke_path(
                        &mut marks,
                        &knots,
                        ink.size,
                        ink.hardness,
                        paint.alpha_multiply(ink.density.clamp(0., 1.)),
                    )?;
                } else {
                    shape.begin(point(first.at));
                    let mut prev = first;
                    for k in knots[1..].iter().chain([&first]) {
                        shape.cubic_bezier_to(point(prev.outgoing), point(k.incoming), point(k.at));
                        prev = *k;
                    }
                    shape.close();
                }
            }
            if object.ink.is_none() {
                marks.push(Mark::Fill(shape.build(), paint));
            }
        }
        Ok((!marks.is_empty() || text.is_some()).then_some(Self { marks, text }))
    }

    pub fn retained_bytes(&self) -> usize {
        let mut bytes = self.marks.capacity() * size_of::<Mark>();
        for mark in &self.marks {
            if let Mark::Stroke(path, ..) | Mark::Fill(path, ..) = mark {
                // A cubic takes three points and at most one width attribute.
                bytes += path.iter().count() * (size_of::<Point>() * 4 + 1);
            }
        }
        if let Some(t) = &self.text {
            bytes += t.plain_text.capacity()
                + t.runs.capacity() * size_of::<libsai::TextRun>()
                + t.runs.iter().map(|r| r.text.capacity()).sum::<usize>()
                + t.fonts
                    .iter()
                    .map(|f| size_of::<String>() + f.capacity())
                    .sum::<usize>();
        }
        bytes
    }
}

pub(crate) fn coord(p: [f64; 2]) -> Result<Vec2, String> {
    let v = Vec2::from_array(p.map(|n| n as f32));
    if !v.is_finite() {
        return Err("non-finite SAI coordinate".into());
    }
    Ok(v)
}

fn stroke_path(
    marks: &mut Vec<Mark>,
    knots: &[Knot],
    width: f32,
    hardness: f32,
    color: Color,
) -> Result<(), String> {
    if !width.is_finite() || width < 0. || !hardness.is_finite() {
        return Err("invalid stroke width or hardness".into());
    }
    // Approximate a round tip with a hard core and a feathered rim.
    // Center the outline in the rim and spread the transition over ±2σ.
    let rim = width * 0.5 * (1. - hardness.clamp(0., 1.));
    let sigma = rim / 4.;
    let width = width - rim;
    let Some(&start) = knots.first() else {
        return Ok(());
    };
    if knots.len() == 1 {
        marks.push(Mark::Dot(
            start.at,
            width * start.pressure * 0.5,
            color.alpha_multiply(start.density),
            sigma * start.pressure,
        ));
        return Ok(());
    }
    // Preserve one continuous outline (including pressure) wherever density is constant.
    let mut i = 0;
    while i + 1 < knots.len() {
        let first = i;
        let a = knots[i];
        let mut pressure = a.pressure;
        let mut path = Path::builder_with_attributes(1);
        path.begin(point(a.at), &[a.pressure]);
        loop {
            let from = knots[i];
            i += 1;
            let to = knots[i];
            pressure += to.pressure;
            if from.outgoing == from.at && to.incoming == to.at {
                path.line_to(point(to.at), &[to.pressure]);
            } else {
                path.cubic_bezier_to(
                    point(from.outgoing),
                    point(to.incoming),
                    point(to.at),
                    &[to.pressure],
                );
            }
            if i + 1 == knots.len() || to.density != a.density || knots[i + 1].density != a.density
            {
                break;
            }
        }
        path.end(false);
        let b = knots[i];
        let brush = if a.density == b.density || a.at == b.at {
            Brush::solid(color.alpha_multiply(a.density))
        } else {
            let [r, g, b0, alpha] = color.to_array();
            Brush::linear(
                vec![
                    [r, g, b0, alpha * a.density, 0.],
                    [r, g, b0, alpha * b.density, 1.],
                ],
                Brush::linear_axis(a.at, b.at, Affine2::IDENTITY),
                Spread::Pad,
            )
        };
        // Internal caps would double the opacity at density changes.
        let mut options = draw::stroke_options(width).with_variable_line_width(0);
        if i + 1 == knots.len() {
            options.end_cap = LineCap::Round;
        }
        if first == 0 {
            options.start_cap = LineCap::Round;
        }
        // Ika blurs a whole outline at one radius, so use its mean pressure.
        let mean_pressure = pressure / (i - first + 1) as f32;
        marks.push(Mark::Stroke(
            path.build(),
            brush,
            options,
            sigma * mean_pressure,
        ));
    }
    Ok(())
}
