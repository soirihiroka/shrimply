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
        let tracks = self.tracks(current)?;
        let previous: Vec<_> = tracks.iter().map(|t| [t[0], t[1]]).collect();
        let current: Vec<_> = tracks.iter().map(|t| [t[2], t[3]]).collect();
        if current.len() < super::MINIMUM_TRACKED_FEATURES {
            return Err(format!(
                "GPU optical flow retained only {} reliable affine tracks",
                current.len()
            ));
        }
        super::estimate_affine_from_points(&current, &previous)
    }

    pub fn tracks(&mut self, current: &RgbaImage) -> Result<Vec<[f32; 6]>, String> {
        let size = UVec2::new(current.width as u32, current.height as u32);
        Ok(self.estimate_flow(current, size)?.reliable_tracks(size))
    }

    fn estimate_flow(
        &mut self,
        current: &RgbaImage,
        size: UVec2,
    ) -> Result<OpticalFlowField, String> {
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
        Ok(flow)
    }
}
