//! AOSP-faithful text selection handles, magnifier loupe, and floating action toolbar.
use std::hash::Hash;

use ika::{
    draw::{Corners, FillRule, Path},
    gpu::{
        canvas::Canvas,
        scene::{Backdrop, Material},
    },
};
use lyon_path::math::point;
use panko::{Color, Vec2, vec2};
use panko_geometry::Rect;

use crate::{
    Button, ButtonStyle, Frame, Theme,
    button::Radius,
    canvas::{FontId, ika_rect},
    math::{floating_toolbar_bounds, magnifier_bounds},
};

use super::touch::{
    CaretAnchor, FLOATING_TOOLBAR_HEIGHT, HANDLE_VISUAL_SIZE, HandleKind, MAGNIFIER_SIZE,
    MAGNIFIER_VERTICAL_OFFSET, MAGNIFIER_ZOOM, OverlaySnapshot,
};

const KAPPA: f32 = 0.552_284_8;
const TOOLBAR_BUTTON_PAD_X: f32 = 14.0;
const TOOLBAR_INSET_X: f32 = 6.0;
const TOOLBAR_GAP: f32 = 2.0;

#[derive(Clone, Copy)]
pub struct ToolbarItem<'a, A> {
    pub label: &'a str,
    pub action: A,
}

/// Draw the unified AOSP text overlay (handles, magnifier, and floating toolbar)
/// in top-level window coordinates so nothing is clipped by scrolled entries.
pub fn draw_text_overlay<A: Copy + Eq + Hash, T: Theme>(
    frame: &mut Frame<'_, A, T>,
    viewport: Rect,
    overlay: &OverlaySnapshot,
    toolbar: &[ToolbarItem<'_, A>],
) -> Option<Rect> {
    let accent = overlay.accent.unwrap_or_else(|| frame.colors().primary);
    let canvas = frame.painter.canvas();
    if let Some(anchor) = overlay.start_handle {
        draw_handle(canvas, anchor, HandleKind::Start, accent);
    }
    if let Some(anchor) = overlay.end_handle {
        draw_handle(canvas, anchor, HandleKind::End, accent);
    }
    if let Some(anchor) = overlay.insertion_handle {
        draw_handle(canvas, anchor, HandleKind::Insertion, accent);
    }
    if let Some(source) = overlay.magnifier {
        draw_magnifier(frame, viewport, source);
    }
    if let Some(anchor) = overlay.toolbar_anchor
        && !toolbar.is_empty()
    {
        let clearance = if overlay.has_handles() {
            HANDLE_VISUAL_SIZE + 4.0
        } else {
            0.0
        };
        return Some(draw_floating_toolbar(
            frame, viewport, anchor, clearance, toolbar,
        ));
    }
    None
}

fn draw_handle(canvas: &Canvas, anchor: CaretAnchor, kind: HandleKind, color: Color) {
    // Compose paints a single tinted shape. The blinking caret belongs to the field.
    canvas.fill(&teardrop_path(anchor, kind), color, FillRule::NonZero);
}

/// Build a Compose teardrop anchored with its sharp tip at `anchor.bottom`,
/// properly oriented for horizontal (LTR/RTL), rotated, and vertical text.
fn teardrop_path(anchor: CaretAnchor, kind: HandleKind) -> Path {
    let r = match kind {
        HandleKind::Insertion => HANDLE_VISUAL_SIZE / (1.0 + std::f32::consts::SQRT_2),
        HandleKind::Start | HandleKind::End => HANDLE_VISUAL_SIZE * 0.5,
    };
    let k = r * KAPPA;
    let origin = anchor.bottom;
    let (right, down) = (anchor.right(), anchor.down());
    let map = |x: f32, y: f32| {
        let (lx, ly) = match kind {
            HandleKind::Insertion => {
                // Rotate the left teardrop by -45 deg around (0, 0) so the tip points along -down.
                let c = std::f32::consts::FRAC_1_SQRT_2;
                ((x + y) * c, (y - x) * c)
            }
            HandleKind::Start | HandleKind::End => {
                if anchor.points_left(kind) {
                    (x, y)
                } else {
                    (-x, y)
                }
            }
        };
        let p = origin + right * lx + down * ly;
        point(p.x, p.y)
    };
    // Canonical left teardrop: sharp corner at (0, 0), circle centered at (-r, r) with radius r.
    let mut b = Path::builder();
    b.begin(map(0.0, 0.0));
    b.line_to(map(0.0, r));
    b.cubic_bezier_to(map(0.0, r + k), map(-r + k, 2.0 * r), map(-r, 2.0 * r));
    b.cubic_bezier_to(map(-r - k, 2.0 * r), map(-2.0 * r, r + k), map(-2.0 * r, r));
    b.cubic_bezier_to(map(-2.0 * r, r - k), map(-r - k, 0.0), map(-r, 0.0));
    b.line_to(map(0.0, 0.0));
    b.end(true);
    b.build()
}

fn draw_magnifier<A: Copy + Eq + Hash, T: Theme>(
    frame: &Frame<'_, A, T>,
    viewport: Rect,
    source: Vec2,
) {
    let bounds = magnifier_bounds(viewport, source, MAGNIFIER_SIZE, MAGNIFIER_VERTICAL_OFFSET);
    let style = frame.theme.dropdown_style();
    let radius = style.radius.clamp(4.0, 12.0);
    let corners = Corners::Round(radius);
    let canvas = frame.painter.canvas();
    frame
        .painter
        .offset_shadows(bounds, radius, Color::<f32>::BLACK, style.shadows);
    let to_device = canvas.local_to_device();
    let src_px = to_device.transform_point2(source);
    let dst_px = to_device.transform_point2(bounds.center());
    canvas.material(
        ika_rect(bounds),
        corners,
        Material {
            wgsl: include_str!("magnifier.wgsl"),
            inputs: [
                [src_px.x, src_px.y, MAGNIFIER_ZOOM, 0.0],
                [dst_px.x, dst_px.y, 0.0, 0.0],
                [0.0; 4],
                [0.0; 4],
            ],
            backdrop: Some(Backdrop::Raw),
        },
    );
    frame
        .painter
        .stroke_inside(bounds, radius, 1.0, style.border);
}

fn draw_floating_toolbar<A: Copy + Eq + Hash, T: Theme>(
    frame: &mut Frame<'_, A, T>,
    viewport: Rect,
    anchor: Rect,
    handle_clearance: f32,
    items: &[ToolbarItem<'_, A>],
) -> Rect {
    let font = FontId::label().semibold();
    let mut widths = Vec::with_capacity(items.len());
    let mut total_w = TOOLBAR_INSET_X * 2.0;
    for (i, item) in items.iter().enumerate() {
        let w = (font.width(item.label).ceil() + TOOLBAR_BUTTON_PAD_X * 2.0).max(52.0);
        widths.push(w);
        total_w += w + if i > 0 { TOOLBAR_GAP } else { 0.0 };
    }
    let max_w = (viewport.width() - 32.0).max(80.0);
    let scale_x = if total_w > max_w {
        max_w / total_w
    } else {
        1.0
    };
    let size = vec2((total_w * scale_x).min(max_w), FLOATING_TOOLBAR_HEIGHT);
    let panel = floating_toolbar_bounds(viewport, anchor, size, handle_clearance);
    let mut style = frame.theme.dropdown_style();
    style.radius = (size.y * 0.5).min(style.radius.max(12.0));
    frame.menu_surface(panel, None, None, &style);

    let mut x = panel.left() + TOOLBAR_INSET_X * scale_x;
    for (item, w) in items.iter().zip(widths) {
        let bw = w * scale_x;
        let rect = Rect::from_xywh(x, panel.top(), bw, panel.height());
        frame.draw(
            Button::new(item.label, item.action)
                .style(ButtonStyle::TEXT)
                .radius(Radius::Full)
                .font(font),
            rect,
        );
        if let Some(target) = frame.last_target(item.action) {
            target.tab_stop = false;
        }
        x += bw + TOOLBAR_GAP * scale_x;
    }
    panel
}
