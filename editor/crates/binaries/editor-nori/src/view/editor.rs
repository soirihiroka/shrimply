use super::*;
use crate::editor::{DesktopInspector, Editor, Layout};

pub(super) struct Context<'a> {
    pub size: Vec2,
    pub body: Rect,
    pub scale: f32,
    pub chrome: (f32, f32),
    pub gpu: &'a mut Gpu,
    pub nodes: &'a mut Nodes,
    pub status: &'a mut String,
    pub pane_focus: Option<Pane>,
    pub divider_axis: Option<Axis>,
    pub inspector_tab: InspectorTab,
    pub inspector_scroll: &'a mut usize,
    pub inspector_limit: &'a mut usize,
    pub properties: &'a mut Vec<Property>,
}

impl View for Editor {
    type Context<'a> = Context<'a>;

    fn draw(&mut self, ui: &mut Ui<'_>, context: Context<'_>) {
        let Context {
            size,
            body,
            scale,
            chrome: (leading, trailing),
            gpu,
            nodes,
            status,
            pane_focus,
            divider_axis,
            inspector_tab,
            inspector_scroll,
            inspector_limit,
            properties,
        } = context;
        let canvas = ui.painter.canvas();
        let theme = ui.theme;
        let layout = Layout::new(body, self.view, self.fullscreen);
        let panel_rows = [
            (
                12.0,
                88.0,
                "Project",
                Action::ProjectMenu,
                ButtonStyle::TEXT,
                false,
            ),
            (
                104.0,
                96.0,
                "Inspector",
                Action::Inspector,
                ButtonStyle::TEXT,
                self.view.inspector_visible,
            ),
            (
                204.0,
                98.0,
                "Timeline",
                Action::Timeline,
                ButtonStyle::TEXT,
                self.view.timeline_visible,
            ),
            (
                size.x - trailing - 92.0,
                84.0,
                "Export…",
                Action::Export,
                ButtonStyle::PRIMARY,
                false,
            ),
        ];
        for (x, width, label, action, role, selected) in panel_rows {
            button(
                ui,
                Rect::from_xywh(
                    x + if action == Action::Export {
                        0.0
                    } else {
                        leading
                    },
                    8.0,
                    width,
                    CONTROL_HEIGHT,
                ),
                label,
                action,
                role,
                selected,
            );
        }
        ui.panel(layout.viewer);
        if let Err(error) = self.draw_preview(canvas, gpu, layout.preview, scale)
            && *status != error
        {
            tracing::warn!(%error, "Nori preview could not draw");
            *status = error;
        }
        nodes.push(("preview", "canvas", layout.preview));
        focus_ring(ui, layout.viewer, pane_focus == Some(Pane::Preview));
        let transport = layout.transport;
        let player = player_state::snapshot(&self.session.player_state);
        let left = transport.left() + 8.0;
        let y = transport.center().y - CONTROL_HEIGHT * 0.5;
        for (offset, width, label, action, role) in [
            (0.0, 38.0, "‹", Action::Previous, ButtonStyle::TEXT),
            (
                42.0,
                63.0,
                if player.playing { "Pause" } else { "Play" },
                Action::Play,
                ButtonStyle::SURFACE,
            ),
            (109.0, 38.0, "›", Action::Next, ButtonStyle::TEXT),
        ] {
            button(
                ui,
                Rect::from_xywh(left + offset, y, width, CONTROL_HEIGHT),
                label,
                action,
                role,
                false,
            );
        }
        ui.label(
            Rect::from_xywh(
                left + 160.0,
                y,
                (transport.width() - 280.0).max(0.0),
                CONTROL_HEIGHT,
            ),
            &time_format::playback_readout(player.position, player.duration, true),
            13.0,
        );
        button(
            ui,
            Rect::from_xywh(transport.right() - 92.0, y, 82.0, CONTROL_HEIGHT),
            if self.fullscreen { "Restore" } else { "Expand" },
            Action::Fullscreen,
            ButtonStyle::TEXT,
            self.fullscreen,
        );
        if !status.is_empty() {
            ui.painter
                .with_clip_rect(layout.preview)
                .system_text_ellipsized(
                    Rect::from_xywh(
                        layout.preview.left() + 12.0,
                        layout.preview.top() + 12.0,
                        (layout.preview.width() - 24.0).max(0.0),
                        30.0,
                    ),
                    status.as_str(),
                    FontId::proportional(13.0),
                    Color::WHITE,
                );
        }

        if let Some(split) = &layout.inspector {
            ui.panel(split.leading);
            focus_ring(ui, split.leading, pane_focus == Some(Pane::Inspector));
            ui.divider(split.divider, divider_axis == Some(Axis::Horizontal));
            nodes.push(("inspector-divider", "separator", split.divider));
            nodes.push(("inspector", "panel", split.leading));
            let bounds = split.leading;
            let x = bounds.left() + 10.0;
            let y = bounds.top() + 8.0;
            let width = (bounds.width() - 20.0) / 3.0;
            for (index, (label, tab)) in [
                ("Inspect", InspectorTab::Inspect),
                ("Files", InspectorTab::Files),
                ("Settings", InspectorTab::Settings),
            ]
            .into_iter()
            .enumerate()
            {
                button(
                    ui,
                    Rect::from_xywh(
                        x + index as f32 * width,
                        y,
                        width - BUTTON_GAP,
                        CONTROL_HEIGHT,
                    ),
                    label,
                    Action::InspectorTab(tab),
                    ButtonStyle::TEXT,
                    inspector_tab == tab,
                );
            }
            let content = Rect::from_xywh(
                x,
                y + 44.0,
                bounds.width() - 20.0,
                (bounds.height() - 58.0).max(0.0),
            );
            let painter = ui.painter.with_clip_rect(content);
            let mut rows = Vec::new();
            match inspector_tab {
                InspectorTab::Inspect => {
                    let document = DesktopInspector::inspector_document(&self.inspector);
                    let target = document.target;
                    let mut rows = vec![(document.title, None)];
                    if !matches!(target, shrimply_inspector_core::InspectorTarget::MediaBin) {
                        for category in document.categories {
                            for item in category.items {
                                let section = match item {
                                    InspectorListItem::Item(item) => {
                                        rows.push((item.presentation.title.clone(), None));
                                        item.section
                                    }
                                    InspectorListItem::Flat(section) => section,
                                };
                                for control in section
                                    .controls
                                    .into_iter()
                                    .filter(|control| control.visible)
                                {
                                    if matches!(
                                        control.kind,
                                        ControlKind::InfoArtwork | ControlKind::Action
                                    ) {
                                        continue;
                                    }
                                    let editable = control.sensitive
                                        && control.editable
                                        && matches!(
                                            control.kind,
                                            ControlKind::Boolean
                                                | ControlKind::Number
                                                | ControlKind::Fraction
                                                | ControlKind::Text
                                                | ControlKind::Selector
                                                | ControlKind::OptionalSelector
                                                | ControlKind::LayeredNumber
                                                | ControlKind::LayeredBoolean
                                                | ControlKind::LayeredSelector,
                                        );
                                    let text = format!("{}  {}", control.label, control.value);
                                    if editable {
                                        let index = properties.len();
                                        properties.push(Property {
                                            target: target.clone(),
                                            control,
                                        });
                                        rows.push((text, Some(index)));
                                    } else {
                                        rows.push((text, None));
                                    }
                                }
                            }
                        }
                    }
                    let visible = (content.height() / 32.0).floor() as usize;
                    *inspector_limit = rows.len().saturating_sub(visible);
                    *inspector_scroll = (*inspector_scroll).min(*inspector_limit);
                    for (index, (text, property)) in rows
                        .into_iter()
                        .skip(*inspector_scroll)
                        .take(visible)
                        .enumerate()
                    {
                        let row = Rect::from_xywh(
                            content.left(),
                            content.top() + index as f32 * 32.0,
                            content.width(),
                            30.0,
                        );
                        if let Some(property) = property {
                            button(
                                ui,
                                row,
                                &text,
                                Action::Property(property),
                                ButtonStyle::SURFACE,
                                false,
                            );
                        } else {
                            ui.label(row, &text, if index == 0 { 16.0 } else { 13.0 });
                        }
                    }
                }
                InspectorTab::Files => {
                    button(
                        ui,
                        Rect::from_xywh(content.left(), content.top(), 98.0, CONTROL_HEIGHT),
                        "Add files…",
                        Action::ImportBin,
                        ButtonStyle::SURFACE,
                        false,
                    );
                    rows.push((String::new(), 13.0));
                    let project = self.session.project.borrow();
                    let mut names = project
                        .asset_files
                        .values()
                        .map(|asset| asset.path().display().to_string())
                        .collect::<Vec<_>>();
                    names.sort_unstable();
                    *inspector_limit = names
                        .len()
                        .saturating_sub((content.height() / 28.0).floor() as usize);
                    rows.extend(names.into_iter().map(|name| (name, 13.0)));
                }
                InspectorTab::Settings => {
                    let project = shrimply_inspector_core::project::presentation(
                        &self.session.project.borrow(),
                    );
                    rows.push((project.name.clone(), 16.0));
                    for detail in project.details() {
                        rows.push((
                            format!("{}  {}", shrimply_i18n::text(detail.label), detail.value),
                            13.0,
                        ));
                    }
                    let y = content.top() + rows.len() as f32 * 28.0;
                    button(
                        ui,
                        Rect::from_xywh(content.left(), y, 152.0, CONTROL_HEIGHT),
                        "Project settings…",
                        Action::ProjectSettings,
                        ButtonStyle::SURFACE,
                        false,
                    );
                }
            }
            for (index, (text, font)) in rows.into_iter().enumerate() {
                let y = content.top() + (index as f32 - *inspector_scroll as f32) * 28.0;
                painter.system_text_ellipsized(
                    Rect::from_xywh(content.left(), y, content.width(), 28.0),
                    text,
                    FontId::proportional(font),
                    theme.colors.window_fg,
                );
            }
        }
        if let Some(split) = &layout.timeline {
            ui.panel(split.trailing);
            ui.divider(split.divider, divider_axis == Some(Axis::Vertical));
            nodes.push(("timeline-divider", "separator", split.divider));
        }
        if let Some(toolbar) = layout.track_toolbar {
            let tools = TimelineTools::new(self.session.preferences.clone());
            let state = tools.state();
            let x = toolbar.left() + 8.0;
            let y = toolbar.center().y - CONTROL_HEIGHT * 0.5;
            button(
                ui,
                Rect::from_xywh(x, y, 94.0, CONTROL_HEIGHT),
                "Add track",
                Action::AddTrack,
                ButtonStyle::SURFACE,
                false,
            );
            for (index, tool) in TimelineTool::ALL.into_iter().enumerate() {
                let label = match tool {
                    TimelineTool::Overwrite => "Insert",
                    _ => tool.description().label,
                };
                let bounds =
                    Rect::from_xywh(x + 102.0 + index as f32 * 76.0, y, 72.0, CONTROL_HEIGHT);
                button(
                    ui,
                    bounds,
                    label,
                    Action::Tool(index),
                    ButtonStyle::TEXT,
                    tool.active(state),
                );
            }
        }
        if let Some(tracks) = layout.tracks {
            nodes.push(("timeline", "canvas", tracks));
            self.draw_tracks(canvas, tracks, theme.colors.accent_bg);
            if let Some(split) = &layout.timeline {
                focus_ring(ui, split.trailing, pane_focus == Some(Pane::Timeline));
            }
        }
    }
}
