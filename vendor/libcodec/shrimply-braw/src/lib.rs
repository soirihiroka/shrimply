// SPDX-License-Identifier: LGPL-3.0-or-later

//! Hybrid CPU + WebGPU decoder for Blackmagic RAW (`.braw`) frames.
//!
//! Tile entropy decoding and dequantization run on the CPU; inverse DCT,
//! edge deblocking, luma-guided chroma upsampling, 12-bit linearization,
//! highlight recovery, color transforms, tone curves, and optional 3D LUTs
//! execute on a WebGPU compute queue.

pub mod color;
pub mod container;
mod entropy;
pub mod lut;
pub mod packet;

pub use color::{
    DevelopOptions, Gamut, TransferCurve, apply_transfer_curve, kelvin_tint_relative_gains,
};
pub use container::{
    ClipIndex, ClipMetadata, FrameLocation, FrameMetadata, ToneCurveMetadata, is_braw_fourcc,
    split_frame_packet,
};
pub use lut::CubeLut;
pub use packet::{CodingMode, FrameHeader};

#[cfg(feature = "wgpu")]
use color::PreparedColor;
#[cfg(feature = "wgpu")]
use entropy::{DecodedCoefficients, decode_frame_coefficients};
#[cfg(feature = "wgpu")]
use wgpu::util::DeviceExt;

/// Hybrid CPU + WebGPU Blackmagic RAW frame decoder.
#[cfg(feature = "wgpu")]
pub struct Decoder {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipelines: Option<Pipelines>,
    scratch: Option<ScratchPlanes>,
}

#[cfg(feature = "wgpu")]
struct Pipelines {
    idct_luma: wgpu::ComputePipeline,
    idct_chroma: wgpu::ComputePipeline,
    idct_luma_12k: wgpu::ComputePipeline,
    idct_chroma_12k: wgpu::ComputePipeline,
    deblock_v: wgpu::ComputePipeline,
    deblock_h: wgpu::ComputePipeline,
    develop_rgba8: wgpu::ComputePipeline,
    develop_rgb48: wgpu::ComputePipeline,
}

#[cfg(feature = "wgpu")]
struct ScratchPlanes {
    y: wgpu::Buffer,
    c1: wgpu::Buffer,
    c2: wgpu::Buffer,
    rgb48: Option<wgpu::Buffer>,
}

#[cfg(feature = "wgpu")]
struct PreparedFrame {
    frame_meta: FrameMetadata,
    coeffs: DecodedCoefficients,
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
            scratch: None,
        }
    }

    /// Decode a demuxed `.braw` frame packet into an `Rgba8Unorm` WebGPU texture view.
    pub fn decode(
        &mut self,
        packet: &[u8],
        options: &DevelopOptions,
    ) -> Result<wgpu::TextureView, &'static str> {
        let frame = self.prepare_frame(packet, options, false)?;
        let [out_w, out_h] = frame.out_size;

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

        self.dispatch(&frame, options, DevelopTarget::Rgba8(&view))?;
        Ok(view)
    }

    /// Decode a demuxed `.braw` frame packet on WebGPU and read back native
    /// 16-bit interleaved `RGB48LE` bytes.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn decode_rgb48_bytes(
        &mut self,
        packet: &[u8],
        options: &DevelopOptions,
    ) -> Result<(u32, u32, Vec<u8>), &'static str> {
        let frame = self.prepare_frame(packet, options, true)?;
        let [out_w, out_h] = frame.out_size;

        let rgb48_bytes = u64::from(out_w) * u64::from(out_h) * 6;
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("BRAW RGB48 readback"),
            size: rgb48_bytes,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        self.dispatch(&frame, options, DevelopTarget::Rgb48(&staging, rgb48_bytes))?;

        let slice = staging.slice(..);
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
        let bytes = mapped.to_vec();
        drop(mapped);
        staging.unmap();
        Ok((out_w, out_h, bytes))
    }

    fn prepare_frame(
        &self,
        packet: &[u8],
        options: &DevelopOptions,
        rgb48: bool,
    ) -> Result<PreparedFrame, &'static str> {
        let (frame_meta, payload) = split_frame_packet(packet)?;
        let header = FrameHeader::parse(payload)?;
        let coeffs = decode_frame_coefficients(payload, &header)?;
        let (crop_origin, [mut out_w, out_h]) =
            options.resolve_viewport(coeffs.width, coeffs.height);
        if rgb48 {
            out_w &= !1;
            if out_w < 2 {
                return Err("BRAW RGB48 output width must be at least 2 pixels");
            }
        }
        self.check_limits(&coeffs, out_w, out_h, rgb48)?;
        Ok(PreparedFrame {
            frame_meta,
            coeffs,
            crop_origin,
            out_size: [out_w, out_h],
        })
    }

    fn check_limits(
        &self,
        coeffs: &DecodedCoefficients,
        out_w: u32,
        out_h: u32,
        rgb48: bool,
    ) -> Result<(), &'static str> {
        let limits = self.device.limits();
        let storage_limit = limits
            .max_buffer_size
            .min(limits.max_storage_buffer_binding_size);
        if !rgb48
            && (out_w > limits.max_texture_dimension_2d || out_h > limits.max_texture_dimension_2d)
        {
            return Err("BRAW frame exceeds WebGPU texture limits");
        }
        let y_bytes = u64::from(coeffs.width) * u64::from(coeffs.height) * 2;
        let luma_coeff_bytes = (coeffs.luma.len() * 2) as u64;
        let out_bytes = if rgb48 {
            u64::from(out_w) * u64::from(out_h) * 6
        } else {
            0
        };
        if y_bytes.max(luma_coeff_bytes).max(out_bytes) > storage_limit {
            return Err("BRAW frame exceeds WebGPU storage buffer limits");
        }
        Ok(())
    }

    fn dispatch(
        &mut self,
        frame: &PreparedFrame,
        options: &DevelopOptions,
        target: DevelopTarget<'_>,
    ) -> Result<(), &'static str> {
        let coeffs = &frame.coeffs;
        let crop_origin = frame.crop_origin;
        let out_size = frame.out_size;
        let frame_meta = frame.frame_meta;
        let y_bytes = u64::from(coeffs.width) * u64::from(coeffs.height) * 2;
        let c_bytes = (u64::from(coeffs.width / 2) * u64::from(coeffs.height / 2) * 2).max(4);
        let need_rgb48 = match target {
            DevelopTarget::Rgba8(_) => None,
            #[cfg(not(target_arch = "wasm32"))]
            DevelopTarget::Rgb48(_, bytes) => Some(bytes),
        };

        let recreate = self.scratch.as_ref().is_none_or(|s| {
            s.y.size() < y_bytes
                || s.c1.size() < c_bytes
                || s.c2.size() < c_bytes
                || need_rgb48.is_some_and(|b| s.rgb48.as_ref().is_none_or(|buf| buf.size() < b))
        });
        if recreate {
            let make = |label, size, extra| {
                self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(label),
                    size,
                    usage: wgpu::BufferUsages::STORAGE | extra,
                    mapped_at_creation: false,
                })
            };
            self.scratch = Some(ScratchPlanes {
                y: make("BRAW Y plane", y_bytes, wgpu::BufferUsages::empty()),
                c1: make("BRAW C1 plane", c_bytes, wgpu::BufferUsages::empty()),
                c2: make("BRAW C2 plane", c_bytes, wgpu::BufferUsages::empty()),
                rgb48: need_rgb48
                    .map(|bytes| make("BRAW RGB48 output", bytes, wgpu::BufferUsages::COPY_SRC)),
            });
        }
        let scratch = self.scratch.as_ref().expect("allocated BRAW scratch");

        let prepared = PreparedColor::build(
            coeffs.width,
            coeffs.height,
            coeffs.mb_cols as u32,
            coeffs.mb_rows as u32,
            crop_origin,
            out_size,
            coeffs.deblock_weights,
            frame_meta,
            options,
        );

        let params_buf = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("BRAW params"),
                contents: bytemuck::bytes_of(&prepared.params),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let upload_storage = |label, contents: &[u8]| {
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(label),
                    contents,
                    usage: wgpu::BufferUsages::STORAGE,
                })
        };

        let luma_buf = upload_storage("BRAW luma coeffs", bytemuck::cast_slice(&coeffs.luma));
        let c1_buf = upload_storage("BRAW c1 coeffs", bytemuck::cast_slice(&coeffs.chroma1));
        let c2_buf = upload_storage("BRAW c2 coeffs", bytemuck::cast_slice(&coeffs.chroma2));
        let mut padded_flags = coeffs.deblock_flags.clone();
        while padded_flags.len() % 4 != 0 {
            padded_flags.push(0);
        }
        if padded_flags.is_empty() {
            padded_flags.resize(4, 0);
        }
        let flags_buf = upload_storage("BRAW deblock flags", &padded_flags);
        let curve_buf = upload_storage(
            "BRAW 1D curve LUT",
            bytemuck::cast_slice(&prepared.curve_lut),
        );
        let lut3d_buf = upload_storage("BRAW 3D LUT", bytemuck::cast_slice(&prepared.lut_3d));

        let pipelines = self.pipelines.get_or_insert_with(|| {
            let shader = self
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("BRAW"),
                    source: wgpu::ShaderSource::Wgsl(include_str!("braw.wgsl").into()),
                });
            let make = |entry| {
                self.device
                    .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                        label: Some(entry),
                        layout: None,
                        module: &shader,
                        entry_point: Some(entry),
                        compilation_options: Default::default(),
                        cache: None,
                    })
            };
            Pipelines {
                idct_luma: make("idct_luma"),
                idct_chroma: make("idct_chroma"),
                idct_luma_12k: make("idct_luma_12k"),
                idct_chroma_12k: make("idct_chroma_12k"),
                deblock_v: make("deblock_v"),
                deblock_h: make("deblock_h"),
                develop_rgba8: make("develop_rgba8"),
                develop_rgb48: make("develop_rgb48"),
            }
        });

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Decode BRAW"),
            });

        let dispatch = |encoder: &mut wgpu::CommandEncoder,
                        pipeline: &wgpu::ComputePipeline,
                        entries: &[wgpu::BindGroupEntry<'_>],
                        groups: [u32; 3]| {
            let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries,
            });
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(groups[0], groups[1], groups[2]);
        };

        let mb_cols = coeffs.mb_cols as u32;
        let mb_rows = coeffs.mb_rows as u32;

        match coeffs.mode {
            CodingMode::BayerSingle | CodingMode::BayerMulti => {
                // 1. Luma 8x8 iDCT
                dispatch(
                    &mut encoder,
                    &pipelines.idct_luma,
                    &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: params_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: luma_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 5,
                            resource: scratch.y.as_entire_binding(),
                        },
                    ],
                    [(mb_cols * 2).div_ceil(8), mb_rows, 1],
                );
                // 2. Chroma 4x8 iDCT (z=0 C1, z=1 C2)
                dispatch(
                    &mut encoder,
                    &pipelines.idct_chroma,
                    &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: params_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: c1_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: c2_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 6,
                            resource: scratch.c1.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 7,
                            resource: scratch.c2.as_entire_binding(),
                        },
                    ],
                    [mb_cols.div_ceil(8), mb_rows, 2],
                );
                // 3. Vertical & Horizontal edge deblocking on Luma
                if mb_rows > 1 {
                    dispatch(
                        &mut encoder,
                        &pipelines.deblock_v,
                        &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: params_buf.as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 4,
                                resource: flags_buf.as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 5,
                                resource: scratch.y.as_entire_binding(),
                            },
                        ],
                        [mb_cols.div_ceil(8), (mb_rows - 1).div_ceil(8), 1],
                    );
                }
                if mb_cols > 0 {
                    dispatch(
                        &mut encoder,
                        &pipelines.deblock_h,
                        &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: params_buf.as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 4,
                                resource: flags_buf.as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 5,
                                resource: scratch.y.as_entire_binding(),
                            },
                        ],
                        [mb_cols.div_ceil(8), mb_rows.div_ceil(8), 1],
                    );
                }
            }
            CodingMode::Rgbw12k | CodingMode::Rgbw24x6 => {
                dispatch(
                    &mut encoder,
                    &pipelines.idct_luma_12k,
                    &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: params_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: luma_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 5,
                            resource: scratch.y.as_entire_binding(),
                        },
                    ],
                    [mb_cols * 2, mb_rows, 1],
                );
                dispatch(
                    &mut encoder,
                    &pipelines.idct_chroma_12k,
                    &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: params_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: c1_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: c2_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 6,
                            resource: scratch.c1.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 7,
                            resource: scratch.c2.as_entire_binding(),
                        },
                    ],
                    [mb_cols, mb_rows, 2],
                );
            }
        }

        // 4. Demosaic, linearization, highlight recovery, color science, 1D + 3D LUT
        let [out_w, out_h] = out_size;
        match target {
            DevelopTarget::Rgba8(view) => {
                dispatch(
                    &mut encoder,
                    &pipelines.develop_rgba8,
                    &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: params_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 5,
                            resource: scratch.y.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 6,
                            resource: scratch.c1.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 7,
                            resource: scratch.c2.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 8,
                            resource: curve_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 9,
                            resource: lut3d_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 10,
                            resource: wgpu::BindingResource::TextureView(view),
                        },
                    ],
                    [out_w.div_ceil(8), out_h.div_ceil(8), 1],
                );
            }
            #[cfg(not(target_arch = "wasm32"))]
            DevelopTarget::Rgb48(staging, bytes) => {
                let rgb48_buf = scratch.rgb48.as_ref().expect("allocated RGB48 output");
                dispatch(
                    &mut encoder,
                    &pipelines.develop_rgb48,
                    &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: params_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 5,
                            resource: scratch.y.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 6,
                            resource: scratch.c1.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 7,
                            resource: scratch.c2.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 8,
                            resource: curve_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 9,
                            resource: lut3d_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 11,
                            resource: rgb48_buf.as_entire_binding(),
                        },
                    ],
                    [(out_w / 2).div_ceil(8), out_h.div_ceil(8), 1],
                );
                encoder.copy_buffer_to_buffer(rgb48_buf, 0, staging, 0, bytes);
            }
        }

        self.queue.submit([encoder.finish()]);
        Ok(())
    }
}

#[cfg(feature = "wgpu")]
enum DevelopTarget<'a> {
    Rgba8(&'a wgpu::TextureView),
    #[cfg(not(target_arch = "wasm32"))]
    Rgb48(&'a wgpu::Buffer, u64),
}
