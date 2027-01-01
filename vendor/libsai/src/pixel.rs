//! Sparse 32x32 tile storage and pixel conversion for SAI 1 and SAI 2.
//!
//! Internally, SAI stores raster layer tiles as premultiplied 16-bit fixed-point
//! BGRA (`[B, G, R, A]`) in the range `0..=0x4000` (`16384` == `1.0`), and mask
//! tiles as 16-bit coverage values in `0..=0x4000`.

/// Side length of a SAI layer/mask tile in pixels.
pub const TILE_SIZE: usize = 32;

/// Number of pixels in one 32x32 tile.
pub const TILE_PIXELS: usize = TILE_SIZE * TILE_SIZE;

/// Fixed-point value representing 1.0 in SAI2 16-bit premultiplied channels.
pub const CHANNEL_MAX: u16 = 0x4000;

/// A single 32x32 tile of premultiplied 16-bit BGRA pixels (`0..=0x4000`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RgbaTile {
    /// Uniform solid premultiplied `[B, G, R, A]` pixel across all 32x32 pixels.
    Solid([u16; 4]),
    /// Full 32x32 raster data in row-major order (`y * 32 + x`).
    Pixels(Box<[[u16; 4]; TILE_PIXELS]>),
}

/// A single 32x32 tile of 16-bit mask values (`0..=0x4000`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MaskTile {
    /// Uniform solid coverage value across all 32x32 pixels.
    Solid(u16),
    /// Full 32x32 coverage values in row-major order (`y * 32 + x`).
    Pixels(Box<[u16; TILE_PIXELS]>),
}

/// Signed pixel bounding box `(x, y, width, height)`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PixelBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Sparse 32x32 tile grid for a raster layer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TileGrid {
    /// Pixel origin of tile `(0, 0)` in canvas coordinates.
    pub origin_x: i32,
    pub origin_y: i32,
    /// Number of tiles horizontally and vertically.
    pub tiles_x: u32,
    pub tiles_y: u32,
    /// Row-major `tiles_x * tiles_y` sparse tiles (`None` == fully transparent).
    pub tiles: Vec<Option<RgbaTile>>,
}

/// Sparse 32x32 tile grid for a single-channel mask.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MaskGrid {
    /// Pixel origin of tile `(0, 0)` in canvas coordinates.
    pub origin_x: i32,
    pub origin_y: i32,
    /// Number of tiles horizontally and vertically.
    pub tiles_x: u32,
    pub tiles_y: u32,
    /// Default value for omitted (`None`) tiles (`0` = transparent/masked, `0x4000` = opaque).
    pub default_value: u16,
    /// Row-major `tiles_x * tiles_y` sparse tiles.
    pub tiles: Vec<Option<MaskTile>>,
}

/// Contiguous 8-bit image buffer (`RGBA` or `BGRA`, 4 bytes per pixel).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// Contiguous 8-bit single-channel mask buffer (1 byte per pixel).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaskImage {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// Convert a fixed-point `0..=0x4000` value to `0..=255` with rounding.
#[inline]
pub fn fixed14_to_u8(v: u16) -> u8 {
    (((u32::from(v.min(CHANNEL_MAX)) * 255) + 0x2000) >> 14).min(255) as u8
}

/// Convert a premultiplied 16-bit BGRA (`0..=0x4000`) pixel to straight 8-bit RGBA.
#[inline]
pub fn bgra14_premul_to_rgba8_straight(px: [u16; 4]) -> [u8; 4] {
    let a = px[3].min(CHANNEL_MAX);
    if a == 0 {
        return [0, 0, 0, 0];
    }
    let a32 = u32::from(a);
    let half = a32 >> 1;
    let r = ((u32::from(px[2].min(a)) * 255 + half) / a32).min(255) as u8;
    let g = ((u32::from(px[1].min(a)) * 255 + half) / a32).min(255) as u8;
    let b = ((u32::from(px[0].min(a)) * 255 + half) / a32).min(255) as u8;
    [r, g, b, fixed14_to_u8(a)]
}

/// Convert a premultiplied 16-bit BGRA (`0..=0x4000`) pixel to premultiplied 8-bit RGBA.
#[inline]
pub fn bgra14_premul_to_rgba8_premul(px: [u16; 4]) -> [u8; 4] {
    let a = px[3].min(CHANNEL_MAX);
    [
        fixed14_to_u8(px[2].min(a)),
        fixed14_to_u8(px[1].min(a)),
        fixed14_to_u8(px[0].min(a)),
        fixed14_to_u8(a),
    ]
}

/// Convert a premultiplied 16-bit BGRA (`0..=0x4000`) pixel to premultiplied 8-bit BGRA.
#[inline]
pub fn bgra14_premul_to_bgra8_premul(px: [u16; 4]) -> [u8; 4] {
    let a = px[3].min(CHANNEL_MAX);
    [
        fixed14_to_u8(px[0].min(a)),
        fixed14_to_u8(px[1].min(a)),
        fixed14_to_u8(px[2].min(a)),
        fixed14_to_u8(a),
    ]
}

#[inline]
fn tile_index(tx: u32, ty: u32, tiles_x: u32, tiles_y: u32) -> Option<usize> {
    if tx >= tiles_x || ty >= tiles_y {
        return None;
    }
    (ty as usize)
        .checked_mul(tiles_x as usize)?
        .checked_add(tx as usize)
}

struct TileClip {
    dst_x: usize,
    dst_y: usize,
    src_x: usize,
    src_y: usize,
    width: usize,
    height: usize,
}

fn for_each_overlapping_tile<T>(
    origin_x: i32,
    origin_y: i32,
    tiles_x: u32,
    tiles_y: u32,
    tiles: &[Option<T>],
    bounds: PixelBounds,
    mut visit: impl FnMut(&T, TileClip),
) {
    if bounds.width == 0 || bounds.height == 0 || tiles_x == 0 || tiles_y == 0 {
        return;
    }
    let dst_x0 = i64::from(bounds.x);
    let dst_y0 = i64::from(bounds.y);
    let dst_x1 = dst_x0 + i64::from(bounds.width);
    let dst_y1 = dst_y0 + i64::from(bounds.height);

    for ty in 0..tiles_y {
        let tile_y0 = i64::from(origin_y) + i64::from(ty) * TILE_SIZE as i64;
        let y_start = tile_y0.max(dst_y0);
        let y_end = (tile_y0 + TILE_SIZE as i64).min(dst_y1);
        if y_start >= y_end {
            continue;
        }
        for tx in 0..tiles_x {
            let Some(tile) = tile_index(tx, ty, tiles_x, tiles_y)
                .and_then(|i| tiles.get(i))
                .and_then(Option::as_ref)
            else {
                continue;
            };
            let tile_x0 = i64::from(origin_x) + i64::from(tx) * TILE_SIZE as i64;
            let x_start = tile_x0.max(dst_x0);
            let x_end = (tile_x0 + TILE_SIZE as i64).min(dst_x1);
            if x_start >= x_end {
                continue;
            }
            visit(
                tile,
                TileClip {
                    dst_x: (x_start - dst_x0) as usize,
                    dst_y: (y_start - dst_y0) as usize,
                    src_x: (x_start - tile_x0) as usize,
                    src_y: (y_start - tile_y0) as usize,
                    width: (x_end - x_start) as usize,
                    height: (y_end - y_start) as usize,
                },
            );
        }
    }
}

impl TileGrid {
    pub fn new(origin_x: i32, origin_y: i32, tiles_x: u32, tiles_y: u32) -> Self {
        let count = (tiles_x as usize)
            .checked_mul(tiles_y as usize)
            .expect("tile grid dimensions overflow");
        Self {
            origin_x,
            origin_y,
            tiles_x,
            tiles_y,
            tiles: vec![None; count],
        }
    }

    /// Bounding box in canvas pixel coordinates of all allocated tiles.
    pub fn pixel_bounds(&self) -> PixelBounds {
        PixelBounds {
            x: self.origin_x,
            y: self.origin_y,
            width: self.tiles_x.saturating_mul(TILE_SIZE as u32),
            height: self.tiles_y.saturating_mul(TILE_SIZE as u32),
        }
    }

    pub fn get_tile(&self, tx: u32, ty: u32) -> Option<&RgbaTile> {
        let idx = tile_index(tx, ty, self.tiles_x, self.tiles_y)?;
        self.tiles.get(idx)?.as_ref()
    }

    pub fn set_tile(&mut self, tx: u32, ty: u32, tile: RgbaTile) {
        if let Some(slot) =
            tile_index(tx, ty, self.tiles_x, self.tiles_y).and_then(|i| self.tiles.get_mut(i))
        {
            *slot = Some(tile);
        }
    }

    /// Rasterize the region `bounds` into a contiguous 8-bit buffer using `convert`.
    pub fn render_region(
        &self,
        bounds: PixelBounds,
        convert: impl Fn([u16; 4]) -> [u8; 4],
    ) -> RgbaImage {
        let w = bounds.width as usize;
        let h = bounds.height as usize;
        let len = w
            .checked_mul(h)
            .and_then(|px| px.checked_mul(4))
            .expect("image dimensions overflow");
        let mut out = vec![0u8; len];
        for_each_overlapping_tile(
            self.origin_x,
            self.origin_y,
            self.tiles_x,
            self.tiles_y,
            &self.tiles,
            bounds,
            |tile, clip| match tile {
                RgbaTile::Solid(px) => {
                    let c = convert(*px);
                    if c == [0, 0, 0, 0] {
                        return;
                    }
                    for dy in clip.dst_y..clip.dst_y + clip.height {
                        let row_off = (dy * w + clip.dst_x) * 4;
                        for dx in 0..clip.width {
                            let off = row_off + dx * 4;
                            out[off..off + 4].copy_from_slice(&c);
                        }
                    }
                }
                RgbaTile::Pixels(pixels) => {
                    for row in 0..clip.height {
                        let src_row = (clip.src_y + row) * TILE_SIZE + clip.src_x;
                        let dst_row = ((clip.dst_y + row) * w + clip.dst_x) * 4;
                        for col in 0..clip.width {
                            let c = convert(pixels[src_row + col]);
                            let off = dst_row + col * 4;
                            out[off..off + 4].copy_from_slice(&c);
                        }
                    }
                }
            },
        );
        RgbaImage {
            width: bounds.width,
            height: bounds.height,
            data: out,
        }
    }

    /// Rasterize the canvas rectangle `(0, 0, canvas_w, canvas_h)` to straight RGBA8.
    pub fn to_rgba8_straight(&self, canvas_w: u32, canvas_h: u32) -> RgbaImage {
        self.render_region(
            PixelBounds {
                x: 0,
                y: 0,
                width: canvas_w,
                height: canvas_h,
            },
            bgra14_premul_to_rgba8_straight,
        )
    }

    /// Rasterize the canvas rectangle `(0, 0, canvas_w, canvas_h)` to premultiplied RGBA8.
    pub fn to_rgba8_premul(&self, canvas_w: u32, canvas_h: u32) -> RgbaImage {
        self.render_region(
            PixelBounds {
                x: 0,
                y: 0,
                width: canvas_w,
                height: canvas_h,
            },
            bgra14_premul_to_rgba8_premul,
        )
    }

    /// Rasterize the canvas rectangle `(0, 0, canvas_w, canvas_h)` to premultiplied BGRA8.
    pub fn to_bgra8_premul(&self, canvas_w: u32, canvas_h: u32) -> RgbaImage {
        self.render_region(
            PixelBounds {
                x: 0,
                y: 0,
                width: canvas_w,
                height: canvas_h,
            },
            bgra14_premul_to_bgra8_premul,
        )
    }
}

impl MaskGrid {
    pub fn new(
        origin_x: i32,
        origin_y: i32,
        tiles_x: u32,
        tiles_y: u32,
        default_value: u16,
    ) -> Self {
        let count = (tiles_x as usize)
            .checked_mul(tiles_y as usize)
            .expect("mask grid dimensions overflow");
        Self {
            origin_x,
            origin_y,
            tiles_x,
            tiles_y,
            default_value,
            tiles: vec![None; count],
        }
    }

    pub fn pixel_bounds(&self) -> PixelBounds {
        PixelBounds {
            x: self.origin_x,
            y: self.origin_y,
            width: self.tiles_x.saturating_mul(TILE_SIZE as u32),
            height: self.tiles_y.saturating_mul(TILE_SIZE as u32),
        }
    }

    pub fn get_tile(&self, tx: u32, ty: u32) -> Option<&MaskTile> {
        let idx = tile_index(tx, ty, self.tiles_x, self.tiles_y)?;
        self.tiles.get(idx)?.as_ref()
    }

    pub fn set_tile(&mut self, tx: u32, ty: u32, tile: MaskTile) {
        if let Some(slot) =
            tile_index(tx, ty, self.tiles_x, self.tiles_y).and_then(|i| self.tiles.get_mut(i))
        {
            *slot = Some(tile);
        }
    }

    /// Rasterize the region `bounds` into a contiguous 8-bit alpha mask.
    pub fn render_region(&self, bounds: PixelBounds) -> MaskImage {
        let w = bounds.width as usize;
        let h = bounds.height as usize;
        let len = w.checked_mul(h).expect("mask image dimensions overflow");
        let fill = fixed14_to_u8(self.default_value);
        let mut out = vec![fill; len];
        for_each_overlapping_tile(
            self.origin_x,
            self.origin_y,
            self.tiles_x,
            self.tiles_y,
            &self.tiles,
            bounds,
            |tile, clip| match tile {
                MaskTile::Solid(v) => {
                    let c = fixed14_to_u8(*v);
                    for dy in clip.dst_y..clip.dst_y + clip.height {
                        let start = dy * w + clip.dst_x;
                        out[start..start + clip.width].fill(c);
                    }
                }
                MaskTile::Pixels(pixels) => {
                    for row in 0..clip.height {
                        let src_row = (clip.src_y + row) * TILE_SIZE + clip.src_x;
                        let dst_row = (clip.dst_y + row) * w + clip.dst_x;
                        for col in 0..clip.width {
                            out[dst_row + col] = fixed14_to_u8(pixels[src_row + col]);
                        }
                    }
                }
            },
        );
        MaskImage {
            width: bounds.width,
            height: bounds.height,
            data: out,
        }
    }

    pub fn to_mask_u8(&self, canvas_w: u32, canvas_h: u32) -> MaskImage {
        self.render_region(PixelBounds {
            x: 0,
            y: 0,
            width: canvas_w,
            height: canvas_h,
        })
    }
}
