use super::{Buffer, Renderer, SharedImage};
use ika_wgpu::{
    canvas::Canvas,
    waveform::{self, Options},
};

pub use ika_wgpu::waveform::Mode as WaveformMode;

#[derive(Clone, Copy)]
pub enum WaveformInput<'a> {
    Composite(&'a Buffer, [u32; 2]),
    Clip(&'a Buffer, [u32; 2]),
    Empty,
}

pub(super) struct Waveform {
    plot: waveform::Waveform,
    clip: Option<(SharedImage, Buffer)>,
    previous: Option<(Option<Buffer>, WaveformMode)>,
}

impl Waveform {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        Self {
            plot: waveform::Waveform::new(device),
            clip: None,
            previous: None,
        }
    }

    pub(super) fn clip_texture(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        renderer: &Renderer,
        buffer: &Buffer,
        size: [u32; 2],
    ) -> Result<wgpu::Texture, String> {
        if let Some((image, previous)) = &self.clip
            && image.size == size
            && previous.address() == buffer.address()
        {
            return Ok(image.webgpu.output.clone());
        }
        let mut image = match self.clip.take() {
            Some((image, _)) if image.size == size => image,
            _ => SharedImage::new_input(device, queue, size)?,
        };
        image.upload(device, queue, renderer, buffer)?;
        let texture = image.webgpu.output.clone();
        self.clip = Some((image, buffer.clone()));
        Ok(texture)
    }

    pub(super) fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        canvas: &Canvas,
        sample: Option<(&Buffer, wgpu::Texture)>,
        mode: WaveformMode,
    ) -> Result<(), String> {
        let buffer_address = sample.as_ref().map(|(buffer, _)| buffer.address());
        if !self
            .previous
            .as_ref()
            .is_some_and(|(buffer, previous_mode)| {
                *previous_mode == mode && buffer.as_ref().map(Buffer::address) == buffer_address
            })
        {
            let view = sample
                .as_ref()
                .map(|(_, texture)| texture.create_view(&Default::default()));
            self.plot.update(
                device,
                queue,
                view.as_ref(),
                Options {
                    mode,
                    ..Default::default()
                },
            )?;
            self.previous = Some((sample.map(|(buffer, _)| buffer.clone()), mode));
        }
        self.plot.draw(canvas);
        Ok(())
    }
}
