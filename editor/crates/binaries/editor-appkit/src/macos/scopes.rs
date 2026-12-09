use super::{Editor, canvas, layout};
use ika::gpu::{
    audio_scope::AudioScope,
    canvas::Canvas,
    waveform::{Mode, Options, Waveform},
    wgpu::TextureView,
};
use objc2::runtime::ProtocolObject;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained, sel};
use objc2_app_kit::{
    NSColor, NSControlStateValueOff, NSControlStateValueOn, NSEvent, NSEventModifierFlags,
    NSGestureRecognizerState, NSMenu, NSMenuItem, NSPressGestureRecognizer, NSSplitView,
    NSSplitViewDelegate, NSSplitViewDividerStyle, NSView,
};
use objc2_foundation::{NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, ns_string};
use shrimply_components_core::layout::{
    SCOPES_MIN_EXTENT, scopes_extent_with_divider, scopes_stacked_with_divider,
};
use shrimply_components_nori::tree::ROW_HEIGHT;
use shrimply_cross_ui_core::editor::EditorSession;
use shrimply_editor_state::player_state;
use shrimply_preview_render_core::scopes::{Context, Mode as PaneMode, Pane, Viewport};
use shrimply_preview_render_metal::PreviewTexture;
use shrimply_surface_metal::CanvasRenderer;
use std::cell::{Cell, RefCell};

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    struct ScopesDivider;

    unsafe impl NSObjectProtocol for ScopesDivider {}

    unsafe impl NSSplitViewDelegate for ScopesDivider {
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
    f64::from(scopes_extent_with_divider(
        total as f32,
        stacked,
        preferred as f32,
        split.dividerThickness() as f32,
    ))
}

#[derive(Default)]
struct ScopeViewState {
    scope: RefCell<Pane>,
    changed: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ScopeViewState]
    struct ScopeView;

    unsafe impl NSObjectProtocol for ScopeView {}

    impl ScopeView {
        #[unsafe(method(isFlipped))]
        fn flipped(&self) -> bool { true }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            let y = self.convertPoint_fromView(event.locationInWindow(), None).y as f32;
            if !event.modifierFlags().contains(NSEventModifierFlags::Control)
                && self.ivars().scope.borrow_mut().toggle(y, self.bounds().size.height as f32)
            {
                self.ivars().changed.set(true);
            } else {
                let _: () = unsafe { msg_send![super(self), mouseUp: event] };
            }
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll(&self, event: &NSEvent) {
            let scale = if event.hasPreciseScrollingDeltas() { 1.0 } else { ROW_HEIGHT };
            if self.ivars().scope.borrow_mut().scroll(-event.scrollingDeltaY() as f32 * scale, self.bounds().size.height as f32) {
                self.ivars().changed.set(true);
            } else {
                let _: () = unsafe { msg_send![super(self), scrollWheel: event] };
            }
        }
    }
);

pub(super) struct Scopes {
    pub split: Retained<NSSplitView>,
    _divider: Retained<ScopesDivider>,
    viewer: Retained<NSView>,
    pane: Retained<NSView>,
    view: Retained<ScopeView>,
    menu: Retained<NSMenu>,
    shown: Cell<bool>,
    fullscreen: Cell<bool>,
    saved_extent: Cell<[f32; 2]>,
    layout_size: Cell<NSSize>,
    menu_state: Cell<Option<(Option<Context>, PaneMode)>>,
    drawing: RefCell<Option<Drawing>>,
}

struct Drawing {
    renderer: CanvasRenderer,
    plot: Waveform,
    audio: Option<AudioScope>,
    dark: bool,
    input: Option<(PreviewTexture, TextureView)>,
    mode: Option<Mode>,
    presented: Option<[u32; 2]>,
}

impl Scopes {
    pub(super) fn new(editor: &Editor, viewer: &NSView) -> Self {
        let mtm = editor.mtm();
        let view = ScopeView::alloc(mtm).set_ivars(ScopeViewState::default());
        let view: Retained<ScopeView> =
            unsafe { msg_send![super(view), initWithFrame: NSRect::ZERO] };
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!(""));
        menu.setAutoenablesItems(false);
        for mode in PaneMode::ALL {
            let label = mode.menu_label(None);
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(label.as_deref().unwrap_or_default()),
                    Some(sel!(selectScopeMode:)),
                    ns_string!(""),
                )
            };
            unsafe { item.setTarget(Some(editor)) };
            item.setTag(mode as isize);
            item.setHidden(label.is_none());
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
        split.setDividerStyle(NSSplitViewDividerStyle::PaneSplitter);
        let viewer = layout::pane(viewer, mtm);
        let pane = layout::filled_pane(&view, &NSColor::blackColor(), mtm).into_super();
        split.addArrangedSubview(&viewer);
        split.addArrangedSubview(&pane);
        pane.setHidden(true);
        let divider: Retained<ScopesDivider> =
            unsafe { msg_send![ScopesDivider::alloc(mtm), init] };
        split.setDelegate(Some(ProtocolObject::from_ref(&*divider)));

        Self {
            split,
            _divider: divider,
            viewer,
            pane,
            view,
            menu,
            shown: Cell::new(false),
            fullscreen: Cell::new(false),
            saved_extent: Cell::default(),
            layout_size: Cell::new(NSSize::ZERO),
            menu_state: Cell::default(),
            drawing: RefCell::new(None),
        }
    }

    pub(super) fn toggle(&self) {
        self.update_orientation();
        self.remember_extent();
        self.shown.set(!self.shown.get());
        self.apply_visibility();
    }

    pub(super) fn set_fullscreen(&self, fullscreen: bool) {
        if self.fullscreen.replace(fullscreen) != fullscreen {
            if fullscreen {
                self.remember_extent();
            }
            self.apply_visibility();
        }
    }

    fn apply_visibility(&self) {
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
        self.pane.setHidden(!shown);
        self.viewer.setFrame(viewer);
        self.pane.setFrame(pane);
        if shown && let Some(drawing) = self.drawing.borrow_mut().as_mut() {
            drawing.presented = None;
        }
    }

    fn remember_extent(&self) {
        if !self.pane.isHidden() {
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
        let stacked =
            scopes_stacked_with_divider(size.width as f32, split.dividerThickness() as f32);
        let changed = split.isVertical() == stacked;
        if changed {
            self.remember_extent();
            split.setVertical(!stacked);
        }
        if changed || self.pane.isHidden() {
            self.apply_visibility();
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
        if let Some(mode) = PaneMode::from_tag(item.tag() as i32) {
            self.view.ivars().scope.borrow_mut().select(mode);
            self.view.ivars().changed.set(true);
        }
    }

    fn sync_menu(&self, (context, active): (Option<Context>, PaneMode)) {
        if self.menu_state.replace(Some((context, active))) == Some((context, active)) {
            return;
        }
        for entry in self.menu.itemArray().iter() {
            let mode = PaneMode::from_tag(entry.tag() as i32).expect("scopes menu mode");
            let label = mode.menu_label(context);
            entry.setHidden(label.is_none());
            if let Some(label) = label {
                entry.setTitle(&NSString::from_str(&label));
            }
            entry.setState(if mode == active {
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

    pub(super) fn render(
        &self,
        preview: &canvas::CanvasView,
        session: &EditorSession,
    ) -> Result<(), String> {
        self.update_orientation();
        let bounds = self.view.bounds().size;
        let window = self.view.window().filter(|_| {
            !self.view.isHiddenOrHasHiddenAncestor() && bounds.width > 0.0 && bounds.height > 0.0
        });
        let texture = preview.scope_texture(window.is_some());
        let view = self.view.ivars();
        let mut scope = view.scope.borrow_mut();
        let Some(window) = window else {
            scope.suspend();
            preview.set_scope_highlight(None);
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
                audio: None,
                dark: false,
                input: None,
                mode: None,
                presented: None,
            });
        }
        let drawing = drawing.as_mut().expect("initialized scopes renderer");
        let dark = shrimply_cross_ui_theme::current().window_bg.to_array()[0] < 0.5;
        let sources = preview.scope_sources();
        let menu_changed = scope.sync(
            &session.project.borrow(),
            &session.selection_state,
            player_state::snapshot(&session.player_state),
            sources.as_deref(),
        );
        let mouse = self
            .view
            .convertPoint_fromView(window.mouseLocationOutsideOfEventStream(), None);
        let hovered =
            window.isKeyWindow() && objc2_foundation::NSPointInRect(mouse, self.view.visibleRect());
        let hover_changed = scope.hover(hovered.then_some(mouse.y as f32), bounds.height as f32);
        preview.set_scope_highlight(scope.highlight(sources.as_deref(), bounds.height as f32));
        let interaction_changed = view.changed.replace(false);
        let dark_changed = drawing.dark != dark;
        drawing.dark = dark;
        let menu = scope.menu();
        self.sync_menu(menu);
        let rgb = menu.1.rgb();
        let texture = texture.filter(|_| rgb.is_some());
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
        if let Some(mode) = rgb
            && (changed || drawing.mode != rgb)
        {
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
            drawing.presented = None;
        }
        drawing.mode = rgb;
        if menu_changed || hover_changed || interaction_changed || dark_changed {
            drawing.presented = None;
        }
        if drawing.presented != Some(size) {
            let layer = drawing.renderer.layer();
            layer.setContentsScale(scale);
            layer.setDrawableSize(NSSize::new(size[0].into(), size[1].into()));
            let (canvas, background) = if rgb.is_some() {
                let canvas = Canvas::new(size);
                drawing.plot.draw(&canvas);
                (canvas, Waveform::BACKGROUND)
            } else {
                let viewport = Viewport {
                    size,
                    scale: scale as f32,
                    dark,
                };
                let canvas = CanvasRenderer::with_gpu(|gpu| {
                    scope.canvas(viewport, &mut drawing.audio, gpu.device(), gpu.queue())
                })?;
                (canvas, viewport.background())
            };
            if drawing.renderer.present(&canvas, background)? {
                drawing.presented = Some(size);
            }
        }
        Ok(())
    }
}
