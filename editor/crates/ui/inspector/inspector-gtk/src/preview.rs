use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

use adw::prelude::*;
use shrimply_components_gtk::{tr, ui::I18nWidgetExt};
use shrimply_inspector_core::preview::{
    Preview, capture_target, media_kind, playback_range, waveform_bars,
};
use shrimply_preview_gtk::{ClipTransport, inspect_video};
use shrimply_project_document::project::{ItemKind, Time};

use crate::{InspectorContext, player_state, properties};

pub(super) struct Page {
    pub root: gtk::Box,
    audio_frame: Option<gtk::Overlay>,
    player: Option<ClipTransport>,
    audio: Option<Waveform>,
    status: gtk::Stack,
    spinner: adw::Spinner,
    label: gtk::Label,
    current: Option<Preview>,
}

impl Page {
    pub(super) fn new(list: &gtk::Box, context: &InspectorContext) -> Self {
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .valign(gtk::Align::Start)
            .build();
        let info = gtk::Button::from_icon_name("info-outline-symbolic");
        info.add_css_class("flat");
        info.set_tooltip_i18n("Info");
        let properties_context = context.clone();
        info.connect_clicked(move |button| {
            properties::show(button.upcast_ref(), &properties_context)
        });

        let kind = media_kind(&context.list_target).expect("Inspect has a media kind");
        let player = matches!(kind, ItemKind::Audio | ItemKind::Video)
            .then(|| ClipTransport::new(&context.player_state, &info));
        let audio = (kind == ItemKind::Audio).then(|| Waveform::new(&context.player_state));

        let spinner = adw::Spinner::new();
        spinner.set_halign(gtk::Align::Center);
        spinner.set_valign(gtk::Align::Center);
        let label = gtk::Label::builder().wrap(true).build();
        let status = gtk::Stack::builder()
            .hhomogeneous(false)
            .vhomogeneous(false)
            .build();
        status.add_child(&spinner);
        status.add_child(&label);
        let audio_frame = audio.as_ref().map(|audio| {
            let frame = gtk::Overlay::builder().child(&audio.widget).build();
            status.set_valign(gtk::Align::Center);
            frame.add_overlay(&status);
            frame
        });
        let scroll_policy = |root: &gtk::Box, policy| {
            if let Some(viewport) = root
                .ancestor(gtk::Viewport::static_type())
                .and_downcast::<gtk::Viewport>()
            {
                viewport.set_vscroll_policy(policy);
            }
        };
        root.connect_map(move |root| scroll_policy(root, gtk::ScrollablePolicy::Natural));
        root.connect_unmap(move |root| scroll_policy(root, gtk::ScrollablePolicy::Minimum));
        if let Some(capture) = capture_target(&context.list_target) {
            // Start the scoped renderer when the Inspect page is first shown.
            let project = context.project.clone();
            let transport = context.player_state.clone();
            let preferences = context.preferences.clone();
            let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
            body.connect_map(move |body| {
                if body.first_child().is_none() {
                    body.append(&inspect_video(
                        project.clone(),
                        transport.clone(),
                        preferences.clone(),
                        capture.clone(),
                    ));
                }
            });
            root.append(&body);
        } else {
            if let Some(frame) = &audio_frame {
                root.append(frame);
            } else {
                root.append(&status);
            }
            let controller = context.inspector_core.clone();
            let target = context.list_target.clone();
            let refresh = context.refresh.clone();
            root.connect_map(move |_| {
                controller.set_preview_visible(&target, true);
                refresh();
            });
            let controller = context.inspector_core.clone();
            let target = context.list_target.clone();
            root.connect_unmap(move |_| controller.set_preview_visible(&target, false));
        }
        if let Some(player) = &player {
            root.append(&player.widget);
        } else {
            info.set_halign(gtk::Align::End);
            root.append(&info);
        }
        root.append(list);
        Self {
            root,
            audio_frame,
            player,
            audio,
            status,
            spinner,
            label,
            current: None,
        }
    }

    pub(super) fn update(&mut self, model: Preview, context: &InspectorContext) {
        if let Some(player) = &self.player {
            let range = match &model {
                Preview::Waveform { range, .. } => Some(*range),
                _ => playback_range(
                    &context.project.borrow(),
                    &context.list_target,
                    player_state::snapshot(&context.player_state).position,
                ),
            };
            player.set_range(range);
        }
        if self.current.as_ref() == Some(&model) {
            return;
        }
        self.current = Some(model.clone());
        self.status.set_visible(true);
        if let Some(frame) = &self.audio_frame {
            frame.set_visible(!matches!(model, Preview::Empty));
        }
        if let (Some(audio), Preview::Waveform { bars, range, .. }) = (&self.audio, &model) {
            audio.waveform.replace(Some((bars.clone(), *range)));
            audio.widget.set_can_target(true);
            audio.widget.queue_draw();
            self.status.set_visible(false);
            return;
        }
        if let Some(audio) = &self.audio {
            audio.waveform.take();
            audio.widget.set_can_target(false);
            audio.widget.queue_draw();
        }
        let text = match model {
            Preview::Loading => {
                self.status.set_visible_child(&self.spinner);
                return;
            }
            Preview::Text(text) | Preview::Failed(text) => text,
            _ => tr!("No preview available").into_owned(),
        };
        self.label.set_label(&text);
        self.status.set_visible_child(&self.label);
    }
}

type WaveformData = (Arc<[u8]>, [Time; 2]);

struct Waveform {
    widget: gtk::DrawingArea,
    waveform: Rc<RefCell<Option<WaveformData>>>,
}

impl Waveform {
    fn new(player: &player_state::SharedPlayerState) -> Self {
        let widget = gtk::DrawingArea::builder()
            .content_height(96)
            .hexpand(true)
            .can_target(false)
            .build();
        widget.set_cursor_from_name(Some("pointer"));
        let waveform: Rc<RefCell<Option<WaveformData>>> = Rc::default();
        let draw_data = waveform.clone();
        let draw_player = player.clone();
        widget.set_draw_func(move |widget, cr, width, height| {
            let data = draw_data.borrow();
            let Some((bars, [start, end])) = data.as_ref() else {
                return;
            };
            let width = f64::from(width);
            let height = f64::from(height);
            let mid = height / 2.0;
            let position = player_state::snapshot(&draw_player)
                .position
                .clamp(*start, *end);
            let progress = position.saturating_sub(*start);
            let duration = end.saturating_sub(*start);
            let playhead = width * panko_core::time_ratio_f64(progress, duration);
            let fg = widget.color();
            let accent = adw::StyleManager::for_display(&widget.display()).accent_color_rgba();
            cr.set_line_width(2.0);
            for (x, peak) in waveform_bars(bars, width) {
                let radius = ((mid - 3.0) * peak).max(1.0);
                let (color, opacity) = if x <= playhead {
                    (accent, 1.0)
                } else {
                    (fg, 0.50)
                };
                cr.set_source_rgba(
                    color.red().into(),
                    color.green().into(),
                    color.blue().into(),
                    opacity,
                );
                cr.move_to(x, mid - radius);
                cr.line_to(x, mid + radius);
                cr.stroke().expect("draw waveform bar");
            }
            cr.set_source_rgba(
                accent.red().into(),
                accent.green().into(),
                accent.blue().into(),
                1.0,
            );
            cr.set_line_width(1.0);
            cr.move_to(playhead.clamp(0.5, (width - 0.5).max(0.5)), 0.0);
            cr.rel_line_to(0.0, height);
            cr.stroke().expect("draw waveform playhead");
        });
        let redraw = widget.downgrade();
        let alive = redraw.clone();
        player_state::connect_while_alive_named(
            player,
            "inspector waveform playhead",
            move || alive.upgrade().is_some(),
            move |event| {
                if matches!(event, player_state::PlayerEvent::State(change) if change.position.is_some())
                    && let Some(widget) = redraw.upgrade()
                {
                    widget.queue_draw();
                }
            },
        );

        let gesture = gtk::GestureDrag::builder().button(1).build();
        let active = Rc::new(Cell::new(false));
        let seek = {
            let waveform = waveform.clone();
            let player = player.clone();
            move |gesture: &gtk::GestureDrag, x: f64| {
                let Some((_, [start, end])) = waveform.borrow().clone() else {
                    return;
                };
                let width = gesture.widget().map_or(1, |widget| widget.width().max(1));
                let offset = x.round().clamp(0.0, f64::from(width)) as u32;
                let fraction = panko_core::fraction_new(i64::from(offset), i64::from(width));
                player_state::seek_time(
                    &player,
                    start.saturating_add(end.saturating_sub(start).scaled(fraction)),
                );
            }
        };
        gesture.connect_drag_begin({
            let active = active.clone();
            let player = player.clone();
            let seek = seek.clone();
            move |gesture, x, _| {
                active.set(true);
                player_state::set_scrubbing(&player, true);
                seek(gesture, x);
            }
        });
        gesture.connect_drag_update(move |gesture, dx, _| {
            if let Some((x, _)) = gesture.start_point() {
                seek(gesture, x + dx);
            }
        });
        let finish = {
            let player = player.clone();
            move || {
                if active.replace(false) {
                    player_state::set_scrubbing(&player, false);
                }
            }
        };
        let done = finish.clone();
        gesture.connect_drag_end(move |_, _, _| done());
        let cancel = finish.clone();
        gesture.connect_cancel(move |_, _| cancel());
        widget.connect_unmap(move |_| finish());
        widget.add_controller(gesture);

        Self { widget, waveform }
    }
}
