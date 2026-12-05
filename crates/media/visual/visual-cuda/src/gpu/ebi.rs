use super::{CudaVideoCompositor, VisualFrame};
use crate::layer::VectorOperation;
use shrimply_gpu_cuda::{
    external::{ImageDescriptor, ImageDestination, ImportedImage},
    sys,
};
use shrimply_project_document::project::CanvasSize;
use shrimply_visual_core::ebi::{RecordedVisual, gpu::VulkanOutput};

pub(super) struct Output {
    renderer: VulkanOutput,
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
        self.fail_if_superseded()?;
        let frame = self.allocate_rgba_layer(render_size.width, render_size.height)?;
        let context = self.context.clone();
        let stream = self.stream.clone();
        if self.ebi_gpu.is_none() {
            let uuid = context
                .device_uuid()
                .map_err(|error| format!("Ebi CUDA device: {error:?}"))?;
            self.ebi_gpu = Some(Output {
                renderer: VulkanOutput::new(uuid)?,
                image: None,
            });
        }
        let output = self.ebi_gpu.as_mut().expect("initialized Ebi GPU output");
        if let Some(image) = &output.image {
            image.synchronize()?;
        }
        let result = (|| {
            let (semaphore, export) =
                output
                    .renderer
                    .render(visual, render_size, canvas_size, operations, false)?;
            if let Some(export) = export {
                output.image = Some(ImportedImage::new(
                    context,
                    stream.clone(),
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
                )?);
            }
            let image = output.image.as_ref().ok_or("missing Ebi CUDA image")?;
            let memory_type = match frame.memory_kind(0) {
                Some(shrimply_gpu_cuda_memory::MemoryKind::Managed) => {
                    sys::CUmemorytype_enum_CU_MEMORYTYPE_UNIFIED
                }
                _ => sys::CUmemorytype_enum_CU_MEMORYTYPE_DEVICE,
            };
            let plane = frame.plane(0).ok_or("missing Ebi CUDA RGBA plane")?;
            image.copy_rgba_to(
                &stream,
                semaphore,
                ImageDestination {
                    address: plane.device_ptr,
                    pitch_bytes: plane.pitch_bytes,
                    memory_type,
                },
            )
        })();
        if result.is_err() {
            self.ebi_gpu = None;
        }
        result?;
        Ok(frame)
    }
}
