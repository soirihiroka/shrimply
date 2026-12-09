use super::{Editor, canvas, inspector_split, layout, layout_split::animate_panel};
use ika::gpu::{
    canvas::Canvas,
    waveform::{Mode, Options, Waveform},
    wgpu::TextureView,
};
use objc2::runtime::ProtocolObject;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained, sel};
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSColor, NSControlStateValueOff, NSControlStateValueOn,
    NSGestureRecognizerState, NSMenu, NSMenuItem, NSPressGestureRecognizer, NSSplitView,
    NSSplitViewDelegate, NSSplitViewDividerStyle, NSView,
};
use objc2_foundation::{
    NSInsetRect, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, ns_string,
};
use shrimply_components_core::layout::{SCOPES_MIN_EXTENT, scopes_extent, scopes_stacked};
use shrimply_preview_render_metal::PreviewTexture;
use shrimply_surface_metal::CanvasRenderer;
use std::cell::{Cell, RefCell};

const DIVIDER_GRAB_MARGIN: f64 = 5.0;

#[derive(Default)]
struct DividerState {
    animating: Cell<bool>,
    generation: Cell<u64>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = DividerState]
    struct ScopesDivider;

    unsafe impl NSObjectProtocol for ScopesDivider {}

    unsafe impl NSSplitViewDelegate for ScopesDivider {
        #[unsafe(method(splitView:effectiveRect:forDrawnRect:ofDividerAtIndex:))]
        fn divider_rect(
            &self,
            split: &NSSplitView,
            rect: NSRect,
            _drawn: NSRect,
            _index: isize,
        ) -> NSRect {
            if self.ivars().animating.get() {
                return NSRect::ZERO;
            }
            if rect.is_empty() {
                return rect;
            }
            if split.isVertical() {
                NSInsetRect(rect, -DIVIDER_GRAB_MARGIN, 0.0)
            } else {
                NSInsetRect(rect, 0.0, -DIVIDER_GRAB_MARGIN)
            }
        }

        #[unsafe(method(splitView:constrainSplitPosition:ofSubviewAt:))]
        fn constrain_position(&self, split: &NSSplitView, position: f64, _index: isize) -> f64 {
            let total = extent_of(split.bounds().size, !split.isVertical());
            let available = (total - split.dividerThickness()).max(0.0);
            available
                - scope_extent(
                    split,
                    (available - position).max(f64::from(SCOPES_MIN_EXTENT)),
                )
        }

        #[unsafe(method(splitView:shouldAdjustSizeOfSubview:))]
        fn resize_preview(&self, split: &NSSplitView, view: &NSView) -> bool {
            split
                .arrangedSubviews()
                .firstObject()
                .is_some_and(|preview| std::ptr::eq(&*preview, view))
        }
    }
);

fn extent_of(size: NSSize, stacked: bool) -> f64 {
    if stacked { size.height } else { size.width }
}

fn scope_extent(split: &NSSplitView, preferred: f64) -> f64 {
    let stacked = !split.isVertical();
    let total = extent_of(split.bounds().size, stacked);
    f64::from(scopes_extent(total as f32, stacked, preferred as f32))
}

pub(super) struct Scopes {
    pub split: Retained<NSSplitView>,
    divider: Retained<ScopesDivider>,
    viewer: Retained<NSView>,
    pane: Retained<NSView>,
    view: Retained<NSView>,
    menu: Retained<NSMenu>,
    shown: Cell<bool>,
    fullscreen: Cell<bool>,
    saved_extent: Cell<[f32; 2]>,
    layout_size: Cell<NSSize>,
    mode: Cell<Mode>,
    drawing: RefCell<Option<Drawing>>,
}

struct Drawing {
    renderer: CanvasRenderer,
    plot: Waveform,
    input: Option<(PreviewTexture, TextureView)>,
    mode: Option<Mode>,
    presented: Option<[u32; 2]>,
}

impl Scopes {
    pub(super) fn new(editor: &Editor, viewer: &NSView) -> Self {
        let mtm = editor.mtm();
        let view = NSView::initWithFrame(NSView::alloc(mtm), NSRect::ZERO);
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!(""));
        menu.setAutoenablesItems(false);
        for (tag, label) in ["Waveform", "RGB Parade"].into_iter().enumerate() {
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(&shrimply_i18n::text(label)),
                    Some(sel!(selectScopeMode:)),
                    ns_string!(""),
                )
            };
            unsafe { item.setTarget(Some(editor)) };
            item.setTag(tag as isize);
            item.setState(if tag == 0 {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
            menu.addItem(&item);
        }
        unsafe { view.setMenu(Some(&menu)) };
        let press = unsafe {
            NSPressGestureRecognizer::initWithTarget_action(
                NSPressGestureRecognizer::alloc(mtm),
                Some(editor),
                Some(sel!(openScopeMenu:)),
            )
        };
        view.addGestureRecognizer(&press);

        let split = NSSplitView::initWithFrame(NSSplitView::alloc(mtm), NSRect::ZERO);
        split.setVertical(true);
        split.setDividerStyle(NSSplitViewDividerStyle::Thin);
        let viewer = inspector_split::pane(viewer, mtm);
        let pane = layout::filled_pane(&view, &NSColor::blackColor(), mtm).into_super();
        split.addArrangedSubview(&viewer);
        split.addArrangedSubview(&pane);
        pane.setHidden(true);
        let divider = ScopesDivider::alloc(mtm).set_ivars(DividerState::default());
        let divider: Retained<ScopesDivider> = unsafe { msg_send![super(divider), init] };
        split.setDelegate(Some(ProtocolObject::from_ref(&*divider)));

        Self {
            split,
            divider,
            viewer,
            pane,
            view,
            menu,
            shown: Cell::new(false),
            fullscreen: Cell::new(false),
            saved_extent: Cell::default(),
            layout_size: Cell::new(NSSize::ZERO),
            mode: Cell::new(Mode::Waveform),
            drawing: RefCell::new(None),
        }
    }

    pub(super) fn toggle(&self) {
        self.update_orientation();
        self.remember_extent();
        self.shown.set(!self.shown.get());
        self.apply_visibility(true);
    }

    pub(super) fn set_fullscreen(&self, fullscreen: bool) {
        if self.fullscreen.replace(fullscreen) != fullscreen {
            if fullscreen {
                self.remember_extent();
            }
            self.apply_visibility(false);
        }
    }

    fn apply_visibility(&self, animate: bool) {
        let shown = self.shown.get() && !self.fullscreen.get();
        let stacked = !self.split.isVertical();
        let size = self.split.bounds().size;
        let total = extent_of(size, stacked);
        let scope = if shown {
            scope_extent(
                &self.split,
                f64::from(self.saved_extent.get()[usize::from(stacked)]),
            )
        } else {
            0.0
        };
        let position = (total - scope).max(0.0);
        let viewer_extent = if shown {
            (position - self.split.dividerThickness()).max(0.0)
        } else {
            position
        };
        let (viewer, pane) = if stacked {
            (
                NSRect::new(NSPoint::ZERO, NSSize::new(size.width, viewer_extent)),
                NSRect::new(NSPoint::new(0.0, position), NSSize::new(size.width, scope)),
            )
        } else {
            (
                NSRect::new(NSPoint::ZERO, NSSize::new(viewer_extent, size.height)),
                NSRect::new(NSPoint::new(position, 0.0), NSSize::new(scope, size.height)),
            )
        };
        let state = self.divider.ivars();
        let generation = state.generation.get().wrapping_add(1);
        state.generation.set(generation);
        state.animating.set(animate);
        if animate {
            if shown {
                self.pane.setHidden(false);
            }
            let viewer_view = self.viewer.clone();
            let scope_view = self.pane.clone();
            let divider = self.divider.clone();
            let scope_to_hide = self.pane.clone();
            let completion = block2::RcBlock::new(move || {
                if divider.ivars().generation.get() == generation {
                    scope_to_hide.setHidden(!shown);
                    divider.ivars().animating.set(false);
                }
            });
            animate_panel(
                move || {
                    viewer_view.animator().setFrame(viewer);
                    scope_view.animator().setFrame(pane);
                },
                Some(&completion),
            );
        } else {
            self.pane.setHidden(!shown);
            self.viewer.setFrame(viewer);
            self.pane.setFrame(pane);
        }
        if shown && let Some(drawing) = self.drawing.borrow_mut().as_mut() {
            drawing.presented = None;
        }
    }

    fn remember_extent(&self) {
        if self.shown.get() && !self.pane.isHidden() && !self.divider.ivars().animating.get() {
            let stacked = !self.split.isVertical();
            let mut saved = self.saved_extent.get();
            saved[usize::from(stacked)] = extent_of(self.pane.frame().size, stacked) as f32;
            self.saved_extent.set(saved);
        }
    }

    fn update_orientation(&self) {
        let split = &self.split;
        let size = split.bounds().size;
        if self.layout_size.replace(size) == size {
            return;
        }
        let stacked = scopes_stacked(size.width as f32);
        let changed = split.isVertical() == stacked;
        if changed {
            self.remember_extent();
            split.setVertical(!stacked);
        }
        if changed || self.pane.isHidden() || self.divider.ivars().animating.get() {
            self.apply_visibility(false);
        } else {
            let extent = extent_of(self.pane.frame().size, stacked);
            let clamped = scope_extent(split, extent);
            if extent != clamped {
                split.setPosition_ofDividerAtIndex(
                    (extent_of(size, stacked) - clamped - split.dividerThickness()).max(0.0),
                    0,
                );
            }
        }
    }

    pub(super) fn select_mode(&self, item: &NSMenuItem) {
        self.mode.set(if item.tag() == 0 {
            Mode::Waveform
        } else {
            Mode::Parade
        });
        for entry in self.menu.itemArray().iter() {
            entry.setState(if entry.tag() == item.tag() {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
        }
    }

    pub(super) fn open_menu(&self, gesture: &NSPressGestureRecognizer) {
        if gesture.state() == NSGestureRecognizerState::Began {
            self.menu.popUpMenuPositioningItem_atLocation_inView(
                None,
                gesture.locationInView(Some(&self.view)),
                Some(&self.view),
            );
        }
    }

    pub(super) fn render(&self, preview: &canvas::CanvasView) -> Result<(), String> {
        self.update_orientation();
        let bounds = self.view.bounds().size;
        let window = self.view.window().filter(|_| {
            !self.view.isHiddenOrHasHiddenAncestor() && bounds.width > 0.0 && bounds.height > 0.0
        });
        let texture = preview.scope_texture(window.is_some());
        let Some(window) = window else {
            if let Some(drawing) = self.drawing.borrow_mut().as_mut()
                && drawing.input.take().is_some()
            {
                drawing.mode = None;
                drawing.presented = None;
            }
            return Ok(());
        };
        let scale = window.backingScaleFactor();
        let size = [
            (bounds.width * scale).ceil() as u32,
            (bounds.height * scale).ceil() as u32,
        ];
        if size.contains(&0) {
            return Ok(());
        }
        let mut drawing = self.drawing.borrow_mut();
        if drawing.is_none() {
            let renderer = CanvasRenderer::new()?;
            self.view.setLayer(Some(renderer.layer()));
            self.view.setWantsLayer(true);
            *drawing = Some(Drawing {
                renderer,
                plot: CanvasRenderer::with_gpu(|gpu| Waveform::new(gpu.device())),
                input: None,
                mode: None,
                presented: None,
            });
        }
        let drawing = drawing.as_mut().expect("initialized scopes renderer");
        let changed = drawing
            .input
            .as_ref()
            .map(|(native, _)| std::ptr::from_ref(&**native))
            != texture.as_ref().map(|native| std::ptr::from_ref(&**native));
        if changed {
            drawing.input = texture
                .map(|texture| {
                    let view = unsafe { drawing.renderer.import_rgba_texture(&texture) }?;
                    Ok::<_, String>((texture, view))
                })
                .transpose()?;
        }
        let mode = self.mode.get();
        if changed || drawing.mode != Some(mode) {
            CanvasRenderer::with_gpu(|gpu| {
                drawing.plot.update(
                    gpu.device(),
                    gpu.queue(),
                    drawing.input.as_ref().map(|(_, view)| view),
                    Options {
                        mode,
                        ..Default::default()
                    },
                )
            })?;
            drawing.mode = Some(mode);
            drawing.presented = None;
        }
        if drawing.presented != Some(size) {
            let layer = drawing.renderer.layer();
            layer.setContentsScale(scale);
            layer.setDrawableSize(NSSize::new(size[0].into(), size[1].into()));
            let canvas = Canvas::new(size);
            drawing.plot.draw(&canvas);
            if drawing.renderer.present(&canvas, Waveform::BACKGROUND)? {
                drawing.presented = Some(size);
            }
        }
        Ok(())
    }
}
