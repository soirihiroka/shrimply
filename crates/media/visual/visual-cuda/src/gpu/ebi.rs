use super::{CudaVideoCompositor, VisualFrame};
use crate::layer::{self, GpuFrame, ResolvedCompositing, VectorOperation, VisualState};
use shrimply_gpu_cuda::{
    CudaContext, CudaStream,
    external::{ImageDescriptor, ImportedImage, LinearRgba},
    sys,
};
use shrimply_project_document::project::{CanvasSize, LayerBlendMode, VideoSampleMethod};
use shrimply_visual_core::ebi::{RecordedVisual, gpu::VulkanOutput};
use shrimply_visual_frame::{GpuFrame as _, cuda::ImportedFrame};
use std::sync::Arc;

pub(super) struct Output {
    renderer: VulkanOutput<ImportedImage>,
    image: Option<ImportedImage>,
}

impl CudaVideoCompositor {
    pub(crate) fn render_ebi(
        &mut self,
        render_size: CanvasSize,
        canvas_size: CanvasSize,
        visual: &RecordedVisual,
        operations: &[VectorOperation],
    ) -> Result<VisualFrame, String> {
        self.render_gpu_output(render_size, |compositor, renderer| {
            let context = compositor.context.clone();
            let stream = compositor.stream.clone();
            let mut video = Vec::new();
            for input in visual.video_frames() {
                video.push(renderer.import_video(
                    input,
                    |export| import_image(context.clone(), stream.clone(), export),
                    |image, semaphore| {
                        let native = input.frame.native();
                        let size = CanvasSize {
                            width: native.width(),
                            height: native.height(),
                        };
                        let decoded =
                            ImportedFrame::import(&mut context.clone(), input.frame.clone())?;
                        let layer = layer::frame_layer(
                            GpuFrame::Nv12(decoded.frame),
                            VisualState {
                                transform: panko_geometry::ComposedTransform2D::IDENTITY,
                                bounds: Default::default(),
                                sampling: VideoSampleMethod::Nearest,
                                compositing: ResolvedCompositing {
                                    opacity: 1.0,
                                    blend_mode: LayerBlendMode::Normal,
                                },
                            },
                        );
                        let rgba = compositor.render_layer_to_rgba(size, &layer)?;
                        image.copy_rgba_from(&stream, semaphore, linear_rgba(&rgba)?)?;
                        image.synchronize()
                    },
                )?);
            }
            renderer.render(visual, render_size, canvas_size, operations, video)
        })
    }

    pub(super) fn render_gpu_output(
        &mut self,
        size: CanvasSize,
        draw: impl FnOnce(
            &mut Self,
            &mut VulkanOutput<ImportedImage>,
        ) -> Result<
            (u64, Option<shrimply_visual_core::ebi::gpu::ExportedFrame>),
            String,
        >,
    ) -> Result<VisualFrame, String> {
        self.fail_if_superseded()?;
        let frame = self.allocate_rgba_layer(size.width.max(1), size.height.max(1))?;
        let context = self.context.clone();
        let stream = self.stream.clone();
        if self.ebi_gpu.is_none() {
            let uuid = context
                .device_uuid()
                .map_err(|error| format!("CUDA device: {error:?}"))?;
            self.ebi_gpu = Some(Output {
                renderer: VulkanOutput::new(uuid)?,
                image: None,
            });
        }
        let mut output = self.ebi_gpu.take().expect("initialized GPU output");
        let result = (|| {
            if let Some(image) = &output.image {
                image.synchronize()?;
            }
            let (semaphore, export) = draw(self, &mut output.renderer)?;
            if let Some(export) = export {
                output.image = Some(import_image(context, stream.clone(), export)?);
            }
            let image = output
                .image
                .as_ref()
                .ok_or("missing CUDA compositor image")?;
            image.copy_rgba_to(&stream, semaphore, linear_rgba(&frame)?)
        })();
        result?;
        self.ebi_gpu = Some(output);
        Ok(frame)
    }
}

fn import_image(
    context: Arc<CudaContext>,
    stream: Arc<CudaStream>,
    export: shrimply_visual_core::ebi::gpu::ExportedFrame,
) -> Result<ImportedImage, String> {
    ImportedImage::new(
        context,
        stream,
        ImageDescriptor {
            #[cfg(target_os = "linux")]
            fd: export.fd,
            #[cfg(target_os = "linux")]
            semaphore_fd: export.semaphore_fd,
            #[cfg(windows)]
            handle: export.handle,
            #[cfg(windows)]
            semaphore_handle: export.semaphore_handle,
            allocation_size: export.allocation_size,
            width: export.width,
            height: export.height,
        },
    )
}

fn linear_rgba(frame: &VisualFrame) -> Result<LinearRgba, String> {
    let plane = frame.plane(0).ok_or("missing Ebi CUDA RGBA plane")?;
    let memory_type = match frame.memory_kind(0) {
        Some(shrimply_gpu_cuda_memory::MemoryKind::Managed) => {
            sys::CUmemorytype_enum_CU_MEMORYTYPE_UNIFIED
        }
        _ => sys::CUmemorytype_enum_CU_MEMORYTYPE_DEVICE,
    };
    Ok(LinearRgba {
        address: plane.device_ptr,
        pitch_bytes: plane.pitch_bytes,
        memory_type,
    })
}
