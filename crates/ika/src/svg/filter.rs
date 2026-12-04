//! Budgeted SVG filter plans lowered to Ika's resolved-layer effects.

use crate::{
    draw::{self, Corners, Rect},
    gpu::{
        canvas::Canvas,
        scene::{Composite, LayerEffect, LayerLight, LayerValues, LightSource},
    },
};
use panko::{Color, Vec2, Vec3, math::color_matrix};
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
    Empty,
    Region(usize),
    Effect(usize, LayerEffect),
    Offset(usize, Vec2),
    Lighting {
        source: usize,
        light: LayerLight,
        filter_region: Rect,
    },
    Turbulence {
        frequency: Vec2,
        octaves: u32,
        fractal: bool,
        linear: bool,
        stitch: bool,
        lattice: LayerValues,
    },
    Blur {
        source: usize,
        deviation: Vec2,
        linear: bool,
    },
    Flood(Color),
    Merge(Vec<usize>),
    Pair {
        source: usize,
        backdrop: usize,
        effect: LayerEffect,
    },
    Displacement {
        source: usize,
        map: usize,
        scale: f32,
        channels: [u8; 2],
        linear: bool,
    },
    Morphology {
        source: usize,
        radius: Vec2,
        erode: bool,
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
            let region = filter.rect();
            let region = draw::rect([region.left(), region.top(), region.right(), region.bottom()]);
            let source = plan.add(Some(region), Operation::Region(plan.output))?;
            let mut references = HashMap::new();
            let mut source_alpha = None;
            for (index, primitive) in filter.primitives().iter().enumerate() {
                let rect = primitive.rect();
                let bounds = draw::rect([rect.left(), rect.top(), rect.right(), rect.bottom()]);
                let crop = region.intersection(&bounds);
                let mut input = |input: &usvg::filter::Input| match input {
                    usvg::filter::Input::SourceGraphic => Ok(source),
                    usvg::filter::Input::SourceAlpha => {
                        if let Some(index) = source_alpha {
                            return Ok(index);
                        }
                        let index = plan.add(
                            None,
                            Operation::Effect(
                                source,
                                LayerEffect::ColorMatrix {
                                    rows: [[0.; 5], [0.; 5], [0.; 5], [0., 0., 0., 1., 0.]],
                                    linear: false,
                                },
                            ),
                        )?;
                        source_alpha = Some(index);
                        Ok(index)
                    }
                    usvg::filter::Input::Reference(name) => {
                        references.get(name.as_str()).copied().ok_or_else(|| {
                            format!("SVG filter references an unavailable input: {name}")
                        })
                    }
                };
                let linear = primitive.color_interpolation() == ColorInterpolation::LinearRGB;
                let operation = match primitive.kind() {
                    Kind::ComponentTransfer(transfer) => {
                        let mut values = Vec::new();
                        let channels = [
                            transfer.func_r(),
                            transfer.func_g(),
                            transfer.func_b(),
                            transfer.func_a(),
                        ]
                        .map(|channel| transfer_function(channel, &mut values));
                        Operation::Effect(
                            input(transfer.input())?,
                            LayerEffect::ComponentTransfer {
                                channels,
                                values: LayerValues::new(values),
                                linear,
                            },
                        )
                    }
                    Kind::ColorMatrix(matrix) => Operation::Effect(
                        input(matrix.input())?,
                        LayerEffect::ColorMatrix {
                            rows: matrix_rows(matrix.kind()),
                            linear,
                        },
                    ),
                    Kind::GaussianBlur(blur) => Operation::Blur {
                        source: input(blur.input())?,
                        deviation: Vec2::new(blur.std_dev_x().get(), blur.std_dev_y().get()),
                        linear,
                    },
                    Kind::DropShadow(shadow) => {
                        let source = input(shadow.input())?;
                        let color = shadow.color();
                        let rows = [
                            [0., 0., 0., 0., f32::from(color.red) / 255.],
                            [0., 0., 0., 0., f32::from(color.green) / 255.],
                            [0., 0., 0., 0., f32::from(color.blue) / 255.],
                            [0., 0., 0., shadow.opacity().get(), 0.],
                        ];
                        let tinted = plan.add(
                            None,
                            Operation::Effect(
                                source,
                                LayerEffect::ColorMatrix {
                                    rows,
                                    linear: false,
                                },
                            ),
                        )?;
                        let blurred = plan.add(
                            None,
                            Operation::Blur {
                                source: tinted,
                                deviation: Vec2::new(
                                    shadow.std_dev_x().get(),
                                    shadow.std_dev_y().get(),
                                ),
                                linear,
                            },
                        )?;
                        let shifted = plan.add(
                            None,
                            Operation::Offset(blurred, Vec2::new(shadow.dx(), shadow.dy())),
                        )?;
                        Operation::Merge(vec![shifted, source])
                    }
                    Kind::Offset(offset) => Operation::Offset(
                        input(offset.input())?,
                        Vec2::new(offset.dx(), offset.dy()),
                    ),
                    Kind::Flood(flood) => {
                        let color = flood.color();
                        Operation::Flood(
                            Color::from_rgb8(color.red, color.green, color.blue)
                                .with_alpha(flood.opacity().get()),
                        )
                    }
                    Kind::Merge(merge) => Operation::Merge(
                        merge.inputs().iter().map(input).collect::<Result<_, _>>()?,
                    ),
                    Kind::Blend(blend) => {
                        let mode = super::blend(blend.mode());
                        Operation::Pair {
                            source: input(blend.input1())?,
                            backdrop: input(blend.input2())?,
                            effect: if linear {
                                LayerEffect::BlendLinear(mode)
                            } else {
                                LayerEffect::Blend(mode)
                            },
                        }
                    }
                    Kind::Composite(composite) => Operation::Pair {
                        source: input(composite.input1())?,
                        backdrop: input(composite.input2())?,
                        effect: LayerEffect::Composite {
                            operation: match composite.operator() {
                                CompositeOperator::Over => Composite::Over,
                                CompositeOperator::In => Composite::In,
                                CompositeOperator::Out => Composite::Out,
                                CompositeOperator::Atop => Composite::Atop,
                                CompositeOperator::Xor => Composite::Xor,
                                CompositeOperator::Arithmetic { k1, k2, k3, k4 } => {
                                    Composite::Arithmetic([k1, k2, k3, k4])
                                }
                            },
                            linear,
                        },
                    },
                    Kind::DisplacementMap(map) => Operation::Displacement {
                        source: input(map.input1())?,
                        map: input(map.input2())?,
                        scale: map.scale(),
                        channels: [map.x_channel_selector(), map.y_channel_selector()].map(
                            |channel| match channel {
                                ColorChannel::R => 0,
                                ColorChannel::G => 1,
                                ColorChannel::B => 2,
                                ColorChannel::A => 3,
                            },
                        ),
                        linear,
                    },
                    Kind::Morphology(morphology) => Operation::Morphology {
                        source: input(morphology.input())?,
                        radius: Vec2::new(morphology.radius_x().get(), morphology.radius_y().get()),
                        erode: morphology.operator() == MorphologyOperator::Erode,
                    },
                    Kind::DiffuseLighting(spec) => {
                        let color = spec.lighting_color();
                        Operation::Lighting {
                            source: input(spec.input())?,
                            light: LayerLight {
                                source: light_source(spec.light_source()),
                                color: Color::from_rgb8(color.red, color.green, color.blue),
                                surface_scale: spec.surface_scale(),
                                strength: spec.diffuse_constant(),
                                specular_exponent: None,
                                linear,
                            },
                            filter_region: region,
                        }
                    }
                    Kind::SpecularLighting(spec) => {
                        let color = spec.lighting_color();
                        Operation::Lighting {
                            source: input(spec.input())?,
                            light: LayerLight {
                                source: light_source(spec.light_source()),
                                color: Color::from_rgb8(color.red, color.green, color.blue),
                                surface_scale: spec.surface_scale(),
                                strength: spec.specular_constant(),
                                specular_exponent: Some(spec.specular_exponent()),
                                linear,
                            },
                            filter_region: region,
                        }
                    }
                    Kind::Turbulence(noise) => Operation::Turbulence {
                        frequency: Vec2::new(
                            noise.base_frequency_x().get(),
                            noise.base_frequency_y().get(),
                        ),
                        octaves: noise.num_octaves(),
                        fractal: noise.kind() == TurbulenceKind::FractalNoise,
                        linear,
                        stitch: noise.stitch_tiles(),
                        lattice: LayerValues::new(panko::math::noise::svg_lattice(noise.seed())),
                    },
                    Kind::Image(_) => Operation::Image {
                        filter: Arc::clone(filter),
                        index,
                        origin: Vec2::new(rect.left(), rect.top()),
                    },
                    other => return Err(format!("Unsupported SVG filter primitive: {other:?}")),
                };
                plan.output = plan.add(
                    crop,
                    if crop.is_some() {
                        operation
                    } else {
                        Operation::Empty
                    },
                )?;
                references.insert(primitive.result(), plan.output);
            }
        }
        Ok(plan)
    }

    fn add(&mut self, crop: Option<Rect>, operation: Operation) -> Result<usize, String> {
        let work = |i: usize| self.stages[i].work;
        let work = 1 + match &operation {
            Operation::Source
            | Operation::Empty
            | Operation::Flood(_)
            | Operation::Image { .. }
            | Operation::Turbulence { .. } => 0,
            Operation::Effect(source, _)
            | Operation::Lighting { source, .. }
            | Operation::Region(source)
            | Operation::Blur { source, .. }
            | Operation::Offset(source, _)
            | Operation::Morphology { source, .. } => work(*source),
            Operation::Merge(inputs) => inputs.iter().map(|&input| work(input)).sum(),
            Operation::Pair {
                source, backdrop, ..
            }
            | Operation::Displacement {
                source,
                map: backdrop,
                ..
            } => work(*source) + work(*backdrop),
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
        let layer = |index, effect| {
            canvas.save_layer_with(1., effect);
            self.stage(canvas, index, content);
            canvas.restore();
        };
        match operation {
            Operation::Source => unreachable!("source renders directly"),
            Operation::Empty => (),
            Operation::Region(source) => self.stage(canvas, *source, content),
            Operation::Effect(source, effect) => {
                let affects_empty = match effect {
                    LayerEffect::ColorMatrix { rows, .. } => rows[3][4] > 0.,
                    LayerEffect::ComponentTransfer { .. } => true,
                    _ => false,
                };
                if let Some(crop) = crop.filter(|_| affects_empty) {
                    canvas.save_layer_in(crop, effect.clone());
                    self.stage(canvas, *source, content);
                    canvas.restore();
                } else {
                    layer(*source, effect.clone());
                }
            }
            Operation::Lighting {
                source,
                light,
                filter_region,
            } => {
                if let Some(crop) = crop {
                    let to_local = canvas.local_to_device().inverse();
                    let halo = to_local.matrix2.x_axis.abs() + to_local.matrix2.y_axis.abs();
                    if let Some(input) = crop.inflate(halo.x, halo.y).intersection(filter_region) {
                        canvas.save_layer_in(
                            input,
                            LayerEffect::Lighting {
                                light: *light,
                                to_local,
                            },
                        );
                        self.stage(canvas, *source, content);
                        canvas.restore();
                    }
                }
            }
            Operation::Offset(source, offset) => layer(
                *source,
                LayerEffect::Offset(canvas.local_to_device().transform_vector2(*offset)),
            ),
            Operation::Blur {
                source,
                deviation,
                linear,
            } => {
                let transform = canvas.local_to_device().matrix2;
                canvas.save_layer_with(
                    1.,
                    LayerEffect::DirectionalBlur {
                        sigma: transform.y_axis * deviation.y,
                        linear: *linear,
                    },
                );
                layer(
                    *source,
                    LayerEffect::DirectionalBlur {
                        sigma: transform.x_axis * deviation.x,
                        linear: *linear,
                    },
                );
                canvas.restore();
            }
            Operation::Flood(color) => {
                if let Some(rect) = crop {
                    canvas.rect(rect, Corners::Round(0.), *color);
                }
            }
            Operation::Merge(inputs) => {
                for &index in inputs {
                    self.stage(canvas, index, content);
                }
            }
            Operation::Pair {
                source,
                backdrop,
                effect,
            } => {
                self.stage(canvas, *backdrop, content);
                if let Some(crop) = crop {
                    canvas.save_layer_in(crop, effect.clone());
                    self.stage(canvas, *source, content);
                    canvas.restore();
                }
            }
            Operation::Displacement {
                source,
                map,
                scale,
                channels,
                linear,
            } => {
                let transform = canvas.local_to_device().matrix2;
                let axes = [transform.x_axis * *scale, transform.y_axis * *scale];
                self.stage(canvas, *map, content);
                if let Some(crop) = crop {
                    let pad = scale.abs() * 0.5;
                    canvas.save_layer_in(
                        crop.inflate(pad, pad),
                        LayerEffect::DisplacementMap {
                            axes,
                            channels: *channels,
                            linear: *linear,
                        },
                    );
                    self.stage(canvas, *source, content);
                    canvas.restore();
                }
            }
            Operation::Morphology {
                source,
                radius,
                erode,
            } => {
                let transform = canvas.local_to_device().matrix2;
                canvas.morphology(
                    [transform.x_axis * radius.x, transform.y_axis * radius.y],
                    *erode,
                    || self.stage(canvas, *source, content),
                );
            }
            Operation::Turbulence {
                frequency,
                octaves,
                fractal,
                linear,
                stitch,
                lattice,
            } => {
                if let Some(bounds) = crop {
                    canvas.save_layer_in(
                        bounds,
                        LayerEffect::Turbulence {
                            to_local: canvas.local_to_device().inverse(),
                            frequency: *frequency,
                            tile: stitch.then_some(bounds),
                            octaves: *octaves,
                            fractal: *fractal,
                            linear: *linear,
                            lattice: lattice.clone(),
                        },
                    );
                    canvas.restore();
                }
            }
            Operation::Image {
                filter,
                index,
                origin,
            } => {
                let Kind::Image(image) = filter.primitives()[*index].kind() else {
                    unreachable!("normalized SVG filter image")
                };
                canvas.save();
                canvas.transform(panko::Affine2::from_translation(*origin));
                content(Some(image.root()));
                canvas.restore();
            }
        }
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
        TransferFunction::Gamma {
            amplitude,
            exponent,
            offset,
        } => [2., *amplitude, *exponent, *offset],
        TransferFunction::Table(table) | TransferFunction::Discrete(table) => {
            if table.is_empty() {
                return [0.; 4];
            }
            let start = values.len();
            values.extend_from_slice(table);
            let mode = if matches!(function, TransferFunction::Table(_)) {
                3.
            } else {
                4.
            };
            [mode, start as f32, table.len() as f32, 0.]
        }
    }
}

fn light_source(source: usvg::filter::LightSource) -> LightSource {
    use usvg::filter::LightSource as Svg;
    match source {
        Svg::DistantLight(light) => {
            let (azimuth_sin, azimuth_cos) = light.azimuth.to_radians().sin_cos();
            let (elevation_sin, elevation_cos) = light.elevation.to_radians().sin_cos();
            LightSource::Distant(Vec3::new(
                azimuth_cos * elevation_cos,
                azimuth_sin * elevation_cos,
                elevation_sin,
            ))
        }
        Svg::PointLight(light) => LightSource::Point(Vec3::new(light.x, light.y, light.z)),
        Svg::SpotLight(light) => {
            let position = Vec3::new(light.x, light.y, light.z);
            let target = Vec3::new(light.points_at_x, light.points_at_y, light.points_at_z);
            LightSource::Spot {
                position,
                direction: (target - position).normalize_or_zero(),
                exponent: light.specular_exponent.get(),
                cone_cosine: light
                    .limiting_cone_angle
                    .map_or(0., |angle| angle.to_radians().cos())
                    .max(0.),
            }
        }
    }
}
