use super::*;
use nori::{
    animation::{Instant, Timing, Transition, ease_out_cubic},
    split::{Axis, Drag, Split},
};
use nori_ui::ToolRail;
use shrimply_components_nori::audio_meter;
use shrimply_components_nori::layout::{
    self, INSPECTOR_MIN_WIDTH, MIN_PREVIEW_WIDTH, PANEL_ANIMATION_DURATION_MS,
};
use std::time::Duration;

const TIMELINE_MIN: f32 = shrimply_timeline_nori::tools::MIN_HEIGHT;
const PREVIEW_MIN: f32 = 140.0;
pub const BUTTON: f32 = 34.0;
pub const GAP: f32 = 8.0;

pub struct Panels {
    inspector: Transition,
    timeline: Transition,
    scopes: Transition,
    tools: Transition,
    track_controls: Transition,
    audio_monitor: Transition,
}

impl Panels {
    pub fn new(view: EditorLayout) -> Self {
        Self {
            inspector: Transition::new(f64::from(view.inspector_visible)),
            timeline: Transition::new(f64::from(view.timeline_visible)),
            scopes: Transition::default(),
            tools: Transition::new(f64::from(view.timeline_tools_visible)),
            track_controls: Transition::new(f64::from(view.timeline_track_controls_visible)),
            audio_monitor: Transition::new(f64::from(view.timeline_audio_monitor_visible)),
        }
    }
}

impl Editor {
    pub fn advance_panels(&mut self) -> bool {
        let panels = &mut self.panels;
        let layout = self.panel_layout.get();
        let targets = [
            (&mut panels.inspector, layout.inspector_visible),
            (&mut panels.timeline, layout.timeline_visible),
            (&mut panels.scopes, self.scopes_visible),
            (&mut panels.tools, layout.timeline_tools_visible),
            (
                &mut panels.track_controls,
                layout.timeline_track_controls_visible,
            ),
            (
                &mut panels.audio_monitor,
                layout.timeline_audio_monitor_visible,
            ),
        ];
        if targets
            .iter()
            .all(|(panel, visible)| panel.is_settled(f64::from(*visible)))
        {
            return false;
        }
        let timing = Timing {
            duration: Duration::from_millis(PANEL_ANIMATION_DURATION_MS.into()),
            easing: ease_out_cubic,
        };
        let now = Instant::now();
        let mut animating = false;
        for (panel, visible) in targets {
            animating |= panel.advance(now, f64::from(visible), timing);
        }
        animating
    }
}

pub struct Layout {
    pub body: Rect,
    pub top: Rect,
    pub inspector: Option<nori_ui::Panes>,
    pub inspection: Option<Split>,
    inspection_limits: [f32; 2],
    inspection_handle: bool,
    pub overlay: bool,
    pub timeline: Option<Split>,
    pub preview: Rect,
    pub rail: Option<Rect>,
    pub scopes: Option<Split>,
    pub elements: Option<Split>,
    pub transport: Rect,
    pub track_toolbar: Option<Rect>,
    pub track_controls_progress: f64,
    pub tracks: Option<Rect>,
    pub meter: Option<Rect>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Inspector,
    Inspection,
    Timeline,
    Scopes,
    Elements,
}

/// Only the captured divider owns the preview. Canceling simply drops it.
pub(crate) struct Divider {
    pub panel: Panel,
    pub split: Drag,
    pub extent: Option<f32>,
}

impl Divider {
    pub fn commit(self, editor: &mut Editor) -> Result<(), String> {
        let Some(extent) = self.extent else {
            return Ok(());
        };
        match self.panel {
            Panel::Inspector => {
                preferences::update_editor_layout(&editor.session.preferences, |v| {
                    v.inspector_width = extent
                })?;
            }
            Panel::Timeline => {
                preferences::update_editor_layout(&editor.session.preferences, |v| {
                    v.timeline_fraction = extent
                })?;
            }
            Panel::Scopes => editor.scope_width = extent,
            Panel::Elements => editor.tree_fraction = extent,
            Panel::Inspection => editor.inspection_fraction = Some(extent),
        }
        Ok(())
    }
}

pub fn scope_body(mut bounds: Rect) -> Rect {
    bounds.min.y = (bounds.top() + BUTTON + GAP).min(bounds.bottom());
    bounds
}

fn inspector_body(doc: &InspectorDocument, bounds: Rect, ebi_bar: bool) -> Rect {
    let mut top = bounds.top();
    if doc.categories.len() > 1 {
        top += 12. + BUTTON + 8.;
    }
    if ebi_bar {
        top += BUTTON + 8.;
    }
    Rect::from_min_max(vec2(bounds.left(), top.min(bounds.bottom())), bounds.max)
}

fn has_inspection_bottom(doc: &InspectorDocument) -> bool {
    doc.ebi.is_some()
        || doc
            .categories
            .iter()
            .find(|c| c.icon == shrimply_inspector_core::CategoryIcon::Preview)
            .is_some_and(|c| !c.items.is_empty())
}

pub struct InspectionMetrics {
    pub transport: bool,
    pub bar_height: f32,
    pub preferred: f32,
    pub video_size: Option<Vec2>,
}

impl InspectionMetrics {
    pub fn for_bounds(inspection: &inspect::Inspection, bounds: Rect, info: bool) -> Self {
        use shrimply_project_document::project::ItemKind;
        let kind = shrimply_inspector_core::preview::media_kind(&inspection.target);
        let transport = matches!(kind, Some(ItemKind::Audio | ItemKind::Video));
        let bar_height = if transport {
            transport_bounds(bounds).height()
        } else if info {
            BUTTON
        } else {
            0.
        };
        let video_size = (kind == Some(ItemKind::Video)).then(|| {
            let size = inspection.project.borrow().canvas_size;
            vec2(size.width.max(1) as f32, size.height.max(1) as f32)
        });
        let body = if let Some(size) = video_size {
            bounds.width() * size.y / size.x
        } else if kind == Some(ItemKind::Audio) {
            96.
        } else {
            BUTTON
        };
        Self {
            transport,
            bar_height,
            preferred: body + bar_height,
            video_size,
        }
    }
}

impl Layout {
    pub fn preview_covered(&self) -> bool {
        self.overlay && self.inspector.is_some()
    }

    pub fn track_panel_at(&self, point: Vec2) -> Option<Rect> {
        self.tracks.filter(|tracks| tracks.contains(point))
    }

    pub fn preview_contains(&self, point: Vec2) -> bool {
        !self.preview_covered() && self.preview.contains(point)
    }

    pub fn handle(&self, panel: Panel) -> Option<&Split> {
        match panel {
            Panel::Inspector => self.inspector.as_ref()?.handle(),
            Panel::Inspection => self.inspection.as_ref().filter(|_| self.inspection_handle),
            Panel::Timeline => self
                .timeline
                .as_ref()
                .filter(|_| self.body.height() > TIMELINE_MIN + PREVIEW_MIN),
            Panel::Scopes => self.scopes.as_ref().filter(|_| !self.overlay),
            Panel::Elements => self.elements.as_ref().filter(|_| !self.overlay),
        }
    }

    pub fn handle_at(&self, point: Vec2, glass: bool, touch: bool) -> Option<(Panel, &Split)> {
        [
            Panel::Timeline,
            Panel::Inspector,
            Panel::Inspection,
            Panel::Scopes,
            Panel::Elements,
        ]
        .into_iter()
        .find_map(|panel| {
            let split = self.handle(panel)?;
            nori_ui::split_view::divider_hit_bounds(split, glass, touch)
                .contains(point)
                .then_some((panel, split))
        })
    }

    pub fn position(&self, panel: Panel, split: &Split, leading: f32) -> f32 {
        match panel {
            Panel::Scopes => {
                let width = split.bounds().width();
                layout::scopes_width(width, (width - leading).max(1.))
            }
            Panel::Elements => (leading / split.bounds().height().max(1.)).clamp(0., 1.),
            Panel::Inspection => {
                let bounds = split.bounds();
                let leading = Split::new(Axis::Vertical, bounds, leading, self.inspection_limits)
                    .leading
                    .height();
                (leading / bounds.height().max(1.)).clamp(0., 1.)
            }
            Panel::Inspector => Split::new(
                Axis::Horizontal,
                self.top,
                leading,
                [INSPECTOR_MIN_WIDTH, MIN_PREVIEW_WIDTH],
            )
            .leading
            .width(),
            Panel::Timeline => {
                let leading = Split::new(
                    Axis::Vertical,
                    self.body,
                    leading,
                    [PREVIEW_MIN, TIMELINE_MIN],
                )
                .leading
                .height();
                (1.0 - leading / Axis::Vertical.available(self.body).max(1.0)).clamp(0.05, 0.95)
            }
        }
    }
}

pub fn rail_bounds(host: Rect) -> Rect {
    Rect::from_xywh(host.left(), host.top(), ToolRail::WIDTH, host.height())
}

pub fn stacked_transport(width: f32) -> bool {
    layout::transport_stacked(width - 2. * GAP)
}

pub fn transport_bounds(viewer: Rect) -> Rect {
    let stacked = stacked_transport(viewer.width());
    let height =
        (2.0 * GAP + BUTTON + if stacked { BUTTON + GAP } else { 0.0 }).min(viewer.height());
    Rect::from_xywh(
        viewer.left(),
        viewer.bottom() - height,
        viewer.width(),
        height,
    )
}

impl Editor {
    pub fn layout(&self, size: Vec2, header_height: f32, divider: Option<&Divider>) -> Layout {
        let view = self.panel_layout.get();
        let extent = |panel, axis, fallback| {
            divider
                .filter(|d| d.panel == panel && d.split.axis == axis)
                .and_then(|d| d.extent)
                .unwrap_or(fallback)
        };
        let body = if self.fullscreen {
            Rect::from_min_size(Vec2::ZERO, size)
        } else {
            crate::view::body(size, header_height)
        };
        let panels = &self.panels;
        let timeline = (!self.fullscreen && panels.timeline.value() > 0.0).then(|| {
            let available = Axis::Vertical.available(body);
            let expanded = (extent(Panel::Timeline, Axis::Vertical, view.timeline_fraction)
                * available)
                .max(TIMELINE_MIN)
                .min((available - PREVIEW_MIN).max(0.0));
            Split::reveal_trailing(
                Axis::Vertical,
                body,
                expanded,
                panels.timeline.value() as f32,
            )
        });
        let top = timeline.as_ref().map_or(body, |split| split.leading);
        let inspector = (!self.fullscreen && panels.inspector.value() > 0.).then(|| {
            nori_ui::SplitView::new(INSPECTOR_MIN_WIDTH, MIN_PREVIEW_WIDTH)
                .width(extent(
                    Panel::Inspector,
                    Axis::Horizontal,
                    view.inspector_width,
                ))
                .reveal(panels.inspector.value() as f32)
                .resolve(top)
        });
        let mut inspection_limits = [0.; 2];
        let mut inspection_handle = false;
        let inspection = inspector
            .as_ref()
            .filter(|panes| {
                panes.split.leading.width() >= 1.0 && has_inspection_bottom(&self.document)
            })
            .zip(self.inspection.as_ref())
            .and_then(|(panes, inspection)| {
                let ebi = self.document.ebi.is_some();
                let area = inspector_body(&self.document, panes.split.leading, ebi);
                if area.height() <= 0. {
                    return None;
                }
                let metrics = InspectionMetrics::for_bounds(inspection, area, !ebi);
                let min_top = (metrics.bar_height + BUTTON).min(area.height() * 0.5);
                let min_bottom = (2. * BUTTON).min(area.height() * 0.5);
                inspection_limits = [min_top, min_bottom];
                inspection_handle =
                    panels.inspector.value() == 1.0 && area.height() > min_top + min_bottom;
                let leading = divider
                    .filter(|d| d.panel == Panel::Inspection && d.split.axis == Axis::Vertical)
                    .and_then(|d| d.extent)
                    .or(self.inspection_fraction)
                    .map_or(metrics.preferred, |fraction| area.height() * fraction);
                Some(Split::new(Axis::Vertical, area, leading, inspection_limits))
            });
        let viewer = inspector.as_ref().map_or(top, |panes| panes.split.trailing);
        let overlay = inspector.as_ref().is_some_and(|panes| panes.overlay);
        let scopes = (!self.fullscreen && panels.scopes.value() > 0.).then(|| {
            let width = layout::scopes_width(
                viewer.width(),
                extent(Panel::Scopes, Axis::Horizontal, self.scope_width),
            );
            Split::reveal_trailing(
                Axis::Horizontal,
                viewer,
                width,
                panels.scopes.value() as f32,
            )
        });
        let elements = scopes
            .as_ref()
            .filter(|_| self.scope.is_ebi())
            .map(|split| {
                let body = scope_body(split.trailing);
                let min =
                    (2. * shrimply_components_nori::tree::ROW_HEIGHT).min(body.height() * 0.5);
                Split::new(
                    Axis::Vertical,
                    body,
                    body.height() * extent(Panel::Elements, Axis::Vertical, self.tree_fraction),
                    [min; 2],
                )
            });
        let viewer = scopes.as_ref().map_or(viewer, |split| split.leading);
        let mut transport = transport_bounds(viewer);
        if self.fullscreen {
            transport.min.y = (transport.min.y - 8.).max(viewer.top());
        }
        let host = if self.fullscreen {
            viewer
        } else {
            Rect::from_min_max(viewer.min, vec2(viewer.right(), transport.top()))
        };
        let rail = (!self.fullscreen && self.rail_visible.get()).then(|| rail_bounds(host));
        let preview = Rect::from_min_max(
            vec2(rail.map_or(host.left(), |r| r.right()), host.top()),
            host.max,
        );
        let track_toolbar = timeline
            .as_ref()
            .filter(|_| panels.tools.value() > 0.0)
            .map(|split| {
                let bounds = split.trailing;
                Rect::from_xywh(
                    bounds.left(),
                    bounds.top(),
                    (ToolRail::WIDTH * panels.tools.value() as f32).round(),
                    bounds.height(),
                )
            });
        let meter = timeline
            .as_ref()
            .filter(|_| panels.audio_monitor.value() > 0.0)
            .map(|split| {
                let bounds = split.trailing;
                let width = (audio_meter::DEFAULT_WIDTH as f32
                    * panels.audio_monitor.value() as f32)
                    .round();
                Rect::from_xywh(bounds.right() - width, bounds.top(), width, bounds.height())
            });
        let tracks = timeline.as_ref().map(|split| {
            let bounds = split.trailing;
            Rect::from_min_max(
                vec2(
                    track_toolbar.map_or(bounds.left(), |r| r.right()),
                    bounds.top(),
                ),
                vec2(meter.map_or(bounds.right(), |r| r.left()), bounds.bottom()),
            )
        });
        Layout {
            body,
            top,
            inspector,
            inspection,
            inspection_limits,
            inspection_handle,
            overlay,
            timeline,
            preview,
            transport,
            rail,
            scopes,
            elements,
            track_toolbar,
            track_controls_progress: panels.track_controls.value(),
            tracks,
            meter,
        }
    }
}
