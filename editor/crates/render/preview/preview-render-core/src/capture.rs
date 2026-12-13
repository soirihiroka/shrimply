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

    pub fn png(&self) -> Result<Vec<u8>, String> {
        let width = self.width.try_into().map_err(|_| "negative frame width")?;
        let height = self
            .height
            .try_into()
            .map_err(|_| "negative frame height")?;
        ika::image::encode_png(width, height, &self.pixels)
    }
}
