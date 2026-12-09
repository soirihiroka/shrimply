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
        media,
        Mode::Inspect,
    );
    let video = surface.widget();
    video.set_height_request(1);
    video.set_vexpand(false);
    let size_project = project.clone();
    video.connect_resize(move |video, width, _| {
        let size = size_project.borrow().canvas_size;
        let height = (i64::from(width) * i64::from(size.height) / i64::from(size.width.max(1)))
            .clamp(1, i64::from(i32::MAX)) as i32;
        if video.height_request() != height {
            video.set_height_request(height);
        }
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
    let root = gtk::Overlay::builder().child(video).build();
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
        let elapsed = gtk::Label::builder().css_classes(["numeric"]).build();
        let duration = gtk::Label::builder().css_classes(["numeric"]).build();
        let times = gtk::CenterBox::builder()
            .start_widget(&elapsed)
            .center_widget(&play)
            .end_widget(&duration)
            .build();
        let controls = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        times.set_hexpand(true);
        controls.append(&times);
        controls.append(info);
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.append(&scale);
        widget.append(&controls);
        let tick_seek = seek.clone();
        let sync: Rc<dyn Fn()> = Rc::new({
            let scale = scale.downgrade();
            let elapsed = elapsed.downgrade();
            let duration = duration.downgrade();
            let player = Rc::downgrade(player);
            let range = range.clone();
            move || {
                let (Some(scale), Some(elapsed), Some(duration), Some(player)) = (
                    scale.upgrade(),
                    elapsed.upgrade(),
                    duration.upgrade(),
                    player.upgrade(),
                ) else {
                    return;
                };
                let state = player_state::snapshot(&player);
                let [start, end] = range.get().unwrap_or([Time::ZERO, state.duration]);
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
