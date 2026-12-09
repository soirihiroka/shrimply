use super::{Draft, native_color};
use block2::RcBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::Bool;
use objc2::{AnyThread, DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibility, NSBezierPath, NSColor, NSCompositingOperation,
    NSDownArrowFunctionKey as DOWN_ARROW_KEY, NSEvent, NSGradient, NSGradientDrawingOptions,
    NSGraphicsContext, NSImage, NSLeftArrowFunctionKey as LEFT_ARROW_KEY, NSRectFill,
    NSRectFillUsingOperation, NSRightArrowFunctionKey as RIGHT_ARROW_KEY,
    NSUpArrowFunctionKey as UP_ARROW_KEY, NSView,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
};
use panko::Color;
use shrimply_components_core::color::picker::{
    BAR_SIZE, CHECKER_DARK, CHECKER_LIGHT, CHECKER_SIZE, SELECTION_SIZE, THUMB_RADIUS, TRACK_SIZE,
    alpha_stops, hue_stops, plane_stops,
};
use shrimply_components_core::math::{ColorSelection, color_selection, color_selection_key};
use std::rc::Rc;

pub(super) struct SelectionIvars {
    control: ColorSelection,
    draft: Rc<Draft>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = SelectionIvars]
    pub(super) struct SelectionView;

    unsafe impl NSObjectProtocol for SelectionView {}

    impl SelectionView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool { true }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool { true }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if let Some(window) = self.window() {
                window.makeFirstResponder(Some(self));
            }
            self.point(event);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) { self.point(event); }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let key = match event.charactersIgnoringModifiers().and_then(|s| s.to_string().chars().next()).map(u32::from) {
                Some(LEFT_ARROW_KEY) => "left",
                Some(RIGHT_ARROW_KEY) => "right",
                Some(UP_ARROW_KEY) => "up",
                Some(DOWN_ARROW_KEY) => "down",
                _ => {
                    unsafe { let _: () = msg_send![super(self), keyDown: event]; }
                    return;
                }
            };
            let SelectionIvars { control, draft } = self.ivars();
            if let Some(next) = color_selection_key(draft.value.get(), *control, key) {
                draft.update(next);
            }
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) { self.draw(); }

        #[unsafe(method(drawFocusRingMask))]
        fn draw_focus_ring_mask(&self) { NSRectFill(self.bounds()); }

        #[unsafe(method(focusRingMaskBounds))]
        fn focus_ring_mask_bounds(&self) -> NSRect { self.bounds() }
    }
);

impl SelectionView {
    pub(super) fn new(
        control: ColorSelection,
        label: &str,
        draft: Rc<Draft>,
        mtm: MainThreadMarker,
    ) -> Retained<Self> {
        let edge = f64::from(SELECTION_SIZE);
        let bar = f64::from(BAR_SIZE);
        let size = match control {
            ColorSelection::Plane => NSSize::new(edge, edge),
            ColorSelection::Hue => NSSize::new(bar, edge),
            ColorSelection::Alpha => NSSize::new(edge, bar),
        };
        let view = Self::alloc(mtm).set_ivars(SelectionIvars { control, draft });
        let view: Retained<Self> =
            unsafe { msg_send![super(view), initWithFrame: NSRect::new(NSPoint::ZERO, size)] };
        view.widthAnchor()
            .constraintEqualToConstant(size.width)
            .setActive(true);
        view.heightAnchor()
            .constraintEqualToConstant(size.height)
            .setActive(true);
        let label = NSString::from_str(&shrimply_i18n::text(label));
        view.setToolTip(Some(&label));
        view.setAccessibilityLabel(Some(&label));
        view.ivars()
            .draft
            .fields
            .borrow_mut()
            .push(Weak::new(&*view));
        view
    }

    fn track(&self) -> NSRect {
        let bounds = self.bounds();
        let NSSize { width, height } = bounds.size;
        match self.ivars().control {
            ColorSelection::Plane => bounds,
            ColorSelection::Hue => NSRect::new(
                NSPoint::new((width - TRACK_SIZE) / 2.0, THUMB_RADIUS),
                NSSize::new(TRACK_SIZE, height - 2.0 * THUMB_RADIUS),
            ),
            ColorSelection::Alpha => NSRect::new(
                NSPoint::new(THUMB_RADIUS, (height - TRACK_SIZE) / 2.0),
                NSSize::new(width - 2.0 * THUMB_RADIUS, TRACK_SIZE),
            ),
        }
    }

    fn point(&self, event: &NSEvent) {
        let point = self.convertPoint_fromView(event.locationInWindow(), None);
        let track = self.track();
        let SelectionIvars { control, draft } = self.ivars();
        let x = point.x - track.origin.x;
        let y = point.y - track.origin.y;
        let position = match control {
            ColorSelection::Plane => [x / (track.size.width - 1.0), y / (track.size.height - 1.0)],
            ColorSelection::Hue => [y / track.size.height, 0.0],
            ColorSelection::Alpha => [x / track.size.width, 0.0],
        };
        let position = position.map(|axis| axis as f32);
        draft.update(color_selection(draft.value.get(), *control, position));
    }

    fn draw(&self) {
        let SelectionIvars { control, draft } = self.ivars();
        let value = draft.value.get();
        let track = self.track();
        let thumb = match control {
            ColorSelection::Plane => {
                let [vertical, horizontal] = plane_stops(value.hue);
                gradient(track, vertical, true);
                gradient(track, horizontal, false);
                let x = f64::from(value.value) * (track.size.width - 1.0);
                let y = f64::from(1.0 - value.saturation) * (track.size.height - 1.0);
                NSPoint::new(x, y)
            }
            ColorSelection::Hue => {
                NSGraphicsContext::saveGraphicsState_class();
                capsule(track, TRACK_SIZE / 2.0).addClip();
                gradient(track, hue_stops().map(|(_, color)| color), true);
                NSGraphicsContext::restoreGraphicsState_class();
                NSPoint::new(
                    track.mid().x,
                    track.min().y + track.size.height * f64::from(value.hue / 360.0),
                )
            }
            ColorSelection::Alpha => {
                NSGraphicsContext::saveGraphicsState_class();
                capsule(track, TRACK_SIZE / 2.0).addClip();
                checkerboard(track);
                gradient(track, alpha_stops(value.color()), false);
                NSGraphicsContext::restoreGraphicsState_class();
                NSPoint::new(
                    track.min().x + track.size.width * f64::from(value.alpha),
                    track.mid().y,
                )
            }
        };
        let radius = if matches!(control, ColorSelection::Plane) {
            THUMB_RADIUS / 2.0
        } else {
            THUMB_RADIUS - 1.0
        };
        let bounds = NSRect::new(
            NSPoint::new(thumb.x - radius, thumb.y - radius),
            NSSize::new(radius * 2.0, radius * 2.0),
        );
        let marker = NSBezierPath::bezierPathWithOvalInRect(bounds);
        stroke_selection(&marker);
    }
}

pub(super) fn swatch_image(
    color: Color<u8>,
    size: NSSize,
    radius: f64,
    selected: bool,
) -> Retained<NSImage> {
    let draw = RcBlock::new(move |bounds: NSRect| {
        NSGraphicsContext::saveGraphicsState_class();
        capsule(bounds, radius).addClip();
        if color.a < u8::MAX {
            checkerboard(bounds);
        }
        native_color(color).setFill();
        NSRectFillUsingOperation(bounds, NSCompositingOperation::SourceOver);
        if selected {
            let mark = capsule(
                NSRect::new(
                    NSPoint::new(bounds.origin.x + 2.0, bounds.origin.y + 2.0),
                    NSSize::new(bounds.size.width - 4.0, bounds.size.height - 4.0),
                ),
                radius,
            );
            stroke_selection(&mark);
        }
        NSGraphicsContext::restoreGraphicsState_class();
        Bool::YES
    });
    NSImage::imageWithSize_flipped_drawingHandler(size, true, &draw)
}

fn stroke_selection(path: &NSBezierPath) {
    NSColor::blackColor().setStroke();
    path.setLineWidth(3.0);
    path.stroke();
    NSColor::whiteColor().setStroke();
    path.setLineWidth(1.5);
    path.stroke();
}

fn capsule(rect: NSRect, radius: f64) -> Retained<NSBezierPath> {
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(rect, radius, radius)
}

fn gradient(rect: NSRect, colors: impl IntoIterator<Item = Color<u8>>, vertical: bool) {
    let colors: Vec<_> = colors.into_iter().map(native_color).collect();
    let colors = NSArray::from_retained_slice(&colors);
    let gradient =
        NSGradient::initWithColors(NSGradient::alloc(), &colors).expect("picker gradient");
    let start = rect.min();
    let end = if vertical {
        NSPoint::new(start.x, rect.max().y)
    } else {
        NSPoint::new(rect.max().x, start.y)
    };
    gradient.drawFromPoint_toPoint_options(start, end, NSGradientDrawingOptions::empty());
}

fn checkerboard(bounds: NSRect) {
    NSColor::colorWithWhite_alpha(CHECKER_LIGHT, 1.0).setFill();
    NSRectFill(bounds);
    NSColor::colorWithWhite_alpha(CHECKER_DARK, 1.0).setFill();
    let columns = (bounds.size.width / CHECKER_SIZE).ceil() as usize;
    let rows = (bounds.size.height / CHECKER_SIZE).ceil() as usize;
    for y in 0..rows {
        for x in (y % 2..columns).step_by(2) {
            NSRectFill(NSRect::new(
                NSPoint::new(
                    bounds.min().x + x as f64 * CHECKER_SIZE,
                    bounds.min().y + y as f64 * CHECKER_SIZE,
                ),
                NSSize::new(CHECKER_SIZE, CHECKER_SIZE),
            ));
        }
    }
}
