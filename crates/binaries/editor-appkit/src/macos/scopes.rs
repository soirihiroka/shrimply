use super::{Editor, canvas, layout};
use ika::gpu::{
    canvas::Canvas,
    waveform::{Mode, Options, Waveform},
    wgpu::TextureView,
};
use objc2::{MainThreadOnly, rc::Retained, sel};
use objc2_app_kit::{
    NSControlStateValueOff, NSControlStateValueOn, NSGestureRecognizerState, NSMenu, NSMenuItem,
    NSPressGestureRecognizer, NSSplitViewController, NSSplitViewDividerStyle, NSSplitViewItem,
    NSView,
};
use objc2_foundation::{NSRect, NSSize, NSString, ns_string};
use shrimply_preview_render_metal::PreviewTexture;
use shrimply_surface_metal::CanvasRenderer;
use std::cell::{Cell, RefCell};

const PANE_WIDTH: f64 = 320.0;

pub(super) struct Scopes {
    pub split: Retained<NSSplitViewController>,
    item: Retained<NSSplitViewItem>,
    view: Retained<NSView>,
    menu: Retained<NSMenu>,
    shown: Cell<bool>,
    fullscreen: Cell<bool>,
    positioned: Cell<bool>,
    mode: Cell<Mode>,
    drawing: RefCell<Option<Drawing>>,
}

struct Drawing {
    renderer: CanvasRenderer,
    plot: Waveform,
    input: Option<(PreviewTexture, TextureView)>,
    mode: Option<Mode>,
    presented: Option<([u32; 2], panko::Color)>,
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
        video.setMinimumThickness(PANE_WIDTH / 2.0);
        let item = layout::split_item(&view, mtm);
        item.setCanCollapse(true);
        item.setMinimumThickness(PANE_WIDTH / 4.0);
        split.addSplitViewItem(&video);
        split.addSplitViewItem(&item);
        item.setCollapsed(true);

        Self {
            split,
            item,
            view,
            menu,
            shown: Cell::new(false),
            fullscreen: Cell::new(false),
            positioned: Cell::new(false),
            mode: Cell::new(Mode::Waveform),
            drawing: RefCell::new(None),
        }
    }

    pub(super) fn toggle(&self) {
        let shown = if self.fullscreen.get() {
            !self.shown.get()
        } else {
            self.item.isCollapsed()
        };
        self.shown.set(shown);
        self.apply_visibility();
    }

    pub(super) fn set_fullscreen(&self, fullscreen: bool) {
        if self.fullscreen.replace(fullscreen) != fullscreen {
            if fullscreen {
                self.shown.set(!self.item.isCollapsed());
            }
            self.apply_visibility();
        }
    }

    fn apply_visibility(&self) {
        let shown = self.shown.get() && !self.fullscreen.get();
        self.item.setCollapsed(!shown);
        if shown && !self.positioned.replace(true) {
            let split = self.split.splitView();
            split.setPosition_ofDividerAtIndex(
                (split.bounds().size.width - PANE_WIDTH).max(PANE_WIDTH / 2.0),
                0,
            );
        }
        if let Some(drawing) = self.drawing.borrow_mut().as_mut() {
            drawing.presented = None;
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
        let window = self.view.window().filter(|_| !self.item.isCollapsed());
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
        let bounds = self.view.bounds().size;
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
        let background = shrimply_cross_ui_theme::current().view_bg;
        if drawing.presented != Some((size, background)) {
            let layer = drawing.renderer.layer();
            layer.setContentsScale(scale);
            layer.setDrawableSize(NSSize::new(size[0].into(), size[1].into()));
            let canvas = Canvas::new(size);
            drawing.plot.draw(&canvas);
            if drawing.renderer.present(&canvas, background)? {
                drawing.presented = Some((size, background));
            }
        }
        Ok(())
    }
}
