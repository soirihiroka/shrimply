use super::{Editor, canvas, layout, layout_split::animate_collapse};
use ika::gpu::{
    canvas::Canvas,
    waveform::{Mode, Options, Waveform},
    wgpu::TextureView,
};
use objc2::{MainThreadOnly, rc::Retained, sel};
use objc2_app_kit::{
    NSBox, NSBoxType, NSColor, NSControlStateValueOff, NSControlStateValueOn,
    NSGestureRecognizerState, NSLayoutPriorityDefaultHigh, NSMenu, NSMenuItem,
    NSPressGestureRecognizer, NSSplitViewController, NSSplitViewDividerStyle, NSSplitViewItem,
    NSSplitViewItemCollapseBehavior, NSTitlePosition, NSView,
};
use objc2_foundation::{NSRect, NSSize, NSString, ns_string};
use shrimply_components_core::layout::{
    MIN_PREVIEW_WIDTH, SCOPES_MIN_EXTENT, scopes_extent, scopes_stacked,
};
use shrimply_preview_render_metal::PreviewTexture;
use shrimply_surface_metal::CanvasRenderer;
use std::cell::{Cell, RefCell};

pub(super) struct Scopes {
    pub split: Retained<NSSplitViewController>,
    video: Retained<NSSplitViewItem>,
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

        let split = NSSplitViewController::new(mtm);
        split.splitView().setVertical(true);
        split
            .splitView()
            .setDividerStyle(NSSplitViewDividerStyle::Thin);
        let video = layout::split_item(viewer, mtm);
        let background = NSBox::new(mtm);
        background.setBoxType(NSBoxType::Custom);
        background.setTitlePosition(NSTitlePosition::NoTitle);
        background.setBorderWidth(0.0);
        background.setContentViewMargins(NSSize::ZERO);
        background.setFillColor(&NSColor::blackColor());
        background.setContentView(Some(&view));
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
            split,
            video,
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
        if shown {
            self.set_preferred_extent();
        }
        if animate {
            animate_collapse(&self.item, !shown, None);
        } else {
            self.item.setCollapsed(!shown);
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

    fn set_preferred_extent(&self) -> (f64, f64) {
        let split = self.split.splitView();
        let stacked = !split.isVertical();
        let size = split.bounds().size;
        let total = if stacked { size.height } else { size.width };
        let extent = f64::from(scopes_extent(
            total as f32,
            stacked,
            self.saved_extent.get()[usize::from(stacked)],
        ));
        if total > 0.0 {
            self.item.setPreferredThicknessFraction(extent / total);
        }
        (total, extent)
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
            split.setVertical(!stacked);
        }
        let total = if stacked { size.height } else { size.width };
        let video_min = if stacked {
            total / 2.0
        } else {
            f64::from(MIN_PREVIEW_WIDTH)
        };
        self.video.setMinimumThickness(video_min);
        self.item.setMinimumThickness(
            (total - video_min - split.dividerThickness()).clamp(0.0, f64::from(SCOPES_MIN_EXTENT)),
        );
        if changed && !self.item.isCollapsed() {
            let (total, extent) = self.set_preferred_extent();
            split.adjustSubviews();
            split.setPosition_ofDividerAtIndex(
                (total - extent - split.dividerThickness()).max(0.0),
                0,
            );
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
