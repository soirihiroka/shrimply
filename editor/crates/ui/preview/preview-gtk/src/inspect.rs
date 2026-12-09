use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use adw::prelude::*;
use gtk::glib;
use shrimply_components_gtk::ui::I18nWidgetExt;
use shrimply_preview_render_core::CaptureTarget;

use crate::{
    PreviewMedia, Time, playback_shortcuts, player_state,
    player_state::SharedPlayerState,
    preferences::store::SharedPreferences,
    preview_focus,
    preview_surface::{Mode, PreviewController},
    project::Project,
    selection_state, time_format,
    transport::{self, PlaybarSeek},
};

pub fn inspect_video(
    project: Rc<RefCell<Project>>,
    player: SharedPlayerState,
    preferences: SharedPreferences,
    target: CaptureTarget,
) -> gtk::Overlay {
    let media = PreviewMedia::new(
        project.clone(),
        player.clone(),
        None,
        preferences.clone(),
        true,
        move |project, config, _| {
            shrimply_preview_runtime::spawn_inspection_worker(project, config, target)
        },
    );
    let surface = PreviewController::new(
        project.clone(),
        player.clone(),
        selection_state::new(),
        preview_focus::new(),
        preferences.clone(),
        media.clone(),
        Mode::Inspect,
    );
    let video = surface.widget();
    video.set_vexpand(false);
    let ratio = move || {
        let size = project.borrow().canvas_size;
        size.width.max(1) as f32 / size.height.max(1) as f32
    };
    let frame = gtk::AspectFrame::builder()
        .obey_child(false)
        .ratio(ratio())
        .yalign(0.0)
        .child(video)
        .build();
    let weak = frame.downgrade();
    let alive = weak.clone();
    player_state::connect_while_alive_named(
        &player,
        "inspector video aspect",
        move || alive.upgrade().is_some(),
        move |event| {
            if matches!(event, player_state::PlayerEvent::Project(change) if change.video)
                && let Some(frame) = weak.upgrade()
            {
                frame.set_ratio(ratio());
            }
        },
    );
    video.connect_resize(move |video, width, height| {
        let scale = video.scale_factor() as u32;
        media.set_preview_extent(Some([
            width.max(1) as u32 * scale,
            height.max(1) as u32 * scale,
        ]));
    });
    playback_shortcuts::attach(video, Some(preferences), move |command| {
        shrimply_editor_state::shortcuts::playback(&player, command)
    });

    let spinner = adw::Spinner::new();
    spinner.set_halign(gtk::Align::Center);
    spinner.set_valign(gtk::Align::Center);
    let error = gtk::Label::builder()
        .wrap(true)
        .valign(gtk::Align::Center)
        .css_classes(["error"])
        .visible(false)
        .build();
    let root = gtk::Overlay::builder().child(&frame).build();
    root.add_overlay(&spinner);
    root.add_overlay(&error);
    let surface = surface.weak();
    root.add_tick_callback(move |_, _| {
        let Some(surface) = surface() else {
            return glib::ControlFlow::Break;
        };
        let update = surface.poll_media();
        if let Some(message) = update.errors.first() {
            error.set_label(message);
            error.set_visible(true);
        }
        if update.visual.is_some() {
            error.set_visible(false);
        }
        surface.present(update.visual);
        spinner.set_visible(update.running && !surface.has_frame() && !error.is_visible());
        if update.running {
            glib::ControlFlow::Continue
        } else {
            glib::ControlFlow::Break
        }
    });
    root
}

pub struct ClipTransport {
    pub widget: gtk::Box,
    range: Rc<Cell<Option<[Time; 2]>>>,
    sync: Rc<dyn Fn()>,
}

impl ClipTransport {
    pub fn new(player: &SharedPlayerState, info: &gtk::Button) -> Self {
        let range = Rc::new(Cell::new(None));
        let play = transport::play_button(player, Some(range.clone()));
        play.add_css_class("circular");
        let scale = transport::seek_scale();
        scale.set_tooltip_i18n("Playback");
        let seek = PlaybarSeek::attach(&scale, player, Some(range.clone()));
        let elapsed = gtk::Label::builder().css_classes(["monospace"]).build();
        let duration = gtk::Label::builder().css_classes(["monospace"]).build();
        let end = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        end.append(&duration);
        end.append(info);
        let readout = gtk::CenterBox::builder()
            .start_widget(&elapsed)
            .end_widget(&end)
            .build();
        play.set_halign(gtk::Align::Center);
        play.set_valign(gtk::Align::Center);
        let times = gtk::Overlay::builder().child(&readout).build();
        times.add_overlay(&play);
        times.set_measure_overlay(&play, true);
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.set_margin_start(8);
        widget.set_margin_end(8);
        widget.append(&scale);
        widget.append(&times);
        let tick_seek = seek.clone();
        let sync: Rc<dyn Fn()> = Rc::new({
            let scale = scale.downgrade();
            let play = play.downgrade();
            let elapsed = elapsed.downgrade();
            let duration = duration.downgrade();
            let player = Rc::downgrade(player);
            let range = range.clone();
            move || {
                let (Some(scale), Some(play), Some(elapsed), Some(duration), Some(player)) = (
                    scale.upgrade(),
                    play.upgrade(),
                    elapsed.upgrade(),
                    duration.upgrade(),
                    player.upgrade(),
                ) else {
                    return;
                };
                let state = player_state::snapshot(&player);
                let [start, end] = range.get().unwrap_or([Time::ZERO; 2]);
                scale.set_sensitive(range.get().is_some());
                play.set_sensitive(range.get().is_some());
                elapsed.set_label(&time_format::playback_time(
                    state.position.clamp(start, end).saturating_sub(start),
                ));
                duration.set_label(&time_format::playback_time(end.saturating_sub(start)));
                seek.sync(&scale, state);
            }
        });
        scale.add_tick_callback({
            let player = player.clone();
            let seek = tick_seek;
            move |_, _| {
                seek.flush(&player);
                glib::ControlFlow::Continue
            }
        });
        let alive = widget.downgrade();
        let update = sync.clone();
        player_state::connect_while_alive_named(
            player,
            "inspector transport",
            move || alive.upgrade().is_some(),
            move |_| update(),
        );
        sync();
        Self {
            widget,
            range,
            sync,
        }
    }

    pub fn set_range(&self, range: Option<[Time; 2]>) {
        if self.range.replace(range) != range {
            (self.sync)();
        }
    }
}
