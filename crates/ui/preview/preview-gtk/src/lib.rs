#![recursion_limit = "256"]

use shrimply_components_gtk::tr;
use shrimply_components_gtk::ui::I18nFileFilterExt;
use shrimply_components_gtk::ui::I18nMenuExt;
use shrimply_components_gtk::ui::I18nWidgetExt;
use std::cell::{Cell, RefCell};

mod fullscreen;
mod paint_toolbar;
mod preview_surface;
mod rail;
mod transport;
use shrimply_preview_render_core::playback::toolbar::{
    self as preview_toolbar, ContextAction, RailSlot,
};
use shrimply_preview_runtime::PreviewMedia;
pub use shrimply_preview_runtime::{
    playback_speed_label, playback_time_label, rendered_frame_rate_label,
};

pub use panko::Color;
pub use panko_core::Fraction;
pub use shrimply_audio_engine as audio;
pub use shrimply_components_gtk::{gl_loader, playback_shortcuts};
pub use shrimply_editor_state::player_state;
pub use shrimply_editor_state::preview_focus;
pub use shrimply_project_document::{caption, project, time_format};
pub use shrimply_project_evaluation as transform_eval;
pub use shrimply_property_model::timeline_value;
pub use shrimply_render_core::math;
pub use shrimply_timeline_edit::selection_state;
pub use shrimply_visual_modifiers as modifiers;

pub mod preferences {
    pub use shrimply_editor_state::preferences as store;
}

pub mod timeline {
    pub use shrimply_components_gtk::canvas as renderer;
}
use std::{rc::Rc, sync::Arc};

use crate::audio::AudioPlayer;
use crate::player_state::SharedPlayerState;
use crate::preferences::store as preferences_store;
use crate::preview_focus::SharedPreviewFocus;
use crate::preview_surface::PreviewController;
use crate::project::{Project, Time};
use crate::selection_state::SharedSelectionState;
use crate::timeline::renderer::vec2;
use adw::prelude::{AdwDialogExt, AlertDialogExt};
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use shrimply_components_gtk::ui::ActivityIndicator;
use shrimply_paint_edit_nori::{PAINT_PREVIEW_STATE, PaintPreviewState};
use shrimply_playback_performance as playback_performance;
use shrimply_preview_runtime::VideoEvent;

use shrimply_preview_provider_nori::playback::STEP_REPEAT_TICK;

pub fn new(
    project: Rc<RefCell<Project>>,
    player_state: SharedPlayerState,
    playback_performance: playback_performance::SharedCollector,
    selection_state: SharedSelectionState,
    preview_focus: SharedPreviewFocus,
    preferences: preferences_store::SharedPreferences,
    audio_player: Rc<AudioPlayer>,
) -> (gtk::Widget, gio::SimpleAction) {
    let scopes = gio::SimpleAction::new_stateful("scopes", None, &false.to_variant());
    let view = player(
        project,
        player_state,
        playback_performance,
        Some((selection_state, preview_focus, &scopes)),
        preferences,
        audio_player,
    );
    (view.upcast(), scopes)
}

pub fn snapshot(
    project: Project,
    preferences: preferences_store::SharedPreferences,
) -> Result<gtk::Widget, String> {
    let player_state = player_state::new(project.duration(), project.fps);
    let performance = playback_performance::open(Arc::new(project.clone()));
    let audio = Rc::new(AudioPlayer::new(&project, Arc::default())?);
    let project = Rc::new(RefCell::new(project));
    player_state::connect_audio_playback(&project, &player_state, &audio);
    let view = player(
        project,
        player_state.clone(),
        performance,
        None,
        preferences,
        audio.clone(),
    );
    view.add_tick_callback(move |view, _| {
        player_state::tick(&player_state);
        if let Some(error) = audio.take_failure() {
            player_state::set_playing(&player_state, false);
            let alert =
                adw::AlertDialog::new(Some(tr!("Audio playback stopped").as_ref()), Some(&error));
            alert.add_response("close", tr!("Close").as_ref());
            alert.set_close_response("close");
            alert.present(Some(view));
        }
        glib::ControlFlow::Continue
    });
    Ok(view.upcast())
}

fn player(
    project: Rc<RefCell<Project>>,
    player_state: SharedPlayerState,
    playback_performance: playback_performance::SharedCollector,
    editing: Option<(SharedSelectionState, SharedPreviewFocus, &gio::SimpleAction)>,
    preferences: preferences_store::SharedPreferences,
    audio_player: Rc<AudioPlayer>,
) -> gtk::Overlay {
    let read_only = editing.is_none();
    if !read_only {
        fullscreen::install_css();
    }
    let ((selection_state, preview_focus), scope_action) = editing.map_or_else(
        || ((selection_state::new(), preview_focus::new()), None),
        |(selection, focus, scopes)| ((selection, focus), Some(scopes)),
    );
    let media = PreviewMedia::new(
        project.clone(),
        player_state.clone(),
        playback_performance.clone(),
        preferences.clone(),
        read_only,
        if read_only {
            shrimply_preview_runtime::spawn_snapshot_worker
        } else {
            shrimply_preview_runtime::spawn_worker
        },
    );
    let video_surface = PreviewController::new(
        project.clone(),
        player_state.clone(),
        selection_state.clone(),
        preview_focus,
        preferences.clone(),
        media.clone(),
        read_only,
    );

    let duration = project.borrow().duration();
    let progress_scale = gtk::Scale::with_range(
        gtk::Orientation::Horizontal,
        0.0,
        duration.as_secs_f64().max(0.01),
        0.01,
    );
    progress_scale.set_draw_value(false);
    progress_scale.set_hexpand(true);

    let step_back_button = gtk::Button::from_icon_name(preview_toolbar::STEP_BACK_ICON);
    step_back_button.set_tooltip_i18n("Step back one frame");
    let play_button = gtk::Button::from_icon_name(preview_toolbar::PLAY_ICON);
    play_button.set_tooltip_i18n("Play");
    let step_forward_button = gtk::Button::from_icon_name(preview_toolbar::STEP_FORWARD_ICON);
    step_forward_button.set_tooltip_i18n("Step forward one frame");
    let fullscreen_button = gtk::Button::from_icon_name(preview_toolbar::FULLSCREEN_ICON);
    fullscreen_button.set_tooltip_i18n("Fullscreen preview");
    fullscreen_button.set_visible(!read_only);
    let guide_button = rail::toggle();
    guide_button.set_child(Some(&rail::icon(preview_toolbar::GUIDE_ICON)));
    guide_button.set_tooltip_i18n("Guide");
    guide_button.set_active(preferences_store::snapshot(&preferences).preview_guides_visible);
    let guide_preferences = preferences.clone();
    guide_button.connect_toggled(move |button| {
        preferences_store::set_preview_guides_visible(&guide_preferences, button.is_active());
    });
    let synced_guide_button = guide_button.downgrade();
    preferences_store::connect(&preferences, move |snapshot| {
        if let Some(button) = synced_guide_button.upgrade()
            && button.is_active() != snapshot.preview_guides_visible
        {
            button.set_active(snapshot.preview_guides_visible);
        }
    });
    step_back_button.add_css_class("flat");
    play_button.add_css_class("flat");
    step_forward_button.add_css_class("flat");
    fullscreen_button.add_css_class("flat");
    let time_label = gtk::Label::builder()
        .halign(gtk::Align::Start)
        .width_chars(34)
        .build();
    time_label.add_css_class("monospace");
    let (playback_speed, playback_speed_label) =
        rail::readout(tr!("x1").as_ref(), rail::LAYOUT.slot_size);
    rail::slot(&playback_speed);
    playback_speed.add_css_class("preview-rail-speed");
    playback_speed.add_css_class("dim-label");
    playback_speed_label.set_tooltip_i18n("Playback speed");
    let (frame_rate, frame_rate_label) =
        rail::readout(tr!("--").as_ref(), rail::LAYOUT.content_size());
    frame_rate_label.add_css_class("monospace");
    frame_rate_label.add_css_class("preview-frame-rate-label");
    let frame_rate_button = rail::toggle();
    frame_rate_button.set_action_name(Some("win.performance"));
    frame_rate_button.set_tooltip_i18n("Performance");
    frame_rate_button.set_child(Some(&frame_rate));

    let playbar_controls = transport::controls(
        &[&step_back_button, &play_button, &step_forward_button],
        &progress_scale,
        &time_label,
        &fullscreen_button,
    );
    playbar_controls.set_valign(gtk::Align::Start);
    playbar_controls.set_vexpand(false);
    let layout = rail::LAYOUT;
    let left_bar = gtk::Box::new(gtk::Orientation::Vertical, layout.spacing);
    left_bar.set_width_request(layout.width);
    left_bar.set_margin_top(layout.padding);
    left_bar.set_margin_bottom(layout.padding);
    left_bar.set_halign(gtk::Align::Fill);
    left_bar.set_hexpand(true);
    left_bar.set_valign(gtk::Align::Fill);
    left_bar.set_vexpand(true);
    let loading_indicator = rail::activity(preview_toolbar::READY_ICON);
    rail::slot(loading_indicator.widget());
    loading_indicator
        .widget()
        .update_property(&[gtk::accessible::Property::Label(
            tr!("Preview ready").as_ref(),
        )]);
    let (ocr_button, ocr_indicator) = preview_surface::ocr::button(&video_surface, &preferences);
    let divider = rail::divider();
    for slot in layout.slots {
        if read_only && matches!(slot, RailSlot::TextSelection | RailSlot::FrameRate) {
            continue;
        }
        let view: &gtk::Widget = match slot {
            RailSlot::Status => loading_indicator.widget().upcast_ref(),
            RailSlot::FrameRate => frame_rate_button.upcast_ref(),
            RailSlot::Speed => playback_speed.upcast_ref(),
            RailSlot::Divider => divider.upcast_ref(),
            RailSlot::Guides => guide_button.upcast_ref(),
            RailSlot::TextSelection => ocr_button.upcast_ref(),
        };
        left_bar.append(view);
    }
    if !read_only {
        left_bar.append(&paint_toolbar::new(
            project.clone(),
            player_state.clone(),
            selection_state.clone(),
            video_surface.clone(),
        ));
    }
    let side_controls = gtk::Box::new(gtk::Orientation::Vertical, 0);
    side_controls.set_hexpand(false);
    side_controls.set_valign(gtk::Align::Fill);
    side_controls.set_vexpand(true);
    side_controls.set_halign(gtk::Align::Start);
    let rail_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .min_content_width(layout.width)
        .max_content_width(layout.width)
        .propagate_natural_width(true)
        .propagate_natural_height(false)
        .vexpand(true)
        .child(&left_bar)
        .build();
    side_controls.append(&rail_scroll);
    side_controls.set_visible(preferences_store::snapshot(&preferences).preview_controls_visible);

    let video_overlay = gtk::Overlay::new();
    video_overlay.set_hexpand(true);
    video_overlay.set_vexpand(true);
    video_overlay.set_child(Some(video_surface.widget()));
    if !read_only {
        attach_preview_context_menu(&video_surface, preferences.clone());
    }

    let controls_host = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    controls_host.set_hexpand(true);
    controls_host.set_vexpand(true);
    controls_host.append(&side_controls);
    controls_host.append(&video_overlay);
    let layout = gtk::Box::new(gtk::Orientation::Vertical, 0);
    layout.set_hexpand(true);
    layout.set_vexpand(true);
    let scopes = scope_action.map(|action| {
        let pane = preview_surface::scopes::pane(&video_surface);
        let split = gtk::Paned::new(gtk::Orientation::Horizontal);
        controls_host
            .set_width_request(shrimply_components_gtk::layout::MIN_PREVIEW_WIDTH as i32 / 2);
        split.set_start_child(Some(&controls_host));
        split.set_end_child(Some(&pane));
        split.set_shrink_start_child(false);
        split.set_shrink_end_child(false);
        split.set_resize_start_child(true);
        split.set_resize_end_child(false);
        layout.append(&split);
        let weak = split.downgrade();
        action.connect_change_state(move |action, state| {
            let Some(visible) = state.and_then(|state| state.get::<bool>()) else {
                return;
            };
            if let Some(split) = weak.upgrade()
                && let Some(pane) = split.end_child()
            {
                if visible && !split.is_position_set() {
                    split.set_position(
                        (split.width() - preview_surface::scopes::DEFAULT_WIDTH).max(0),
                    );
                }
                pane.set_visible(visible);
                action.set_state(&visible.to_variant());
            }
        });
        pane
    });
    if scopes.is_none() {
        layout.append(&controls_host);
    }
    layout.append(&playbar_controls);
    playback_shortcuts::attach(video_surface.widget(), Some(preferences.clone()), {
        let player = player_state.clone();
        move |command| shrimply_editor_state::shortcuts::playback(&player, command)
    });

    let preview_area = gtk::Overlay::new();
    preview_area.set_width_request(shrimply_components_gtk::layout::MIN_PREVIEW_WIDTH as i32);
    preview_area.set_hexpand(true);
    preview_area.set_vexpand(true);
    preview_area.set_child(Some(&layout));

    player_state::set_duration(&player_state, duration);

    let playbar_seek = transport::PlaybarSeek::attach(&progress_scale, &player_state);
    update_controls(
        &play_button,
        &time_label,
        &playback_speed_label,
        &progress_scale,
        &playbar_seek,
        &player_state,
    );

    attach_frame_pump(
        PreviewFramePumpWidgets {
            preview_area: preview_area.clone(),
            video_surface: video_surface.clone(),
            loading_indicator,
            frame_rate_label: frame_rate_label.clone(),
            playbar_seek: playbar_seek.clone(),
            ocr_button,
            ocr_indicator,
        },
        player_state.clone(),
    );

    let caption_surface = video_surface.widget().downgrade();
    player_state::connect_named(&player_state, "video player caption render", move |event| {
        if (matches!(event, player_state::PlayerEvent::State(_))
            || matches!(event, player_state::PlayerEvent::Project(change) if change.captions))
            && let Some(area) = caption_surface.upgrade()
        {
            area.queue_render();
        }
    });

    let controls_state = Rc::downgrade(&player_state);
    let controls_play_button = play_button.downgrade();
    let controls_time_label = time_label.downgrade();
    let controls_playback_speed_label = playback_speed_label.downgrade();
    let controls_progress_scale = progress_scale.downgrade();
    player_state::connect_named(&player_state, "video player controls update", move |_| {
        let (Some(player), Some(play), Some(time), Some(speed), Some(scale)) = (
            controls_state.upgrade(),
            controls_play_button.upgrade(),
            controls_time_label.upgrade(),
            controls_playback_speed_label.upgrade(),
            controls_progress_scale.upgrade(),
        ) else {
            return;
        };
        update_controls(&play, &time, &speed, &scale, &playbar_seek, &player);
    });

    let play_state = player_state.clone();
    play_button.connect_clicked(move |_| {
        let snapshot = player_state::snapshot(&play_state);
        tracing::info!(
            "Play button clicked: playing {} -> {}, position {} / {}",
            snapshot.playing,
            !snapshot.playing,
            snapshot.position.as_label(),
            snapshot.duration.as_label()
        );
        player_state::toggle_playing(&play_state);
    });

    attach_step_button(&step_back_button, player_state.clone(), -1);
    attach_step_button(&step_forward_button, player_state.clone(), 1);
    if let Some(scopes) = scopes {
        fullscreen::attach(
            fullscreen::Widgets {
                layout: layout.clone(),
                video_overlay,
                controls: playbar_controls,
                side_controls,
                scopes,
                left_bar,
                button: fullscreen_button.clone(),
                video_surface: video_surface.clone(),
                preferences,
            },
            player_state.clone(),
        );
    }

    let stop_media = media;
    let stop_audio_player = audio_player.clone();
    layout.connect_unrealize(move |_| {
        stop_media.stop();
        stop_audio_player.stop();
    });

    let clear_text = gio::SimpleAction::new("clear-text", None);
    let weak = video_surface.weak();
    clear_text.connect_activate(move |_, _| {
        if let Some(preview) = weak() {
            preview.clear_ocr_selection();
        }
    });
    let actions = gio::SimpleActionGroup::new();
    actions.add_action(&clear_text);
    if !read_only {
        let fullscreen = gio::SimpleAction::new("fullscreen", None);
        let button = fullscreen_button.downgrade();
        fullscreen.connect_activate(move |_, _| {
            if let Some(button) = button.upgrade() {
                button.emit_clicked();
            }
        });
        actions.add_action(&fullscreen);
    }
    preview_area.insert_action_group("viewer", Some(&actions));
    preview_area
}

struct PreviewFramePumpWidgets {
    preview_area: gtk::Overlay,
    video_surface: PreviewController,
    loading_indicator: ActivityIndicator,
    frame_rate_label: gtk::Label,
    playbar_seek: Rc<transport::PlaybarSeek>,
    ocr_button: gtk::ToggleButton,
    ocr_indicator: ActivityIndicator,
}

fn attach_frame_pump(widgets: PreviewFramePumpWidgets, player_state: SharedPlayerState) {
    let PreviewFramePumpWidgets {
        preview_area,
        video_surface,
        loading_indicator,
        frame_rate_label,
        playbar_seek,
        ocr_button,
        ocr_indicator,
    } = widgets;
    preview_area.add_tick_callback(move |_, _| {
        playbar_seek.flush(&player_state);
        let update = video_surface.poll_media();
        if !update.running {
            return glib::ControlFlow::Break;
        }
        if update.toolbar_changed {
            let toolbar = video_surface.toolbar();
            frame_rate_label.set_label(&toolbar.frame_rate);
            if loading_indicator.set_busy(toolbar.loading) {
                loading_indicator
                    .widget()
                    .update_property(&[gtk::accessible::Property::Label(&toolbar.status)]);
            }
        }

        if let Some(event) = update.visual {
            match event {
                VideoEvent::Frame {
                    frame,
                    position,
                    revision,
                    settled,
                    ..
                } => {
                    video_surface.set_frame(frame, position, revision, settled);
                }
                VideoEvent::Clear { size, .. } => {
                    video_surface.clear_frame(size);
                }
                VideoEvent::Manim(_) | VideoEvent::RenderError { .. } | VideoEvent::Error(_) => {
                    unreachable!()
                }
            }
        }

        video_surface.update_text_button(&ocr_button, &ocr_indicator);
        glib::ControlFlow::Continue
    });
}

fn attach_preview_context_menu(
    video_surface: &PreviewController,
    preferences: preferences_store::SharedPreferences,
) {
    let surface = video_surface.weak();
    let open = gio::SimpleAction::new(
        "open",
        Some(glib::VariantTy::new("(ddb)").expect("preview context parameters")),
    );
    open.connect_activate(move |_, parameter| {
        let Some(surface) = surface() else {
            return;
        };
        let area = surface.widget().clone();
        let (x, y, touch) = parameter
            .and_then(|value| value.get::<(f64, f64, bool)>())
            .expect("preview context source and position");
        let menu = gio::Menu::new();
        let actions = gio::SimpleActionGroup::new();
        if surface.select_ocr_context(vec2(x as f32, y as f32)) {
            menu.append_i18n(preview_toolbar::COPY_TEXT_LABEL, "preview.copy-text");
            let copy_text = gio::SimpleAction::new("copy-text", None);
            let copy_surface = surface.clone();
            copy_text.connect_activate(move |_, _| {
                copy_surface.copy_ocr_selection();
            });
            actions.add_action(&copy_text);
            menu.append_i18n(
                preview_toolbar::CREATE_SELECTION_LABEL,
                "preview.create-selection",
            );
            let create = gio::SimpleAction::new("create-selection", None);
            let create_surface = surface.clone();
            create.connect_activate(move |_, _| {
                if let Err(error) = create_surface.create_ocr_highlights() {
                    show_preview_error(
                        create_surface.widget(),
                        tr!("Could not create selection").as_ref(),
                        &error,
                    );
                }
            });
            actions.add_action(&create);
            show_preview_menu(&area, (x, y, touch), &menu, &actions, &preferences);
            return;
        }
        for item in preview_toolbar::context_menu(&preferences, true) {
            menu.append(
                Some(&item.label),
                Some(&format!("preview.{}", item.action.id())),
            );
            if item.checked.is_some() {
                let preferences = preferences.clone();
                let action = shrimply_components_gtk::ui::menu_action(
                    item.action.id(),
                    item.checked,
                    move || {
                        assert!(
                            item.action.activate(&preferences).is_none(),
                            "checked preview action completes in shared core"
                        );
                        preview_toolbar::context_menu(&preferences, true)
                            .into_iter()
                            .find(|entry| entry.action == item.action)
                            .and_then(|entry| entry.checked)
                    },
                );
                actions.add_action(&action);
            }
        }
        if surface.can_inspect_ebi() {
            menu.append_i18n("Inspect Ebi Element", "preview.inspect-ebi");
            let inspect = gio::SimpleAction::new("inspect-ebi", None);
            let inspect_surface = surface.clone();
            inspect.connect_activate(move |_, _| {
                let surface = inspect_surface.clone();
                glib::idle_add_local_once(move || {
                    if surface.widget().is_mapped() {
                        surface.inspect_ebi(vec2(x as f32, y as f32));
                    }
                });
            });
            actions.add_action(&inspect);
        }
        let copy = gio::SimpleAction::new(ContextAction::CopyImage.id(), None);
        copy.set_enabled(surface.has_frame());
        let copy_area = area.clone();
        let copy_surface = surface.clone();
        copy.connect_activate(move |_, _| match copy_surface.current_frame_texture() {
            Ok(Some(texture)) => copy_area.display().clipboard().set_texture(&texture),
            Ok(None) => {}
            Err(error) => show_preview_error(&copy_area, "Could not copy preview image", &error),
        });
        actions.add_action(&copy);

        let save = gio::SimpleAction::new(ContextAction::SaveImage.id(), None);
        save.set_enabled(surface.has_frame());
        let save_area = area.clone();
        let save_surface = surface.clone();
        let save_preferences = preferences.clone();
        save.connect_activate(move |_, _| {
            let texture = match save_surface.current_frame_texture() {
                Ok(Some(texture)) => texture,
                Ok(None) => return,
                Err(error) => {
                    show_preview_error(&save_area, "Could not save preview image", &error);
                    return;
                }
            };
            let filter = gtk::FileFilter::new();
            filter.set_name_i18n("PNG image");
            filter.add_mime_type("image/png");
            filter.add_pattern("*.png");
            let filters = gio::ListStore::new::<gtk::FileFilter>();
            filters.append(&filter);
            let label = "Save Preview Image";
            let dialog = gtk::FileDialog::builder()
                .title(tr!(label).as_ref())
                .initial_name("preview.png")
                .filters(&filters)
                .default_filter(&filter)
                .build();
            let initial_folder = preferences_store::preview_image_folder(&save_preferences)
                .or_else(|| glib::user_special_dir(glib::UserDirectory::Pictures));
            if let Some(folder) = initial_folder {
                dialog.set_initial_folder(Some(&gio::File::for_path(folder)));
            }
            let parent = save_area.root().and_downcast::<gtk::Window>();
            let result_area = save_area.clone();
            let result_preferences = save_preferences.clone();
            shrimply_components_gtk::file_picker::save(
                label,
                &dialog,
                parent.as_ref(),
                move |result| {
                    let Ok(file) = result else {
                        return;
                    };
                    let Some(mut path) = file.path() else {
                        show_preview_error(
                            &result_area,
                            "Could not save preview image",
                            "The selected location does not have a local path.",
                        );
                        return;
                    };
                    if !path
                        .extension()
                        .and_then(|extension| extension.to_str())
                        .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
                    {
                        path.set_extension("png");
                    }
                    if let Some(folder) = path.parent() {
                        preferences_store::set_preview_image_folder(&result_preferences, folder);
                    }
                    if let Err(error) = texture.save_to_png(&path) {
                        show_preview_error(
                            &result_area,
                            "Could not save preview image",
                            &error.to_string(),
                        );
                    }
                },
            );
        });
        actions.add_action(&save);

        show_preview_menu(&area, (x, y, touch), &menu, &actions, &preferences);
    });
    let actions = gio::SimpleActionGroup::new();
    actions.add_action(&open);
    video_surface
        .widget()
        .insert_action_group("preview-context", Some(&actions));
    let click = gtk::GestureClick::new();
    click.set_button(3);
    let area = video_surface.widget().downgrade();
    click.connect_pressed(move |_, _, x, y| {
        let Some(area) = area.upgrade() else {
            return;
        };
        area.activate_action("preview-context.open", Some(&(x, y, false).to_variant()))
            .expect("preview context menu is installed");
    });
    video_surface.widget().add_controller(click);
}

fn show_preview_menu(
    area: &gtk::GLArea,
    (x, y, touch): (f64, f64, bool),
    menu: &gio::Menu,
    actions: &gio::SimpleActionGroup,
    preferences: &preferences_store::SharedPreferences,
) {
    if shrimply_components_gtk::layout::menu_uses_bottom_sheet(if touch {
        "touch"
    } else {
        "pointer"
    }) {
        let dialog = shrimply_components_gtk::ui::action_menu_sheet(menu, "preview", actions, &[]);
        dialog.present(Some(area));
        return;
    }
    let popover = preview_popover(area, menu, x, y);
    popover.insert_action_group("preview", Some(actions));
    if actions.has_action("copy-text") {
        let controller = gtk::EventControllerKey::new();
        controller.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = popover.downgrade();
        let preferences = preferences.clone();
        controller.connect_key_pressed(move |_, key, _, flags| {
            use preferences_store::shortcuts::{self, Command, Platform, Scope};
            if shrimply_components_gtk::shortcuts::chord(key, flags).is_some_and(|chord| {
                shortcuts::resolve(&preferences, Scope::Preview, Platform::Gtk, chord)
                    == Some(Command::CopyPreviewText)
            }) && let Some(popover) = weak.upgrade()
            {
                popover
                    .activate_action("preview.copy-text", None)
                    .expect("OCR copy action is installed");
                popover.popdown();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        popover.add_controller(controller);
    }
    popover.popup();
}

fn preview_popover(area: &gtk::GLArea, menu: &gio::Menu, x: f64, y: f64) -> gtk::PopoverMenu {
    let parent = area.parent().expect("preview GLArea must have a parent");
    let point = area
        .compute_point(&parent, &gtk::graphene::Point::new(x as f32, y as f32))
        .expect("preview coordinates must translate to its parent");
    let popover = gtk::PopoverMenu::from_model(Some(menu));
    popover.set_has_arrow(false);
    popover.set_position(gtk::PositionType::Bottom);
    popover.set_halign(gtk::Align::Start);
    popover.set_parent(&parent);
    popover.set_pointing_to(Some(&gdk::Rectangle::new(
        point.x() as i32,
        point.y() as i32,
        1,
        1,
    )));
    shrimply_components_gtk::ui::unparent_on_close(&popover);
    popover
}

fn show_preview_error(area: &gtk::GLArea, heading: &str, body: &str) {
    let dialog = adw::AlertDialog::new(Some(heading), Some(body));
    dialog.present(area.root().and_downcast::<gtk::Window>().as_ref());
}

fn update_controls(
    play_button: &gtk::Button,
    time_label: &gtk::Label,
    playback_speed_label: &gtk::Label,
    progress_scale: &gtk::Scale,
    playbar_seek: &transport::PlaybarSeek,
    player_state: &SharedPlayerState,
) {
    let snapshot = player_state::snapshot(player_state);
    if snapshot.playing {
        play_button.set_icon_name(preview_toolbar::PAUSE_ICON);
        play_button.set_tooltip_i18n("Pause");
    } else {
        play_button.set_icon_name(preview_toolbar::PLAY_ICON);
        play_button.set_tooltip_i18n("Play");
    }

    time_label.set_label(&playback_time_label(snapshot.position, snapshot.duration));
    let playback_speed_text = crate::playback_speed_label(snapshot.playback_speed);
    playback_speed_label.set_label(&playback_speed_text);
    playback_speed_label.set_tooltip_text(Some(&shrimply_components_gtk::i18n::text_args(
        "Playback speed %{speed}",
        &[("speed", playback_speed_text)],
    )));

    playbar_seek.sync(progress_scale, snapshot);
}

fn attach_step_button(button: &gtk::Button, player_state: SharedPlayerState, delta: i32) {
    let press_generation = Rc::new(Cell::new(0u64));
    let click = gtk::GestureClick::new();
    click.set_button(1);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);

    let pressed_state = player_state.clone();
    let pressed_generation = press_generation.clone();
    click.connect_pressed(move |_, _, _, _| {
        let generation = pressed_generation.get().wrapping_add(1);
        pressed_generation.set(generation);
        player_state::set_playing(&pressed_state, false);
        player_state::step_frames(&pressed_state, delta);

        let repeat_state = pressed_state.clone();
        let repeat_generation = pressed_generation.clone();
        glib::timeout_add_local(STEP_REPEAT_TICK, move || {
            if repeat_generation.get() != generation {
                return glib::ControlFlow::Break;
            }

            player_state::set_playing(&repeat_state, false);
            player_state::step_frames(&repeat_state, delta);
            glib::ControlFlow::Continue
        });
    });

    let released_generation = press_generation.clone();
    click.connect_released(move |_, _, _, _| {
        released_generation.set(released_generation.get().wrapping_add(1));
    });

    let cancelled_generation = press_generation.clone();
    click.connect_cancel(move |_, _| {
        cancelled_generation.set(cancelled_generation.get().wrapping_add(1));
    });

    button.add_controller(click);
}
