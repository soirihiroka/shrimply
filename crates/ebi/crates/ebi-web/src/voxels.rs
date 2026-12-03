use ebi_core::{Animation, Fraction, Geometry, math::to_f64};
use ebi_render::wgpu;
use ebi_voxel::SceneSource;
use ebi_voxel_render::{COLOR_FORMAT, RenderSettings, Renderer};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub(super) struct Voxels {
    renderer: Renderer,
    blitter: wgpu::util::TextureBlitter,
    color: wgpu::TextureView,
    busy: Arc<AtomicBool>,
    size: [u32; 2],
}

impl Voxels {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        configuration: &wgpu::SurfaceConfiguration,
    ) -> Result<Self, String> {
        let size = [configuration.width, configuration.height];
        let blitter = wgpu::util::TextureBlitter::new(device, configuration.format);
        Ok(Self {
            renderer: Renderer::from_device(device.clone(), queue.clone(), Default::default())?,
            blitter,
            color: Self::color_target(device, size),
            busy: Arc::default(),
            size,
        })
    }

    pub fn resize(&mut self, size: [u32; 2]) {
        self.color = Self::color_target(&self.renderer.device, size);
        self.size = size;
    }

    fn color_target(device: &wgpu::Device, [width, height]: [u32; 2]) -> wgpu::TextureView {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("Ebi voxel canvas input"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: COLOR_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default())
    }

    pub fn busy(&self) -> bool {
        self.busy.load(Ordering::Acquire)
    }

    pub fn draw(
        &mut self,
        animation: &Animation,
        time: Fraction,
        target: &wgpu::TextureView,
    ) -> Result<(), String> {
        let elements = animation.sample(time)?;
        if elements.len() > 1 {
            return Err("multiple VoxelScene samples cannot share a voxel view".into());
        }
        let renderer = &mut self.renderer;
        let mut encoder = renderer
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Ebi voxel canvas"),
            });
        drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        }));

        if let Some(element) = elements.first() {
            let Geometry::Voxel(scene) = element.geometry.as_ref() else {
                return Err("invalid 2D element in a voxel view".into());
            };
            let camera = scene.resolve_camera(self.size)?;
            let options = RenderSettings {
                width: self.size[0],
                height: self.size[1],
                opacity: to_f64(element.opacity)? as f32,
                time,
                lights: scene.lights.clone(),
                environment: scene.environment,
                ..Default::default()
            };
            match &scene.source {
                SceneSource::Volume(volume) => {
                    renderer.render(volume, &camera, &options, &self.color)?
                }
                SceneSource::Instances(instances) => {
                    renderer.render_instances(instances, &camera, &options, &self.color)?
                }
            };
            self.blitter
                .copy(&renderer.device, &mut encoder, &self.color, target);
        }
        renderer.queue.submit([encoder.finish()]);
        self.busy.store(true, Ordering::Release);
        let busy = self.busy.clone();
        renderer
            .queue
            .on_submitted_work_done(move || busy.store(false, Ordering::Release));
        Ok(())
    }
}
