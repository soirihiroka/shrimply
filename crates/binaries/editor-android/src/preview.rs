//! Direct Ika WebGPU preview presentation with zero-copy Android hardware video import.
use crate::runtime::Runtime;
use ika::{
    draw::Corners,
    gpu::{
        canvas::{Canvas, ImageSampling},
        scene::{GpuRenderer, SurfacePresenter},
        waveform::{Mode, Options, Waveform},
    },
};
use shrimply_gpu_vulkan::HardwareInput;
use shrimply_preferences_core::{PreviewDownsampleMethod, PreviewUpsampleMethod};
use shrimply_preview_interaction_nori::{captions, guides, surface};
use shrimply_preview_provider_nori::{Color, Rect, drawing::path_rect, math};
use shrimply_preview_render_core::capture::PresentedFrame;
use shrimply_project_document::{CaptionItem, Time};

pub(crate) const SCOPE_SURFACE: usize = i32::MAX as usize;

#[derive(Clone)]
struct VideoBuffer {
    buffer: ika_video_render::Buffer,
    size: [u32; 2],
}

impl PartialEq for VideoBuffer {
    fn eq(&self, other: &Self) -> bool {
        self.buffer.address() == other.buffer.address() && self.size == other.size
    }
}

#[derive(Clone, PartialEq)]
pub(crate) struct ScopeFrame {
    video: Option<VideoBuffer>,
    mode: Mode,
}

impl ScopeFrame {
    pub(crate) fn new(runtime: &Runtime, mode: Mode) -> Self {
        let target = runtime
            .media
            .as_ref()
            .and_then(|media| media.scope_target());
        let video = runtime
            .preview_frame
            .as_ref()
            .and_then(PresentedFrame::image)
            .and_then(|frame| frame.scope_source(target.as_deref()))
            .map(|(buffer, size)| VideoBuffer {
                buffer: buffer.clone(),
                size,
            });
        Self { video, mode }
    }
}

#[derive(Clone, PartialEq)]
pub(crate) struct Frame {
    video: Option<VideoBuffer>,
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
    pub(crate) fn video_address(&self) -> Option<u64> {
        self.video.as_ref().map(|video| video.buffer.address())
    }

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
            video: image.map(|frame| VideoBuffer {
                buffer: frame.rendered.clone(),
                size: [frame.width, frame.height],
            }),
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
    native: Option<ika_video_render::Renderer>,
    slots: [Option<HardwareInput>; 2],
    active_slot: usize,
    uploaded: Option<VideoBuffer>,
    waveform: Option<Waveform>,
    plotted: Option<ScopeFrame>,
}

impl Preview {
    pub(crate) fn draw_scope(
        &mut self,
        presenter: &mut SurfacePresenter,
        gpu: &mut GpuRenderer,
        pixels: [u32; 2],
        frame: &ScopeFrame,
    ) -> Result<bool, String> {
        if self.plotted.as_ref() != Some(frame) {
            if let Some(video) = frame.video.as_ref() {
                self.upload_video(gpu, video)?;
            }
            let waveform = self
                .waveform
                .get_or_insert_with(|| Waveform::new(gpu.device()));
            let input = frame
                .video
                .as_ref()
                .and_then(|_| self.slots[self.active_slot].as_ref().map(|slot| &slot.view));
            waveform.update(
                gpu.device(),
                gpu.queue(),
                input,
                Options {
                    mode: frame.mode,
                    ..Default::default()
                },
            )?;
            self.plotted = Some(frame.clone());
        }
        let canvas = Canvas::new(pixels);
        self.waveform
            .as_ref()
            .expect("initialized Android waveform")
            .draw(&canvas);
        presenter.present(gpu, &canvas, shrimply_cross_ui_theme::current().view_bg)
    }

    pub(crate) fn draw(
        &mut self,
        presenter: &mut SurfacePresenter,
        gpu: &mut GpuRenderer,
        pixels: [u32; 2],
        frame: &Frame,
        density: f32,
        overlay_valid: bool,
    ) -> Result<bool, String> {
        let [width, height] = pixels;
        let overlay = frame
            .overlay
            .as_ref()
            .filter(|overlay| overlay_valid && overlay.size == pixels);
        shrimply_profiling::increment(if frame.video.is_some() {
            "Preview / Frames with texture"
        } else {
            "Preview / Frames without texture"
        });
        if let Some(video) = frame.video.as_ref() {
            self.upload_video(gpu, video)?;
        } else {
            self.uploaded = None;
        }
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
        let logical_rect = logical(rect);
        let logical_clip = logical(clip);
        let base = surface::overlay_canvas(pixels, density);
        surface::draw_background(
            &base,
            surface::BackgroundAppearance {
                content_rect: logical_rect,
                clip_rect: logical_clip,
                background: frame.background,
                shadow_size: frame.shadow,
                pixel_scale: density,
            },
        );
        if let Some(video) = frame.video.as_ref()
            && let Some(slot) = self.slots[self.active_slot].as_ref()
        {
            let sampling = match surface::video_sampling(
                logical_rect.size(),
                density,
                video.size,
                frame.upsample,
                frame.downsample,
            ) {
                ImageSampling::Nearest => ImageSampling::Nearest,
                ImageSampling::Linear | ImageSampling::Trilinear | ImageSampling::Bicubic => {
                    ImageSampling::Linear
                }
            };
            base.save();
            base.clip_rect(path_rect(logical_clip), Corners::Round(0.0));
            base.image_view(path_rect(logical_rect), &slot.view, 1., sampling);
            base.restore();
        }
        if !frame.captions.is_empty() {
            captions::draw_active_captions(
                &base,
                &frame.captions,
                frame.caption_position,
                captions::CaptionAppearance {
                    preview_rect: Rect::from_xywh(
                        0.,
                        0.,
                        width as f32 / density,
                        height as f32 / density,
                    ),
                    font_size: frame.caption_size,
                    background_color: frame.caption_background,
                    bottom_inset: 0.,
                },
                None,
            );
        }
        if let Some(overlay) = overlay {
            overlay.with_canvas(|overlay_canvas| {
                presenter.present_slices(gpu, pixels, &[&base, overlay_canvas], Color::TRANSPARENT)
            })
        } else {
            presenter.present(gpu, &base, Color::TRANSPARENT)
        }
    }

    fn upload_video(&mut self, gpu: &GpuRenderer, video: &VideoBuffer) -> Result<(), String> {
        if self.uploaded.as_ref() == Some(video) && self.slots[self.active_slot].is_some() {
            return Ok(());
        }
        let next = 1 - self.active_slot;
        if self.native.is_none() {
            self.native = Some(ika_video_render::Renderer::new()?);
        }
        let slot = match &mut self.slots[next] {
            Some(existing) if existing.size() == video.size => existing,
            slot => {
                *slot = Some(HardwareInput::new(gpu.device(), video.size)?);
                slot.as_mut().expect("allocated Android video input")
            }
        };
        let ready = slot.release(gpu.device(), gpu.queue())?;
        let ready = self
            .native
            .as_mut()
            .expect("initialized Android Vulkan transfer")
            .copy_buffer_to_hardware(&video.buffer, &slot.buffer, ready)?;
        slot.acquire(gpu.device(), gpu.queue(), ready)?;
        self.active_slot = next;
        self.uploaded = Some(video.clone());
        Ok(())
    }
}
