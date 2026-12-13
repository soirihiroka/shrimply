use crate::{Buffer, Renderer, Submission};
use ash::vk;
use shrimply_denoise_oidn::{Device, Filter, Image, Images, Quality};
use std::sync::Arc;

pub(crate) struct State {
    device: Arc<Device>,
    filters: [Filter; 2],
}

pub(crate) struct Guides<'a> {
    pub colors: [(&'a Buffer, &'a Buffer); 2],
    pub albedo: &'a Buffer,
    pub depth_normal: &'a Buffer,
    pub size: (u32, u32),
    pub quality: Quality,
}

impl Renderer {
    pub(crate) fn denoise_oidn(
        &mut self,
        guides: Guides<'_>,
        submissions: &mut Vec<Submission>,
    ) -> Result<(), String> {
        if self.oidn.is_none() {
            let device = Device::for_uuid(self.device_uuid())?;
            self.oidn = Some(State {
                filters: [Filter::new(device.clone())?, Filter::new(device.clone())?],
                device,
            });
        }
        let resources = [
            guides.colors[0].0.clone(),
            guides.colors[0].1.clone(),
            guides.colors[1].0.clone(),
            guides.colors[1].1.clone(),
            guides.albedo.clone(),
            guides.depth_normal.clone(),
        ];
        let device = self.oidn.as_ref().expect("initialized OIDN GPU state").device.clone();
        let colors = [
            (guides.colors[0].0.oidn(&device)?, guides.colors[0].1.oidn(&device)?),
            (guides.colors[1].0.oidn(&device)?, guides.colors[1].1.oidn(&device)?),
        ];
        let albedo = guides.albedo.oidn(&device)?;
        let normal = guides.depth_normal.oidn(&device)?;
        let release = self.external_buffers(&resources, false)?;
        release.wait().expect("Vulkan failed while releasing OIDN buffer ownership");
        submissions.push(release);
        let state = self.oidn.as_mut().expect("initialized OIDN GPU state");
        let result = state.filters.iter_mut().zip(colors).try_for_each(|(filter, (color, output))| unsafe {
            filter.execute(
                Images {
                    color: Image::Shared { buffer: color, offset: 0 },
                    output: Image::Shared { buffer: output, offset: 0 },
                    albedo: Some(Image::Shared { buffer: albedo, offset: 0 }),
                    normal: Some(Image::Shared { buffer: normal, offset: size_of::<f32>() }),
                    size: guides.size,
                },
                guides.quality,
            )
        });
        let completion = state.device.synchronize();
        submissions.push(
            self.external_buffers(&resources, true)
                .expect("Vulkan could not reacquire OIDN buffer ownership"),
        );
        result.and(completion)
    }

    fn external_buffers(&self, resources: &[Buffer; 6], acquire: bool) -> Result<Submission, String> {
        let command = self.command()?;
        let (src_fam, dst_fam, src_access, dst_access) = if acquire {
            (
                vk::QUEUE_FAMILY_EXTERNAL,
                self.device.family,
                vk::AccessFlags::empty(),
                vk::AccessFlags::SHADER_READ | vk::AccessFlags::SHADER_WRITE,
            )
        } else {
            (
                self.device.family,
                vk::QUEUE_FAMILY_EXTERNAL,
                vk::AccessFlags::MEMORY_WRITE,
                vk::AccessFlags::empty(),
            )
        };
        let barriers = std::array::from_fn::<_, 6, _>(|i| {
            vk::BufferMemoryBarrier::default()
                .buffer(resources[i].raw())
                .size(vk::WHOLE_SIZE)
                .src_queue_family_index(src_fam)
                .dst_queue_family_index(dst_fam)
                .src_access_mask(src_access)
                .dst_access_mask(dst_access)
        });
        unsafe {
            self.device.cmd_barrier(
                command,
                vk::PipelineStageFlags::ALL_COMMANDS,
                vk::PipelineStageFlags::ALL_COMMANDS,
                &[],
                &barriers,
                &[],
            );
        }
        self.submit(command, resources.to_vec())
    }
}
