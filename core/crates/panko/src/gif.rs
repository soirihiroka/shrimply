use rayon::prelude::*;

use super::Color;

pub const GIF_ALPHA_THRESHOLD: u8 = 128;
const GIF_PALETTE_SIZE: usize = 256;
const GIF_HISTOGRAM_BITS: usize = 5;
const GIF_HISTOGRAM_LEVELS: usize = 1 << GIF_HISTOGRAM_BITS;
const GIF_HISTOGRAM_SIZE: usize =
    GIF_HISTOGRAM_LEVELS * GIF_HISTOGRAM_LEVELS * GIF_HISTOGRAM_LEVELS;
const GIF_ERROR_DIVISOR: i32 = 16;

pub struct GifQuantization {
    pub indices: Vec<u8>,
    pub palette: [u32; GIF_PALETTE_SIZE],
}

#[derive(Clone, Copy, Default)]
struct HistogramEntry {
    color: [u8; 3],
    count: u64,
}

struct PaletteBox(Vec<HistogramEntry>);

impl PaletteBox {
    fn range(&self, channel: usize) -> u8 {
        let (mut min, mut max) = (u8::MAX, 0);
        for entry in &self.0 {
            let v = entry.color[channel];
            min = min.min(v);
            max = max.max(v);
        }
        max.saturating_sub(min)
    }

    fn total_count(&self) -> u64 {
        self.0.iter().map(|entry| entry.count).sum()
    }

    fn score(&self) -> u64 {
        let range = (0..3).map(|c| self.range(c)).max().unwrap_or(0);
        u64::from(range) * self.total_count()
    }

    fn split(mut self) -> Option<(Self, Self)> {
        if self.0.len() < 2 {
            return None;
        }
        let channel = (0..3).max_by_key(|&c| self.range(c)).unwrap();
        self.0.sort_unstable_by_key(|entry| entry.color[channel]);
        let halfway = self.total_count() / 2;
        let mut accumulated = 0;
        let split = self
            .0
            .iter()
            .enumerate()
            .find_map(|(index, entry)| {
                accumulated += entry.count;
                (accumulated >= halfway && index + 1 < self.0.len()).then_some(index + 1)
            })
            .unwrap_or(self.0.len() / 2);
        let other = self.0.split_off(split);
        Some((self, Self(other)))
    }

    fn average(&self) -> Color<u8> {
        let count = self.total_count();
        let rgb = std::array::from_fn(|channel| {
            (self
                .0
                .iter()
                .map(|entry| u64::from(entry.color[channel]) * entry.count)
                .sum::<u64>()
                / count) as u8
        });
        Color::<u8>::from(rgb)
    }
}

pub fn quantize_gif_rgba(
    rgba: &[u8],
    width: usize,
    height: usize,
    palette_size: u16,
) -> GifQuantization {
    assert_eq!(rgba.len(), width * height * 4, "GIF RGBA buffer size");
    assert!((2..=GIF_PALETTE_SIZE).contains(&usize::from(palette_size)));
    let mut histogram = vec![HistogramEntry::default(); GIF_HISTOGRAM_SIZE];
    for pixel in rgba.as_chunks::<4>().0 {
        if pixel[3] < GIF_ALPHA_THRESHOLD {
            continue;
        }
        let rgb = [pixel[0], pixel[1], pixel[2]];
        let entry = &mut histogram[histogram_index(rgb)];
        entry.color = rgb;
        entry.count += 1;
    }
    let entries: Vec<_> = histogram.into_iter().filter(|e| e.count > 0).collect();
    let mut boxes = if entries.is_empty() {
        Vec::new()
    } else {
        vec![PaletteBox(entries)]
    };
    while boxes.len() < usize::from(palette_size) - 1 {
        let Some(index) = boxes
            .iter()
            .enumerate()
            .filter(|(_, color_box)| color_box.0.len() > 1)
            .max_by_key(|(_, color_box)| color_box.score())
            .map(|(index, _)| index)
        else {
            break;
        };
        let Some((first, second)) = boxes.swap_remove(index).split() else {
            break;
        };
        boxes.push(first);
        boxes.push(second);
    }
    let mut colors: Vec<_> = boxes.iter().map(PaletteBox::average).collect();
    colors.sort_unstable_by_key(|color| (color.r, color.g, color.b));

    let mut palette = [u32::from_be_bytes([u8::MAX, 0, 0, 0]); GIF_PALETTE_SIZE];
    palette[0] = 0;
    for (entry, color) in palette.iter_mut().skip(1).zip(&colors) {
        *entry = u32::from_be_bytes([u8::MAX, color.r, color.g, color.b]);
    }

    let mut lookup = vec![0_u8; GIF_HISTOGRAM_SIZE];
    lookup
        .par_iter_mut()
        .enumerate()
        .for_each(|(index, slot)| {
            let sample = histogram_color(index);
            *slot = colors
                .iter()
                .enumerate()
                .min_by_key(|(_, color)| color_distance(sample, **color))
                .map_or(0, |(i, _)| (i + 1) as u8);
        });

    let mut indices = vec![0; width * height];
    let mut current_errors = vec![[0_i32; 3]; width + 2];
    let mut next_errors = vec![[0_i32; 3]; width + 2];
    for (row, output) in rgba
        .chunks_exact(width * 4)
        .zip(indices.chunks_exact_mut(width))
    {
        for (x, (pixel, output)) in row.as_chunks::<4>().0.iter().zip(output).enumerate() {
            if pixel[3] < GIF_ALPHA_THRESHOLD {
                current_errors[x + 1] = [0; 3];
                continue;
            }
            let adjusted = std::array::from_fn(|c| {
                (i32::from(pixel[c]) + current_errors[x + 1][c] / GIF_ERROR_DIVISOR)
                    .clamp(0, i32::from(u8::MAX)) as u8
            });
            let palette_index = lookup[histogram_index(adjusted)];
            *output = palette_index;
            let selected = colors[usize::from(palette_index) - 1].to_rgb_array();
            for channel in 0..3 {
                let error = i32::from(adjusted[channel]) - i32::from(selected[channel]);
                current_errors[x + 2][channel] += error * 7;
                next_errors[x][channel] += error * 3;
                next_errors[x + 1][channel] += error * 5;
                next_errors[x + 2][channel] += error;
            }
        }
        std::mem::swap(&mut current_errors, &mut next_errors);
        next_errors.fill([0; 3]);
    }
    GifQuantization { indices, palette }
}

fn histogram_index([red, green, blue]: [u8; 3]) -> usize {
    let shift = 8 - GIF_HISTOGRAM_BITS;
    (usize::from(red) >> shift) << (GIF_HISTOGRAM_BITS * 2)
        | (usize::from(green) >> shift) << GIF_HISTOGRAM_BITS
        | (usize::from(blue) >> shift)
}

fn histogram_color(index: usize) -> Color<u8> {
    let mask = GIF_HISTOGRAM_LEVELS - 1;
    let expand = |value: usize| (value * usize::from(u8::MAX) / mask) as u8;
    Color::<u8>::from_rgb(
        expand((index >> (GIF_HISTOGRAM_BITS * 2)) & mask),
        expand((index >> GIF_HISTOGRAM_BITS) & mask),
        expand(index & mask),
    )
}

fn color_distance(first: Color<u8>, second: Color<u8>) -> u32 {
    let red = i32::from(first.r) - i32::from(second.r);
    let green = i32::from(first.g) - i32::from(second.g);
    let blue = i32::from(first.b) - i32::from(second.b);
    (red * red * 2 + green * green * 4 + blue * blue) as u32
}
