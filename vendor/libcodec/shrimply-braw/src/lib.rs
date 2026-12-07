// SPDX-License-Identifier: LGPL-3.0-or-later

//! WebGPU compute decoder for Blackmagic RAW (`.braw`) frames.
//!
//! Frame header parsing runs on the CPU; tile Huffman entropy decoding,
//! dequantization, inverse DCT, edge deblocking, luma-guided chroma upsampling,
//! 12-bit linearization, highlight recovery, color transforms, tone curves,
//! and optional 3D LUTs execute on a WebGPU compute queue.

pub mod color;
pub mod container;
mod entropy;
pub mod lut;
pub mod packet;

pub use color::{
    CameraModel, DecodeScale, DevelopOptions, Gamut, TransferCurve, apply_transfer_curve,
    kelvin_tint_relative_gains,
};
pub use container::{
    ClipIndex, ClipMetadata, FrameLocation, FrameMetadata, ToneCurveMetadata, is_braw_fourcc,
    split_frame_packet,
};
pub use lut::CubeLut;
pub use packet::{CodingMode, FrameHeader};

#[cfg(feature = "wgpu")]
use color::{CURVE_LUT_LEN, CurveCacheKey, GpuParams, build_curve_lut, build_gpu_params};
#[cfg(feature = "wgpu")]
use entropy::{
    DecodeUniforms, FRAME_TABLES_LEN, TileDesc, build_gpu_vlc_tables, prepare_tile_dispatch,
};
#[cfg(feature = "wgpu")]
use std::hash::{DefaultHasher, Hash, Hasher};

/// WebGPU compute Blackmagic RAW frame decoder.
#[cfg(feature = "wgpu")]
pub struct Decoder {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipelines: Option<Pipelines>,
    tiles: Vec<TileDesc>,
    gpu: Option<GpuState>,
}

#[cfg(feature = "wgpu")]
struct Pipelines {
    decode_tiles_single: wgpu::ComputePipeline,
    decode_tiles_multi: wgpu::ComputePipeline,
    idct_luma: wgpu::ComputePipeline,
    idct_chroma: wgpu::ComputePipeline,
    idct_luma_12k: wgpu::ComputePipeline,
    idct_chroma_12k: wgpu::ComputePipeline,
    deblock_v: wgpu::ComputePipeline,
    deblock_h: wgpu::ComputePipeline,
    develop_rgba8: wgpu::ComputePipeline,
    #[cfg(not(target_arch = "wasm32"))]
    develop_rgba8_buf: wgpu::ComputePipeline,
    #[cfg(not(target_arch = "wasm32"))]
    develop_rgb48: wgpu::ComputePipeline,
    vlc_tables: wgpu::Buffer,
}

#[cfg(feature = "wgpu")]
#[derive(Clone, Copy, Eq, PartialEq)]
struct LutCacheKey {
    size: u32,
    is_3d: bool,
    len: usize,
    hash: u64,
}

#[cfg(feature = "wgpu")]
impl LutCacheKey {
    fn from_lut(lut: &CubeLut) -> Self {
        let mut hasher = DefaultHasher::new();
        for &[r, g, b] in &lut.table {
            [r.to_bits(), g.to_bits(), b.to_bits()].hash(&mut hasher);
        }
        Self {
            size: lut.size,
            is_3d: lut.is_3d,
            len: lut.table.len(),
            hash: hasher.finish(),
        }
    }
}

#[cfg(feature = "wgpu")]
struct GpuState {
    decode_uniforms: wgpu::Buffer,
    raw_payload: wgpu::Buffer,
    tile_descs: wgpu::Buffer,
    frame_tables: wgpu::Buffer,
    params: wgpu::Buffer,
    luma_coeffs: wgpu::Buffer,
    c1_coeffs: wgpu::Buffer,
    c2_coeffs: wgpu::Buffer,
    deblock_flags: wgpu::Buffer,
    y_plane: wgpu::Buffer,
    c1_plane: wgpu::Buffer,
    c2_plane: wgpu::Buffer,
    curve_lut: wgpu::Buffer,
    lut_3d: wgpu::Buffer,
    curve_key: Option<CurveCacheKey>,
    lut_key: Option<LutCacheKey>,

    bg_decode_single: wgpu::BindGroup,
    bg_decode_multi: wgpu::BindGroup,
    bg_idct_luma: wgpu::BindGroup,
    bg_idct_chroma: wgpu::BindGroup,
    bg_idct_luma_12k: wgpu::BindGroup,
    bg_idct_chroma_12k: wgpu::BindGroup,
    bg_deblock_v: wgpu::BindGroup,
    bg_deblock_h: wgpu::BindGroup,

    #[cfg(not(target_arch = "wasm32"))]
    readback_out: Option<wgpu::Buffer>,
    #[cfg(not(target_arch = "wasm32"))]
    readback_staging: Option<wgpu::Buffer>,
    #[cfg(not(target_arch = "wasm32"))]
    bg_develop_rgba8_buf: Option<wgpu::BindGroup>,
    #[cfg(not(target_arch = "wasm32"))]
    bg_develop_rgb48: Option<wgpu::BindGroup>,
}

#[cfg(feature = "wgpu")]
#[derive(Clone, Copy)]
enum OutputKind {
    Texture,
    #[cfg(not(target_arch = "wasm32"))]
    Rgba8Readback,
    #[cfg(not(target_arch = "wasm32"))]
    Rgb48Readback,
}

#[cfg(feature = "wgpu")]
struct ParsedPacket<'a> {
    frame_meta: FrameMetadata,
    payload: &'a [u8],
    header: FrameHeader,
    crop_origin: [u32; 2],
    out_size: [u32; 2],
}

#[cfg(feature = "wgpu")]
impl Decoder {
    /// Use an existing WebGPU device and queue so decoded textures stay on the GPU.
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        Self {
            device,
            queue,
            pipelines: None,
            tiles: Vec::new(),
            gpu: None,
        }
    }

    /// Decode a demuxed `.braw` frame packet into an `Rgba8Unorm` WebGPU texture view.
    pub fn decode(
        &mut self,
        packet: &[u8],
        options: &DevelopOptions,
    ) -> Result<wgpu::TextureView, &'static str> {
        let parsed = self.parse_packet(packet, options, OutputKind::Texture)?;
        let [out_w, out_h] = parsed.out_size;

        let view = self
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("Decoded BRAW"),
                size: wgpu::Extent3d {
                    width: out_w,
                    height: out_h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
                texture_binding_view_dimension: None,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default());

        self.dispatch(&parsed, options, DevelopTarget::Rgba8Texture(&view))?;
        Ok(view)
    }

    /// Decode a demuxed `.braw` frame packet on WebGPU into a caller-owned `RGBA8` buffer
    /// (reusing existing capacity to avoid page-fault overhead) with `extra_tail_padding`
    /// zero bytes appended for FFmpeg safety.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn decode_rgba8_into(
        &mut self,
        packet: &[u8],
        options: &DevelopOptions,
        extra_tail_padding: usize,
        out: &mut Vec<u8>,
    ) -> Result<(u32, u32), &'static str> {
        self.decode_readback_into(
            packet,
            options,
            OutputKind::Rgba8Readback,
            extra_tail_padding,
            out,
        )
    }

    /// Decode a demuxed `.braw` frame packet on WebGPU into a caller-owned `RGB48LE` buffer
    /// (reusing existing capacity to avoid page-fault overhead) with `extra_tail_padding`
    /// zero bytes appended for FFmpeg safety.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn decode_rgb48_into(
        &mut self,
        packet: &[u8],
        options: &DevelopOptions,
        extra_tail_padding: usize,
        out: &mut Vec<u8>,
    ) -> Result<(u32, u32), &'static str> {
        self.decode_readback_into(
            packet,
            options,
            OutputKind::Rgb48Readback,
            extra_tail_padding,
            out,
        )
    }

    /// Decode a demuxed `.braw` frame packet on WebGPU and read back native
    /// 16-bit interleaved `RGB48LE` bytes.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn decode_rgb48_bytes(
        &mut self,
        packet: &[u8],
        options: &DevelopOptions,
    ) -> Result<(u32, u32, Vec<u8>), &'static str> {
        let mut out = Vec::new();
        let (w, h) = self.decode_rgb48_into(packet, options, 0, &mut out)?;
        Ok((w, h, out))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn decode_readback_into(
        &mut self,
        packet: &[u8],
        options: &DevelopOptions,
        kind: OutputKind,
        extra_tail_padding: usize,
        out: &mut Vec<u8>,
    ) -> Result<(u32, u32), &'static str> {
        let parsed = self.parse_packet(packet, options, kind)?;
        let [out_w, out_h] = parsed.out_size;
        let (byte_len, target) = match kind {
            OutputKind::Rgba8Readback => {
                let bytes = u64::from(out_w) * u64::from(out_h) * 4;
                (bytes, DevelopTarget::Rgba8Readback(bytes))
            }
            OutputKind::Rgb48Readback => {
                let bytes = u64::from(out_w) * u64::from(out_h) * 6;
                (bytes, DevelopTarget::Rgb48Readback(bytes))
            }
            OutputKind::Texture => unreachable!(),
        };
        self.dispatch(&parsed, options, target)?;
        self.readback_into(byte_len, extra_tail_padding, out)?;
        Ok((out_w, out_h))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn readback_into(
        &self,
        byte_len: u64,
        extra_tail_padding: usize,
        out: &mut Vec<u8>,
    ) -> Result<(), &'static str> {
        let staging = self
            .gpu
            .as_ref()
            .and_then(|g| g.readback_staging.as_ref())
            .ok_or("Missing BRAW readback staging buffer")?;
        let slice = staging.slice(..byte_len);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        rx.recv()
            .map_err(|_| "BRAW GPU readback channel dropped")?
            .map_err(|_| "BRAW GPU readback failed")?;
        let mapped = slice
            .get_mapped_range()
            .map_err(|_| "BRAW GPU map range failed")?;
        let data_len = mapped.len();
        let total = data_len + extra_tail_padding;
        if out.len() != total {
            out.resize(total, 0);
        }
        let workers = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .min(4);
        if workers > 1 && data_len >= 4 * 1024 * 1024 {
            let chunk = data_len.div_ceil(workers);
            std::thread::scope(|s| {
                for (dst, src) in out[..data_len].chunks_mut(chunk).zip(mapped.chunks(chunk)) {
                    s.spawn(move || dst.copy_from_slice(src));
                }
            });
        } else {
            out[..data_len].copy_from_slice(&mapped);
        }
        if extra_tail_padding > 0 {
            out[data_len..total].fill(0);
        }
        drop(mapped);
        staging.unmap();
        Ok(())
    }

    fn parse_packet<'a>(
        &self,
        packet: &'a [u8],
        options: &DevelopOptions,
        kind: OutputKind,
    ) -> Result<ParsedPacket<'a>, &'static str> {
        let (frame_meta, payload) = split_frame_packet(packet)?;
        let header = FrameHeader::parse(payload)?;
        let (crop_origin, [out_w, out_h]) = options.resolve_viewport(header.width, header.height);
        #[cfg(not(target_arch = "wasm32"))]
        let out_w = if matches!(kind, OutputKind::Rgb48Readback) {
            let aligned = out_w & !1;
            if aligned < 2 {
                return Err("BRAW RGB48 output width must be at least 2 pixels");
            }
            aligned
        } else {
            out_w
        };
        self.check_limits(&header, payload.len(), out_w, out_h, kind)?;
        Ok(ParsedPacket {
            frame_meta,
            payload,
            header,
            crop_origin,
            out_size: [out_w, out_h],
        })
    }

    fn storage_limit(&self) -> u64 {
        let limits = self.device.limits();
        limits
            .max_buffer_size
            .min(limits.max_storage_buffer_binding_size)
    }

    fn check_limits(
        &self,
        header: &FrameHeader,
        payload_len: usize,
        out_w: u32,
        out_h: u32,
        kind: OutputKind,
    ) -> Result<(), &'static str> {
        let limits = self.device.limits();
        let storage_limit = self.storage_limit();
        if matches!(kind, OutputKind::Texture)
            && (out_w > limits.max_texture_dimension_2d || out_h > limits.max_texture_dimension_2d)
        {
            return Err("BRAW frame exceeds WebGPU texture limits");
        }
        let mb_count = header.mb_cols() as u64 * header.mb_rows() as u64;
        let y_bytes = u64::from(header.width) * u64::from(header.height) * 2;
        let luma_coeff_bytes = mb_count * 2 * header.mode.luma_block_len() as u64 * 2;
        let out_bytes = match kind {
            OutputKind::Texture => 0,
            #[cfg(not(target_arch = "wasm32"))]
            OutputKind::Rgba8Readback => u64::from(out_w) * u64::from(out_h) * 4,
            #[cfg(not(target_arch = "wasm32"))]
            OutputKind::Rgb48Readback => u64::from(out_w) * u64::from(out_h) * 6,
        };
        if y_bytes
            .max(luma_coeff_bytes)
            .max(out_bytes)
            .max(payload_len.next_multiple_of(4) as u64)
            > storage_limit
        {
            return Err("BRAW frame exceeds WebGPU storage buffer limits");
        }
        Ok(())
    }

    fn dispatch(
        &mut self,
        parsed: &ParsedPacket<'_>,
        options: &DevelopOptions,
        target: DevelopTarget<'_>,
    ) -> Result<(), &'static str> {
        let payload = parsed.payload;
        let header = &parsed.header;
        let crop_origin = parsed.crop_origin;
        let out_size = parsed.out_size;
        let frame_meta = parsed.frame_meta;
        let storage_limit = self.storage_limit();
        let pipelines = self.pipelines.get_or_insert_with(|| {
            let entropy_shader = self
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("BRAW Entropy"),
                    source: wgpu::ShaderSource::Wgsl(include_str!("entropy.wgsl").into()),
                });
            let main_shader = self
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("BRAW"),
                    source: wgpu::ShaderSource::Wgsl(include_str!("braw.wgsl").into()),
                });
            let make = |module: &wgpu::ShaderModule, entry| {
                self.device
                    .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                        label: Some(entry),
                        layout: None,
                        module,
                        entry_point: Some(entry),
                        compilation_options: Default::default(),
                        cache: None,
                    })
            };
            let vlc_data = build_gpu_vlc_tables();
            let vlc_bytes = bytemuck::cast_slice(&vlc_data);
            let vlc_tables = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("BRAW VLC tables"),
                size: vlc_bytes.len() as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.queue.write_buffer(&vlc_tables, 0, vlc_bytes);

            Pipelines {
                decode_tiles_single: make(&entropy_shader, "decode_tiles_single"),
                decode_tiles_multi: make(&entropy_shader, "decode_tiles_multi"),
                idct_luma: make(&main_shader, "idct_luma"),
                idct_chroma: make(&main_shader, "idct_chroma"),
                idct_luma_12k: make(&main_shader, "idct_luma_12k"),
                idct_chroma_12k: make(&main_shader, "idct_chroma_12k"),
                deblock_v: make(&main_shader, "deblock_v"),
                deblock_h: make(&main_shader, "deblock_h"),
                develop_rgba8: make(&main_shader, "develop_rgba8"),
                #[cfg(not(target_arch = "wasm32"))]
                develop_rgba8_buf: make(&main_shader, "develop_rgba8_buf"),
                #[cfg(not(target_arch = "wasm32"))]
                develop_rgb48: make(&main_shader, "develop_rgb48"),
                vlc_tables,
            }
        });

        let active_streams = match options.scale {
            DecodeScale::Full => header.num_streams as u32,
            DecodeScale::Half => (header.num_streams as u32).min(2),
            DecodeScale::Quarter => 1,
        };
        let (decode_uniforms, frame_tables_data) =
            prepare_tile_dispatch(header, active_streams, &mut self.tiles);
        let tile_count = self.tiles.len() as u32;
        let mb_cols = header.mb_cols() as u32;
        let mb_rows = header.mb_rows() as u32;
        let mb_count = u64::from(mb_cols) * u64::from(mb_rows);

        let payload_bytes = payload.len().next_multiple_of(4).max(4) as u64;
        let payload_alloc = ((payload_bytes * 5) / 4)
            .next_multiple_of(4)
            .min(storage_limit & !3)
            .max(payload_bytes);
        let tiles_bytes = (self.tiles.len() * std::mem::size_of::<TileDesc>()).max(48) as u64;
        let luma_coeff_bytes = (mb_count * 2 * header.mode.luma_block_len() as u64 * 2).max(4);
        let chroma_coeff_bytes = (mb_count * header.mode.chroma_block_len() as u64 * 2).max(4);
        let flags_bytes = (mb_count * 4).max(4);
        let y_bytes = u64::from(header.width) * u64::from(header.height) * 2;
        let c_bytes = (u64::from(header.width / 2) * u64::from(header.height / 2) * 2).max(4);
        let lut3d_bytes = options
            .lut
            .as_ref()
            .map_or(16_u64, |lut| (lut.table.len() * 16).max(16) as u64);

        let need_rebuild = self.gpu.as_ref().is_none_or(|g| {
            g.tile_descs.size() < tiles_bytes
                || g.luma_coeffs.size() < luma_coeff_bytes
                || g.c1_coeffs.size() < chroma_coeff_bytes
                || g.deblock_flags.size() < flags_bytes
                || g.y_plane.size() < y_bytes
                || g.c1_plane.size() < c_bytes
                || g.lut_3d.size() < lut3d_bytes
        });

        let make_buf = |label, size, usage| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let make_bg = |pipeline: &wgpu::ComputePipeline, entries: &[wgpu::BindGroupEntry<'_>]| {
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries,
            })
        };

        if need_rebuild {
            let decode_uniforms_buf = make_buf(
                "BRAW decode uniforms",
                std::mem::size_of::<DecodeUniforms>() as u64,
                wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            );
            let raw_payload = make_buf(
                "BRAW compressed payload",
                payload_alloc,
                wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            );
            let tile_descs = make_buf(
                "BRAW tile descriptors",
                tiles_bytes,
                wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            );
            let frame_tables = make_buf(
                "BRAW frame tables",
                (FRAME_TABLES_LEN * 8) as u64,
                wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            );
            let params = make_buf(
                "BRAW params",
                std::mem::size_of::<GpuParams>() as u64,
                wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            );
            let luma_coeffs = make_buf(
                "BRAW luma coeffs",
                luma_coeff_bytes,
                wgpu::BufferUsages::STORAGE,
            );
            let c1_coeffs = make_buf(
                "BRAW c1 coeffs",
                chroma_coeff_bytes,
                wgpu::BufferUsages::STORAGE,
            );
            let c2_coeffs = make_buf(
                "BRAW c2 coeffs",
                chroma_coeff_bytes,
                wgpu::BufferUsages::STORAGE,
            );
            let deblock_flags = make_buf(
                "BRAW deblock flags",
                flags_bytes,
                wgpu::BufferUsages::STORAGE,
            );
            let y_plane = make_buf("BRAW Y plane", y_bytes, wgpu::BufferUsages::STORAGE);
            let c1_plane = make_buf("BRAW C1 plane", c_bytes, wgpu::BufferUsages::STORAGE);
            let c2_plane = make_buf("BRAW C2 plane", c_bytes, wgpu::BufferUsages::STORAGE);
            let curve_lut = make_buf(
                "BRAW 1D curve LUT",
                (CURVE_LUT_LEN * 4) as u64,
                wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            );
            let lut_3d = make_buf(
                "BRAW 3D LUT",
                lut3d_bytes,
                wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            );

            let (bg_decode_single, bg_decode_multi) = make_decode_bind_groups(
                &self.device,
                pipelines,
                &decode_uniforms_buf,
                &raw_payload,
                &tile_descs,
                &frame_tables,
                &luma_coeffs,
                &c1_coeffs,
                &c2_coeffs,
                &deblock_flags,
            );
            let luma_entries = [
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: luma_coeffs.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: y_plane.as_entire_binding(),
                },
            ];
            let chroma_entries = [
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: c1_coeffs.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: c2_coeffs.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: c1_plane.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: c2_plane.as_entire_binding(),
                },
            ];
            let deblock_entries = [
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: deblock_flags.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: y_plane.as_entire_binding(),
                },
            ];

            let bg_idct_luma = make_bg(&pipelines.idct_luma, &luma_entries);
            let bg_idct_chroma = make_bg(&pipelines.idct_chroma, &chroma_entries);
            let bg_idct_luma_12k = make_bg(&pipelines.idct_luma_12k, &luma_entries);
            let bg_idct_chroma_12k = make_bg(&pipelines.idct_chroma_12k, &chroma_entries);
            let bg_deblock_v = make_bg(&pipelines.deblock_v, &deblock_entries);
            let bg_deblock_h = make_bg(&pipelines.deblock_h, &deblock_entries);

            self.gpu = Some(GpuState {
                decode_uniforms: decode_uniforms_buf,
                raw_payload,
                tile_descs,
                frame_tables,
                params,
                luma_coeffs,
                c1_coeffs,
                c2_coeffs,
                deblock_flags,
                y_plane,
                c1_plane,
                c2_plane,
                curve_lut,
                lut_3d,
                curve_key: None,
                lut_key: None,
                bg_decode_single,
                bg_decode_multi,
                bg_idct_luma,
                bg_idct_chroma,
                bg_idct_luma_12k,
                bg_idct_chroma_12k,
                bg_deblock_v,
                bg_deblock_h,
                #[cfg(not(target_arch = "wasm32"))]
                readback_out: None,
                #[cfg(not(target_arch = "wasm32"))]
                readback_staging: None,
                #[cfg(not(target_arch = "wasm32"))]
                bg_develop_rgba8_buf: None,
                #[cfg(not(target_arch = "wasm32"))]
                bg_develop_rgb48: None,
            });
        }

        let gpu = self.gpu.as_mut().expect("allocated BRAW GPU state");

        // Grow only the compressed payload buffer on VBR spikes without recreating planes/LUTs.
        if gpu.raw_payload.size() < payload_bytes {
            gpu.raw_payload = make_buf(
                "BRAW compressed payload",
                payload_alloc,
                wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            );
            let (bg_single, bg_multi) = make_decode_bind_groups(
                &self.device,
                pipelines,
                &gpu.decode_uniforms,
                &gpu.raw_payload,
                &gpu.tile_descs,
                &gpu.frame_tables,
                &gpu.luma_coeffs,
                &gpu.c1_coeffs,
                &gpu.c2_coeffs,
                &gpu.deblock_flags,
            );
            gpu.bg_decode_single = bg_single;
            gpu.bg_decode_multi = bg_multi;
        }

        // Ensure persistent readback output + staging buffers when reading back to CPU.
        #[cfg(not(target_arch = "wasm32"))]
        let readback_bytes = match target {
            DevelopTarget::Rgba8Texture(_) => None,
            DevelopTarget::Rgba8Readback(b) | DevelopTarget::Rgb48Readback(b) => Some(b),
        };
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(bytes) = readback_bytes {
            let grow = gpu.readback_out.as_ref().is_none_or(|b| b.size() < bytes);
            if grow {
                let out_buf = make_buf(
                    "BRAW readback output",
                    bytes,
                    wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                );
                let staging_buf = make_buf(
                    "BRAW readback staging",
                    bytes,
                    wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                );
                gpu.bg_develop_rgba8_buf = Some(make_develop_bind_group(
                    &self.device,
                    &pipelines.develop_rgba8_buf,
                    gpu,
                    12,
                    out_buf.as_entire_binding(),
                ));
                gpu.bg_develop_rgb48 = Some(make_develop_bind_group(
                    &self.device,
                    &pipelines.develop_rgb48,
                    gpu,
                    11,
                    out_buf.as_entire_binding(),
                ));
                gpu.readback_out = Some(out_buf);
                gpu.readback_staging = Some(staging_buf);
            }
        }

        // Upload compact compressed payload, tile table, and uniforms.
        let aligned_len = payload.len() & !3;
        if aligned_len > 0 {
            self.queue
                .write_buffer(&gpu.raw_payload, 0, &payload[..aligned_len]);
        }
        if aligned_len < payload.len() {
            let mut tail = [0_u8; 4];
            let rem = payload.len() - aligned_len;
            tail[..rem].copy_from_slice(&payload[aligned_len..]);
            self.queue
                .write_buffer(&gpu.raw_payload, aligned_len as u64, &tail);
        }
        self.queue
            .write_buffer(&gpu.tile_descs, 0, bytemuck::cast_slice(&self.tiles));
        self.queue.write_buffer(
            &gpu.frame_tables,
            0,
            bytemuck::cast_slice(&frame_tables_data),
        );
        self.queue.write_buffer(
            &gpu.decode_uniforms,
            0,
            bytemuck::bytes_of(&decode_uniforms),
        );

        let params = build_gpu_params(
            header.width,
            header.height,
            mb_cols,
            mb_rows,
            crop_origin,
            out_size,
            header.deblock_weights,
            frame_meta,
            options,
        );
        self.queue
            .write_buffer(&gpu.params, 0, bytemuck::bytes_of(&params));

        // Upload 1D transfer curve LUT only when curve parameters change.
        let curve_key = CurveCacheKey::from_options(options);
        if gpu.curve_key != Some(curve_key) {
            let curve_lut = build_curve_lut(options);
            self.queue
                .write_buffer(&gpu.curve_lut, 0, bytemuck::cast_slice(&curve_lut));
            gpu.curve_key = Some(curve_key);
        }

        // Upload 3D/1D Cube LUT only when the LUT changes.
        let lut_key = options.lut.as_ref().map(LutCacheKey::from_lut);
        if gpu.lut_key != lut_key {
            if let Some(lut) = &options.lut {
                let bytes = lut.pack_rgba32f_bytes();
                self.queue.write_buffer(&gpu.lut_3d, 0, &bytes);
            }
            gpu.lut_key = lut_key;
        }

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Decode BRAW"),
            });

        let [out_w, out_h] = out_size;

        // Encode all compute passes (entropy -> iDCT -> deblock -> develop) in one submission.
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());

            if header.mode == CodingMode::BayerSingle {
                pass.set_pipeline(&pipelines.decode_tiles_single);
                pass.set_bind_group(0, &gpu.bg_decode_single, &[]);
                pass.dispatch_workgroups(tile_count, 1, 1);
            } else {
                pass.set_pipeline(&pipelines.decode_tiles_multi);
                pass.set_bind_group(0, &gpu.bg_decode_multi, &[]);
                pass.dispatch_workgroups(tile_count, 1, 1);
            }

            match header.mode {
                CodingMode::BayerSingle | CodingMode::BayerMulti => {
                    pass.set_pipeline(&pipelines.idct_luma);
                    pass.set_bind_group(0, &gpu.bg_idct_luma, &[]);
                    pass.dispatch_workgroups((mb_cols * 2).div_ceil(8), mb_rows, 1);

                    pass.set_pipeline(&pipelines.idct_chroma);
                    pass.set_bind_group(0, &gpu.bg_idct_chroma, &[]);
                    pass.dispatch_workgroups(mb_cols.div_ceil(8), mb_rows, 2);

                    if options.scale == DecodeScale::Full && mb_rows > 1 {
                        pass.set_pipeline(&pipelines.deblock_v);
                        pass.set_bind_group(0, &gpu.bg_deblock_v, &[]);
                        pass.dispatch_workgroups(mb_cols.div_ceil(8), (mb_rows - 1).div_ceil(8), 1);
                    }
                    if options.scale == DecodeScale::Full && mb_cols > 0 {
                        pass.set_pipeline(&pipelines.deblock_h);
                        pass.set_bind_group(0, &gpu.bg_deblock_h, &[]);
                        pass.dispatch_workgroups(mb_cols.div_ceil(8), mb_rows.div_ceil(8), 1);
                    }
                }
                CodingMode::Rgbw12k | CodingMode::Rgbw24x6 => {
                    pass.set_pipeline(&pipelines.idct_luma_12k);
                    pass.set_bind_group(0, &gpu.bg_idct_luma_12k, &[]);
                    pass.dispatch_workgroups(mb_cols * 2, mb_rows, 1);

                    pass.set_pipeline(&pipelines.idct_chroma_12k);
                    pass.set_bind_group(0, &gpu.bg_idct_chroma_12k, &[]);
                    pass.dispatch_workgroups(mb_cols, mb_rows, 2);
                }
            }

            match target {
                DevelopTarget::Rgba8Texture(view) => {
                    let bg = make_develop_bind_group(
                        &self.device,
                        &pipelines.develop_rgba8,
                        gpu,
                        10,
                        wgpu::BindingResource::TextureView(view),
                    );
                    pass.set_pipeline(&pipelines.develop_rgba8);
                    pass.set_bind_group(0, &bg, &[]);
                    pass.dispatch_workgroups(out_w.div_ceil(16), out_h.div_ceil(8), 1);
                }
                #[cfg(not(target_arch = "wasm32"))]
                DevelopTarget::Rgba8Readback(_) => {
                    let bg = gpu
                        .bg_develop_rgba8_buf
                        .as_ref()
                        .expect("allocated RGBA8 bind group");
                    pass.set_pipeline(&pipelines.develop_rgba8_buf);
                    pass.set_bind_group(0, bg, &[]);
                    pass.dispatch_workgroups(out_w.div_ceil(16), out_h.div_ceil(8), 1);
                }
                #[cfg(not(target_arch = "wasm32"))]
                DevelopTarget::Rgb48Readback(_) => {
                    let bg = gpu
                        .bg_develop_rgb48
                        .as_ref()
                        .expect("allocated RGB48 bind group");
                    pass.set_pipeline(&pipelines.develop_rgb48);
                    pass.set_bind_group(0, bg, &[]);
                    pass.dispatch_workgroups((out_w / 2).div_ceil(16), out_h.div_ceil(8), 1);
                }
            }
        }

        #[cfg(not(target_arch = "wasm32"))]
        if let Some(bytes) = readback_bytes {
            let out_buf = gpu.readback_out.as_ref().expect("allocated readback out");
            let staging_buf = gpu
                .readback_staging
                .as_ref()
                .expect("allocated readback staging");
            encoder.copy_buffer_to_buffer(out_buf, 0, staging_buf, 0, bytes);
        }

        self.queue.submit([encoder.finish()]);
        Ok(())
    }
}

#[cfg(feature = "wgpu")]
#[allow(clippy::too_many_arguments)]
fn make_decode_bind_groups(
    device: &wgpu::Device,
    pipelines: &Pipelines,
    decode_uniforms: &wgpu::Buffer,
    raw_payload: &wgpu::Buffer,
    tile_descs: &wgpu::Buffer,
    frame_tables: &wgpu::Buffer,
    luma_coeffs: &wgpu::Buffer,
    c1_coeffs: &wgpu::Buffer,
    c2_coeffs: &wgpu::Buffer,
    deblock_flags: &wgpu::Buffer,
) -> (wgpu::BindGroup, wgpu::BindGroup) {
    let entries = [
        wgpu::BindGroupEntry {
            binding: 0,
            resource: decode_uniforms.as_entire_binding(),
        },
        wgpu::BindGroupEntry {
            binding: 1,
            resource: raw_payload.as_entire_binding(),
        },
        wgpu::BindGroupEntry {
            binding: 2,
            resource: tile_descs.as_entire_binding(),
        },
        wgpu::BindGroupEntry {
            binding: 3,
            resource: pipelines.vlc_tables.as_entire_binding(),
        },
        wgpu::BindGroupEntry {
            binding: 4,
            resource: frame_tables.as_entire_binding(),
        },
        wgpu::BindGroupEntry {
            binding: 5,
            resource: luma_coeffs.as_entire_binding(),
        },
        wgpu::BindGroupEntry {
            binding: 6,
            resource: c1_coeffs.as_entire_binding(),
        },
        wgpu::BindGroupEntry {
            binding: 7,
            resource: c2_coeffs.as_entire_binding(),
        },
        wgpu::BindGroupEntry {
            binding: 8,
            resource: deblock_flags.as_entire_binding(),
        },
    ];
    let single = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipelines.decode_tiles_single.get_bind_group_layout(0),
        entries: &entries,
    });
    let multi = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipelines.decode_tiles_multi.get_bind_group_layout(0),
        entries: &entries,
    });
    (single, multi)
}

#[cfg(feature = "wgpu")]
fn make_develop_bind_group(
    device: &wgpu::Device,
    pipeline: &wgpu::ComputePipeline,
    gpu: &GpuState,
    out_binding: u32,
    out_resource: wgpu::BindingResource<'_>,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: gpu.params.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: gpu.y_plane.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: gpu.c1_plane.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: gpu.c2_plane.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 8,
                resource: gpu.curve_lut.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 9,
                resource: gpu.lut_3d.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: out_binding,
                resource: out_resource,
            },
        ],
    })
}

#[cfg(feature = "wgpu")]
enum DevelopTarget<'a> {
    Rgba8Texture(&'a wgpu::TextureView),
    #[cfg(not(target_arch = "wasm32"))]
    Rgba8Readback(u64),
    #[cfg(not(target_arch = "wasm32"))]
    Rgb48Readback(u64),
}
