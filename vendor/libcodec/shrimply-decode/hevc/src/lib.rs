use shrimply_decode_core::Stream;
pub const SHADER: &str = include_str!("sao.wgsl");
pub fn index(bytes: &[u8]) -> Stream {
    Stream::annex_b(bytes, 35 << 1, |n| matches!((n >> 1) & 63, 19 | 20))
}

pub const PROGRAM: shrimply_decode_core::Program = shrimply_decode_core::Program {
    shader: SHADER,
    stages: &[("sao", &[0, 2])],
    wave_block: None,
};
