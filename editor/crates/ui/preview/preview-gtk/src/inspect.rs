use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use gtk::glib;
use shrimply_preview_render_core::CaptureTarget;

use crate::{
    PreviewMedia, playback_shortcuts, player_state,
    player_state::SharedPlayerState,
    preferences::store::SharedPreferences,
    preview_focus,
    preview_surface::{Mode, PreviewController},
    project::Project,
    selection_state,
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
