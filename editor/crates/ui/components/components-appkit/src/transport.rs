use super::{ActionButton, EffectRole, EffectView, attach_control, symbol};
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSApplication, NSButton, NSColor, NSEventMask, NSEventType, NSFont, NSFontWeightRegular,
    NSLayoutConstraint, NSLayoutConstraintOrientation, NSLayoutPriorityDefaultLow, NSLineBreakMode,
    NSSlider, NSTextAlignment, NSTextField, NSView,
};
use objc2_foundation::{MainThreadMarker, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString};
use std::{
    cell::{Cell, OnceCell},
    rc::Rc,
};

use panko_core::{Time, fraction_from_f64, time_ratio_f64};
use shrimply_editor_state::player_state::{self, SharedPlayerState};
use shrimply_i18n::text;
use shrimply_preview_render_core::playback::{self, toolbar};
use shrimply_project_document::time_format::playback_readout;

const GAP: f64 = 6.0;
const BUTTON_SIZE: f64 = 28.0;
pub const ROW_HEIGHT: f64 = 44.0;

struct State {
    buttons: [Retained<NSView>; 3],
    progress: Retained<NSSlider>,
    time: Retained<NSTextField>,
    trailing: Retained<NSView>,
    height: OnceCell<Retained<NSLayoutConstraint>>,
    stacked: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = State]
    struct Transport;

    unsafe impl NSObjectProtocol for Transport {}

    impl Transport {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            unsafe { let _: () = msg_send![super(self), setFrameSize: size]; }
            self.sync_height(size.width);
            self.setNeedsLayout(true);
        }

        #[unsafe(method(layout))]
        fn layout(&self) {
            unsafe { let _: () = msg_send![super(self), layout]; }
            let width = self.bounds().size.width;
            if width <= 0.0 {
                return;
            }
            let state = self.ivars();
            let stacked = self.sync_height(width);
            let slider_h = state.progress.fittingSize().height;
            let time_size = state.time.fittingSize();
            let time_h = time_size.height;
            let trailing_x = (width - GAP - BUTTON_SIZE).max(GAP);
            let button_y = (ROW_HEIGHT - BUTTON_SIZE) / 2.0;

            if stacked {
                let slider_w = (trailing_x - GAP - GAP).max(0.0);
                state.progress.setFrame(NSRect::new(
                    NSPoint::new(GAP, (ROW_HEIGHT - slider_h) / 2.0),
                    NSSize::new(slider_w, slider_h),
                ));
                state.trailing.setFrame(NSRect::new(
                    NSPoint::new(trailing_x, button_y),
                    NSSize::new(BUTTON_SIZE, BUTTON_SIZE),
                ));
                let mut x = GAP;
                for button in &state.buttons {
                    button.setFrame(NSRect::new(
                        NSPoint::new(x, ROW_HEIGHT + button_y),
                        NSSize::new(BUTTON_SIZE, BUTTON_SIZE),
                    ));
                    x += BUTTON_SIZE + GAP;
                }
                let time_w = (width - GAP - x).max(0.0);
                state.time.setFrame(NSRect::new(
                    NSPoint::new(x, ROW_HEIGHT + (ROW_HEIGHT - time_h) / 2.0),
                    NSSize::new(time_w, time_h),
                ));
            } else {
                let mut x = GAP;
                for button in &state.buttons {
                    button.setFrame(NSRect::new(
                        NSPoint::new(x, button_y),
                        NSSize::new(BUTTON_SIZE, BUTTON_SIZE),
                    ));
                    x += BUTTON_SIZE + GAP;
                }
                let time_w = time_size.width.ceil().min((trailing_x - GAP - x).max(0.0));
                let time_x = (trailing_x - GAP - time_w).max(x);
                let slider_w = (time_x - GAP - x).max(0.0);
                state.progress.setFrame(NSRect::new(
                    NSPoint::new(x, (ROW_HEIGHT - slider_h) / 2.0),
                    NSSize::new(slider_w, slider_h),
                ));
                state.time.setFrame(NSRect::new(
                    NSPoint::new(time_x, (ROW_HEIGHT - time_h) / 2.0),
                    NSSize::new(time_w, time_h),
                ));
                state.trailing.setFrame(NSRect::new(
                    NSPoint::new(trailing_x, button_y),
                    NSSize::new(BUTTON_SIZE, BUTTON_SIZE),
                ));
            }
        }
    }
);

impl Transport {
    fn sync_height(&self, width: f64) -> bool {
        if width <= 0.0 {
            return self.ivars().stacked.get();
        }
        let stacked = shrimply_components_core::layout::transport_stacked(width as f32);
        if let Some(height) = self.ivars().height.get()
            && stacked != self.ivars().stacked.replace(stacked)
        {
            height.setConstant(if stacked {
                ROW_HEIGHT * 2.0
            } else {
                ROW_HEIGHT
            });
        }
        stacked
    }
}

fn build(
    buttons: [Retained<NSView>; 3],
    progress: Retained<NSSlider>,
    time: Retained<NSTextField>,
    trailing: Retained<NSView>,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    time.setAlignment(NSTextAlignment::Right);
    time.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    let view = Transport::alloc(mtm).set_ivars(State {
        buttons,
        progress,
        time,
        trailing,
        height: OnceCell::new(),
        stacked: Cell::new(false),
    });
    let view: Retained<Transport> = unsafe { msg_send![super(view), initWithFrame: NSRect::ZERO] };
    view.setTranslatesAutoresizingMaskIntoConstraints(false);
    view.setContentHuggingPriority_forOrientation(
        NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Horizontal,
    );
    view.setContentCompressionResistancePriority_forOrientation(
        NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Horizontal,
    );
    let state = view.ivars();
    for button in &state.buttons {
        view.addSubview(button);
    }
    view.addSubview(&state.progress);
    view.addSubview(&state.time);
    view.addSubview(&state.trailing);
    let height = view.heightAnchor().constraintEqualToConstant(ROW_HEIGHT);
    height.setActive(true);
    state
        .height
        .set(height)
        .expect("transport height installed once");
    view.into_super()
}

fn circular_glass_button(button: &NSButton, mtm: MainThreadMarker) -> Retained<NSView> {
    button.setBordered(false);
    let effect = EffectView::new(
        NSRect::new(NSPoint::ZERO, NSSize::new(BUTTON_SIZE, BUTTON_SIZE)),
        EffectRole::Controls,
        mtm,
    );
    effect.set_corner_radius(BUTTON_SIZE / 2.0);
    let glass = effect.view();
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    effect.set_content_view(Some(button));
    for constraint in [
        button
            .leadingAnchor()
            .constraintEqualToAnchor(&glass.leadingAnchor()),
        button
            .trailingAnchor()
            .constraintEqualToAnchor(&glass.trailingAnchor()),
        button
            .topAnchor()
            .constraintEqualToAnchor(&glass.topAnchor()),
        button
            .bottomAnchor()
            .constraintEqualToAnchor(&glass.bottomAnchor()),
    ] {
        constraint.setActive(true);
    }
    glass.into()
}

type ClipRange = Rc<Cell<Option<[Time; 2]>>>;

pub struct Playbar {
    pub view: Retained<NSView>,
    player: SharedPlayerState,
    range: Option<ClipRange>,
    buttons: [Retained<NSButton>; 3],
    progress: Retained<NSSlider>,
    time: Retained<NSTextField>,
    playing: Cell<Option<bool>>,
}

impl Playbar {
    pub fn new(
        player: &SharedPlayerState,
        trailing: &NSButton,
        clip: bool,
        mtm: MainThreadMarker,
    ) -> Self {
        let range = clip.then(|| Rc::new(Cell::new(None)));
        let step = |icon, label, delta| {
            let player = player.clone();
            let button = ActionButton::symbol(
                icon,
                &text(label),
                move || {
                    player_state::set_playing(&player, false);
                    player_state::step_frames(&player, delta);
                },
                mtm,
            );
            let button = Retained::from(button.view());
            let interval = toolbar::STEP_REPEAT_TICK.as_secs_f32();
            button.setContinuous(true);
            button.setPeriodicDelay_interval(interval, interval);
            button.sendActionOn(NSEventMask::LeftMouseDown | NSEventMask::Periodic);
            button
        };
        let back = step(toolbar::STEP_BACK_ICON, "Step back one frame", -1);
        let forward = step(toolbar::STEP_FORWARD_ICON, "Step forward one frame", 1);
        let play = ActionButton::symbol(
            toolbar::PLAY_ICON,
            &text("Play"),
            {
                let player = player.clone();
                let range = range.clone();
                move || {
                    playback::toggle_in_range(&player, range.as_ref().and_then(|range| range.get()))
                }
            },
            mtm,
        );
        let buttons = [back, Retained::from(play.view()), forward];

        let progress = unsafe { NSSlider::sliderWithTarget_action(None, None, mtm) };
        progress.setContinuous(true);
        progress.setMinValue(0.0);
        progress.setMaxValue(1.0);
        progress.sendActionOn(
            NSEventMask::LeftMouseDown | NSEventMask::LeftMouseDragged | NSEventMask::LeftMouseUp,
        );
        attach_control(
            &progress,
            {
                let player = player.clone();
                let range = range.clone();
                move |control| {
                    let scrubbing = NSApplication::sharedApplication(mtm)
                        .currentEvent()
                        .is_some_and(|event| {
                            matches!(
                                event.r#type(),
                                NSEventType::LeftMouseDown | NSEventType::LeftMouseDragged
                            )
                        });
                    player_state::set_scrubbing(&player, scrubbing);
                    let [start, end] = range
                        .as_ref()
                        .and_then(|range| range.get())
                        .unwrap_or([Time::ZERO, player_state::snapshot(&player).duration]);
                    let offset = end
                        .saturating_sub(start)
                        .scaled(fraction_from_f64(control.doubleValue()));
                    player_state::seek_time(&player, start.saturating_add(offset));
                }
            },
            mtm,
        );
        let time = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        time.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(
            NSFont::systemFontSize(),
            unsafe { NSFontWeightRegular },
        )));
        time.setTextColor(Some(&NSColor::secondaryLabelColor()));
        let view = build(
            std::array::from_fn(|index| circular_glass_button(&buttons[index], mtm)),
            progress.clone(),
            time.clone(),
            circular_glass_button(trailing, mtm),
            mtm,
        );
        Self {
            view,
            player: player.clone(),
            range,
            buttons,
            progress,
            time,
            playing: Cell::new(None),
        }
    }

    pub fn set_range(&self, bound: Option<[Time; 2]>) {
        if let Some(range) = &self.range {
            range.set(bound);
        }
    }

    pub fn sync(&self) {
        let snapshot = player_state::snapshot(&self.player);
        let bound = self.range.as_ref().and_then(|range| range.get());
        let enabled = self.range.is_none() || bound.is_some();
        self.progress.setEnabled(enabled);
        for button in &self.buttons {
            button.setEnabled(enabled);
        }
        let [start, end] = bound.unwrap_or([Time::ZERO, snapshot.duration]);
        let elapsed = snapshot.position.clamp(start, end).saturating_sub(start);
        let duration = end.saturating_sub(start);
        self.progress
            .setDoubleValue(time_ratio_f64(elapsed, duration));
        let compact = shrimply_components_core::layout::transport_stacked(
            self.view.bounds().size.width as f32,
        );
        let label = NSString::from_str(&playback_readout(elapsed, duration, compact));
        if self.time.stringValue() != label {
            self.time.setStringValue(&label);
            self.view.setNeedsLayout(true);
        }
        if self.playing.replace(Some(snapshot.playing)) != Some(snapshot.playing) {
            let (icon, label) = if snapshot.playing {
                (toolbar::PAUSE_ICON, "Pause")
            } else {
                (toolbar::PLAY_ICON, "Play")
            };
            let label = text(label);
            self.buttons[1].setImage(Some(&symbol(icon, &label)));
            self.buttons[1].setToolTip(Some(&NSString::from_str(&label)));
        }
    }
}
