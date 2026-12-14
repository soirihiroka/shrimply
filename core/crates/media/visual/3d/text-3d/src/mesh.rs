use super::*;
use ika_fonts::native as fonts;
use lyon_tessellation::{
    FillOptions, FillRule, FillTessellator, VertexBuffers,
    geometry_builder::{BuffersBuilder, Positions},
    math::{Point, point},
    path::Path as LyonPath,
};
use pango::Alignment;
use panko::Vec2;
use shrimply_scene_3d::{
    ObjMesh,
    extrude::{MeshBuilder, empty_mesh, safe_roundness},
};
use std::fmt;
#[path = "math.rs"]
mod math;
const OUTLINE_TOLERANCE_EM: f32 = 0.01;
const LAYOUT_EM_SIZE: f64 = 1024.0;

pub struct Geometry<'a> {
    pub text: &'a str,
    pub font_families: &'a [FontFamily],
    pub font_style: TextFontStyle,
    pub font_variations: &'a [FontVariation],
    pub font_weight: f32,
    pub h_align: TextHorizontalAlign,
    pub v_align: VerticalAlign,
    pub direction: TextDirection,
    pub font_size: f32,
    pub depth: f32,
    pub roundness: f32,
    pub smoothness: f32,
}

#[derive(Debug)]
pub struct Text3dError(String);

impl fmt::Display for Text3dError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for Text3dError {}

pub fn generate_mesh(geometry: &Geometry<'_>) -> Result<ObjMesh, Text3dError> {
    if geometry.text.trim().is_empty() {
        return Ok(empty_mesh());
    }
    if !geometry.smoothness.is_finite() {
        return Err(Text3dError("3D text smoothness is not finite".to_string()));
    }
    let font_size = geometry.font_size.max(f32::EPSILON);
    let depth = geometry.depth.max(f32::EPSILON);
    let smoothness = geometry
        .smoothness
        .round()
        .clamp(MIN_SMOOTHNESS, MAX_SMOOTHNESS) as u32;
    let roundness = geometry.roundness.clamp(0.0, depth * 0.5);
    if !font_size.is_finite() || !depth.is_finite() || !roundness.is_finite() {
        return Err(Text3dError("3D text geometry is not finite".to_string()));
    }

    let path = outline(geometry)?;
    let tolerance = OUTLINE_TOLERANCE_EM / smoothness as f32;
    let mut fill = VertexBuffers::<Point, u32>::new();
    FillTessellator::new()
        .tessellate_path(
            &path,
            &FillOptions::default()
                .with_fill_rule(FillRule::NonZero)
                .with_tolerance(tolerance),
            &mut BuffersBuilder::new(&mut fill, Positions),
        )
        .map_err(|error| Text3dError(format!("tessellate 3D text caps: {error:?}")))?;
    let contours: Vec<Vec<Vec2>> = math::boundary_contours(&fill)?
        .into_iter()
        .map(|contour| contour.into_iter().map(|p| p * font_size).collect())
        .collect();
    let roundness = safe_roundness(&contours, roundness, false);
    let mut mesh = MeshBuilder::default();
    let half_depth = depth * 0.5;

    for triangle in fill.indices.as_chunks::<3>().0 {
        let points = triangle.map(|idx| {
            let p = fill.vertices[idx as usize];
            Vec2::new(p.x, p.y) * font_size
        });
        mesh.cap(points, half_depth, true);
        mesh.cap(points, -half_depth, false);
    }

    for contour in contours {
        mesh.extrude_contour(&contour, half_depth, roundness, smoothness, false);
    }
    Ok(mesh.finish())
}

fn outline(geometry: &Geometry<'_>) -> Result<LyonPath, Text3dError> {
    let native = fonts::shaping::layout(
        &geometry
            .font_families
            .iter()
            .map(|font| font.name().to_owned())
            .collect::<Vec<_>>()
            .into(),
        geometry.text,
        &fonts::shaping::Options {
            weight: geometry.font_weight.round().clamp(1., 1000.) as i32,
            style: match geometry.font_style {
                TextFontStyle::Normal => pango::Style::Normal,
                TextFontStyle::Italic => pango::Style::Italic,
                TextFontStyle::Oblique => pango::Style::Oblique,
            },
            variations: geometry
                .font_variations
                .iter()
                .filter(|variation| {
                    variation.value.is_finite()
                        && variation.axis.len() == 4
                        && variation.axis.bytes().all(|byte| byte.is_ascii_graphic())
                        && variation.axis != "wght"
                        && variation.axis != "ital"
                })
                .map(|variation| (variation.axis.clone(), variation.value))
                .collect(),
            vertical: geometry.direction == TextDirection::Vertical,
            alignment: match geometry.direction {
                TextDirection::Horizontal => match geometry.h_align {
                    TextHorizontalAlign::Left | TextHorizontalAlign::Fill => Alignment::Left,
                    TextHorizontalAlign::Center => Alignment::Center,
                    TextHorizontalAlign::Right => Alignment::Right,
                },
                TextDirection::Vertical => match geometry.v_align {
                    VerticalAlign::Top => Alignment::Left,
                    VerticalAlign::Middle => Alignment::Center,
                    VerticalAlign::Bottom => Alignment::Right,
                },
            },
            justify: geometry.direction == TextDirection::Horizontal
                && geometry.h_align == TextHorizontalAlign::Fill,
            ..fonts::shaping::Options::new(LAYOUT_EM_SIZE)
        },
    )
    .map_err(Text3dError)?;
    let shaped = native.shaped().map_err(Text3dError)?;
    let min = Vec2::new(
        (shaped.bounds[0] - shaped.origin[0]) as f32,
        (shaped.bounds[1] - shaped.origin[1]) as f32,
    );
    let size = Vec2::new(
        (shaped.bounds[2] - shaped.bounds[0]) as f32,
        (shaped.bounds[3] - shaped.bounds[1]) as f32,
    );
    let anchor = Vec2::new(
        match geometry.h_align {
            TextHorizontalAlign::Left => 0.0,
            TextHorizontalAlign::Center | TextHorizontalAlign::Fill => size.x * 0.5,
            TextHorizontalAlign::Right => size.x,
        },
        match geometry.v_align {
            VerticalAlign::Top => 0.0,
            VerticalAlign::Middle => size.y * 0.5,
            VerticalAlign::Bottom => size.y,
        },
    );
    let convert = |[x, y]: [f64; 2]| {
        point(
            ((x - shaped.origin[0]) as f32 - min.x - anchor.x) / LAYOUT_EM_SIZE as f32,
            -((y - shaped.origin[1]) as f32 - min.y - anchor.y) / LAYOUT_EM_SIZE as f32,
        )
    };
    let mut output = LyonPath::builder();
    let mut open = false;
    for segment in shaped.outline.iter() {
        match segment {
            ika_fonts::TextSegment::Move(to) => {
                if open {
                    output.end(false);
                }
                output.begin(convert(*to));
                open = true;
            }
            ika_fonts::TextSegment::Line(to) => {
                output.line_to(convert(*to));
            }
            ika_fonts::TextSegment::Curve(a, b, to) => {
                output.cubic_bezier_to(convert(*a), convert(*b), convert(*to));
            }
            ika_fonts::TextSegment::Close => {
                output.end(true);
                open = false;
            }
        }
    }
    if open {
        output.end(false);
    }
    Ok(output.build())
}
