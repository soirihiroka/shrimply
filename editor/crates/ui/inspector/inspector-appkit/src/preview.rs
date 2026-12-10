use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use ika::{
    draw::{Corners, rect},
    gpu::{canvas::ImageSampling, wgpu::TextureView},
};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained};
use objc2_app_kit::{NSColor, NSColorSpace, NSEvent, NSLayoutConstraint, NSTextField, NSView};
use objc2_foundation::{MainThreadMarker, NSObjectProtocol, NSRect, NSSize, NSString};
use panko::Color;
use panko_core::{Time, fraction_new, time_ratio_f64};
use shrimply_components_appkit::{
    ActionButton, Spinner, column_append, column_stack, row_stack, transport::Playbar,
};
use shrimply_editor_state::{
    player_state::{self, SharedPlayerState},
    preferences::SharedPreferences,
};
use shrimply_i18n::text;
use shrimply_inspector_core::{
    InspectorTarget,
    preview::{Preview, capture_target, media_kind, playback_range, waveform_bars},
};
use shrimply_preview_interaction_nori::surface::{Surface, overlay_canvas};
use shrimply_preview_render_core::{playback::PreviewMedia, worker::VideoEvent};
use shrimply_preview_render_metal::{Frame, Presenter, spawn_inspection_worker};
use shrimply_project_document::project::{ItemKind, Project};
use shrimply_surface_metal::CanvasRenderer;
use shrimply_timeline_edit::selection_state;

type Range = Rc<Cell<Option<[Time; 2]>>>;

struct WaveformSeek {
    player: SharedPlayerState,
    range: Range,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = WaveformSeek]
    struct WaveformView;

    unsafe impl NSObjectProtocol for WaveformView {}

    impl WaveformView {
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            self.seek(event);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            self.seek(event);
        }
    }
);

impl WaveformView {
    fn seek(&self, event: &NSEvent) {
        let width = self.bounds().size.width.round().max(1.0) as i64;
        let x = self
            .convertPoint_fromView(event.locationInWindow(), None)
            .x
            .round() as i64;
        seek(
            &self.ivars().player,
            &self.ivars().range,
            x.clamp(0, width),
            width,
        );
    }
}

fn seek(player: &SharedPlayerState, range: &Range, numerator: i64, denominator: i64) {
    if let Some([start, end]) = range.get() {
        let offset = end
            .saturating_sub(start)
            .scaled(fraction_new(numerator, denominator));
        player_state::seek_time(player, start.saturating_add(offset));
    }
}

struct Video {
    media: PreviewMedia<Frame>,
    surface: Surface,
    presenter: Presenter,
    texture: Option<TextureView>,
}

pub(super) struct Playback {
    pub target: InspectorTarget,
    pub root: Retained<NSView>,
    kind: ItemKind,
    display: Retained<NSView>,
    status: Retained<NSTextField>,
    spinner: Spinner,
    height: Option<Retained<NSLayoutConstraint>>,
    transport: Option<Playbar>,
    range: Range,
    renderer: Option<CanvasRenderer>,
    video: Option<Video>,
    failed: bool,
    redraw: bool,
    previous: Option<Preview>,
    position: Option<Time>,
    palette: Option<[Color; 2]>,
}

impl Playback {
    pub fn new(
        target: InspectorTarget,
        player: &SharedPlayerState,
        open: impl Fn() + 'static,
        mtm: MainThreadMarker,
    ) -> Self {
        let kind = media_kind(&target).expect("Inspect has a media kind");
        let range: Range = Rc::default();
        let root = column_stack(0.0, mtm);
        let display = if kind == ItemKind::Audio {
            let view = WaveformView::alloc(mtm).set_ivars(WaveformSeek {
                player: player.clone(),
                range: range.clone(),
            });
            let view: Retained<WaveformView> =
                unsafe { msg_send![super(view), initWithFrame: NSRect::ZERO] };
            view.into_super()
        } else {
            NSView::new(mtm)
        };
        let height = match kind {
            ItemKind::Video => Some(display.heightAnchor().constraintEqualToConstant(1.0)),
            ItemKind::Audio => Some(display.heightAnchor().constraintEqualToConstant(96.0)),
            _ => None,
        };
        let spinner = Spinner::new(mtm);
        if let Some(height) = &height {
            height.setActive(true);
            let media = NSView::new(mtm);
            display.setTranslatesAutoresizingMaskIntoConstraints(false);
            spinner
                .view()
                .setTranslatesAutoresizingMaskIntoConstraints(false);
            media.addSubview(&display);
            media.addSubview(spinner.view());
            for constraint in [
                display
                    .leadingAnchor()
                    .constraintEqualToAnchor(&media.leadingAnchor()),
                display
                    .trailingAnchor()
                    .constraintEqualToAnchor(&media.trailingAnchor()),
                display
                    .topAnchor()
                    .constraintEqualToAnchor(&media.topAnchor()),
                display
                    .bottomAnchor()
                    .constraintEqualToAnchor(&media.bottomAnchor()),
                spinner
                    .view()
                    .centerXAnchor()
                    .constraintEqualToAnchor(&media.centerXAnchor()),
                spinner
                    .view()
                    .centerYAnchor()
                    .constraintEqualToAnchor(&media.centerYAnchor()),
            ] {
                constraint.setActive(true);
            }
            column_append(&root, &media);
        }
        let status = NSTextField::wrappingLabelWithString(&NSString::from_str(""), mtm);
        column_append(&root, &status);
        status.setHidden(true);
        spinner.view().setHidden(true);

        let info = ActionButton::symbol("info-outline-symbolic", &text("Info"), open, mtm);
        let transport = height
            .as_ref()
            .map(|_| Playbar::new(player, info.view(), true, mtm));
        if let Some(transport) = &transport {
            column_append(&root, &transport.view);
        } else {
            let row = row_stack(0.0, mtm);
            row.addArrangedSubview(&NSView::new(mtm));
            row.addArrangedSubview(info.view());
            column_append(&root, &row);
        }

        Self {
            target,
            root: root.into_super(),
            kind,
            display,
            status,
            spinner,
            height,
            transport,
            range,
            renderer: None,
            video: None,
            failed: false,
            redraw: true,
            previous: None,
            position: None,
            palette: None,
        }
    }

    pub fn hide(&self) {
        if let Some(video) = &self.video {
            video.media.set_visible(false);
        }
    }

    pub fn poll(
        &mut self,
        project: &Rc<RefCell<Project>>,
        player: &SharedPlayerState,
        preferences: &SharedPreferences,
        model: &Preview,
    ) {
        if self.root.isHiddenOrHasHiddenAncestor() || self.root.window().is_none() {
            self.hide();
            return;
        }
        let snapshot = player_state::snapshot(player);
        if let Some(transport) = &self.transport {
            let range = match model {
                Preview::Waveform { range, .. } => Some(*range),
                _ => playback_range(&project.borrow(), &self.target, snapshot.position),
            };
            self.range.set(range);
            transport.set_range(range);
            transport.sync(snapshot);
        }
        let changed = self.previous.as_ref() != Some(model);
        if changed {
            self.previous = Some(model.clone());
        }
        if self.kind == ItemKind::Video {
            let size = project.borrow().canvas_size;
            let natural = self.root.bounds().size.width * f64::from(size.height)
                / f64::from(size.width.max(1));
            let height = self
                .root
                .enclosingScrollView()
                .and_then(|scroll| {
                    let transport = self.transport.as_ref()?;
                    Some(natural.min(
                        (scroll.contentSize().height - transport.view.frame().size.height).max(1.0),
                    ))
                })
                .unwrap_or(natural);
            if let Some(constraint) = &self.height
                && height > 0.0
                && constraint.constant() != height
            {
                constraint.setConstant(height);
            }
            if self.video.is_none() && !self.failed {
                let target = capture_target(&self.target).expect("video capture target");
                let media = PreviewMedia::new(
                    project.clone(),
                    player.clone(),
                    None,
                    preferences.clone(),
                    true,
                    move |project, config, _| spawn_inspection_worker(project, config, target),
                );
                self.video = Some(Video {
                    media,
                    surface: Surface::new(&selection_state::new()),
                    presenter: Presenter::default(),
                    texture: None,
                });
            }
            if let Some(video) = &mut self.video {
                video.media.set_visible(true);
                let update = video
                    .media
                    .poll_with_surface(|apply| apply(&mut video.surface));
                if let Some(error) = update.errors.last() {
                    self.status.setStringValue(&NSString::from_str(error));
                    self.status.setHidden(false);
                }
                match update.visual {
                    Some(VideoEvent::Frame { frame, .. }) => {
                        video.presenter.set_frame(frame);
                        video.texture = None;
                        self.redraw = true;
                        self.status.setHidden(true);
                    }
                    Some(VideoEvent::Clear { size, .. }) => {
                        video.presenter.clear(size);
                        video.texture = None;
                        self.redraw = true;
                        self.status.setHidden(true);
                    }
                    _ => {}
                }
                let busy =
                    update.running && !video.presenter.has_frame() && update.errors.is_empty();
                self.show_busy(busy);
            }
        } else if changed {
            let message = match model {
                Preview::Text(value) | Preview::Failed(value) => Some(value.as_str().into()),
                Preview::Empty => Some(text("No preview available")),
                _ => None,
            };
            if let Some(message) = &message {
                self.status.setStringValue(&NSString::from_str(message));
            }
            self.status.setHidden(message.is_none());
            self.show_busy(matches!(model, Preview::Loading));
            self.redraw = true;
        }
        if self.position.replace(snapshot.position) != Some(snapshot.position)
            && self.kind == ItemKind::Audio
        {
            self.redraw = true;
        }
        if self.height.is_some()
            && !self.failed
            && let Err(error) = self.draw(model)
        {
            self.failed = true;
            self.video.take();
            self.status.setStringValue(&NSString::from_str(&error));
            self.status.setHidden(false);
            self.show_busy(false);
        }
    }

    fn show_busy(&self, busy: bool) {
        if busy == self.spinner.view().isHidden() {
            self.spinner.view().setHidden(!busy);
            self.spinner.set_active(busy);
        }
    }

    fn draw(&mut self, model: &Preview) -> Result<(), String> {
        let Some(window) = self.display.window() else {
            return Ok(());
        };
        let size = self.display.bounds().size;
        if size.width < 1.0 || size.height < 1.0 {
            return Ok(());
        }
        if self.renderer.is_none() {
            let renderer = CanvasRenderer::transparent()?;
            self.display.setLayer(Some(renderer.layer()));
            self.display.setWantsLayer(true);
            self.renderer = Some(renderer);
        }
        let renderer = self.renderer.as_mut().expect("inspection renderer");
        let scale = window.backingScaleFactor();
        let drawable = NSSize::new((size.width * scale).ceil(), (size.height * scale).ceil());
        let layer = renderer.layer();
        if layer.drawableSize() != drawable || layer.contentsScale() != scale {
            layer.setContentsScale(scale);
            layer.setDrawableSize(drawable);
            self.redraw = true;
        }
        if matches!(model, Preview::Waveform { .. }) {
            let palette = [
                native_color(&NSColor::controlAccentColor(), 1.0),
                native_color(&NSColor::labelColor(), 0.5),
            ];
            self.redraw |= self.palette.replace(palette) != Some(palette);
        }
        if !self.redraw {
            return Ok(());
        }
        let canvas = overlay_canvas(
            [drawable.width as u32, drawable.height as u32],
            scale as f32,
        );
        if let Some(video) = &mut self.video {
            video
                .media
                .set_preview_extent(Some([drawable.width as u32, drawable.height as u32]));
            if video.texture.is_none() {
                video.texture = video
                    .presenter
                    .texture()
                    .map(|texture| {
                        // The presenter only publishes completed, immutable Metal textures.
                        unsafe { renderer.import_rgba_texture(texture) }
                    })
                    .transpose()?;
            }
            if let Some(texture) = &video.texture {
                let source = texture.texture().size();
                let aspect = f64::from(source.width) / f64::from(source.height.max(1));
                let width = size.width.min(size.height * aspect);
                let height = width / aspect;
                let margin = (size.width - width) / 2.0;
                canvas.image_view_premultiplied(
                    rect([margin as f32, 0.0, (margin + width) as f32, height as f32]),
                    texture,
                    1.0,
                    ImageSampling::Trilinear,
                );
            }
        } else if let Preview::Waveform {
            bars,
            range: [start, end],
            ..
        } = model
        {
            let position = self.position.unwrap_or(*start).clamp(*start, *end);
            let progress =
                time_ratio_f64(position.saturating_sub(*start), end.saturating_sub(*start));
            let playhead = progress * size.width;
            let mid = size.height / 2.0;
            let [accent, muted] = self.palette.expect("waveform colors");
            for (x, peak) in waveform_bars(bars, size.width) {
                let radius = ((mid - 3.0) * peak).max(1.0);
                canvas.rect(
                    rect([
                        (x - 1.0) as f32,
                        (mid - radius) as f32,
                        (x + 1.0) as f32,
                        (mid + radius) as f32,
                    ]),
                    Corners::Round(0.0),
                    if x <= playhead { accent } else { muted },
                );
            }
            let x = playhead.min(size.width - 1.0) as f32;
            canvas.rect(
                rect([x, 0.0, x + 1.0, size.height as f32]),
                Corners::Round(0.0),
                accent,
            );
        }
        self.redraw = !renderer.present(&canvas, Color::default())?;
        Ok(())
    }
}

fn native_color(color: &NSColor, opacity: f32) -> Color {
    color
        .colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())
        .map_or(Color::ACCENT_BLUE, |color| {
            Color::new(
                color.redComponent() as f32,
                color.greenComponent() as f32,
                color.blueComponent() as f32,
                opacity,
            )
        })
}
