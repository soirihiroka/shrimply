use super::{Editor, canvas, layout, layout_split::animate_collapse};
use ika::gpu::{
    canvas::Canvas,
    waveform::{Mode, Options, Waveform},
    wgpu::TextureView,
};
use objc2::{MainThreadOnly, define_class, msg_send, rc::Retained, sel};
use objc2_app_kit::{
    NSColor, NSControlStateValueOff, NSControlStateValueOn, NSGestureRecognizerState,
    NSLayoutPriorityDefaultHigh, NSMenu, NSMenuItem, NSPressGestureRecognizer, NSSplitView,
    NSSplitViewController, NSSplitViewDividerStyle, NSSplitViewItem,
    NSSplitViewItemCollapseBehavior, NSView,
};
use objc2_foundation::{NSInsetRect, NSObjectProtocol, NSRect, NSSize, NSString, ns_string};
use shrimply_components_core::layout::{SCOPES_MIN_EXTENT, scopes_extent, scopes_stacked};
use shrimply_preview_render_metal::PreviewTexture;
use shrimply_surface_metal::CanvasRenderer;
use std::cell::{Cell, RefCell};

const DIVIDER_GRAB_MARGIN: f64 = 5.0;

define_class!(
    #[unsafe(super(NSSplitViewController))]
    #[thread_kind = MainThreadOnly]
    struct ScopesController;

    unsafe impl NSObjectProtocol for ScopesController {}

    impl ScopesController {
        #[unsafe(method(splitView:effectiveRect:forDrawnRect:ofDividerAtIndex:))]
        fn divider_rect(&self, split: &NSSplitView, proposed: NSRect, drawn: NSRect, index: isize) -> NSRect {
            let rect: NSRect = unsafe {
                msg_send![super(self), splitView: split, effectiveRect: proposed, forDrawnRect: drawn, ofDividerAtIndex: index]
            };
            if rect.is_empty() {
                return rect;
            }
            if split.isVertical() {
                NSInsetRect(rect, -DIVIDER_GRAB_MARGIN, 0.0)
            } else {
                NSInsetRect(rect, 0.0, -DIVIDER_GRAB_MARGIN)
            }
        }
    }
);

pub(super) struct Scopes {
    pub split: Retained<NSSplitViewController>,
    item: Retained<NSSplitViewItem>,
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

        let split: Retained<ScopesController> =
            unsafe { msg_send![ScopesController::alloc(mtm), init] };
        split.splitView().setVertical(true);
        split
            .splitView()
            .setDividerStyle(NSSplitViewDividerStyle::Thin);
        let video = layout::split_item(viewer, mtm);
        let background = layout::filled_pane(&view, &NSColor::blackColor(), mtm);
        let item = layout::split_item(&background, mtm);
        item.setCanCollapse(true);
        item.setHoldingPriority(NSLayoutPriorityDefaultHigh);
        item.setCollapseBehavior(
            NSSplitViewItemCollapseBehavior::PreferResizingSiblingsWithFixedSplitView,
        );
        split.addSplitViewItem(&video);
        split.addSplitViewItem(&item);
        item.setCollapsed(true);

        Self {
            split: split.into_super(),
            item,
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
        let shown = if self.fullscreen.get() {
            !self.shown.get()
        } else {
            self.item.isCollapsed()
        };
        self.shown.set(shown);
        self.apply_visibility(true);
    }

    pub(super) fn set_fullscreen(&self, fullscreen: bool) {
        if self.fullscreen.replace(fullscreen) != fullscreen {
            if fullscreen {
                self.remember_extent();
                self.shown.set(!self.item.isCollapsed());
            }
            self.apply_visibility(false);
        }
    }

    fn apply_visibility(&self, animate: bool) {
        let shown = self.shown.get() && !self.fullscreen.get();
        if animate && shown {
            let split = self.split.splitView();
            let item = self.item.clone();
            let saved = self.saved_extent.get();
            let completion = block2::RcBlock::new(move || {
                if !item.isCollapsed() {
                    Self::restore_extent(&split, saved);
                }
            });
            animate_collapse(&self.item, false, Some(&completion));
        } else if animate {
            animate_collapse(&self.item, true, None);
        } else {
            self.item.setCollapsed(!shown);
            if shown {
                Self::restore_extent(&self.split.splitView(), self.saved_extent.get());
            }
        }
        if shown && let Some(drawing) = self.drawing.borrow_mut().as_mut() {
            drawing.presented = None;
        }
    }

    fn remember_extent(&self) {
        if !self.item.isCollapsed() {
            let stacked = !self.split.splitView().isVertical();
            let size = self.view.bounds().size;
            let mut saved = self.saved_extent.get();
            saved[usize::from(stacked)] = if stacked { size.height } else { size.width } as f32;
            self.saved_extent.set(saved);
        }
    }

    fn restore_extent(split: &NSSplitView, saved: [f32; 2]) {
        split.layoutSubtreeIfNeeded();
        let stacked = !split.isVertical();
        let size = split.bounds().size;
        let total = if stacked { size.height } else { size.width };
        let extent = f64::from(scopes_extent(
            total as f32,
            stacked,
            saved[usize::from(stacked)],
        ));
        split.setPosition_ofDividerAtIndex((total - extent - split.dividerThickness()).max(0.0), 0);
    }

    fn update_orientation(&self) {
        let split = self.split.splitView();
        let size = split.bounds().size;
        if self.layout_size.replace(size) == size {
            return;
        }
        let stacked = scopes_stacked(size.width as f32);
        let changed = split.isVertical() == stacked;
        if changed {
            self.remember_extent();
            if !self.fullscreen.get() {
                self.shown.set(!self.item.isCollapsed());
            }
            self.item.setCollapsed(true);
            split.setVertical(!stacked);
        }
        let total = if stacked { size.height } else { size.width };
        let limit = scopes_extent(total as f32, stacked, f32::MAX);
        self.item
            .setMinimumThickness(f64::from(SCOPES_MIN_EXTENT.min(limit)));
        self.item.setMaximumThickness(f64::from(limit));
        if changed {
            self.apply_visibility(false);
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
