use panko::{Mat3, UVec2};
use panko_geometry::optical_flow::OpticalFlowField;
use shrimply_vision::RgbaImage;

pub struct Estimator {
    renderer: ika_video_render::Renderer,
    previous: ika_video_render::Buffer,
}

impl Estimator {
    pub fn new(previous: &RgbaImage) -> Result<Self, String> {
        let renderer = ika_video_render::Renderer::new()?;
        let previous = renderer.upload(&previous.data)?;
        Ok(Self { renderer, previous })
    }

    pub fn estimate(&mut self, current: &RgbaImage) -> Result<Mat3, String> {
        let size = UVec2::new(current.width as u32, current.height as u32);
        let current = self.renderer.upload(&current.data)?;
        let mut submissions = Vec::new();
        let field = self.renderer.optical_flow(
            self.previous.clone(),
            current.clone(),
            (size.x, size.y),
            &mut submissions,
        )?;
        submissions
            .last()
            .ok_or("GPU optical flow submitted no work")?
            .wait()?;
        let read = |buffer: &ika_video_render::Buffer| -> Result<_, String> {
            Ok(self
                .renderer
                .readback(buffer)?
                .as_chunks::<{ size_of::<[f32; 2]>() }>()
                .0
                .iter()
                .map(|bytes| {
                    panko::Vec2::new(
                        f32::from_ne_bytes(bytes[..4].try_into().expect("flow x component")),
                        f32::from_ne_bytes(bytes[4..].try_into().expect("flow y component")),
                    )
                })
                .collect())
        };
        let flow = OpticalFlowField::new(
            UVec2::new(field.grid.0, field.grid.1),
            read(&field.forward)?,
            read(&field.backward)?,
        )?;
        self.previous = current;
        let tracks = flow.reliable_tracks(size);
        if tracks.len() < super::MINIMUM_TRACKED_FEATURES {
            return Err(format!(
                "GPU optical flow retained only {} reliable affine tracks",
                tracks.len()
            ));
        }
        let (previous, current): (Vec<_>, Vec<_>) = tracks
            .into_iter()
            .map(|t| ([t[0], t[1]], [t[2], t[3]]))
            .unzip();
        super::estimate_affine_from_points(&current, &previous)
    }
}
