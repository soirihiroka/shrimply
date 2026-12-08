use shrimply_project_document::project::CanvasSize;

#[derive(Clone)]
pub enum PresentedFrame<F> {
    Image(F),
    Clear(CanvasSize),
}

impl<F> PresentedFrame<F> {
    pub fn image(&self) -> Option<&F> {
        match self {
            Self::Image(frame) => Some(frame),
            Self::Clear(_) => None,
        }
    }
}

/// Readback for explicit image capture; ordinary preview presentation stays on the GPU.
pub struct RgbaFrame {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u8>,
}

impl RgbaFrame {
    pub fn from_dimensions(width: u32, height: u32, pixels: Vec<u8>) -> Result<Self, String> {
        Ok(Self {
            width: i32::try_from(width).map_err(|_| "Frame width is too large")?,
            height: i32::try_from(height).map_err(|_| "Frame height is too large")?,
            pixels,
        })
    }

    pub fn transparent(size: CanvasSize) -> Self {
        Self {
            width: size.width.try_into().expect("valid canvas width"),
            height: size.height.try_into().expect("valid canvas height"),
            pixels: vec![0; size.width as usize * size.height as usize * 4],
        }
    }

    pub fn png(&self) -> Result<Vec<u8>, String> {
        let width = self.width.try_into().map_err(|_| "negative frame width")?;
        let height = self
            .height
            .try_into()
            .map_err(|_| "negative frame height")?;
        ika::image::encode_png(width, height, &self.pixels)
    }
}
