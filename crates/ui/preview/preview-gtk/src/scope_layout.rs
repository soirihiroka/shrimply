use adw::prelude::*;
use gtk::{gio, glib};
use shrimply_components_gtk::layout::{
    MIN_PREVIEW_WIDTH, PANEL_ANIMATION_DURATION_MS, PANEL_DIVIDER_WIDTH, SCOPES_STACK_WIDTH,
    scopes_extent,
};
use std::{cell::Cell, rc::Rc};

pub(super) struct ScopeLayout {
    pub widget: adw::BreakpointBin,
    split: gtk::Paned,
    plot: gtk::Box,
    action: gio::SimpleAction,
    animation: adw::TimedAnimation,
    saved_extent: Cell<[f32; 2]>,
    fullscreen: Cell<bool>,
}

impl ScopeLayout {
    pub(super) fn new(preview: &gtk::Box, plot: gtk::Box, action: &gio::SimpleAction) -> Rc<Self> {
        preview.set_width_request(MIN_PREVIEW_WIDTH as i32);
        let split = gtk::Paned::builder()
            .start_child(preview)
            .end_child(&plot)
            .resize_start_child(true)
            .resize_end_child(false)
            .shrink_start_child(false)
            .build();
        let widget = adw::BreakpointBin::builder()
            .child(&split)
            .width_request(MIN_PREVIEW_WIDTH as i32)
            .height_request(preview.measure(gtk::Orientation::Vertical, -1).0.max(1))
            .hexpand(true)
            .vexpand(true)
            .build();
        let target = adw::CallbackAnimationTarget::new({
            let split = split.downgrade();
            move |extent| {
                if let Some(split) = split.upgrade() {
                    Self::set_extent(&split, extent);
                }
            }
        });
        let animation =
            adw::TimedAnimation::new(&split, 0.0, 0.0, PANEL_ANIMATION_DURATION_MS, target);
        let layout = Rc::new(Self {
            widget,
            split,
            plot,
            action: action.clone(),
            animation,
            saved_extent: Cell::default(),
            fullscreen: Cell::default(),
        });

        let breakpoint = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            f64::from(SCOPES_STACK_WIDTH).next_down(),
            adw::LengthUnit::Px,
        ));
        breakpoint.connect_apply({
            let layout = Rc::downgrade(&layout);
            move |_| {
                if let Some(layout) = layout.upgrade() {
                    layout.set_orientation(gtk::Orientation::Vertical);
                }
            }
        });
        breakpoint.connect_unapply({
            let layout = Rc::downgrade(&layout);
            move |_| {
                if let Some(layout) = layout.upgrade() {
                    layout.set_orientation(gtk::Orientation::Horizontal);
                }
            }
        });
        layout.widget.add_breakpoint(breakpoint);
        action.connect_change_state({
            let layout = Rc::downgrade(&layout);
            move |action, value| {
                if let Some(layout) = layout.upgrade()
                    && let Some(value) = value.and_then(glib::Variant::get::<bool>)
                {
                    layout.remember_extent();
                    action.set_state(&value.to_variant());
                    layout.sync(true);
                }
            }
        });
        layout.animation.connect_done({
            let layout = Rc::downgrade(&layout);
            move |_| {
                if let Some(layout) = layout.upgrade()
                    && !layout.shown()
                {
                    layout.plot.set_visible(false);
                }
            }
        });
        layout
    }

    pub(super) fn set_fullscreen(&self, fullscreen: bool) {
        if fullscreen {
            self.remember_extent();
        }
        self.fullscreen.set(fullscreen);
        self.sync(false);
    }

    fn set_orientation(self: &Rc<Self>, orientation: gtk::Orientation) {
        // The previous allocation belongs to the other axis. Keep the new
        // divider position fixed until the split has been allocated again.
        self.split.set_resize_start_child(false);
        self.split.set_resize_end_child(true);
        self.split.set_orientation(orientation);
        self.sync(false);
        let layout = Rc::downgrade(self);
        self.widget.add_tick_callback(move |_, _| {
            let Some(layout) = layout.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if !layout.split.is_mapped() {
                return glib::ControlFlow::Continue;
            }
            glib::idle_add_local_once(move || {
                layout.split.set_resize_start_child(true);
                layout.split.set_resize_end_child(false);
                if layout.animation.state() != adw::AnimationState::Playing {
                    layout.sync(false);
                }
            });
            glib::ControlFlow::Break
        });
    }

    fn shown(&self) -> bool {
        !self.fullscreen.get() && self.action.state().and_then(|value| value.get()) == Some(true)
    }

    fn remember_extent(&self) {
        if self.shown()
            && self.plot.is_visible()
            && self.animation.state() != adw::AnimationState::Playing
        {
            let stacked = self.split.orientation() == gtk::Orientation::Vertical;
            let mut saved = self.saved_extent.get();
            saved[usize::from(stacked)] = if stacked {
                self.plot.height()
            } else {
                self.plot.width()
            } as f32;
            self.saved_extent.set(saved);
        }
    }

    fn sync(&self, animate: bool) {
        let shown = self.shown();
        let stacked = self.split.orientation() == gtk::Orientation::Vertical;
        let total = if stacked {
            self.widget.height()
        } else {
            self.widget.width()
        };
        let target = if shown {
            f64::from(scopes_extent(
                total as f32,
                stacked,
                self.saved_extent.get()[usize::from(stacked)],
            ))
        } else {
            0.0
        };
        let current = if !self.plot.is_visible() {
            0.0
        } else if self.animation.state() == adw::AnimationState::Playing {
            self.animation.value()
        } else {
            f64::from(if stacked {
                self.plot.height()
            } else {
                self.plot.width()
            })
        };
        self.animation.set_value_from(current);
        self.animation.reset();
        if animate && self.widget.is_mapped() && current != target {
            self.plot.set_visible(true);
            self.animation.set_value_to(target);
            self.animation.play();
        } else {
            self.plot.set_visible(shown);
            Self::set_extent(&self.split, target);
        }
    }

    fn set_extent(split: &gtk::Paned, extent: f64) {
        let total = if split.orientation() == gtk::Orientation::Vertical {
            split.height()
        } else {
            split.width()
        };
        let divider = if extent > 0.0 {
            PANEL_DIVIDER_WIDTH
        } else {
            0.0
        };
        split.set_position((total - (extent + f64::from(divider)).round() as i32).max(0));
    }
}
