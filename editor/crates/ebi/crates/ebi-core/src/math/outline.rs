//! SVG path parsing, formatting, and sub-character ink-component decomposition.
use crate::{TextSegment, Type, verify::Bounds};
use ika::draw;
use serde::{Deserialize, Serialize};
use svgtypes::{SimplePathSegment, SimplifyingPathParser};

pub const MAX_OUTLINE_SEGMENTS: usize = 16_384;
const MAX_FLATTEN_EDGES: usize = 4096;
const MAX_COORD: f64 = f32::MAX as f64 / 8.;
const EPS: f64 = 1e-6;
const BBOX_EPS: f64 = 1e-3;

/// Hash the SVG commands and exact coordinates without formatting an outline as JSON.
pub fn fingerprint(segments: &[TextSegment]) -> String {
    use std::io::{BufWriter, Write};
    let mut hash = shrimply_resource_pipeline::fingerprint::Writer::default();
    {
        let mut out = BufWriter::new(&mut hash);
        for segment in segments {
            let (command, points): (u8, &[_]) = match *segment {
                TextSegment::Move(p) => (b'M', &[p]),
                TextSegment::Line(p) => (b'L', &[p]),
                TextSegment::Curve(a, b, c) => (b'C', &[a, b, c]),
                TextSegment::Close => (b'Z', &[]),
            };
            out.write_all(&[command]).expect("outline digest");
            for value in points.iter().flatten() {
                out.write_all(&value.to_le_bytes()).expect("outline digest");
            }
        }
        out.flush().expect("outline digest");
    }
    hash.finish()
}

define_string_enum! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub enum SplitMode ("SplitMode", OPTIONS) {
        #[default]
        Components => "components",
        Contours => "contours",
    }
}

define_string_enum! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub enum TextAlign ("TextAlign", OPTIONS) {
        #[default]
        Left => "left",
        Center => "center",
        Right => "right",
    }
}

/// One decomposed vector part in centered local coordinates plus its original center and size.
#[derive(Clone, Debug, PartialEq)]
pub struct DecomposedPart {
    pub segments: Vec<TextSegment>,
    pub center: [f64; 2],
    pub size: [f64; 2],
    pub contours: usize,
}

pub fn bounds_type() -> Type {
    let pt = crate::math::path::point_type();
    Type::record([("min", pt.clone()), ("max", pt)])
}

pub fn part_type() -> Type {
    let pt = crate::math::path::point_type();
    let int = crate::math::cast::Cast::Int.result_type();
    Type::record([
        ("text", Type::String),
        ("glyph_index", int.clone()),
        ("part_index", int.clone()),
        ("position", pt.clone()),
        ("size", pt),
        ("bounds", bounds_type()),
        ("path", Type::String),
        ("contours", int),
    ])
}

pub fn glyph_type() -> Type {
    let pt = crate::math::path::point_type();
    let int = crate::math::cast::Cast::Int.result_type();
    Type::record([
        ("text", Type::String),
        ("index", int.clone()),
        ("character", int.clone()),
        ("line", int),
        ("position", pt.clone()),
        ("size", pt),
        ("advance", Type::length()),
        ("path", Type::String),
        ("parts", Type::list(part_type())),
    ])
}

pub fn shaped_text_type() -> Type {
    Type::record([
        ("width", Type::length()),
        ("height", Type::length()),
        ("baseline", Type::length()),
        ("glyphs", Type::list(glyph_type())),
        ("parts", Type::list(part_type())),
    ])
}

fn check_point(x: f64, y: f64) -> Result<[f64; 2], String> {
    if !x.is_finite() || !y.is_finite() || x.abs() > MAX_COORD || y.abs() > MAX_COORD {
        return Err("Outline path coordinates must be finite and within renderer range".into());
    }
    Ok([x, y])
}

/// Parse an SVG path `d` string into absolute cubic/line `TextSegment`s.
pub fn parse_svg_path(d: &str, max_segments: usize) -> Result<Vec<TextSegment>, String> {
    let limit = max_segments.min(MAX_OUTLINE_SEGMENTS);
    let mut out = Vec::new();
    let mut current = [0.0f64; 2];
    let mut start = [0.0f64; 2];
    let mut has_draw = false;
    let mut needs_move = true;
    let push = |out: &mut Vec<TextSegment>, seg: TextSegment| -> Result<(), String> {
        if out.len() >= limit {
            return Err(format!("Outline path exceeds its {limit}-segment budget"));
        }
        out.push(seg);
        Ok(())
    };
    for item in SimplifyingPathParser::from(d) {
        let seg = item.map_err(|e| format!("invalid SVG path: {e}"))?;
        match seg {
            SimplePathSegment::MoveTo { x, y } => {
                let p = check_point(x, y)?;
                current = p;
                start = p;
                needs_move = false;
                push(&mut out, TextSegment::Move(p))?;
            }
            SimplePathSegment::LineTo { x, y } => {
                if needs_move {
                    push(&mut out, TextSegment::Move(start))?;
                    needs_move = false;
                }
                let p = check_point(x, y)?;
                current = p;
                has_draw = true;
                push(&mut out, TextSegment::Line(p))?;
            }
            SimplePathSegment::Quadratic { x1, y1, x, y } => {
                if needs_move {
                    push(&mut out, TextSegment::Move(start))?;
                    needs_move = false;
                }
                let q = check_point(x1, y1)?;
                let end = check_point(x, y)?;
                let c1 = [
                    current[0] + (q[0] - current[0]) * (2. / 3.),
                    current[1] + (q[1] - current[1]) * (2. / 3.),
                ];
                let c2 = [
                    end[0] + (q[0] - end[0]) * (2. / 3.),
                    end[1] + (q[1] - end[1]) * (2. / 3.),
                ];
                current = end;
                has_draw = true;
                push(&mut out, TextSegment::Curve(c1, c2, end))?;
            }
            SimplePathSegment::CurveTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => {
                if needs_move {
                    push(&mut out, TextSegment::Move(start))?;
                    needs_move = false;
                }
                let c1 = check_point(x1, y1)?;
                let c2 = check_point(x2, y2)?;
                let end = check_point(x, y)?;
                current = end;
                has_draw = true;
                push(&mut out, TextSegment::Curve(c1, c2, end))?;
            }
            SimplePathSegment::ClosePath => {
                current = start;
                needs_move = true;
                push(&mut out, TextSegment::Close)?;
            }
        }
    }
    if !has_draw {
        return Err("Outline requires a nonempty SVG path".into());
    }
    Ok(out)
}

/// Format `TextSegment`s as a standard SVG `d` string.
pub fn format_svg_path(segments: &[TextSegment]) -> String {
    let mut out = String::new();
    ika::fonts::write_svg_path(&mut out, segments, |p| p);
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

pub fn translate(segments: &[TextSegment], offset: [f64; 2]) -> Vec<TextSegment> {
    let shift = |[x, y]: [f64; 2]| [x + offset[0], y + offset[1]];
    segments
        .iter()
        .map(|seg| match seg {
            TextSegment::Move(p) => TextSegment::Move(shift(*p)),
            TextSegment::Line(p) => TextSegment::Line(shift(*p)),
            TextSegment::Curve(a, b, c) => TextSegment::Curve(shift(*a), shift(*b), shift(*c)),
            TextSegment::Close => TextSegment::Close,
        })
        .collect()
}

pub fn bounds(segments: &[TextSegment]) -> Bounds {
    crate::math::path::bounds(&draw::outline(segments))
}

/// Center `segments` around `[0, 0]`, returning `(centered, original_center, size)`.
pub fn center_segments(segments: &[TextSegment]) -> (Vec<TextSegment>, [f64; 2], [f64; 2]) {
    let b = bounds(segments);
    let center = [
        (b.min.values[0] + b.max.values[0]) * 0.5,
        (b.min.values[1] + b.max.values[1]) * 0.5,
    ];
    let size = [
        b.max.values[0] - b.min.values[0],
        b.max.values[1] - b.min.values[1],
    ];
    (translate(segments, [-center[0], -center[1]]), center, size)
}

/// Split raw `TextSegment`s into individual closed subpaths (dropping empty/move-only subpaths).
pub fn split_contours(segments: &[TextSegment]) -> Vec<Vec<TextSegment>> {
    let mut contours = Vec::new();
    let mut current = Vec::new();
    let mut has_draw = false;
    let flush = |contours: &mut Vec<Vec<TextSegment>>,
                 current: &mut Vec<TextSegment>,
                 has_draw: &mut bool| {
        if *has_draw && !current.is_empty() {
            if !matches!(current.last(), Some(TextSegment::Close)) {
                current.push(TextSegment::Close);
            }
            contours.push(std::mem::take(current));
        } else {
            current.clear();
        }
        *has_draw = false;
    };
    for seg in segments {
        match seg {
            TextSegment::Move(_) => {
                flush(&mut contours, &mut current, &mut has_draw);
                current.push(seg.clone());
            }
            TextSegment::Line(_) | TextSegment::Curve(..) => {
                if !current.is_empty() {
                    has_draw = true;
                    current.push(seg.clone());
                }
            }
            TextSegment::Close => {
                if has_draw {
                    current.push(TextSegment::Close);
                    flush(&mut contours, &mut current, &mut has_draw);
                } else {
                    current.clear();
                }
            }
        }
    }
    flush(&mut contours, &mut current, &mut has_draw);
    contours
}

struct AnalyzedContour {
    segments: Vec<TextSegment>,
    poly: Vec<[f64; 2]>,
    bbox: [f64; 4],
    signed_area: f64,
    abs_area: f64,
}

fn analyze_contour(segments: Vec<TextSegment>) -> Result<Option<AnalyzedContour>, String> {
    let path = draw::outline(&segments);
    let b = draw::bounds(&path);
    let bbox = [
        f64::from(b.min.x),
        f64::from(b.min.y),
        f64::from(b.max.x),
        f64::from(b.max.y),
    ];
    let diag = (bbox[2] - bbox[0]).hypot(bbox[3] - bbox[1]);
    if !diag.is_finite() || diag <= EPS {
        return Ok(None);
    }
    // `draw::path_edges` flattens at tolerance `(0.025 / scale).max(0.001)`.
    let tol = ((diag * 0.005) as f32).clamp(0.01, 0.5);
    let scale = (0.025 / tol).max(0.001);
    let edges = draw::path_edges(&path, scale, MAX_FLATTEN_EDGES, true)?;
    let mut poly = Vec::with_capacity(edges.len());
    for [x, y, _, _] in edges {
        let p = [f64::from(x), f64::from(y)];
        if poly
            .last()
            .is_none_or(|&prev: &[f64; 2]| (prev[0] - p[0]).hypot(prev[1] - p[1]) > EPS)
        {
            poly.push(p);
        }
    }
    if poly.len() > 2
        && (poly[0][0] - poly[poly.len() - 1][0]).hypot(poly[0][1] - poly[poly.len() - 1][1]) <= EPS
    {
        poly.pop();
    }
    if poly.len() < 3 {
        return Ok(None);
    }
    let mut area2 = 0.0;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        area2 += a[0] * b[1] - b[0] * a[1];
    }
    let signed_area = area2 * 0.5;
    let abs_area = signed_area.abs();
    if abs_area <= 1e-9 {
        return Ok(None);
    }
    Ok(Some(AnalyzedContour {
        segments,
        poly,
        bbox,
        signed_area,
        abs_area,
    }))
}

fn bbox_contains(outer: [f64; 4], inner: [f64; 4]) -> bool {
    outer[0] <= inner[0] + BBOX_EPS
        && outer[1] <= inner[1] + BBOX_EPS
        && outer[2] >= inner[2] - BBOX_EPS
        && outer[3] >= inner[3] - BBOX_EPS
}

fn bbox_overlaps(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] <= b[2] + BBOX_EPS
        && a[2] >= b[0] - BBOX_EPS
        && a[1] <= b[3] + BBOX_EPS
        && a[3] >= b[1] - BBOX_EPS
}

fn point_on_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> bool {
    let abx = b[0] - a[0];
    let aby = b[1] - a[1];
    let len2 = abx * abx + aby * aby;
    if len2 <= EPS * EPS {
        return (p[0] - a[0]).hypot(p[1] - a[1]) <= EPS;
    }
    let apx = p[0] - a[0];
    let apy = p[1] - a[1];
    let t = (apx * abx + apy * aby) / len2;
    if !(-EPS..=1. + EPS).contains(&t) {
        return false;
    }
    let cx = a[0] + abx * t.clamp(0., 1.);
    let cy = a[1] + aby * t.clamp(0., 1.);
    (p[0] - cx).hypot(p[1] - cy) <= 1e-4
}

fn point_on_polygon(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    for i in 0..poly.len() {
        if point_on_segment(p, poly[i], poly[(i + 1) % poly.len()]) {
            return true;
        }
    }
    false
}

fn point_in_polygon(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let mut inside = false;
    let n = poly.len();
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x_cross = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if p[0] < x_cross {
                inside = !inside;
            }
        }
    }
    inside
}

fn cross(o: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

fn segments_properly_intersect(a1: [f64; 2], a2: [f64; 2], b1: [f64; 2], b2: [f64; 2]) -> bool {
    let d1 = cross(a1, a2, b1);
    let d2 = cross(a1, a2, b2);
    let d3 = cross(b1, b2, a1);
    let d4 = cross(b1, b2, a2);
    ((d1 > EPS && d2 < -EPS) || (d1 < -EPS && d2 > EPS))
        && ((d3 > EPS && d4 < -EPS) || (d3 < -EPS && d4 > EPS))
}

fn polygons_cross(a: &[[f64; 2]], b: &[[f64; 2]]) -> bool {
    for i in 0..a.len() {
        let a1 = a[i];
        let a2 = a[(i + 1) % a.len()];
        let a_min_x = a1[0].min(a2[0]);
        let a_max_x = a1[0].max(a2[0]);
        let a_min_y = a1[1].min(a2[1]);
        let a_max_y = a1[1].max(a2[1]);
        for j in 0..b.len() {
            let b1 = b[j];
            let b2 = b[(j + 1) % b.len()];
            if a_max_x < b1[0].min(b2[0]) - EPS
                || b1[0].max(b2[0]) < a_min_x - EPS
                || a_max_y < b1[1].min(b2[1]) - EPS
                || b1[1].max(b2[1]) < a_min_y - EPS
            {
                continue;
            }
            if segments_properly_intersect(a1, a2, b1, b2) {
                return true;
            }
        }
    }
    false
}

fn sample_points(poly: &[[f64; 2]]) -> impl Iterator<Item = [f64; 2]> + '_ {
    (0..poly.len()).flat_map(|i| {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        [a, [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5]]
    })
}

fn contour_contains(outer: &AnalyzedContour, inner: &AnalyzedContour) -> bool {
    if outer.abs_area <= inner.abs_area || !bbox_contains(outer.bbox, inner.bbox) {
        return false;
    }
    if polygons_cross(&outer.poly, &inner.poly) {
        return false;
    }
    let mut found_inside = false;
    for pt in sample_points(&inner.poly) {
        if point_on_polygon(pt, &outer.poly) {
            continue;
        }
        if !point_in_polygon(pt, &outer.poly) {
            return false;
        }
        found_inside = true;
    }
    found_inside
}

struct InkGroup {
    solids: Vec<usize>,
    holes: Vec<usize>,
    bbox: [f64; 4],
}

impl InkGroup {
    fn contains_strict_ink_point(&self, pt: [f64; 2], contours: &[AnalyzedContour]) -> bool {
        let in_solid = self.solids.iter().any(|&i| {
            !point_on_polygon(pt, &contours[i].poly) && point_in_polygon(pt, &contours[i].poly)
        });
        if !in_solid {
            return false;
        }
        !self.holes.iter().any(|&h| {
            point_in_polygon(pt, &contours[h].poly) || point_on_polygon(pt, &contours[h].poly)
        })
    }

    fn has_point_in(&self, other: &Self, contours: &[AnalyzedContour]) -> bool {
        self.solids.iter().any(|&s| {
            bbox_overlaps(contours[s].bbox, other.bbox)
                && sample_points(&contours[s].poly)
                    .any(|pt| other.contains_strict_ink_point(pt, contours))
        })
    }

    fn intersects(&self, other: &Self, contours: &[AnalyzedContour]) -> bool {
        if !bbox_overlaps(self.bbox, other.bbox) {
            return false;
        }
        for &si in &self.solids {
            for &sj in &other.solids {
                if bbox_overlaps(contours[si].bbox, contours[sj].bbox)
                    && polygons_cross(&contours[si].poly, &contours[sj].poly)
                {
                    return true;
                }
            }
        }
        other.has_point_in(self, contours) || self.has_point_in(other, contours)
    }
}

fn find(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

fn union_bbox(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

fn quantize(v: f64) -> i64 {
    (v * 100.).round() as i64
}

fn build_part(segments: &[TextSegment], contours: usize) -> DecomposedPart {
    let (centered, center, size) = center_segments(segments);
    DecomposedPart {
        segments: centered,
        center,
        size,
        contours,
    }
}

/// Decompose a glyph outline into sub-character parts, sorted top-to-bottom then left-to-right.
pub fn decompose(segments: &[TextSegment], mode: SplitMode) -> Result<Vec<DecomposedPart>, String> {
    let raw = split_contours(segments);
    if raw.is_empty() {
        return Ok(Vec::new());
    }
    let mut contours = Vec::with_capacity(raw.len());
    for contour in raw {
        if let Some(analyzed) = analyze_contour(contour)? {
            contours.push(analyzed);
        }
    }
    if contours.is_empty() {
        return Ok(Vec::new());
    }
    let mut parts = match mode {
        SplitMode::Contours => contours
            .into_iter()
            .map(|c| build_part(&c.segments, 1))
            .collect::<Vec<_>>(),
        SplitMode::Components => {
            let n = contours.len();
            // Process largest contours first so every parent is classified before its children.
            let mut order: Vec<usize> = (0..n).collect();
            order.sort_by(|&a, &b| contours[b].abs_area.total_cmp(&contours[a].abs_area));

            // Walking predecessors in reverse hits the smallest enclosing contour first.
            let mut direct_parent = vec![None::<usize>; n];
            for (pos, &child) in order.iter().enumerate() {
                direct_parent[child] = order[..pos]
                    .iter()
                    .rev()
                    .copied()
                    .find(|&cand| contour_contains(&contours[cand], &contours[child]));
            }

            let mut is_hole = vec![false; n];
            let mut group_of = vec![0usize; n];
            let mut groups: Vec<InkGroup> = Vec::new();
            for &idx in &order {
                match direct_parent[idx] {
                    None => {
                        let gid = groups.len();
                        group_of[idx] = gid;
                        groups.push(InkGroup {
                            solids: vec![idx],
                            holes: Vec::new(),
                            bbox: contours[idx].bbox,
                        });
                    }
                    Some(p) if is_hole[p] => {
                        // A contour inside a hole starts a separate solid island (e.g. "回", "®").
                        let gid = groups.len();
                        group_of[idx] = gid;
                        groups.push(InkGroup {
                            solids: vec![idx],
                            holes: Vec::new(),
                            bbox: contours[idx].bbox,
                        });
                    }
                    Some(p) => {
                        let gid = group_of[p];
                        group_of[idx] = gid;
                        if contours[idx].signed_area.signum() != contours[p].signed_area.signum() {
                            is_hole[idx] = true;
                            groups[gid].holes.push(idx);
                        } else {
                            groups[gid].solids.push(idx);
                            groups[gid].bbox = union_bbox(groups[gid].bbox, contours[idx].bbox);
                        }
                    }
                }
            }

            // Merge intersecting solid ink groups (e.g. overlapping strokes in variable fonts).
            let g_count = groups.len();
            let mut uf: Vec<usize> = (0..g_count).collect();
            for i in 0..g_count {
                for j in (i + 1)..g_count {
                    let ri = find(&mut uf, i);
                    let rj = find(&mut uf, j);
                    if ri != rj && groups[i].intersects(&groups[j], &contours) {
                        uf[rj] = ri;
                    }
                }
            }

            let mut merged: Vec<Vec<usize>> = vec![Vec::new(); g_count];
            for (gid, group) in groups.into_iter().enumerate() {
                let root = find(&mut uf, gid);
                merged[root].extend(group.solids);
                merged[root].extend(group.holes);
            }

            let mut out = Vec::new();
            for mut indices in merged {
                if indices.is_empty() {
                    continue;
                }
                indices.sort_unstable();
                let count = indices.len();
                let mut combined = Vec::new();
                for idx in indices {
                    combined.extend_from_slice(&contours[idx].segments);
                }
                out.push(build_part(&combined, count));
            }
            out
        }
    };
    parts.sort_by_key(|p| (quantize(p.center[1]), quantize(p.center[0])));
    Ok(parts)
}
