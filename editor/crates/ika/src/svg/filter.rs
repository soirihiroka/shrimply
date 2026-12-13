//! Budgeted SVG filter plans lowered to Ika's resolved-layer effects.

use crate::{
    draw::{Corners, Rect},
    gpu::{
        canvas::Canvas,
        scene::{Composite, LayerEffect, LayerLight, LayerValues, LightSource},
    },
    svg_brush::svg_color,
    with_save,
};
use panko::{Affine2, Color, Vec2, Vec3, math::color_matrix};
use std::{collections::HashMap, sync::Arc};
use usvg::filter::{
    ColorChannel, ColorInterpolation, ColorMatrixKind, CompositeOperator, Filter, Kind,
    MorphologyOperator, TransferFunction, TurbulenceKind,
};

const MAX_PRIMITIVES: usize = 128;
const MAX_REPLAY: usize = 256;

pub(super) struct Plan {
    output: usize,
    stages: Vec<Stage>,
}

struct Stage {
    crop: Option<Rect>,
    operation: Operation,
    work: usize,
}

enum Operation {
    Source,
    Pass(Option<usize>),
    Unary(usize, UnaryOp),
    Binary(usize, usize, BinaryOp),
    Leaf(LeafOp),
    Merge(Vec<usize>),
}

enum UnaryOp {
    Effect(LayerEffect),
    Offset(Vec2),
    Blur(Vec2, bool),
    Lighting(LayerLight, Rect),
    Morphology(Vec2, bool),
}

enum BinaryOp {
    Effect(LayerEffect),
    Displacement {
        scale: f32,
        channels: [u8; 2],
        linear: bool,
    },
}

enum LeafOp {
    Flood(Color),
    Turbulence {
        frequency: Vec2,
        octaves: u32,
        fractal: bool,
        linear: bool,
        stitch: bool,
        lattice: LayerValues,
    },
    Image {
        filter: Arc<Filter>,
        index: usize,
        origin: Vec2,
    },
}

impl Plan {
    pub(super) fn new(filters: &[Arc<Filter>]) -> Result<Self, String> {
        let mut plan = Self {
            output: 0,
            stages: vec![Stage {
                crop: None,
                operation: Operation::Source,
                work: 1,
            }],
        };
        for filter in filters {
            let region = super::usvg_rect(filter.rect().to_rect());
            let source = plan.add(Some(region), Operation::Pass(Some(plan.output)))?;
            let mut references = HashMap::new();
            let mut source_alpha = None;
            for (index, primitive) in filter.primitives().iter().enumerate() {
                let rect = primitive.rect();
                let crop = region.intersection(&super::usvg_rect(rect.to_rect()));
                let mut input = |input: &usvg::filter::Input| match input {
                    usvg::filter::Input::SourceGraphic => Ok(source),
                    usvg::filter::Input::SourceAlpha => {
                        if let Some(i) = source_alpha {
                            return Ok(i);
                        }
                        let i = plan.add(
                            None,
                            Operation::Unary(source, UnaryOp::Effect(tint_matrix(Color::BLACK, 1.))),
                        )?;
                        source_alpha = Some(i);
                        Ok(i)
                    }
                    usvg::filter::Input::Reference(name) => references
                        .get(name.as_str())
                        .copied()
                        .ok_or_else(|| format!("SVG filter references an unavailable input: {name}")),
                };
                let linear = primitive.color_interpolation() == ColorInterpolation::LinearRGB;
                let mut lighting = |inp, src, color, surface_scale, strength, specular_exponent| {
                    Ok::<_, String>(Operation::Unary(
                        input(inp)?,
                        UnaryOp::Lighting(
                            LayerLight {
                                source: light_source(src),
                                color: svg_color(color),
                                surface_scale,
                                strength,
                                specular_exponent,
                                linear,
                            },
                            region,
                        ),
                    ))
                };
                let operation = match primitive.kind() {
                    Kind::ComponentTransfer(t) => {
                        let mut values = Vec::new();
                        let channels = [t.func_r(), t.func_g(), t.func_b(), t.func_a()]
                            .map(|c| transfer_function(c, &mut values));
                        Operation::Unary(
                            input(t.input())?,
                            UnaryOp::Effect(LayerEffect::ComponentTransfer {
                                channels,
                                values: LayerValues::new(values),
                                linear,
                            }),
                        )
                    }
                    Kind::ColorMatrix(m) => Operation::Unary(
                        input(m.input())?,
                        UnaryOp::Effect(LayerEffect::ColorMatrix {
                            rows: matrix_rows(m.kind()),
                            linear,
                        }),
                    ),
                    Kind::GaussianBlur(b) => Operation::Unary(
                        input(b.input())?,
                        UnaryOp::Blur(Vec2::new(b.std_dev_x().get(), b.std_dev_y().get()), linear),
                    ),
                    Kind::DropShadow(s) => {
                        let src = input(s.input())?;
                        let tinted = plan.add(
                            None,
                            Operation::Unary(
                                src,
                                UnaryOp::Effect(tint_matrix(svg_color(s.color()), s.opacity().get())),
                            ),
                        )?;
                        let blurred = plan.add(
                            None,
                            Operation::Unary(
                                tinted,
                                UnaryOp::Blur(
                                    Vec2::new(s.std_dev_x().get(), s.std_dev_y().get()),
                                    linear,
                                ),
                            ),
                        )?;
                        let shifted = plan.add(
                            None,
                            Operation::Unary(blurred, UnaryOp::Offset(Vec2::new(s.dx(), s.dy()))),
                        )?;
                        Operation::Merge(vec![shifted, src])
                    }
                    Kind::Offset(o) => Operation::Unary(
                        input(o.input())?,
                        UnaryOp::Offset(Vec2::new(o.dx(), o.dy())),
                    ),
                    Kind::Flood(f) => {
                        Operation::Leaf(LeafOp::Flood(svg_color(f.color()).with_alpha(f.opacity().get())))
                    }
                    Kind::Merge(m) => {
                        Operation::Merge(m.inputs().iter().map(input).collect::<Result<_, _>>()?)
                    }
                    Kind::Blend(b) => Operation::Binary(
                        input(b.input1())?,
                        input(b.input2())?,
                        BinaryOp::Effect(super::blend_effect(b.mode(), linear)),
                    ),
                    Kind::Composite(c) => Operation::Binary(
                        input(c.input1())?,
                        input(c.input2())?,
                        BinaryOp::Effect(LayerEffect::Composite {
                            operation: match c.operator() {
                                CompositeOperator::Over => Composite::Over,
                                CompositeOperator::In => Composite::In,
                                CompositeOperator::Out => Composite::Out,
                                CompositeOperator::Atop => Composite::Atop,
                                CompositeOperator::Xor => Composite::Xor,
                                CompositeOperator::Lighter => super::LIGHTER,
                                CompositeOperator::Arithmetic { k1, k2, k3, k4 } => {
                                    Composite::Arithmetic([k1, k2, k3, k4])
                                }
                            },
                            linear,
                        }),
                    ),
                    Kind::DisplacementMap(m) => Operation::Binary(
                        input(m.input1())?,
                        input(m.input2())?,
                        BinaryOp::Displacement {
                            scale: m.scale(),
                            channels: [m.x_channel_selector(), m.y_channel_selector()].map(|c| {
                                match c {
                                    ColorChannel::R => 0,
                                    ColorChannel::G => 1,
                                    ColorChannel::B => 2,
                                    ColorChannel::A => 3,
                                }
                            }),
                            linear,
                        },
                    ),
                    Kind::Morphology(m) => Operation::Unary(
                        input(m.input())?,
                        UnaryOp::Morphology(
                            Vec2::new(m.radius_x().get(), m.radius_y().get()),
                            m.operator() == MorphologyOperator::Erode,
                        ),
                    ),
                    Kind::DiffuseLighting(s) => lighting(
                        s.input(),
                        s.light_source(),
                        s.lighting_color(),
                        s.surface_scale(),
                        s.diffuse_constant(),
                        None,
                    )?,
                    Kind::SpecularLighting(s) => lighting(
                        s.input(),
                        s.light_source(),
                        s.lighting_color(),
                        s.surface_scale(),
                        s.specular_constant(),
                        Some(s.specular_exponent()),
                    )?,
                    Kind::Turbulence(n) => Operation::Leaf(LeafOp::Turbulence {
                        frequency: Vec2::new(n.base_frequency_x().get(), n.base_frequency_y().get()),
                        octaves: n.num_octaves(),
                        fractal: n.kind() == TurbulenceKind::FractalNoise,
                        linear,
                        stitch: n.stitch_tiles(),
                        lattice: LayerValues::new(panko::math::noise::svg_lattice(n.seed())),
                    }),
                    Kind::Image(_) => Operation::Leaf(LeafOp::Image {
                        filter: Arc::clone(filter),
                        index,
                        origin: Vec2::new(rect.left(), rect.top()),
                    }),
                    other => return Err(format!("Unsupported SVG filter primitive: {other:?}")),
                };
                plan.output = plan.add(
                    crop,
                    if crop.is_some() { operation } else { Operation::Pass(None) },
                )?;
                references.insert(primitive.result(), plan.output);
            }
        }
        Ok(plan)
    }

    fn add(&mut self, crop: Option<Rect>, operation: Operation) -> Result<usize, String> {
        let work = 1 + match &operation {
            Operation::Source | Operation::Pass(None) | Operation::Leaf(_) => 0,
            Operation::Pass(Some(s)) | Operation::Unary(s, _) => self.stages[*s].work,
            Operation::Binary(a, b, _) => self.stages[*a].work + self.stages[*b].work,
            Operation::Merge(inputs) => inputs.iter().map(|&i| self.stages[i].work).sum(),
        };
        let index = self.stages.len();
        if index >= MAX_PRIMITIVES || work > MAX_REPLAY {
            return Err("SVG filter exceeds the Ika layer budget".into());
        }
        self.stages.push(Stage { crop, operation, work });
        Ok(index)
    }

    pub(super) fn draw(&self, canvas: &Canvas, content: impl Fn(Option<&usvg::Group>)) {
        self.stage(canvas, self.output, &content);
    }

    fn stage(&self, canvas: &Canvas, index: usize, content: &impl Fn(Option<&usvg::Group>)) {
        let stage = &self.stages[index];
        if let Operation::Source = stage.operation {
            return content(None);
        }
        if let Some(crop) = stage.crop {
            canvas.mask(
                || self.operation(canvas, &stage.operation, Some(crop), content),
                || canvas.rect(crop, Corners::Round(0.), Color::WHITE),
            );
        } else {
            self.operation(canvas, &stage.operation, None, content);
        }
    }

    fn operation(
        &self,
        canvas: &Canvas,
        operation: &Operation,
        crop: Option<Rect>,
        content: &impl Fn(Option<&usvg::Group>),
    ) {
        let dev = canvas.local_to_device();
        let t = dev.matrix2;
        let run_layer = |region: Option<Rect>, effect: LayerEffect, draw: &dyn Fn()| {
            if let Some(rect) = region {
                canvas.save_layer_in(rect, effect);
            } else {
                canvas.save_layer_with(1., effect);
            }
            draw();
            canvas.restore();
        };
        let layer = |index, region: Option<Rect>, effect| {
            run_layer(region, effect, &|| self.stage(canvas, index, content));
        };
        match operation {
            Operation::Source => unreachable!("source renders directly"),
            Operation::Pass(None) => (),
            Operation::Pass(Some(source)) => self.stage(canvas, *source, content),
            Operation::Merge(inputs) => {
                for &index in inputs {
                    self.stage(canvas, index, content);
                }
            }
            Operation::Unary(source, op) => match op {
                UnaryOp::Effect(effect) => {
                    let affects_empty = matches!(
                        effect,
                        LayerEffect::ColorMatrix { rows, .. } if rows[3][4] > 0.
                    ) || matches!(effect, LayerEffect::ComponentTransfer { .. });
                    layer(*source, crop.filter(|_| affects_empty), effect.clone());
                }
                UnaryOp::Offset(offset) => {
                    layer(*source, None, LayerEffect::Offset(dev.transform_vector2(*offset)));
                }
                UnaryOp::Blur(dev_xy, linear) => {
                    let blur = |sigma| LayerEffect::DirectionalBlur { sigma, linear: *linear };
                    run_layer(None, blur(t.y_axis * dev_xy.y), &|| {
                        layer(*source, None, blur(t.x_axis * dev_xy.x));
                    });
                }
                UnaryOp::Lighting(light, filter_region) => {
                    if let Some(crop) = crop {
                        let to_local = dev.inverse();
                        let halo = to_local.matrix2.x_axis.abs() + to_local.matrix2.y_axis.abs();
                        if let Some(input) = crop.inflate(halo.x, halo.y).intersection(filter_region)
                        {
                            layer(
                                *source,
                                Some(input),
                                LayerEffect::Lighting { light: *light, to_local },
                            );
                        }
                    }
                }
                UnaryOp::Morphology(radius, erode) => {
                    canvas.morphology([t.x_axis * radius.x, t.y_axis * radius.y], *erode, || {
                        self.stage(canvas, *source, content);
                    });
                }
            },
            Operation::Binary(source, other, op) => {
                self.stage(canvas, *other, content);
                let Some(crop) = crop else { return };
                match op {
                    BinaryOp::Effect(effect) => layer(*source, Some(crop), effect.clone()),
                    BinaryOp::Displacement { scale, channels, linear } => {
                        let pad = scale.abs() * 0.5;
                        layer(
                            *source,
                            Some(crop.inflate(pad, pad)),
                            LayerEffect::DisplacementMap {
                                axes: [t.x_axis * *scale, t.y_axis * *scale],
                                channels: *channels,
                                linear: *linear,
                            },
                        );
                    }
                }
            }
            Operation::Leaf(op) => match op {
                LeafOp::Flood(color) => {
                    if let Some(rect) = crop {
                        canvas.rect(rect, Corners::Round(0.), *color);
                    }
                }
                LeafOp::Turbulence {
                    frequency,
                    octaves,
                    fractal,
                    linear,
                    stitch,
                    lattice,
                } => {
                    if let Some(bounds) = crop {
                        run_layer(
                            Some(bounds),
                            LayerEffect::Turbulence {
                                to_local: dev.inverse(),
                                frequency: *frequency,
                                tile: stitch.then_some(bounds),
                                octaves: *octaves,
                                fractal: *fractal,
                                linear: *linear,
                                lattice: lattice.clone(),
                            },
                            &|| {},
                        );
                    }
                }
                LeafOp::Image { filter, index, origin } => {
                    let Kind::Image(image) = filter.primitives()[*index].kind() else {
                        unreachable!("normalized SVG filter image")
                    };
                    with_save(canvas, || {
                        canvas.transform(Affine2::from_translation(*origin));
                        content(Some(image.root()));
                    });
                }
            },
        }
    }
}

fn tint_matrix(color: Color, alpha: f32) -> LayerEffect {
    let [r, g, b, _] = color.to_array();
    LayerEffect::ColorMatrix {
        rows: [
            [0., 0., 0., 0., r],
            [0., 0., 0., 0., g],
            [0., 0., 0., 0., b],
            [0., 0., 0., alpha, 0.],
        ],
        linear: false,
    }
}

fn matrix_rows(kind: &ColorMatrixKind) -> [[f32; 5]; 4] {
    match kind {
        ColorMatrixKind::Matrix(values) => std::array::from_fn(|row| {
            values[row * 5..]
                .first_chunk::<5>()
                .copied()
                .expect("normalized SVG matrix")
        }),
        ColorMatrixKind::Saturate(amount) => color_matrix::saturation(amount.get()),
        ColorMatrixKind::HueRotate(degrees) => color_matrix::hue_rotation(degrees.to_radians()),
        ColorMatrixKind::LuminanceToAlpha => color_matrix::LUMINANCE_TO_ALPHA,
    }
}

fn transfer_function(function: &TransferFunction, values: &mut Vec<f32>) -> [f32; 4] {
    match function {
        TransferFunction::Identity => [0.; 4],
        TransferFunction::Linear { slope, intercept } => [1., *slope, *intercept, 0.],
        TransferFunction::Gamma { amplitude, exponent, offset } => {
            [2., *amplitude, *exponent, *offset]
        }
        TransferFunction::Table(table) | TransferFunction::Discrete(table) => {
            if table.is_empty() {
                return [0.; 4];
            }
            let start = values.len();
            values.extend_from_slice(table);
            let mode = if matches!(function, TransferFunction::Table(_)) { 3. } else { 4. };
            [mode, start as f32, table.len() as f32, 0.]
        }
    }
}

fn light_source(source: usvg::filter::LightSource) -> LightSource {
    use usvg::filter::LightSource as Svg;
    match source {
        Svg::DistantLight(light) => {
            let (az_s, az_c) = light.azimuth.to_radians().sin_cos();
            let (el_s, el_c) = light.elevation.to_radians().sin_cos();
            LightSource::Distant(Vec3::new(az_c * el_c, az_s * el_c, el_s))
        }
        Svg::PointLight(l) => LightSource::Point(Vec3::new(l.x, l.y, l.z)),
        Svg::SpotLight(l) => {
            let position = Vec3::new(l.x, l.y, l.z);
            let target = Vec3::new(l.points_at_x, l.points_at_y, l.points_at_z);
            LightSource::Spot {
                position,
                direction: (target - position).normalize_or_zero(),
                exponent: l.specular_exponent.get(),
                cone_cosine: l
                    .limiting_cone_angle
                    .map_or(0., |a| a.to_radians().cos())
                    .max(0.),
            }
        }
    }
}
