mod artwork;
mod text;

pub use artwork::Artwork;
use ika::compositing::layers::{LayerPixels, validate_canvas};
use libsai::pixel::{PixelBounds, bgra14_premul_to_rgba8_premul, bgra14_premul_to_rgba8_straight};
use shrimply_asset::ReadSeek;
use shrimply_layered_image_common::color::apply_mask_alpha;
use shrimply_layered_image_common::pixels::{
    empty_pixels, pack_canvas_rgba_owned, solid_canvas_rgba, unpremultiply_rgba_in_place,
};
pub use shrimply_layered_image_common::{BlendMode, Group, Node};
use std::collections::HashMap;
use std::io::Read;
use std::sync::Arc;

pub type Document = shrimply_layered_image_common::Document<Content>;
pub type Layer = shrimply_layered_image_common::Layer<Content>;

pub enum Content {
    Raster(Raster),
    Vector(Arc<Artwork>),
}

enum Source {
    Layer {
        pixels: Option<libsai::TileGrid>,
        floating: Option<libsai::TileGrid>,
        mask: Option<Box<libsai::LayerMask>>,
    },
    Paper([u8; 4]),
}

pub struct Raster {
    canvas_w: u32,
    canvas_h: u32,
    source: Source,
}

impl Raster {
    pub fn decode(&self) -> Result<LayerPixels, String> {
        match &self.source {
            Source::Paper(color) => solid_canvas_rgba(self.canvas_w, self.canvas_h, *color),
            Source::Layer {
                pixels,
                floating,
                mask,
            } => {
                let base_grid = pixels.as_ref();
                let float_grid = floating.as_ref();
                let raw_bounds = match (base_grid, float_grid) {
                    (Some(b), Some(f)) => union_bounds(b.pixel_bounds(), f.pixel_bounds()),
                    (Some(b), None) => b.pixel_bounds(),
                    (None, Some(f)) => f.pixel_bounds(),
                    (None, None) => return Ok(empty_pixels()),
                };
                let bounds = clip_bounds(raw_bounds, self.canvas_w, self.canvas_h);
                if bounds.width == 0 || bounds.height == 0 {
                    return Ok(empty_pixels());
                }

                let mut rgba = match (base_grid, float_grid) {
                    (Some(grid), None) | (None, Some(grid)) => {
                        grid.render_region(bounds, bgra14_premul_to_rgba8_straight)
                            .data
                    }
                    (Some(b), Some(f)) => {
                        let mut base = b.render_region(bounds, bgra14_premul_to_rgba8_premul).data;
                        let top = f.render_region(bounds, bgra14_premul_to_rgba8_premul).data;
                        composite_premul_over(&mut base, &top);
                        unpremultiply_rgba_in_place(&mut base);
                        base
                    }
                    (None, None) => unreachable!(),
                };

                if let Some(mask) = mask {
                    apply_mask_alpha(&mut rgba, &mask_alpha(mask, bounds));
                }
                pack_canvas_rgba_owned(
                    self.canvas_w,
                    self.canvas_h,
                    bounds.x,
                    bounds.y,
                    bounds.width,
                    bounds.height,
                    rgba,
                )
            }
        }
    }
}

fn union_bounds(a: PixelBounds, b: PixelBounds) -> PixelBounds {
    if a.width == 0 || a.height == 0 {
        return b;
    }
    if b.width == 0 || b.height == 0 {
        return a;
    }
    let x0 = i64::from(a.x).min(i64::from(b.x));
    let y0 = i64::from(a.y).min(i64::from(b.y));
    let x1 = (i64::from(a.x) + i64::from(a.width)).max(i64::from(b.x) + i64::from(b.width));
    let y1 = (i64::from(a.y) + i64::from(a.height)).max(i64::from(b.y) + i64::from(b.height));
    PixelBounds {
        x: x0.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
        y: y0.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
        width: (x1 - x0).clamp(0, i64::from(u32::MAX)) as u32,
        height: (y1 - y0).clamp(0, i64::from(u32::MAX)) as u32,
    }
}

fn composite_premul_over(dst: &mut [u8], src: &[u8]) {
    for (d, s) in dst
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(src.as_chunks::<4>().0)
    {
        let sa = u16::from(s[3]);
        if sa == 0 {
            continue;
        }
        if sa == 255 {
            *d = *s;
            continue;
        }
        let inv = 255 - sa;
        for c in 0..4 {
            d[c] = (u16::from(s[c]) + (u16::from(d[c]) * inv + 127) / 255).min(255) as u8;
        }
    }
}

fn mask_alpha(mask: &libsai::LayerMask, bounds: PixelBounds) -> Vec<u8> {
    let mut alpha = mask.pixels.render_region(bounds).data;
    if let Some(floating) = &mask.floating
        && floating.tiles_x > 0
        && floating.tiles_y > 0
    {
        let top = floating.render_region(bounds);
        combine_mask_floater(&mut alpha, &top.data, mask.default_filled);
    }
    alpha
}

fn combine_mask_floater(base: &mut [u8], flt: &[u8], default_filled: bool) {
    if default_filled {
        // Algebraic dual of source-over for white-default masks where strokes erase toward 0.
        for (b, &f) in base.iter_mut().zip(flt.iter()) {
            *b = ((u16::from(*b) * u16::from(f) + 127) / 255) as u8;
        }
    } else {
        for (b, &f) in base.iter_mut().zip(flt.iter()) {
            *b = (u16::from(f) + (u16::from(*b) * (255 - u16::from(f)) + 127) / 255).min(255) as u8;
        }
    }
}

fn clip_bounds(b: PixelBounds, canvas_w: u32, canvas_h: u32) -> PixelBounds {
    shrimply_layered_image_common::pixels::canvas_region(
        [canvas_w, canvas_h],
        [i64::from(b.x), i64::from(b.y)],
        [b.width, b.height],
    )
    .map(|r| PixelBounds {
        x: r.origin[0] as i32,
        y: r.origin[1] as i32,
        width: r.size[0],
        height: r.size[1],
    })
    .unwrap_or_default()
}

fn scale_opacity(opacity: u8) -> u8 {
    ((u16::from(opacity.min(100)) * 255 + 50) / 100) as u8
}

fn tile_bytes<T>(tiles: &[Option<T>], heap_size: impl Fn(&T) -> usize) -> usize {
    std::mem::size_of_val(tiles) + tiles.iter().flatten().map(heap_size).sum::<usize>()
}

fn map_blend_mode(mode: libsai::BlendMode) -> Result<BlendMode, String> {
    use libsai::BlendMode as S;
    Ok(match mode {
        S::PassThrough => BlendMode::PassThrough,
        S::Normal => BlendMode::Normal,
        S::Multiply => BlendMode::Multiply,
        S::Screen => BlendMode::Screen,
        S::Overlay => BlendMode::Overlay,
        S::Shine | S::LinearDodge => BlendMode::Add,
        S::Darken => BlendMode::Darken,
        S::ColorBurn => BlendMode::ColorBurn,
        S::LinearBurn => BlendMode::LinearBurn,
        S::DarkerColor => BlendMode::DarkerColor,
        S::Lighten => BlendMode::Lighten,
        S::ColorDodge => BlendMode::ColorDodge,
        S::LighterColor => BlendMode::LighterColor,
        S::SoftLight => BlendMode::SoftLight,
        S::HardLight => BlendMode::HardLight,
        S::VividLight => BlendMode::VividLight,
        S::LinearLight => BlendMode::LinearLight,
        S::PinLight => BlendMode::PinLight,
        S::HardMix | S::IntenseLight => BlendMode::HardMix,
        S::Difference => BlendMode::Difference,
        S::Exclusion => BlendMode::Exclusion,
        S::Subtract => BlendMode::Subtract,
        S::Divide => BlendMode::Divide,
        S::Hue => BlendMode::Hue,
        S::Saturation => BlendMode::Saturation,
        S::Color => BlendMode::Color,
        S::Luminosity => BlendMode::Luminosity,
        other => return Err(format!("unsupported SAI blend mode {other:?}")),
    })
}

pub fn parse(bytes: &[u8]) -> Result<Document, String> {
    let doc = libsai::parse(bytes).map_err(|e| e.to_string())?;
    let width = doc.canvas.width;
    let height = doc.canvas.height;
    validate_canvas(width, height)?;

    let mut output = Document::new(width, height);
    let mut folder_id_map: HashMap<u32, u32> = HashMap::new();

    for layer in doc.layers {
        let parent = layer
            .parent_id
            .and_then(|pid| folder_id_map.get(&pid).copied());
        let opacity = scale_opacity(layer.opacity);
        let name = if layer.name.is_empty() {
            format!("Layer {}", layer.id)
        } else {
            layer.name
        };

        if layer.kind == libsai::LayerKind::Folder {
            if layer.mask.as_ref().is_some_and(|m| m.enabled) {
                return Err(format!(
                    "Unsupported SAI group mask on {:?}. Merge the masked group before importing.",
                    name
                ));
            }
            let group_id = output.push_group(Group {
                blend_mode: map_blend_mode(layer.blend_mode)?,
                clipped: layer.flags.clipping,
                name,
                parent,
                visible: layer.flags.visible,
                opacity,
            });
            folder_id_map.insert(layer.id, group_id);
            continue;
        }

        if matches!(
            layer.kind,
            libsai::LayerKind::PerspectiveRuler
                | libsai::LayerKind::PerspectiveGrid
                | libsai::LayerKind::SymmetryRuler
                | libsai::LayerKind::SelectionMask
                | libsai::LayerKind::LayerMask
        ) && layer.pixels.is_none()
            && layer.floating.is_none()
        {
            continue;
        }

        let structured = layer.linework.as_ref().is_some_and(|v| !v.is_empty())
            || layer
                .vector_data
                .as_ref()
                .is_some_and(|v| !v.objects.is_empty())
            || layer
                .text
                .as_ref()
                .is_some_and(|t| !t.plain_text.is_empty());
        let pixels = layer.pixels.filter(|grid| {
            grid.tiles.iter().flatten().any(|tile| {
                !structured
                    || match tile {
                        libsai::RgbaTile::Solid(px) => px[3] != 0,
                        libsai::RgbaTile::Pixels(data) => data.iter().any(|px| px[3] != 0),
                    }
            })
        });
        let floating = layer
            .floating
            .map(|f| f.pixels)
            .filter(|g| g.tiles_x > 0 && g.tiles_y > 0);
        let mask = layer.mask.filter(|m| m.enabled).map(Box::new);
        for grid in pixels.iter().chain(&floating) {
            output.retained_bytes += tile_bytes(&grid.tiles, |tile| match tile {
                libsai::RgbaTile::Pixels(data) => std::mem::size_of_val(&**data),
                libsai::RgbaTile::Solid(_) => 0,
            });
        }
        if let Some(mask) = &mask {
            for grid in std::iter::once(&mask.pixels).chain(&mask.floating) {
                output.retained_bytes += tile_bytes(&grid.tiles, |tile| match tile {
                    libsai::MaskTile::Pixels(data) => std::mem::size_of_val(&**data),
                    libsai::MaskTile::Solid(_) => 0,
                });
            }
        }
        // Prefer the saved raster when present. A floating selection is a separate overlay.
        let artwork = if pixels.is_none() {
            artwork::Drawing::from_layer(
                layer.linework,
                layer.vector_data,
                layer.text,
                [layer.origin_x, layer.origin_y],
            )
            .map_err(|e| format!("SAI layer {name:?}: {e}"))?
        } else {
            None
        };
        let raster = if let Some(drawing) = artwork {
            output.retained_bytes += drawing.retained_bytes();
            Content::Vector(Arc::new(Artwork {
                drawing,
                floating,
                mask,
            }))
        } else {
            Content::Raster(Raster {
                canvas_w: width,
                canvas_h: height,
                source: Source::Layer {
                    pixels,
                    floating,
                    mask,
                },
            })
        };
        let blend_mode = map_blend_mode(layer.blend_mode)?;
        output.push_layer(Layer {
            name,
            parent,
            raster,
            visible: layer.flags.visible,
            opacity,
            blend_mode,
            clipped: layer.flags.clipping,
        });
    }

    if doc.canvas.color_model == libsai::ColorModel::Rgb {
        let color = match doc.canvas.background_mode {
            0 => [255, 255, 255, 255],
            1 => [0, 0, 0, 255],
            _ => panko::Color::<u8>::from_rgb_u32(doc.canvas.background_color).to_array(),
        };
        output.push_layer(Layer {
            name: "Paper".into(),
            parent: None,
            raster: Content::Raster(Raster {
                canvas_w: width,
                canvas_h: height,
                source: Source::Paper(color),
            }),
            visible: true,
            opacity: u8::MAX,
            blend_mode: BlendMode::Normal,
            clipped: false,
        });
    }

    Ok(output)
}

pub fn parse_reader(mut reader: Box<dyn ReadSeek>) -> Result<Document, String> {
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|e| format!("could not read SAI file: {e}"))?;
    parse(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ika::compositing::layers::LayerLayout;

    fn write_tlv(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
        out.extend_from_slice(tag);
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(payload);
    }

    fn encode_solid_rgba_chunk(tile_x: i32, bgra14: [u16; 4]) -> Vec<u8> {
        let mut row = Vec::new();
        row.push(0xff);
        row.push(0x50 | (tile_x & 0x0f) as u8);
        for c in bgra14 {
            row.extend_from_slice(&c.to_le_bytes());
        }
        row.push(0xff);
        row.push(0xf0 | ((tile_x + 1) & 0x0f) as u8);

        let mut chunk = Vec::new();
        chunk.extend_from_slice(&0x00776172u32.to_le_bytes()); // Raw codec
        chunk.extend_from_slice(&(row.len() as u32).to_le_bytes()); // row 0 size
        chunk.extend_from_slice(&row);
        chunk
    }

    fn encode_solid_mask_chunk(tile_x: i32, val14: u16) -> Vec<u8> {
        let mut row = Vec::new();
        row.push(0xff);
        row.push(0x50 | (tile_x & 0x0f) as u8);
        row.extend_from_slice(&val14.to_le_bytes());
        row.push(0xff);
        row.push(0xf0 | ((tile_x + 1) & 0x0f) as u8);

        let mut chunk = Vec::new();
        chunk.extend_from_slice(&0x00776172u32.to_le_bytes());
        chunk.extend_from_slice(&(row.len() as u32).to_le_bytes());
        chunk.extend_from_slice(&row);
        chunk
    }

    fn build_layr_chunk(
        id: u32,
        kind: &[u8; 4],
        tile_rect: [i32; 4],
        blend: &[u8; 4],
        opacity: u32,
        depth: u8,
        visible: bool,
        clipping: bool,
        name: &str,
        extra_tlvs: &[(&[u8; 4], Vec<u8>)],
    ) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"layr");
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // link_group_id
        out.extend_from_slice(&0u32.to_le_bytes()); // name_number
        out.extend_from_slice(kind);
        out.extend_from_slice(&0i32.to_le_bytes()); // origin_x
        out.extend_from_slice(&0i32.to_le_bytes()); // origin_y
        for v in tile_rect {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(blend);
        out.extend_from_slice(&opacity.to_le_bytes());
        out.push(depth);
        out.push(0); // lock_flags
        out.push(if visible { 0x01 } else { 0x00 }); // misc_flags
        out.push(if clipping { 0x01 } else { 0x00 }); // state_flags

        let mut name_payload = Vec::new();
        let units: Vec<u16> = name.encode_utf16().collect();
        name_payload.extend_from_slice(&(units.len() as u16).to_le_bytes());
        for u in units {
            name_payload.extend_from_slice(&u.to_le_bytes());
        }
        write_tlv(&mut out, b"name", &name_payload);
        for (tag, payload) in extra_tlvs {
            write_tlv(&mut out, tag, payload);
        }
        out.extend_from_slice(&[0u8; 4]); // TLV terminator
        out
    }

    fn build_sai2(
        width: u32,
        height: u32,
        color_model: u8,
        bg_mode: u8,
        bg_color: u32,
        chunks: &[([u8; 4], u32, Vec<u8>)],
    ) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"SAI-CANVAS-TYPE0");
        out.push(0); // subtype
        out.push((bg_mode << 4) | (color_model & 7));
        out.push(0); // size_unit
        out.push(0); // res_unit
        out.extend_from_slice(&width.to_le_bytes());
        out.extend_from_slice(&height.to_le_bytes());
        out.extend_from_slice(&(72u32 << 16).to_le_bytes());
        out.extend_from_slice(&(chunks.len() as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // active_layer_id
        out.extend_from_slice(&0u32.to_le_bytes()); // active_pers_ruler_id
        out.extend_from_slice(&0u32.to_le_bytes()); // selection_source_layer_id
        out.extend_from_slice(&0u32.to_le_bytes()); // active_pers_grid_id
        out.extend_from_slice(&0u32.to_le_bytes()); // active_symm_ruler_id
        out.extend_from_slice(&bg_color.to_le_bytes());
        out.extend_from_slice(b"norm");
        assert_eq!(out.len(), 0x40);

        let data_start = 0x40 + chunks.len() * 16;
        let mut offset = data_start as u64;
        for (tag, obj_id, payload) in chunks {
            out.extend_from_slice(tag);
            out.extend_from_slice(&obj_id.to_le_bytes());
            out.extend_from_slice(&offset.to_le_bytes());
            offset += payload.len() as u64;
        }
        for (_, _, payload) in chunks {
            out.extend_from_slice(payload);
        }
        out
    }

    #[test]
    fn scale_opacity_and_bounds_helpers() {
        assert_eq!(scale_opacity(0), 0);
        assert_eq!(scale_opacity(50), 128);
        assert_eq!(scale_opacity(100), 255);
        assert_eq!(scale_opacity(150), 255);

        assert_eq!(
            clip_bounds(
                PixelBounds {
                    x: -10,
                    y: 5,
                    width: 30,
                    height: 40
                },
                16,
                20
            ),
            PixelBounds {
                x: 0,
                y: 5,
                width: 16,
                height: 15
            }
        );
        assert_eq!(
            clip_bounds(
                PixelBounds {
                    x: 50,
                    y: 50,
                    width: 10,
                    height: 10
                },
                16,
                20
            ),
            PixelBounds::default()
        );
        assert_eq!(
            union_bounds(
                PixelBounds {
                    x: 0,
                    y: 0,
                    width: 32,
                    height: 32
                },
                PixelBounds {
                    x: 32,
                    y: 0,
                    width: 32,
                    height: 32
                },
            ),
            PixelBounds {
                x: 0,
                y: 0,
                width: 64,
                height: 32
            }
        );
    }

    #[test]
    fn maps_standard_and_rejects_sai_only_blend_modes() {
        use libsai::BlendMode as S;
        assert_eq!(map_blend_mode(S::Normal).unwrap(), BlendMode::Normal);
        assert_eq!(map_blend_mode(S::Shine).unwrap(), BlendMode::Add);
        assert_eq!(map_blend_mode(S::LinearDodge).unwrap(), BlendMode::Add);
        assert_eq!(map_blend_mode(S::IntenseLight).unwrap(), BlendMode::HardMix);
        assert_eq!(
            map_blend_mode(S::PassThrough).unwrap(),
            BlendMode::PassThrough
        );

        for unsupported in [
            S::Shade,
            S::ShadeShine,
            S::SaiBurn,
            S::SaiDodge,
            S::SaiBurnDodge,
            S::ColorDifference,
        ] {
            assert!(
                map_blend_mode(unsupported).is_err(),
                "expected {unsupported:?} to return error"
            );
        }
    }

    #[test]
    fn decodes_sai2_folder_floating_pixels_mask_floater_and_custom_paper() {
        // Folder (id=1) containing Paint Layer (id=2) with:
        // - base tile at (tx=0, ty=0): opaque blue BGRA14 [0x4000, 0, 0, 0x4000]
        // - floating tile (id=10) at (tx=1, ty=0): opaque red BGRA14 [0, 0, 0x4000, 0x4000]
        // - enabled layer mask (id=20, default_filled=true) with no base tiles (all 255)
        //   and mask floater (id=21) at (tx=0, ty=0) with 50% coverage (0x2000 -> ~128)
        // - RGB canvas with custom background_mode=2 and background_color=0x00123456 -> [0x12, 0x34, 0x56, 255]
        let folder = build_layr_chunk(
            1,
            b"fold",
            [0, 0, 0, 0],
            b"pass",
            80,
            0,
            true,
            false,
            "Folder",
            &[],
        );

        let mut lflo = Vec::new();
        lflo.extend_from_slice(&10u32.to_le_bytes()); // floater id
        for v in [1i32, 0, 1, 1] {
            lflo.extend_from_slice(&v.to_le_bytes());
        }

        let mut lmsk = Vec::new();
        lmsk.extend_from_slice(&20u32.to_le_bytes()); // mask id
        for v in [0i32, 0, 0, 0] {
            lmsk.extend_from_slice(&v.to_le_bytes());
        }
        lmsk.extend_from_slice(&[1, 1, 1, 0]); // default_filled=1, enabled=1, linked=1

        let mut mflo = Vec::new();
        mflo.extend_from_slice(&21u32.to_le_bytes()); // mask floater id
        for v in [0i32, 0, 1, 1] {
            mflo.extend_from_slice(&v.to_le_bytes());
        }

        let paint = build_layr_chunk(
            2,
            b"norm",
            [0, 0, 1, 1],
            b"mult",
            50,
            1,
            true,
            true,
            "Ink",
            &[(b"lflo", lflo), (b"lmsk", lmsk), (b"mflo", mflo)],
        );

        let base_lpix = encode_solid_rgba_chunk(0, [0x4000, 0, 0, 0x4000]); // opaque blue
        let float_fpix = encode_solid_rgba_chunk(1, [0, 0, 0x4000, 0x4000]); // opaque red
        let mask_fpix = encode_solid_mask_chunk(0, 0x2000); // 50% coverage on tile (0,0)

        let bytes = build_sai2(
            64,
            32,
            1, // ColorModel::Rgb
            2, // custom background color
            0x0012_3456,
            &[
                (*b"layr", 1, folder),
                (*b"layr", 2, paint),
                (*b"lpix", 2, base_lpix),
                (*b"fpix", 10, float_fpix),
                (*b"fpix", 21, mask_fpix),
            ],
        );

        let doc = parse(&bytes).expect("parse synthetic SAI2");
        assert_eq!((doc.width, doc.height), (64, 32));
        assert_eq!(doc.groups.len(), 1);
        assert_eq!(doc.groups[0].name, "Folder");
        assert_eq!(doc.groups[0].opacity, scale_opacity(80));
        assert_eq!(doc.layers.len(), 2); // Ink + Paper
        assert_eq!(
            doc.nodes,
            vec![Node::Group(0), Node::Layer(0), Node::Layer(1)]
        );

        let ink = &doc.layers[0];
        assert_eq!(ink.name, "Ink");
        assert_eq!(ink.parent, Some(0));
        assert_eq!(ink.blend_mode, BlendMode::Multiply);
        assert_eq!(ink.opacity, 128);
        assert!(ink.clipped);

        let Content::Raster(raster) = &ink.raster else {
            panic!("expected raster")
        };
        let px = raster.decode().unwrap();
        let LayerLayout::Rgba { region, .. } = px.layout else {
            panic!("expected Rgba layout");
        };
        assert_eq!(region.origin, [0, 0]);
        assert_eq!(region.size, [64, 32]);
        // Pixel (0, 0) from base tile (blue) masked by mflo (0x2000 -> 128)
        assert_eq!(&px.bytes[0..4], &[0, 0, 255, 128]);
        // Pixel (32, 0) from floating tile (red), outside mflo -> default_filled=255
        let off = 32 * 4;
        assert_eq!(&px.bytes[off..off + 4], &[255, 0, 0, 255]);

        // Paper background layer with custom color 0x00123456 -> [0x12, 0x34, 0x56, 255]
        let paper = &doc.layers[1];
        assert_eq!(paper.name, "Paper");
        let Content::Raster(raster) = &paper.raster else {
            panic!("expected raster")
        };
        let paper_px = raster.decode().unwrap();
        assert_eq!(&paper_px.bytes[0..4], &[0x12, 0x34, 0x56, 255]);
    }
}
