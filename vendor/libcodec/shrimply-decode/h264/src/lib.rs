use shrimply_decode_core::Stream;
pub const SHADER: &str = include_str!("inter.wgsl");
pub const FRAME_NUM_PERIOD: usize = 16; // Checked by front_checkpoint.
pub fn index(bytes: &[u8]) -> Stream {
    Stream::annex_b(bytes, 9, |n| n & 31 == 5)
}

pub fn program(mode: u32) -> shrimply_decode_core::Program {
    shrimply_decode_core::Program {
        shader: SHADER,
        stages: if mode == 1 {
            &[("motion", &[0, 1, 2]), ("inverse", &[0, 1, 2])]
        } else {
            &[("fused", &[0, 1, 2])]
        },
        wave_block: None,
    }
}

pub fn kernels(mode: u32, height: u32) -> (Option<u32>, u32) {
    // With small frames, a single upload is cheaper than per-slice writes.
    let optimized = if height >= 2160 { 3 } else { 1 };
    match mode {
        8 => (Some(0), 1),  // Vectorized luma
        9 => (Some(1), 2),  // GPU chroma DC
        10 => (Some(2), 3), // Direct slice uploads
        11 => (Some(0), optimized),
        4..=7 => (None, optimized),
        _ => (None, 0),
    }
}
