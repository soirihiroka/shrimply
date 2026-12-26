//! Shelf packing shared by scene import, composition and GPU texture atlases.
pub struct Atlas {
    pub size: [u32; 2],
    /// Inner texel rectangles [x, y, width, height], in input order.
    pub tiles: Vec<[u32; 4]>,
}

impl Atlas {
    pub fn pack(
        sizes: impl Iterator<Item = [u32; 2]> + Clone,
        gutter: u32,
        limit: u32,
    ) -> Result<Self, &'static str> {
        const ERROR: &str = "texture atlas exceeds available dimensions";
        let padding = gutter.checked_mul(2).ok_or(ERROR)?;
        let mut widest = 1;
        let mut area = 0u64;
        for [w, h] in sizes.clone() {
            let width = w.checked_add(padding).ok_or(ERROR)?;
            let height = h.checked_add(padding).ok_or(ERROR)?;
            if width > limit || height > limit {
                return Err(ERROR);
            }
            widest = widest.max(width);
            area = area
                .checked_add(u64::from(width) * u64::from(height))
                .ok_or(ERROR)?;
        }
        let target = widest.max((area as f64).sqrt().ceil() as u32).min(limit);
        for width in [target, limit] {
            let mut tiles = Vec::with_capacity(sizes.size_hint().0);
            let (mut x, mut y, mut row, mut used) = (0u32, 0u32, 0u32, 1u32);
            for [w, h] in sizes.clone() {
                if x > width - (w + padding) {
                    y = y.checked_add(row).ok_or(ERROR)?;
                    x = 0;
                    row = 0;
                }
                tiles.push([x + gutter, y.checked_add(gutter).ok_or(ERROR)?, w, h]);
                x += w + padding;
                row = row.max(h + padding);
                used = used.max(x);
            }
            let height = y.checked_add(row).ok_or(ERROR)?.max(1);
            if height <= limit {
                return Ok(Self {
                    size: [used, height],
                    tiles,
                });
            }
        }
        Err(ERROR)
    }

    pub fn pixels(&self) -> Result<usize, &'static str> {
        (self.size[0] as usize)
            .checked_mul(self.size[1] as usize)
            .ok_or("texture atlas size overflow")
    }

    pub fn region(&self, index: usize, [u, v, s, t]: [f32; 4]) -> [f32; 4] {
        let [x, y, w, h] = self.tiles[index];
        let [width, height] = self.size.map(|n| n as f32);
        [
            (x as f32 + u * w as f32) / width,
            (y as f32 + v * h as f32) / height,
            s * w as f32 / width,
            t * h as f32 / height,
        ]
    }
}
