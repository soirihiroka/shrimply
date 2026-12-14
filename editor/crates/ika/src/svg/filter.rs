//! Budgeted SVG filter plans lowered to Ika's resolved-layer effects.

use crate::{
    draw::{self, Corners, Rect},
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
    ColorChannel, ColorInterpolation, ColorMatrixKind, CompositeOperator, Filter, Input, Kind,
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
    Displacement(f32, [u8; 2], bool),
}

enum LeafOp {
    Flood(Color),
    Turbulence(Vec2, u32, [bool; 3], LayerValues),
    Image(Arc<Filter>, usize, Vec2),
}

struct Lowerer<'p, 'f> {
    plan: &'p mut Plan,
    region: Rect,
    source: usize,
    alpha: Option<usize>,
    refs: HashMap<&'f str, usize>,
}

impl Lowerer<'_, '_> {
    fn input(&mut self, inp: &Input) -> Result<usize, String> {
        match inp {
            Input::SourceGraphic => Ok(self.source),
            Input::SourceAlpha => match self.alpha {
                Some(i) => Ok(i),
                None => {
                    let i = self.plan.add(
                        None,
                        Operation::Unary(
                            self.source,
                            UnaryOp::Effect(tint_matrix(Color::BLACK, 1.)),
                        ),
                    )?;
                    self.alpha = Some(i);
                    Ok(i)
                }
            },
            Input::Reference(name) => self
                .refs
                .get(name.as_str())
                .copied()
                .ok_or_else(|| format!("SVG filter references an unavailable input: {name}")),
        }
    }

    fn lower(
        &mut self,
        filter: &Arc<Filter>,
        index: usize,
        prim: &usvg::filter::Primitive,
    ) -> Result<Operation, String> {
        let linear = prim.color_interpolation() == ColorInterpolation::LinearRGB;
        Ok(match prim.kind() {
            Kind::ComponentTransfer(t) => {
                let mut values = Vec::new();
                let channels = [t.func_r(), t.func_g(), t.func_b(), t.func_a()]
                    .map(|c| transfer_function(c, &mut values));
                Operation::Unary(
                    self.input(t.input())?,
                    UnaryOp::Effect(LayerEffect::ComponentTransfer {
                        channels,
                        values: LayerValues::new(values),
                        linear,
                    }),
                )
            }
            Kind::ColorMatrix(m) => Operation::Unary(
                self.input(m.input())?,
                UnaryOp::Effect(LayerEffect::ColorMatrix {
                    rows: matrix_rows(m.kind()),
                    linear,
                }),
            ),
            Kind::GaussianBlur(b) => Operation::Unary(
                self.input(b.input())?,
                UnaryOp::Blur(Vec2::new(b.std_dev_x().get(), b.std_dev_y().get()), linear),
            ),
            Kind::DropShadow(s) => {
                let src = self.input(s.input())?;
                let tint = tint_matrix(svg_color(s.color()), s.opacity().get());
                let t = self
                    .plan
                    .add(None, Operation::Unary(src, UnaryOp::Effect(tint)))?;
                let b = self.plan.add(
                    None,
                    Operation::Unary(
                        t,
                        UnaryOp::Blur(Vec2::new(s.std_dev_x().get(), s.std_dev_y().get()), linear),
                    ),
                )?;
                let o = self.plan.add(
                    None,
                    Operation::Unary(b, UnaryOp::Offset(Vec2::new(s.dx(), s.dy()))),
                )?;
                Operation::Merge(vec![o, src])
            }
            Kind::Offset(o) => Operation::Unary(
                self.input(o.input())?,
                UnaryOp::Offset(Vec2::new(o.dx(), o.dy())),
            ),
            Kind::Flood(f) => Operation::Leaf(LeafOp::Flood(
                svg_color(f.color()).with_alpha(f.opacity().get()),
            )),
            Kind::Merge(m) => Operation::Merge(
                m.inputs()
                    .iter()
                    .map(|i| self.input(i))
                    .collect::<Result<_, _>>()?,
            ),
            Kind::Blend(b) => Operation::Binary(
                self.input(b.input1())?,
                self.input(b.input2())?,
                BinaryOp::Effect(super::blend_effect(b.mode(), linear)),
            ),
            Kind::Composite(c) => Operation::Binary(
                self.input(c.input1())?,
                self.input(c.input2())?,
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
            Kind::DisplacementMap(m) => {
                let ch = [m.x_channel_selector(), m.y_channel_selector()].map(|c| match c {
                    ColorChannel::R => 0,
                    ColorChannel::G => 1,
                    ColorChannel::B => 2,
                    ColorChannel::A => 3,
                });
                Operation::Binary(
                    self.input(m.input1())?,
                    self.input(m.input2())?,
                    BinaryOp::Displacement(m.scale(), ch, linear),
                )
            }
            Kind::Morphology(m) => Operation::Unary(
                self.input(m.input())?,
                UnaryOp::Morphology(
                    Vec2::new(m.radius_x().get(), m.radius_y().get()),
                    m.operator() == MorphologyOperator::Erode,
                ),
            ),
            Kind::DiffuseLighting(s) => self.lighting(
                s.input(),
                s.light_source(),
                s.lighting_color(),
                [s.surface_scale(), s.diffuse_constant()],
                None,
                linear,
            )?,
            Kind::SpecularLighting(s) => self.lighting(
                s.input(),
                s.light_source(),
                s.lighting_color(),
                [s.surface_scale(), s.specular_constant()],
                Some(s.specular_exponent()),
                linear,
            )?,
            Kind::Turbulence(n) => Operation::Leaf(LeafOp::Turbulence(
                Vec2::new(n.base_frequency_x().get(), n.base_frequency_y().get()),
                n.num_octaves(),
                [
                    n.kind() == TurbulenceKind::FractalNoise,
                    linear,
                    n.stitch_tiles(),
                ],
                LayerValues::new(panko::math::noise::svg_lattice(n.seed())),
            )),
            Kind::Image(_) => Operation::Leaf(LeafOp::Image(
                Arc::clone(filter),
                index,
                Vec2::new(prim.rect().left(), prim.rect().top()),
            )),
            other => return Err(format!("Unsupported SVG filter primitive: {other:?}")),
        })
    }

    fn lighting(
        &mut self,
        inp: &Input,
        src: usvg::filter::LightSource,
        color: usvg::Color,
        [surface_scale, strength]: [f32; 2],
        specular_exponent: Option<f32>,
        linear: bool,
    ) -> Result<Operation, String> {
        let light = LayerLight {
            source: light_source(src),
            color: svg_color(color),
            surface_scale,
            strength,
            specular_exponent,
            linear,
        };
        Ok(Operation::Unary(
            self.input(inp)?,
            UnaryOp::Lighting(light, self.region),
        ))
    }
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
            let region = draw::svg::rect(filter.rect().to_rect());
            let source = plan.add(Some(region), Operation::Pass(Some(plan.output)))?;
            let mut ctx = Lowerer {
                plan: &mut plan,
                region,
                source,
                alpha: None,
                refs: HashMap::new(),
            };
            for (index, prim) in filter.primitives().iter().enumerate() {
                let crop = region.intersection(&draw::svg::rect(prim.rect().to_rect()));
                let op = ctx.lower(filter, index, prim)?;
                ctx.plan.output = ctx.plan.add(
                    crop,
                    if crop.is_some() {
                        op
                    } else {
                        Operation::Pass(None)
                    },
                )?;
                ctx.refs.insert(prim.result(), ctx.plan.output);
            }
        }
        Ok(plan)
    }

    fn add(&mut self, crop: Option<Rect>, operation: Operation) -> Result<usize, String> {
        let work = 1 + match &operation {
            Operation::Source | Operation::Pass(None) | Operation::Leaf(_) => 0,
            Operation::Pass(Some(s)) | Operation::Unary(s, _) => self.stages[*s].work,
            Operation::Binary(a, b, _) => self.stages[*a].work + self.stages[*b].work,
            Operation::Merge(xs) => xs.iter().map(|&i| self.stages[i].work).sum(),
        };
        let index = self.stages.len();
        if index >= MAX_PRIMITIVES || work > MAX_REPLAY {
            return Err("SVG filter exceeds the Ika layer budget".into());
        }
        self.stages.push(Stage {
            crop,
            operation,
            work,
        });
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
        if let Operation::Leaf(LeafOp::Flood(c)) = stage.operation {
            if let Some(crop) = stage.crop {
                canvas.rect(crop, Corners::SQUARE, c);
            }
            return;
        }
        match stage.crop {
            Some(crop) => canvas.mask(
                || self.operation(canvas, &stage.operation, Some(crop), content),
                || canvas.rect(crop, Corners::SQUARE, Color::WHITE),
            ),
            None => self.operation(canvas, &stage.operation, None, content),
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
        let run = |region: Option<Rect>, effect: LayerEffect, draw: &dyn Fn()| {
            match region {
                Some(r) => canvas.save_layer_in(r, effect),
                None => canvas.save_layer_with(1., effect),
            }
            draw();
            canvas.restore();
        };
        let layer = |i, r, e| run(r, e, &|| self.stage(canvas, i, content));
        match operation {
            Operation::Source => unreachable!("source renders directly"),
            Operation::Pass(None) => (),
            Operation::Pass(Some(s)) => self.stage(canvas, *s, content),
            Operation::Merge(xs) => xs.iter().for_each(|&i| self.stage(canvas, i, content)),
            Operation::Unary(s, UnaryOp::Effect(e)) => {
                let empty = matches!(e, LayerEffect::ColorMatrix { rows, .. } if rows[3][4] > 0.)
                    || matches!(e, LayerEffect::ComponentTransfer { .. });
                layer(*s, crop.filter(|_| empty), e.clone());
            }
            Operation::Unary(s, UnaryOp::Offset(o)) => {
                layer(*s, None, LayerEffect::Offset(dev.transform_vector2(*o)))
            }
            Operation::Unary(s, UnaryOp::Blur(d, linear)) => {
                let blur = |sigma| LayerEffect::DirectionalBlur {
                    sigma,
                    linear: *linear,
                };
                run(None, blur(t.y_axis * d.y), &|| {
                    layer(*s, None, blur(t.x_axis * d.x))
                });
            }
            Operation::Unary(s, UnaryOp::Lighting(light, region)) => {
                if let Some(c) = crop {
                    let to_local = dev.inverse();
                    let halo = to_local.matrix2.x_axis.abs() + to_local.matrix2.y_axis.abs();
                    if let Some(r) = c.inflate(halo.x, halo.y).intersection(region) {
                        layer(
                            *s,
                            Some(r),
                            LayerEffect::Lighting {
                                light: *light,
                                to_local,
                            },
                        );
                    }
                }
            }
            Operation::Unary(s, UnaryOp::Morphology(r, erode)) => {
                canvas.morphology([t.x_axis * r.x, t.y_axis * r.y], *erode, || {
                    self.stage(canvas, *s, content)
                });
            }
            Operation::Binary(s, other, op) => {
                self.stage(canvas, *other, content);
                let Some(c) = crop else { return };
                match op {
                    BinaryOp::Effect(e) => layer(*s, Some(c), e.clone()),
                    BinaryOp::Displacement(sc, ch, linear) => {
                        let pad = sc.abs() * 0.5;
                        layer(
                            *s,
                            Some(c.inflate(pad, pad)),
                            LayerEffect::DisplacementMap {
                                axes: [t.x_axis * *sc, t.y_axis * *sc],
                                channels: *ch,
                                linear: *linear,
                            },
                        );
                    }
                }
            }
            Operation::Leaf(LeafOp::Flood(_)) => unreachable!("flood handled directly"),
            Operation::Leaf(LeafOp::Turbulence(freq, oct, [fractal, linear, stitch], lattice)) => {
                if let Some(b) = crop {
                    run(
                        Some(b),
                        LayerEffect::Turbulence {
                            to_local: dev.inverse(),
                            frequency: *freq,
                            tile: stitch.then_some(b),
                            octaves: *oct,
                            fractal: *fractal,
                            linear: *linear,
                            lattice: lattice.clone(),
                        },
                        &|| {},
                    );
                }
            }
            Operation::Leaf(LeafOp::Image(filter, index, origin)) => {
                let Kind::Image(img) = filter.primitives()[*index].kind() else {
                    unreachable!("normalized SVG filter image")
                };
                with_save(canvas, || {
                    canvas.transform(Affine2::from_translation(*origin));
                    content(Some(img.root()));
                });
            }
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
        ColorMatrixKind::Matrix(v) => std::array::from_fn(|r| {
            v[r * 5..]
                .first_chunk::<5>()
                .copied()
                .expect("normalized SVG matrix")
        }),
        ColorMatrixKind::Saturate(a) => color_matrix::saturation(a.get()),
        ColorMatrixKind::HueRotate(d) => color_matrix::hue_rotation(d.to_radians()),
        ColorMatrixKind::LuminanceToAlpha => color_matrix::LUMINANCE_TO_ALPHA,
    }
}

fn transfer_function(func: &TransferFunction, values: &mut Vec<f32>) -> [f32; 4] {
    match func {
        TransferFunction::Identity => [0.; 4],
        TransferFunction::Linear { slope, intercept } => [1., *slope, *intercept, 0.],
        TransferFunction::Gamma {
            amplitude,
            exponent,
            offset,
        } => [2., *amplitude, *exponent, *offset],
        TransferFunction::Table(t) | TransferFunction::Discrete(t) => {
            if t.is_empty() {
                return [0.; 4];
            }
            let start = values.len();
            values.extend_from_slice(t);
            let mode = if matches!(func, TransferFunction::Table(_)) {
                3.
            } else {
                4.
            };
            [mode, start as f32, t.len() as f32, 0.]
        }
    }
}

fn light_source(source: usvg::filter::LightSource) -> LightSource {
    use usvg::filter::LightSource as S;
    match source {
        S::DistantLight(l) => {
            let ((as_, ac), (es, ec)) = (
                l.azimuth.to_radians().sin_cos(),
                l.elevation.to_radians().sin_cos(),
            );
            LightSource::Distant(Vec3::new(ac * ec, as_ * ec, es))
        }
        S::PointLight(l) => LightSource::Point(Vec3::new(l.x, l.y, l.z)),
        S::SpotLight(l) => {
            let pos = Vec3::new(l.x, l.y, l.z);
            let tgt = Vec3::new(l.points_at_x, l.points_at_y, l.points_at_z);
            LightSource::Spot {
                position: pos,
                direction: (tgt - pos).normalize_or_zero(),
                exponent: l.specular_exponent.get(),
                cone_cosine: l
                    .limiting_cone_angle
                    .map_or(0., |a| a.to_radians().cos())
                    .max(0.),
            }
        }
    }
}
