//! Native Vulkan texture borrowing and presentation; planning and playback are shared.
use crate::runtime::Runtime;
use ika_video_render::{
    Texture,
    surface::{Layer, Renderer, Sampling},
};
use shrimply_preferences_core::{PreviewDownsampleMethod, PreviewUpsampleMethod};
use shrimply_preview_interaction_nori::{captions, guides, surface};
use shrimply_preview_provider_nori::{Color, Rect, math};
use shrimply_preview_render_core::capture::PresentedFrame;
use shrimply_project_document::{CaptionItem, Time};

#[derive(Clone, PartialEq)]
pub(crate) struct Frame {
    pub source_frame: Option<u64>,
    pub texture: Option<Texture>,
    canvas_size: panko::UVec2,
    background: Color,
    padding: u32,
    shadow: u32,
    upsample: PreviewUpsampleMethod,
    downsample: PreviewDownsampleMethod,
    captions: Vec<CaptionItem>,
    caption_position: Time,
    caption_size: f32,
    caption_background: Color<u8>,
    overlay: Option<shrimply_preview_interaction_nori::surface::Overlay>,
}

impl Frame {
    pub fn new(runtime: &Runtime) -> Self {
        let project = runtime.backend.project();
        let size = project.as_ref().map_or_else(
            || shrimply_project_document::Project::default().canvas_size,
            |project| project.canvas_size,
        );
        let preferences = shrimply_preferences_core::snapshot(&runtime.backend.preferences);
        let position = runtime.preview_position();
        let captions = project.as_ref().map_or_else(Vec::new, |project| {
            captions::active_captions(project, position, preferences.caption_background_color)
        });
        let caption_position = if captions.is_empty() {
            Time::ZERO
        } else {
            position
        };
        let image = runtime
            .preview_frame
            .as_ref()
            .and_then(PresentedFrame::image);
        Self {
            source_frame: image.and_then(|frame| frame.source_frame),
            texture: image.map(|frame| frame.display.clone()),
            canvas_size: panko::uvec2(size.width, size.height),
            background: shrimply_cross_ui_theme::current().window_bg,
            padding: guides::padding_px(
                preferences.preview_padding_px,
                preferences.preview_guides_visible,
                false,
            ),
            shadow: preferences.preview_shadow_size_px,
            upsample: preferences.preview_upsample_method,
            downsample: preferences.preview_downsample_method,
            captions,
            caption_position,
            caption_size: preferences.caption_font_size,
            caption_background: preferences.caption_background_color,
            overlay: runtime.preview_interaction.overlay().cloned(),
        }
    }
}

#[derive(Default)]
pub(crate) struct Preview {
    background: Option<(BackgroundKey, Texture)>,
    captions: Option<(CaptionKey, Texture)>,
    overlay: Option<(surface::Overlay, Texture)>,
}

#[derive(PartialEq)]
struct BackgroundKey {
    size: [u32; 2],
    appearance: surface::BackgroundAppearance,
}

#[derive(PartialEq)]
struct CaptionKey {
    size: [u32; 2],
    density: f32,
    position: Time,
    font_size: f32,
    background: Color<u8>,
    items: Vec<CaptionItem>,
}

impl Preview {
    pub(crate) fn draw(
        &mut self,
        renderer: &mut Renderer,
        frame: &Frame,
        density: f32,
        overlay_valid: bool,
    ) -> Result<bool, String> {
        let (width, height) = renderer.size();
        let pixels = [width, height];
        let overlay = frame
            .overlay
            .as_ref()
            .filter(|overlay| overlay_valid && overlay.size == pixels);
        shrimply_profiling::increment(if frame.texture.is_some() {
            "Preview / Frames with texture"
        } else {
            "Preview / Frames without texture"
        });
        let rect = overlay.map_or_else(
            || {
                math::video_content_rect(
                    panko::ivec2(width as i32, height as i32),
                    frame.canvas_size,
                    (frame.padding as f32 * density).round() as u32,
                )
            },
            |overlay| {
                Rect::from_min_max(
                    overlay.viewport.content_rect.min * density,
                    overlay.viewport.content_rect.max * density,
                )
            },
        );
        let clip = overlay.map_or_else(
            || Rect::from_xywh(0., 0., width as f32, height as f32),
            |overlay| Rect::from_min_max(overlay.clip.min * density, overlay.clip.max * density),
        );
        let logical = |rect: Rect| Rect::from_min_max(rect.min / density, rect.max / density);
        let background = BackgroundKey {
            size: pixels,
            appearance: surface::BackgroundAppearance {
                content_rect: logical(rect),
                clip_rect: logical(clip),
                background: frame.background,
                shadow_size: frame.shadow,
                pixel_scale: density,
            },
        };
        let backdrop = cached(&mut self.background, background, |key| {
            let canvas = surface::overlay_canvas(key.size, density);
            surface::draw_background(&canvas, key.appearance);
            renderer.upload_rgba(key.size, &canvas.read_rgba(Color::TRANSPARENT)?)
        })?;
        let size = (width, height);
        let mut layers = vec![overlay_layer(backdrop, size)];
        if let Some(texture) = frame.texture.as_ref() {
            layers.push(Layer {
                texture,
                rect: [rect.left(), rect.top(), rect.width(), rect.height()],
                clip: Some([clip.left(), clip.top(), clip.right(), clip.bottom()]),
                turns: 0,
                premultiplied: false,
                sampling: video_sampling(frame, rect, texture),
            });
        }
        if frame.captions.is_empty() {
            self.captions = None;
        } else {
            let captions = CaptionKey {
                size: pixels,
                density,
                position: frame.caption_position,
                font_size: frame.caption_size,
                background: frame.caption_background,
                items: frame.captions.clone(),
            };
            let captured = cached(&mut self.captions, captions, |key| {
                let canvas = surface::overlay_canvas(key.size, key.density);
                captions::draw_active_captions(
                    &canvas,
                    &key.items,
                    key.position,
                    captions::CaptionAppearance {
                        preview_rect: Rect::from_xywh(
                            0.,
                            0.,
                            width as f32 / density,
                            height as f32 / density,
                        ),
                        font_size: key.font_size,
                        background_color: key.background,
                        bottom_inset: 0.,
                    },
                    None,
                );
                renderer.upload_rgba(key.size, &canvas.read_rgba(Color::TRANSPARENT)?)
            })?;
            layers.push(overlay_layer(captured, size));
        }
        let Some(overlay) = overlay else {
            self.overlay = None;
            return renderer.present(Color::TRANSPARENT, &layers, None);
        };
        if overlay.reads_backdrop() {
            let backdrop = renderer.read_layers(Color::TRANSPARENT, &layers)?;
            let pixels = overlay.pixels_with_backdrop(&backdrop)?;
            let merged = renderer.upload_rgba(overlay.size, &pixels)?;
            return renderer.present(Color::TRANSPARENT, &[overlay_layer(&merged, size)], None);
        }
        let controls = cached(&mut self.overlay, overlay.clone(), |key| {
            renderer.upload_rgba(key.size, key.pixels()?)
        })?;
        layers.push(overlay_layer(controls, size));
        renderer.present(Color::TRANSPARENT, &layers, None)
    }
}

fn cached<K: PartialEq>(
    cached: &mut Option<(K, Texture)>,
    key: K,
    create: impl FnOnce(&K) -> Result<Texture, String>,
) -> Result<&Texture, String> {
    if cached.as_ref().is_none_or(|(previous, _)| *previous != key) {
        let texture = create(&key)?;
        *cached = Some((key, texture));
    }
    Ok(&cached.as_ref().expect("cached native preview layer").1)
}

fn overlay_layer(texture: &Texture, extent: (u32, u32)) -> Layer<'_> {
    let mut layer = Layer::full(texture, extent);
    layer.premultiplied = true;
    layer.sampling = Sampling::Nearest;
    layer
}

fn video_sampling(frame: &Frame, rect: Rect, texture: &Texture) -> Sampling {
    if rect.width() < texture.width() as f32 || rect.height() < texture.height() as f32 {
        match frame.downsample {
            PreviewDownsampleMethod::Nearest => Sampling::Nearest,
            PreviewDownsampleMethod::Bilinear => Sampling::Linear,
            PreviewDownsampleMethod::Trilinear => Sampling::Mipmapped,
        }
    } else {
        match frame.upsample {
            PreviewUpsampleMethod::Nearest => Sampling::Nearest,
            PreviewUpsampleMethod::Bilinear => Sampling::Linear,
        }
    }
}
