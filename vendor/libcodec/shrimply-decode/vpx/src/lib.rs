use shrimply_decode_core::{Codec, Stream};
pub const SHADER: &str = include_str!("deblock.wgsl");

pub fn index(bytes: &[u8], codec: Codec, w: u32, h: u32) -> Stream {
    let vp8 = codec == Codec::Vp8;
    Stream::ivf(bytes, if vp8 { b"VP80" } else { b"VP90" }, w, h, |frame| {
        if vp8 {
            assert_ne!(frame[0] & 16, 0);
            frame[0] & 1 == 0
        } else {
            assert_eq!(frame[0] & 0xfa, 0x82, "expected visible profile 0 frame");
            frame[0] & 4 == 0
        }
    })
}

pub fn program(codec: Codec) -> shrimply_decode_core::Program {
    shrimply_decode_core::Program {
        shader: SHADER,
        stages: &[("unpack", &[0, 1]), ("deblock", &[0, 1]), ("pack", &[1, 2])],
        wave_block: Some(if codec == Codec::Vp8 { 16 } else { 64 }),
    }
}
