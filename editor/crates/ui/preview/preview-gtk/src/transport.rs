use std::{cell::Cell, rc::Rc};

use adw::prelude::*;
use gtk::{gdk, glib};
use shrimply_components_gtk::{
    layout::{TRANSPORT_ROW_MIN_WIDTH, TRANSPORT_TIME_COLUMNS},
    ui::I18nWidgetExt,
};

use crate::preview_toolbar;

use crate::{player_state, project::Time};
use player_state::{SharedPlayerState, Snapshot};

type ClipRange = Rc<Cell<Option<[Time; 2]>>>;

pub struct Playbar {
    pub widget: gtk::Box,
    range: Option<ClipRange>,
    sync: Rc<dyn Fn()>,
}

impl Playbar {
    pub fn new(player: &SharedPlayerState, trailing: &gtk::Button, clip: bool) -> Self {
        let range = clip.then(|| Rc::new(Cell::new(None)));
        let play = play_button(player, range.clone());
        let step = |icon, label, delta| {
            let button = gtk::Button::from_icon_name(icon);
            button.set_tooltip_i18n(label);
            button.add_css_class("flat");
            attach_step_button(&button, player.clone(), delta, range.clone());
            button
        };
        let back = step(preview_toolbar::STEP_BACK_ICON, "Step back one frame", -1);
        let forward = step(
            preview_toolbar::STEP_FORWARD_ICON,
            "Step forward one frame",
            1,
        );
        let progress = seek_scale();
        progress.set_tooltip_i18n("Playback");
        let time = gtk::Label::builder().css_classes(["monospace"]).build();
        let seek = PlaybarSeek::attach(&progress, player, range.clone());
        let widget = controls(&[&back, &play, &forward], &progress, &time, trailing);
        let sync: Rc<dyn Fn()> = Rc::new({
            let time = time.downgrade();
            let progress = progress.downgrade();
            let buttons = [back, play, forward].map(|button| button.downgrade());
            let state = Rc::downgrade(player);
            let range = range.clone();
            let seek = seek.clone();
            move || {
                let (Some(time), Some(progress), Some(state)) =
                    (time.upgrade(), progress.upgrade(), state.upgrade())
                else {
                    return;
                };
                let snapshot = player_state::snapshot(&state);
                let bound = range.as_ref().and_then(|range| range.get());
                let enabled = range.is_none() || bound.is_some();
                let (position, duration) = if enabled {
                    shrimply_preview_render_core::playback::visible_times(snapshot, bound)
                } else {
                    (Time::ZERO, Time::ZERO)
                };
                time.set_label(&crate::time_format::playback_readout(
                    position,
                    duration,
                    time.width_chars() == 0,
                ));
                progress.set_sensitive(enabled);
                for button in buttons.iter().filter_map(|button| button.upgrade()) {
                    button.set_sensitive(enabled);
                }
                seek.sync(&progress, snapshot);
            }
        });
        let alive = widget.downgrade();
        let update = sync.clone();
        player_state::connect_while_alive_named(
            player,
            "preview playbar",
            move || alive.upgrade().is_some(),
            move |_| update(),
        );
        progress.add_tick_callback({
            let player = player.clone();
            move |_, _| {
                seek.flush(&player);
                glib::ControlFlow::Continue
            }
        });
        time.connect_width_chars_notify({
            let sync = sync.clone();
            move |_| sync()
        });
        sync();
        Self {
            widget,
            range,
            sync,
        }
    }

    pub fn set_range(&self, range: Option<[Time; 2]>) {
        if let Some(current) = &self.range
            && current.replace(range) != range
        {
            (self.sync)();
        }
    }
}

fn play_button(player: &SharedPlayerState, range: Option<ClipRange>) -> gtk::Button {
    let button = gtk::Button::from_icon_name(preview_toolbar::PLAY_ICON);
    button.add_css_class("flat");
    let update = |button: &gtk::Button, playing| {
        let (icon, label) = if playing {
            (preview_toolbar::PAUSE_ICON, "Pause")
        } else {
            (preview_toolbar::PLAY_ICON, "Play")
        };
        button.set_icon_name(icon);
        button.set_tooltip_i18n(label);
    };
    update(&button, player_state::snapshot(player).playing);
    let weak = button.downgrade();
    let alive = weak.clone();
    let state = Rc::downgrade(player);
    player_state::connect_while_alive_named(
        player,
        "playback button",
        move || alive.upgrade().is_some(),
        move |event| {
            if matches!(event, player_state::PlayerEvent::State(_))
                && let (Some(button), Some(state)) = (weak.upgrade(), state.upgrade())
            {
                update(&button, player_state::snapshot(&state).playing);
            }
        },
    );
    let player = player.clone();
    button.connect_clicked(move |_| {
        shrimply_preview_render_core::playback::toggle_in_range(
            &player,
            range.as_ref().and_then(|range| range.get()),
        );
    });
    button
}

fn seek_scale() -> gtk::Scale {
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.01);
    scale.set_draw_value(false);
    scale.set_hexpand(true);
    scale
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SeekInput {
    Button(u32),
    Touch(usize),
}

#[derive(Default)]
struct PlaybarSeek {
    input: Cell<Option<SeekInput>>,
    pending: Cell<Option<Time>>,
    syncing: Cell<bool>,
    range: Option<ClipRange>,
}

impl PlaybarSeek {
    pub(super) fn attach(
        scale: &gtk::Scale,
        player: &SharedPlayerState,
        range: Option<ClipRange>,
    ) -> Rc<Self> {
        let seek = Rc::new(Self {
            range,
            ..Self::default()
        });
        let events = gtk::EventControllerLegacy::new();
        events.set_propagation_phase(gtk::PropagationPhase::Capture);
        events.connect_event({
            let seek = seek.clone();
            let player = player.clone();
            let scale = scale.downgrade();
            move |_, event| {
                let kind = event.event_type();
                let input = match kind {
                    gdk::EventType::ButtonPress | gdk::EventType::ButtonRelease => event
                        .downcast_ref::<gdk::ButtonEvent>()
                        .map(|event| SeekInput::Button(event.button())),
                    gdk::EventType::TouchBegin
                    | gdk::EventType::TouchEnd
                    | gdk::EventType::TouchCancel => {
                        Some(SeekInput::Touch(event.event_sequence().as_ptr() as usize))
                    }
                    _ => None,
                };
                if matches!(
                    kind,
                    gdk::EventType::ButtonPress | gdk::EventType::TouchBegin
                ) && seek.input.get().is_none()
                    && input.is_some()
                {
                    seek.input.set(input);
                    player_state::set_scrubbing(&player, true);
                }
                let finishing = match kind {
                    gdk::EventType::ButtonRelease
                    | gdk::EventType::TouchEnd
                    | gdk::EventType::TouchCancel => input == seek.input.get(),
                    gdk::EventType::GrabBroken => true,
                    _ => false,
                };
                if finishing && let Some(scale) = scale.upgrade() {
                    seek.finish(&scale, &player);
                }
                glib::Propagation::Proceed
            }
        });
        scale.add_controller(events);
        scale.connect_unmap({
            let seek = seek.clone();
            let player = player.clone();
            move |scale| seek.finish(scale, &player)
        });
        scale.connect_value_changed({
            let seek = seek.clone();
            let player = player.clone();
            move |scale| {
                if seek.syncing.get() {
                    return;
                }
                let position = Time::from_seconds_f64(scale.value());
                if seek.input.get().is_some() {
                    seek.pending.set(Some(position));
                } else {
                    player_state::seek_time(&player, position);
                }
            }
        });
        seek
    }

    pub(super) fn sync(&self, scale: &gtk::Scale, snapshot: Snapshot) {
        if self.input.get().is_some() {
            return;
        }
        let [start, end] = self
            .range
            .as_ref()
            .and_then(|range| range.get())
            .unwrap_or([Time::ZERO, snapshot.duration.max(snapshot.position)]);
        let start = start.as_secs_f64();
        let end = end.as_secs_f64().max(start + 0.01);
        self.syncing.set(true);
        scale.set_range(start, end);
        scale.set_value(snapshot.position.as_secs_f64());
        self.syncing.set(false);
    }

    pub(super) fn flush(&self, player: &SharedPlayerState) {
        if let Some(position) = self.pending.take() {
            player_state::seek_time(player, position);
        }
    }

    fn finish(&self, scale: &gtk::Scale, player: &SharedPlayerState) {
        if self.input.take().is_some() {
            player_state::set_scrubbing(player, false);
            self.flush(player);
            self.sync(scale, player_state::snapshot(player));
        }
    }
}

fn controls(
    buttons: &[&gtk::Button],
    progress: &gtk::Scale,
    time: &gtk::Label,
    trailing: &gtk::Button,
) -> gtk::Box {
    const GAP: i32 = 8;
    let transport = gtk::Box::new(gtk::Orientation::Horizontal, GAP);
    for button in buttons {
        transport.append(*button);
    }
    trailing.set_hexpand(false);
    let first = gtk::Box::new(gtk::Orientation::Horizontal, GAP);
    let second = gtk::Box::new(gtk::Orientation::Horizontal, GAP);
    let rows = gtk::Box::new(gtk::Orientation::Vertical, GAP);
    rows.append(&first);
    rows.append(&second);
    let widgets = [
        transport.upcast_ref::<gtk::Widget>(),
        progress.upcast_ref(),
        time.upcast_ref(),
        trailing.upcast_ref(),
    ];
    for widget in widgets {
        first.append(widget);
    }
    second.set_visible(false);
    let wide_minimum = f64::from(rows.measure(gtk::Orientation::Horizontal, -1).0)
        .max(f64::from(TRANSPORT_ROW_MIN_WIDTH));
    let bin = adw::BreakpointBin::new();
    bin.set_child(Some(&rows));
    let sizing_bin = bin.downgrade();
    let rows = rows.downgrade();
    let first = first.downgrade();
    let second = second.downgrade();
    let widgets = widgets.map(|widget| widget.downgrade());
    let arrange: Rc<dyn Fn(bool)> = Rc::new(move |stacked| {
        let (Some(bin), Some(rows), Some(first), Some(second), Some(widgets)) = (
            sizing_bin.upgrade(),
            rows.upgrade(),
            first.upgrade(),
            second.upgrade(),
            widgets
                .iter()
                .map(|widget| widget.upgrade())
                .collect::<Option<Vec<_>>>(),
        ) else {
            return;
        };
        let focus = rows
            .root()
            .and_then(|root| root.focus())
            .filter(|focus| focus.is_ancestor(&rows));
        for widget in &widgets {
            widget
                .parent()
                .and_downcast::<gtk::Box>()
                .expect("transport controls belong to native rows")
                .remove(widget);
        }
        let time = widgets[2]
            .downcast_ref::<gtk::Label>()
            .expect("transport time label");
        time.set_width_chars(if stacked { 0 } else { TRANSPORT_TIME_COLUMNS });
        time.set_max_width_chars(TRANSPORT_TIME_COLUMNS);
        time.set_ellipsize(if stacked {
            gtk::pango::EllipsizeMode::End
        } else {
            gtk::pango::EllipsizeMode::None
        });
        time.set_hexpand(stacked);
        time.set_halign(if stacked {
            gtk::Align::End
        } else {
            gtk::Align::Start
        });
        if stacked {
            first.append(&widgets[1]);
            first.append(&widgets[3]);
            second.append(&widgets[0]);
            second.append(&widgets[2]);
        } else {
            for widget in &widgets {
                first.append(widget);
            }
        }
        second.set_visible(stacked);
        bin.set_height_request(rows.measure(gtk::Orientation::Vertical, -1).0);
        if let Some(focus) = focus {
            focus.grab_focus();
        }
    });
    arrange(true);
    bin.set_width_request(
        bin.child()
            .expect("transport rows")
            .measure(gtk::Orientation::Horizontal, -1)
            .0,
    );
    arrange(false);
    let breakpoint = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        wide_minimum.next_down(),
        adw::LengthUnit::Px,
    ));
    let apply = arrange.clone();
    breakpoint.connect_apply(move |_| apply(true));
    breakpoint.connect_unapply(move |_| arrange(false));
    bin.add_breakpoint(breakpoint);
    let host = gtk::Box::new(gtk::Orientation::Vertical, 0);
    host.set_margin_top(GAP);
    host.set_margin_bottom(GAP);
    host.set_margin_start(GAP);
    host.set_margin_end(GAP);
    host.append(&bin);
    host
}

fn attach_step_button(
    button: &gtk::Button,
    player: SharedPlayerState,
    delta: i32,
    range: Option<ClipRange>,
) {
    let step = Rc::new(move || {
        shrimply_preview_render_core::playback::step_in_range(
            &player,
            delta,
            range.as_ref().and_then(|range| range.get()),
        );
    });
    let pointer = Rc::new(Cell::new(None));
    let generation = Rc::new(Cell::new(0_u64));
    let click = gtk::GestureClick::new();
    click.set_button(gdk::BUTTON_PRIMARY);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    click.connect_pressed({
        let step = step.clone();
        let pointer = pointer.clone();
        let generation = generation.clone();
        move |_, _, _, _| {
            let id = generation.get().wrapping_add(1);
            generation.set(id);
            pointer.set(Some(id));
            step();
            let step = step.clone();
            let generation = generation.clone();
            glib::timeout_add_local(
                shrimply_preview_render_core::playback::toolbar::STEP_REPEAT_TICK,
                move || {
                    if generation.get() != id {
                        return glib::ControlFlow::Break;
                    }
                    step();
                    glib::ControlFlow::Continue
                },
            );
        }
    });
    let finish = {
        let pointer = pointer.clone();
        move || {
            generation.set(generation.get().wrapping_add(1));
            let id = pointer.get();
            let pointer = pointer.clone();
            glib::idle_add_local_once(move || {
                if pointer.get() == id {
                    pointer.set(None);
                }
            });
        }
    };
    let release = finish.clone();
    click.connect_released(move |_, _, _, _| release());
    let cancel = finish.clone();
    click.connect_cancel(move |_, _| cancel());
    button.connect_unmap(move |_| finish());
    button.connect_clicked(move |_| {
        // Native mouse activation follows the capture-phase press; keyboard
        // and accessibility activation still need to take the step.
        if pointer.get().is_none() {
            step();
        }
    });
    button.add_controller(click);
}
