//! Native vertical (top-to-bottom, vertical-rl) text shaping using `harfrust`.
//!
//! Applies OpenType `vert` substitutions, `vkrn`/`GPOS` vertical positioning, `locl`
//! regional CJK forms, and `vmtx`/`VORG` vertical advances and origins directly without
//! rotating glyphs 90 degrees.
use std::{ops::Range, sync::Arc};

use harfrust::{
    Buffer, ClusterLevel, Direction, Feature, Font as HarfFont, Language, ShapeOptions,
    ShaperFont, Tag,
};
use parley::{Alignment, FontData};
use skrifa::instance::NormalizedCoord;

use super::{layout::effective_locale, shaping};
use crate::Font;

#[derive(Clone)]
pub struct VerticalGlyph {
    pub font: FontData,
    pub id: u32,
    pub position: [f32; 2],
    pub size: f32,
    pub skew: f32,
    pub embolden: bool,
    pub coords: Arc<[NormalizedCoord]>,
    pub cluster: Range<usize>,
    pub advance: f32,
}

#[derive(Clone, Debug)]
pub struct VerticalCluster {
    pub range: Range<usize>,
    pub min: [f32; 2],
    pub max: [f32; 2],
}

#[derive(Clone, Debug)]
pub struct VerticalColumn {
    pub range: Range<usize>,
    pub min_x: f32,
    pub max_x: f32,
    pub min_y: f32,
    pub max_y: f32,
    pub clusters: Vec<VerticalCluster>,
}

#[derive(Clone)]
pub struct VerticalLayout {
    pub width: f32,
    pub height: f32,
    pub glyphs: Vec<VerticalGlyph>,
    pub columns: Vec<VerticalColumn>,
}

struct ResolvedRun {
    range: Range<usize>,
    font: FontData,
    skew: f32,
    embolden: bool,
    coords: Arc<[NormalizedCoord]>,
}

struct PendingCluster {
    range: Range<usize>,
    glyph_range: Range<usize>,
    top_y: f32,
    bottom_y: f32,
}

struct PendingColumn {
    range: Range<usize>,
    glyphs: Vec<VerticalGlyph>,
    clusters: Vec<PendingCluster>,
    height: f32,
}

fn logical_line_ranges(text: &str) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let mut lines = Vec::new();
    let mut start = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'\n' {
            let end = if i > start && bytes[i - 1] == b'\r' {
                i - 1
            } else {
                i
            };
            lines.push(start..end);
            start = i + 1;
        }
    }
    lines.push(start..bytes.len());
    lines
}

fn vertical_features(tracking: f32) -> Vec<Feature> {
    let mut features = vec![Feature::new(Tag::new(b"vkrn"), 1, ..)];
    if tracking.abs() > f32::EPSILON {
        for tag in [b"liga", b"clig", b"dlig", b"hlig"] {
            features.push(Feature::new(Tag::new(tag), 0, ..));
        }
    }
    features
}

pub(crate) fn shape_vertical(
    font: &Font,
    text: &str,
    options: &shaping::Options,
) -> Result<VerticalLayout, String> {
    let font_size = options.size as f32;
    let tracking = options.tracking as f32;
    let line_spacing = options.line_spacing as f32;
    let max_col_height = options.width.map(|w| w as f32).filter(|&w| w > 0.0);

    let mut resolved_runs = Vec::new();
    if !text.is_empty() {
        let resolve_opts = shaping::Options {
            vertical: false,
            alignment: Alignment::Left,
            tracking: 0.0,
            line_spacing: 1.0,
            width: None,
            overflow_wrap: None,
            ..options.clone()
        };
        let para = shaping::paragraph(font, text, &resolve_opts)?;
        for line in para.lines() {
            for run in line.runs() {
                let synthesis = run.synthesis();
                let coords: Arc<[NormalizedCoord]> = run
                    .normalized_coords()
                    .iter()
                    .map(|c| NormalizedCoord::from_bits(c.to_bits()))
                    .collect();
                resolved_runs.push(ResolvedRun {
                    range: run.text_range(),
                    font: run.font().clone(),
                    skew: synthesis.skew().map_or(0.0, |a| a.to_radians().tan()),
                    embolden: synthesis.embolden(),
                    coords,
                });
            }
        }
        resolved_runs.sort_by_key(|r| r.range.start);
    }

    let language = effective_locale(text).and_then(|tag| tag.parse::<Language>().ok());
    let features = vertical_features(tracking);
    let mut buffer = Buffer::new();
    let mut pending_columns: Vec<PendingColumn> = Vec::new();

    for line_range in logical_line_ranges(text) {
        if line_range.is_empty() {
            pending_columns.push(PendingColumn {
                range: line_range,
                glyphs: Vec::new(),
                clusters: Vec::new(),
                height: font_size,
            });
            continue;
        }

        let mut line_glyphs: Vec<VerticalGlyph> = Vec::new();
        let mut line_clusters: Vec<PendingCluster> = Vec::new();
        let mut pen_y = 0.0f32;

        for run in &resolved_runs {
            let start = run.range.start.max(line_range.start);
            let end = run.range.end.min(line_range.end);
            if start >= end {
                continue;
            }
            let (data, _) = run.font.data.clone().into_raw_parts();
            let base = HarfFont::new(data, run.font.index)
                .ok_or_else(|| "invalid font data for vertical shaping".to_owned())?;
            let instance = if run.coords.is_empty() {
                base
            } else {
                base.instance_builder()
                    .normalized_coords(
                        run.coords
                            .iter()
                            .map(|c| harfrust::font::NormalizedCoord::from_bits(c.to_bits())),
                    )
                    .build()
            };

            buffer.clear();
            buffer.set_cluster_level(ClusterLevel::MonotoneCharacters);
            for (byte_offset, ch) in text[start..end].char_indices() {
                buffer.push(ch.into(), (start + byte_offset) as u32);
            }
            buffer.set_pre_context(&text[line_range.start..start]);
            buffer.set_post_context(&text[end..line_range.end]);
            buffer.set_direction(Direction::TopToBottom);
            buffer.set_language(language.clone());
            buffer.guess_segment_properties();

            let shaper_font = ShaperFont::new(&instance);
            harfrust::shape(
                &shaper_font,
                &mut buffer,
                ShapeOptions::new()
                    .features(&features)
                    .point_size(Some(font_size)),
            )
            .map_err(|e| format!("vertical text shaping failed: {e:?}"))?;

            let scale = font_size / f32::from(instance.units_per_em().max(1));
            let infos = buffer.glyph_infos();
            let positions = buffer.glyph_positions();

            let mut idx = 0usize;
            while idx < infos.len() {
                let cluster_start = (infos[idx].cluster as usize).clamp(start, end);
                let mut group_end = idx + 1;
                while group_end < infos.len() && infos[group_end].cluster == infos[idx].cluster {
                    group_end += 1;
                }
                let cluster_end = if group_end < infos.len() {
                    (infos[group_end].cluster as usize).clamp(cluster_start, end)
                } else {
                    end
                };

                let glyph_start = line_glyphs.len();
                let cluster_top = pen_y;
                for i in idx..group_end {
                    let info = infos[i];
                    let pos = positions[i];
                    let gx = pos.x_offset as f32 * scale;
                    let gy = pen_y - pos.y_offset as f32 * scale;
                    let adv_y = -(pos.y_advance as f32) * scale;
                    line_glyphs.push(VerticalGlyph {
                        font: run.font.clone(),
                        id: info.glyph_id,
                        position: [gx, gy],
                        size: font_size,
                        skew: run.skew,
                        embolden: run.embolden,
                        coords: run.coords.clone(),
                        cluster: cluster_start..cluster_end,
                        advance: adv_y,
                    });
                    pen_y += adv_y;
                }
                if tracking != 0.0 {
                    pen_y = (pen_y + tracking).max(cluster_top);
                }
                line_clusters.push(PendingCluster {
                    range: cluster_start..cluster_end,
                    glyph_range: glyph_start..line_glyphs.len(),
                    top_y: cluster_top,
                    bottom_y: pen_y,
                });
                idx = group_end;
            }
        }

        // Remove trailing tracking on the last cluster of the line so alignment is tight.
        if tracking != 0.0
            && let Some(last) = line_clusters.last_mut()
        {
            let natural = last
                .glyph_range
                .clone()
                .map(|g| line_glyphs[g].advance)
                .sum::<f32>();
            last.bottom_y = (last.top_y + natural).max(last.top_y);
            pen_y = last.bottom_y;
        }

        if let Some(limit) = max_col_height {
            let mut col_start = 0usize;
            while col_start < line_clusters.len() {
                let origin_y = line_clusters[col_start].top_y;
                let mut col_end = col_start + 1;
                while col_end < line_clusters.len()
                    && line_clusters[col_end].bottom_y - origin_y <= limit
                {
                    col_end += 1;
                }
                let mut glyphs = Vec::new();
                let mut clusters = Vec::new();
                for c in &line_clusters[col_start..col_end] {
                    let g_start = glyphs.len();
                    for g in &line_glyphs[c.glyph_range.clone()] {
                        let mut shifted = g.clone();
                        shifted.position[1] -= origin_y;
                        glyphs.push(shifted);
                    }
                    clusters.push(PendingCluster {
                        range: c.range.clone(),
                        glyph_range: g_start..glyphs.len(),
                        top_y: c.top_y - origin_y,
                        bottom_y: c.bottom_y - origin_y,
                    });
                }
                let col_range = clusters
                    .first()
                    .map_or(line_range.start, |c| c.range.start)
                    ..clusters
                        .last()
                        .map_or(line_range.end, |c| c.range.end);
                let col_height = clusters.last().map_or(font_size, |c| c.bottom_y);
                pending_columns.push(PendingColumn {
                    range: col_range,
                    glyphs,
                    clusters,
                    height: col_height.max(font_size),
                });
                col_start = col_end;
            }
        } else {
            pending_columns.push(PendingColumn {
                range: line_range,
                glyphs: line_glyphs,
                clusters: line_clusters,
                height: pen_y.max(font_size),
            });
        }
    }

    let col_count = pending_columns.len();
    let col_width = font_size;
    let col_step = (font_size * line_spacing).max(1.0);
    let total_width = if col_count == 0 {
        0.0
    } else {
        (col_count - 1) as f32 * col_step + col_width
    };
    let total_height = pending_columns
        .iter()
        .map(|c| c.height)
        .fold(0.0f32, f32::max);

    let mut glyphs = Vec::new();
    let mut columns = Vec::with_capacity(col_count);

    // Stack columns right-to-left (vertical-rl): column 0 is rightmost.
    for (col_idx, col) in pending_columns.into_iter().enumerate() {
        let min_x = (col_count - 1 - col_idx) as f32 * col_step;
        let max_x = min_x + col_width;
        let center_x = min_x + col_width * 0.5;
        let y_shift = match options.alignment {
            Alignment::Center => (total_height - col.height) * 0.5,
            Alignment::Right | Alignment::End => total_height - col.height,
            Alignment::Left | Alignment::Start | Alignment::Justify => 0.0,
        };
        for mut g in col.glyphs {
            g.position[0] += center_x;
            g.position[1] += y_shift;
            glyphs.push(g);
        }
        let clusters = col
            .clusters
            .into_iter()
            .map(|c| VerticalCluster {
                range: c.range,
                min: [min_x, c.top_y + y_shift],
                max: [max_x, c.bottom_y + y_shift],
            })
            .collect();
        columns.push(VerticalColumn {
            range: col.range,
            min_x,
            max_x,
            min_y: y_shift,
            max_y: y_shift + col.height,
            clusters,
        });
    }

    Ok(VerticalLayout {
        width: total_width,
        height: total_height,
        glyphs,
        columns,
    })
}
