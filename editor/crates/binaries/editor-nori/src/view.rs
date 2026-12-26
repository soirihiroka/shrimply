mod controls;
mod dialog;
pub(crate) mod editor;
mod fonts;
mod form;
mod launcher;
#[cfg(not(target_arch = "wasm32"))]
mod loading;
#[cfg(not(target_arch = "wasm32"))]
pub use loading::LoadingImage;
pub(crate) mod settings;

pub use launcher::{Layout as LauncherLayout, Metrics as LauncherMetrics};
pub(super) use nori_ui::scrollbar::scroll_offset;

use crate::{
    app::{Action, App, Screen, drag::Source},
    gpu::Gpu,
};
use ika::gpu::canvas::Canvas;
use nori::split::Axis;
use nori_ui::{Button, ButtonStyle, Frame, Icon, frame::FrameScratch};
use panko::{Affine2, Color, Vec2, vec2};
use shrimply_components_nori::{
    Rect,
    canvas::{FontId, Painter, TextAnchor, ika_rect},
    theme::{Style, Theme},
};
use shrimply_editor_state::player_state;
use shrimply_inspector_core::{ControlKind, InspectorListItem};
use shrimply_project_document::time_format;

use nori_ui::Theme as _;
pub const MARGIN: f32 = 12.0;
const ICON_SIZE: f32 = 16.0;

pub(crate) type Ui<'a> = Frame<'a, Action, Theme>;
type Nodes = Vec<(&'static str, &'static str, Rect)>;

pub fn body(size: Vec2, height: f32) -> Rect {
    Rect::from_xywh(0.0, height, size.x, (size.y - height).max(0.0))
}

const FILE_GAP: f32 = 6.;
const FILE_ICON_WIDTH: f32 = ICON_SIZE + FILE_GAP;

fn media_file_label(
    p: &Painter<'_>,
    mut rect: Rect,
    icon: &str,
    label: &str,
    detail: &str,
    color: Color,
) {
    if !icon.is_empty() {
        let center = vec2(rect.left() + ICON_SIZE / 2., rect.center().y);
        nori_ui::icon(
            p,
            icon,
            Rect::from_center_size(center, Vec2::splat(ICON_SIZE)),
            color,
        );
        rect.min.x += FILE_ICON_WIDTH;
    }
    if !detail.is_empty() {
        let font = FontId::supporting();
        let width = font.width(detail).ceil().min(rect.width() * 0.5);
        let x = rect.right() - width;
        p.text_ellipsized(
            Rect::from_xywh(x, rect.top(), width, rect.height()),
            detail,
            font,
            color,
        );
        rect.max.x = x - FILE_GAP;
    }
    p.text_ellipsized_start(rect, label, FontId::body(), color);
}

pub fn draw(
    event_loop: &winit::event_loop::ActiveEventLoop,
    app: &mut App,
    gpu: &mut Gpu,
    physical_size: [u32; 2],
    scale: f32,
    theme: Theme,
    scratch: FrameScratch<'_>,
) -> (Canvas, Color) {
    let clear = if gpu.transparent_surface {
        Color::TRANSPARENT
    } else {
        theme.colors.window_bg
    };
    let canvas = Canvas::new(physical_size);
    #[cfg(target_os = "android")]
    let back_gesture = app.back_preview();
    #[cfg(not(target_os = "android"))]
    let back_gesture: Option<nori_ui::BackPreview> = None;
    let window = app.ui.window.as_ref().expect("active Nori window");
    let inset = window.inset();
    let origin = window.content_origin();
    let safe = window.safe_insets();
    let popup_space = app
        .ui
        .dropdown
        .as_ref()
        .filter(|popup| !popup.state.bottom_sheet)
        .and_then(|_| window.popup_space());
    let size = window.content_size(vec2(
        physical_size[0] as f32 / scale,
        physical_size[1] as f32 / scale,
    ));
    if gpu.transparent_surface && safe.iter().any(|&v| v > 0.0) {
        canvas.rect(
            ika_rect(Rect::from_xywh(
                0.0,
                0.0,
                physical_size[0] as f32,
                physical_size[1] as f32,
            )),
            ika::draw::Corners::Round(0.0),
            theme.colors.window_bg,
        );
    }
    canvas.save();
    canvas.transform(Affine2::from_scale_angle_translation(
        Vec2::splat(scale),
        0.0,
        origin * scale,
    ));
    let content_bounds = Rect::from_min_size(Vec2::ZERO, size);
    let painter = Painter::themed(&canvas, &theme);
    let maximized = window.fills_surface();
    let radius = if maximized { 0. } else { theme.window_radius };
    let corners = painter.corners(content_bounds, radius);
    if inset > 0. {
        let ink = Color::<f32>::BLACK;
        let bounds = ika_rect(content_bounds);
        if window.active() {
            canvas.outer_shadow(bounds, corners, 5., 14., ink.alpha_multiply(0.15));
            canvas.outer_shadow(bounds, corners, 2., 5., ink.alpha_multiply(0.10));
        } else {
            canvas.outer_shadow(bounds, corners, 5., 10., ink.alpha_multiply(0.08));
        }
        canvas.outer_shadow(bounds, corners, 1., 0., ink.alpha_multiply(0.05));
    }
    if gpu.transparent_surface
        && (inset > 0. || (!window.uses_client_shadow() && !cfg!(target_os = "macos")))
        && !maximized
    {
        canvas.clip_rect(ika_rect(content_bounds), corners);
    }
    let prefs = app
        .window_preferences
        .as_ref()
        .expect("active Nori preferences");
    app.ui.controls.safe_area = nori_ui::SafeArea::new(size, safe);
    app.ui.controls.window_active = window.active();
    app.ui.controls.cursor_blink = prefs.blink;
    app.ui.controls.begin();
    app.ui.nodes.clear();

    let appearance = app.appearance();
    let launcher_layout =
        matches!(app.screen, Screen::Launcher(_)).then(|| app.launcher_layout(size));
    let header_style = app.header_style();
    let native_caption = window.native_caption_insets();
    let buttons = prefs.buttons.for_header(header_style);
    let header_controls = nori_ui::WindowHeader::new(size, buttons, header_style, native_caption);
    let (leading, trailing) = header_controls.insets();
    app.ui.controls.modal_top_inset = if native_caption.is_some_and(|(l, r)| l > 0.0 || r > 0.0)
        || (matches!(
            header_style.caption,
            nori_ui::theme::CaptionStyle::TrafficLights
        ) && leading > 0.0)
    {
        header_style.height
    } else {
        0.0
    };
    let mut ui = Frame {
        painter,
        scratch,
        theme,
        pointer: if app.ui.dialog.is_some() || app.ui.exiting_dialog.is_some() {
            Default::default()
        } else {
            app.ui.pointer
        },
        controls: &mut app.ui.controls,
    };
    let chrome_key = (
        maximized,
        [
            if native_caption.is_some() {
                0
            } else {
                buttons.leading.len() as u8
            },
            if native_caption.is_some() {
                0
            } else {
                buttons.trailing.len() as u8
            },
            u8::from(window.active()),
        ],
    );
    let draw_chrome = |ui: &mut Ui<'_>,
                       chrome: &mut Option<nori_ui::Layer<Action, (bool, [u8; 3])>>,
                       nodes: &mut Nodes| {
        let header = Rect::from_xywh(0., 0., size.x, header_style.height);
        ui.window_handle(header);
        nodes.push(("window.title", "drag-region", header));
        let layer = chrome
            .get_or_insert_with(|| ui.controls.mount().expect("mounted Nori controls").layer());
        layer.draw(ui, header, &chrome_key, |ui, _| {
            header_controls.draw(ui, maximized, Action::Window);
        });
    };
    let mut popup_focus = None;
    let mut preview_visible = false;
    if app.ui.presenter.is_some() {
        ui.pointer = app.ui.pointer;
        ui.painter
            .rect_filled(content_bounds, 0., theme.colors.window_bg);
        let header = Rect::from_xywh(0., 0., size.x, header_style.height);
        #[cfg(not(target_arch = "wasm32"))]
        if let Screen::Revision(revision) = &mut app.screen {
            let mut preview = body(size, header_style.height);
            draw_chrome(&mut ui, &mut app.ui.chrome, &mut app.ui.nodes);
            {
                let title = header_controls.title_bounds(0., 0., 0.);
                let mut label = nori_ui::Label::new(&revision.title);
                let read_only = shrimply_i18n::text("Read Only");
                if revision.playback.is_some() {
                    label = label.subtitle(&read_only);
                }
                let width = (FontId::body().width(&revision.title) + 8.).min(title.width());
                ui.draw(
                    label,
                    Rect::from_center_size(title.center(), vec2(width, title.height())),
                );
            }
            if let Some(playback) = &mut revision.playback {
                preview = revision.controls.revision(
                    &mut ui,
                    preview,
                    playback,
                    revision.rail_visible.get(),
                );
                app.ui.nodes.push(("preview", "canvas", preview));
                if let Err(error) = revision.render_prefs.with(|prefs| {
                    playback
                        .preview()
                        .draw_preview(prefs, &mut ui, gpu, preview, scale)
                }) {
                    revision.error = Some(error);
                }
            }
            if let Some(error) = revision
                .error
                .as_ref()
                .or_else(|| revision.playback.as_ref()?.video.error.as_ref())
            {
                let title = shrimply_i18n::text("Could not open project version");
                ui.draw(
                    nori_ui::Label::new(&title).subtitle(error),
                    preview.outset(Vec2::splat(-20.)),
                );
            } else if revision.playback.is_none() {
                ui.draw(
                    nori_ui::Spinner::default(),
                    Rect::from_center_size(
                        preview.center(),
                        Vec2::splat(ui.theme.spinner_style().default_diameter()),
                    ),
                );
            }
        } else {
            app.ui.nodes.push(("window.title", "drag-region", header));
            dialog::draw_picker(
                app.ui.dialog.as_mut().expect("picker window"),
                &mut ui,
                content_bounds,
            );
        }
    } else {
        let mut base = content_bounds;
        if let Some(layout) = launcher_layout {
            base.min.x = layout.sidebar.right();
            let sidebar = layout.sidebar;
            #[cfg(not(target_arch = "wasm32"))]
            let material = gpu.backdrop.draw(&canvas, sidebar);
            #[cfg(target_arch = "wasm32")]
            let material = false;
            ui.painter.rect_filled(
                sidebar,
                0.,
                if material {
                    theme.colors.sidebar_bg.alpha_multiply(0.5)
                } else {
                    theme.colors.sidebar_bg
                },
            );
        }
        if gpu.transparent_surface || ui.colors().background != theme.colors.window_bg {
            ui.painter.rect_filled(base, 0., ui.colors().background);
        }
        let body = body(size, header_style.height);
        match &mut app.screen {
            Screen::Launcher(model) => {
                let launcher_layout = launcher_layout.expect("launcher has layout");
                let title_bounds =
                    header_controls.title_bounds(launcher_layout.sidebar.right(), 0., 0.);
                launcher::draw(
                    &mut ui,
                    model,
                    launcher::Context {
                        layout: launcher_layout,
                        title: title_bounds.outset(vec2(-MARGIN, 0.0)),
                    },
                );
                app.ui
                    .nodes
                    .push(("projects", "list", launcher_layout.projects));
            }
            #[cfg(not(target_arch = "wasm32"))]
            Screen::Loading(loading) => {
                loading
                    .image
                    .draw(&mut ui, body, &loading.status, &loading.filename);
            }
            #[cfg(not(target_arch = "wasm32"))]
            Screen::Revision(_) => unreachable!("Revisions have an independent presenter"),
            Screen::Editor(editor) => {
                ui.controls.animating |= editor.advance_panels();
                let layout = editor.layout(size, header_style.height, app.ui.gesture.divider());
                preview_visible = !layout.preview_covered();
                editor::draw(
                    editor,
                    &mut ui,
                    &layout,
                    editor::Context {
                        size,
                        scale,
                        header_height: header_style.height,
                        chrome: (leading, trailing),
                        gpu,
                        nodes: &mut app.ui.nodes,
                        toasts: &mut app.ui.toasts,
                        expression_expanded: app
                            .ui
                            .dialog
                            .as_ref()
                            .is_some_and(|d| d.expression.is_some()),
                        drop_clip: match app.ui.drag.target().map(|hit| &hit.id) {
                            Some(crate::app::drag::Destination::Clip(address)) => Some(address),
                            _ => None,
                        },
                        inspector_tab: &mut app.inspector_tab,
                        inspector_scroll: &mut app.inspector_scroll,
                    },
                );
            }
        }

        if !matches!(&app.screen, Screen::Editor(editor) if editor.fullscreen) {
            draw_chrome(&mut ui, &mut app.ui.chrome, &mut app.ui.nodes);
        }
        if theme.style == Style::LiquidGlass
            && (app.ui.dialog.is_some() || app.ui.exiting_dialog.is_some())
        {
            canvas.retain_background(&mut app.ui.dialog_background, clear, gpu.renderer.format());
        } else {
            app.ui.dialog_background = None;
        }
        #[cfg(not(target_arch = "wasm32"))]
        let ready = app.overlays.as_ref().expect("active renderer").is_ready()
            && (app.ui.dialog.as_ref().is_none_or(|d| d.panel.is_none())
                || app.settings_text.as_ref().is_some_and(|r| r.is_ready()));
        #[cfg(target_arch = "wasm32")]
        let ready = true;
        let show_dialog = |dialog: &mut crate::app::Dialog,
                           screen: &mut Screen,
                           ui: &mut Ui<'_>,
                           pointer,
                           nodes| {
            dialog::draw(
                dialog,
                screen,
                ui,
                content_bounds,
                pointer,
                nodes,
                appearance,
            );
            // Resource loading and initial layout precede the entrance.
            dialog.opened_at.get_or_insert_with(web_time::Instant::now);
        };
        if !ready && app.ui.dialog.is_some() {
            ui.controls.modal();
            #[cfg(not(target_arch = "wasm32"))]
            if !matches!(app.screen, Screen::Loading(_)) {
                ui.draw(
                    nori_ui::Spinner::default(),
                    Rect::from_center_size(
                        content_bounds.center(),
                        Vec2::splat(ui.theme.spinner_style().default_diameter()),
                    ),
                );
            }
        } else if let Some(dialog) = &mut app.ui.dialog {
            if dialog.properties().is_some()
                && let Screen::Editor(editor) = &app.screen
            {
                // The timeline can open Properties with the inspector hidden.
                editor.document_revision.get();
            }
            for parent in &mut app.ui.modal_parents {
                show_dialog(parent, &mut app.screen, &mut ui, Default::default(), None);
            }
            dialog.back_preview = back_gesture
                .filter(|_| app.ui.dropdown.as_ref().is_none_or(|p| p.closed.is_some()));
            show_dialog(
                dialog,
                &mut app.screen,
                &mut ui,
                app.ui.pointer,
                Some(&mut app.ui.nodes),
            );
            dialog.back_preview = None;
        }
        if !ready {
            app.ui.exiting_dialog = None;
        }
        if let Some(dialog) = &mut app.ui.exiting_dialog {
            // Modal stops producing a surface once its exit transition finishes.
            dialog.modal_bounds = None;
            ui.without_input(|ui| {
                show_dialog(dialog, &mut app.screen, ui, Default::default(), None);
            });
            if dialog.modal_bounds.is_some() {
                ui.controls.modal();
            } else {
                app.ui.exiting_dialog = None;
            }
        }

        if let Some(popup) = &mut app.ui.dropdown {
            use crate::app::MenuAnchor;
            let (anchor, target) = match popup.anchor {
                MenuAnchor::Control(action) => {
                    let target = ui.controls.targets().iter().rfind(|t| t.action == action);
                    (target.map(|t| t.bounds), target)
                }
                MenuAnchor::Context(point, _) => {
                    (Some(Rect::from_center_size(point, Vec2::ONE)), None)
                }
                MenuAnchor::Bounds(bounds) => (Some(bounds), None),
            };
            if popup.anchor.owner() == Some(Action::Paint(crate::app::PaintAction::Size)) {
                if let Some(anchor) = anchor
                    && let Screen::Editor(editor) = &app.screen
                {
                    let size = editor.surface.paint_tools().read().toolbar_size();
                    let panel = nori_ui::scale::vertical_popover(anchor, content_bounds);
                    ui.controls.modal();
                    ui.popover_surface(panel, None);
                    popup.state.bounds = Some(panel);
                    ui.draw(
                        nori_ui::scale::Scale::new(
                            &size.label(),
                            Action::PaintSize,
                            (size.value - size.minimum) / (size.maximum - size.minimum),
                        )
                        .axis(Axis::Vertical),
                        panel,
                    );
                    popup_focus = Some(Action::PaintSize);
                } else {
                    app.ui.dropdown = None;
                }
            } else if let Some(anchor) = anchor
                && popup
                    .closed
                    .is_none_or(|closed| closed.elapsed() < popup.state.exit_duration(&theme))
            {
                // Glass aligns ordinary pickers to the text. Inspector menus span the field.
                let field = target
                    .filter(|t| t.dropdown.is_some() && matches!(t.action, Action::Property(..)));
                let (trigger, arrow) = target.and_then(|t| t.dropdown).unwrap_or((anchor, anchor));
                let trigger = field.map_or(trigger, |t| t.hover_bounds);
                let selected = popup.selected;
                let opened = popup.opened.elapsed();
                let exit = popup.closed.map(|closed| closed.elapsed());
                let search = popup.search.as_ref().map(|s| s.hint.as_str());
                let style = theme.dropdown_style();
                let transition = popup.pages.outgoing(style.page_motion.duration);
                // Back from a submenu keeps the sheet open. Restore its scale
                // alongside the page slide, starting at the last gesture frame.
                let sheet_back = match (exit, popup.exit_preview, transition) {
                    (Some(_), preview, _) => preview,
                    (None, Some(mut preview), Some((_, elapsed, false))) => {
                        preview.progress *= style.page_motion.sample(1., 0., elapsed).0 as f32;
                        Some(preview)
                    }
                    _ => {
                        popup.exit_preview = None;
                        back_gesture
                    }
                };
                let choices = &popup.choices;
                let state = &mut popup.state;
                fn options<'a>(
                    items: &'a nori_ui::DropdownItems<crate::app::Choice>,
                ) -> impl Fn(usize) -> nori_ui::DropdownOption<'a, Action> + Copy {
                    move |index: usize| {
                        let choice = &items[index];
                        nori_ui::DropdownOption {
                            action: Action::DropdownOption(index),
                            label: &choice.label,
                            selected: choice.selected,
                            disabled: !choice.enabled,
                            trailing_icon: choice.trailing_icon.as_deref(),
                        }
                    }
                }
                let option = options(choices);
                let mut menu =
                    nori_ui::Dropdown::indexed(choices.len(), selected, trigger, &option)
                        .stable_labels()
                        .arrow_anchor(arrow)
                        .back_preview(sheet_back)
                        .opening_elapsed(opened)
                        .exit_elapsed(exit);
                if matches!(popup.anchor, MenuAnchor::Context(..)) {
                    menu = if state.is_command_menu() {
                        menu.context_menu()
                    } else {
                        menu.at_pointer()
                    };
                } else if field.is_some() {
                    menu = menu.fit_field();
                }
                let previous;
                if let Some(((items, old), elapsed, forward)) = transition {
                    previous = options(items);
                    menu = menu.slide_from(old, &previous, elapsed, forward);
                }
                if let Some(hint) = search {
                    menu = menu.searchable(hint, Action::DropdownSearch, Action::ClearSearch);
                }
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(space) = popup_space {
                    if let Err(error) = menu.show_on(
                        &mut ui,
                        space.available,
                        state,
                        |panel, anchor, arrow, shrink| {
                            let mut margin = arrow.map_or(0., |a| a.height());
                            if space.composited {
                                for &(y, spread, blur, _) in style.shadows {
                                    margin = margin.max(Canvas::shadow_padding(
                                        vec2(0., y),
                                        spread,
                                        blur,
                                    ));
                                }
                            }
                            // A shadow alone does not need a separate surface.
                            let outer = arrow.map_or(panel, |tip| {
                                Rect::from_min_max(panel.min.min(tip.min), panel.max.max(tip.max))
                            });
                            if outer.min.min_element() >= 0.
                                && (size - outer.max).min_element() >= 0.
                            {
                                return Ok(None);
                            }
                            let layout = nori_winit::popup::PopupLayout {
                                panel,
                                anchor,
                                arrow,
                                radius: style.radius,
                                fixed_top: search.is_some(),
                                margin: margin.ceil() as i32,
                            };
                            gpu.popup_frame(
                                event_loop,
                                space,
                                layout,
                                shrink,
                                style.surface,
                                style.glass.map(|_| (physical_size, inset)),
                            )
                            .map(Some)
                        },
                    ) {
                        tracing::warn!(%error,"Native menu unavailable");
                        menu.show(&mut ui, content_bounds, state);
                    }
                } else {
                    menu.show(&mut ui, content_bounds, state);
                }
                #[cfg(target_arch = "wasm32")]
                menu.show(&mut ui, content_bounds, state);
                if popup.closed.is_none() {
                    popup_focus = popup
                        .state
                        .highlighted
                        .map(Action::DropdownOption)
                        .or_else(|| popup.search.as_ref().map(|_| Action::DropdownSearch));
                }
            } else {
                app.ui.dropdown = None;
            }
        }
    }
    app.ui.text_toolbar_bounds = App::draw_active_text_overlay(
        &app.screen,
        app.ui.dialog.as_ref(),
        app.ui.dropdown.as_ref(),
        preview_visible,
        &mut ui,
        content_bounds,
    );
    if app.ui.toasts.current().is_some()
        && app.ui.dropdown.is_none()
        && app
            .ui
            .dialog
            .as_ref()
            .is_none_or(|d| d.status_icon != crate::app::Dialog::ERROR_ICON)
    {
        ui.pointer = app.ui.pointer;
        app.ui.toasts.show(
            &mut ui,
            content_bounds,
            Action::Toast,
            (Action::DismissToast, &shrimply_i18n::text("Close")),
            launcher::logo,
        );
    }
    ui.finish(content_bounds);
    if let Some(drag) = app.ui.drag.active()
        && let Source::File { path, icon, .. } = &drag.source
    {
        let font = FontId::body();
        let height = font.line_height();
        let mut width = font.width(path).ceil().min(16. * height);
        let extra = drag
            .payload
            .as_ref()
            .map_or(0, |files| files.paths().count() - 1);
        let detail = if extra > 0 {
            let count = format!("+{extra}");
            width += FILE_GAP + FontId::supporting().width(&count).ceil();
            count
        } else {
            String::new()
        };
        let size = vec2(width + FILE_ICON_WIDTH + 2. * MARGIN, height + MARGIN);
        if let Some(bounds) = ui.drag_surface(content_bounds, size) {
            media_file_label(
                &ui.painter.with_clip_rect(bounds),
                bounds.outset(vec2(-MARGIN, 0.)),
                icon,
                path,
                &detail,
                ui.colors().on_popover,
            );
        }
    }
    #[cfg(target_os = "macos")]
    window.set_sheet_visible(ui.controls.sheet_visible);
    if app.ui.exiting_dialog.is_none()
        && let Some(action) = app.ui.restore_dropdown_focus.take().or(popup_focus)
    {
        ui.controls.focus(Some(action));
    }
    if let Some(scroll) = app.ui.gesture.auto_scroll() {
        ui.draw(
            scroll,
            Rect::from_center_size(scroll.origin(), Vec2::splat(28.)),
        );
    }
    if inset > 0. {
        canvas.border(
            ika_rect(content_bounds),
            corners,
            1.,
            Color::<f32>::WHITE.alpha_multiply(0.07),
        );
    }
    canvas.restore();
    (canvas, clear)
}
