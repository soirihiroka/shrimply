//! Straight-alpha layer sources consumed by the Ika image compositor.
use panko::IVec2;

pub const TILE_EDGE: usize = 64;
const TILE_PIXELS: usize = TILE_EDGE * TILE_EDGE;
const HEADER_WORDS: usize = 7;
const MAX_CANVAS_PIXELS: usize = 268_435_456;
const MAX_TABLE_ENTRIES: usize = 16 * 1024 * 1024;

pub fn validate_canvas(width: u32, height: u32) -> Result<(), String> {
    if !(1..=MAX_CANVAS_PIXELS as u64).contains(&(u64::from(width) * u64::from(height))) {
        return Err(format!("invalid layered image canvas {width}x{height}"));
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub enum LayerLayout {
    Rgba { region: crate::Region, pitch: u32 },
    Tiles,
}

pub struct LayerPixels {
    pub layout: LayerLayout,
    pub bytes: Vec<u8>,
}

/// Packed tiles followed by a table of pixel offsets. Slot zero is reserved
/// for the default pixel, so holes need no pixel storage.
pub struct RgbaTiles {
    bytes: Vec<u8>,
    positions: Vec<IVec2>,
}

impl RgbaTiles {
    pub fn new(count: usize, background: [u8; 4]) -> Result<Self, String> {
        if count > MAX_CANVAS_PIXELS / TILE_PIXELS {
            return Err("image layer exceeds tile budget".into());
        }
        let mut bytes = Vec::new();
        let capacity = (HEADER_WORDS + count * (TILE_PIXELS + 1)) * 4;
        bytes
            .try_reserve_exact(capacity)
            .map_err(|e| e.to_string())?;
        bytes.extend_from_slice(&background);
        bytes.extend_from_slice(&(TILE_EDGE as u32).to_le_bytes());
        bytes.resize(HEADER_WORDS * 4, 0);
        Ok(Self {
            bytes,
            positions: Vec::with_capacity(count),
        })
    }

    pub fn push(&mut self, pos: IVec2) -> Result<&mut [u8], String> {
        if pos.x % TILE_EDGE as i32 != 0 || pos.y % TILE_EDGE as i32 != 0 {
            return Err("misaligned image tile".into());
        }
        self.positions.push(pos / TILE_EDGE as i32);
        let start = self.bytes.len();
        self.bytes.resize(start + TILE_PIXELS * 4, 0);
        Ok(&mut self.bytes[start..])
    }

    pub fn finish(mut self, offset: IVec2) -> Result<LayerPixels, String> {
        let mut min = self.positions.first().copied().unwrap_or_default();
        let mut max = min;
        for &pos in &self.positions {
            min = min.min(pos);
            max = max.max(pos);
        }
        let size = max - min + IVec2::ONE;
        let origin = min * TILE_EDGE as i32;
        let entries = (size.x as usize)
            .checked_mul(size.y as usize)
            .filter(|&n| n <= MAX_TABLE_ENTRIES)
            .ok_or("image tile table too large")?;
        let start = self.bytes.len();
        self.bytes[8..12].copy_from_slice(&((start / 4) as u32).to_le_bytes());
        self.bytes
            .try_reserve_exact(entries * 4)
            .map_err(|e| e.to_string())?;
        self.bytes.resize(start + entries * 4, 0);
        for (index, pos) in self.positions.into_iter().enumerate() {
            let p = pos - min;
            let slot = start + (p.y * size.x + p.x) as usize * 4;
            let address = HEADER_WORDS as u32 + index as u32 * TILE_PIXELS as u32;
            self.bytes[slot..slot + 4].copy_from_slice(&address.to_le_bytes());
        }
        let x = origin
            .x
            .checked_add(offset.x)
            .ok_or("tile x offset overflow")?;
        let y = origin
            .y
            .checked_add(offset.y)
            .ok_or("tile y offset overflow")?;
        for (word, value) in self.bytes[12..HEADER_WORDS * 4]
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip([x, y, size.x, size.y])
        {
            word.copy_from_slice(&value.to_le_bytes());
        }
        Ok(LayerPixels {
            layout: LayerLayout::Tiles,
            bytes: self.bytes,
        })
    }
}
