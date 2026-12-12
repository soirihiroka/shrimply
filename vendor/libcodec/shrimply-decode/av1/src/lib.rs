//! AV1 main profile, low-overhead OBUs in IVF, no hidden pictures.
use shrimply_decode_core::{Program, Stream};
pub const PROGRAM: Program = Program {
    shader: include_str!("grain.wgsl"),
    stages: &[("grain", &[0, 2])],
    wave_block: None,
};

pub fn index(bytes: &[u8], w: u32, h: u32) -> Stream {
    Stream::ivf(bytes, b"AV01", w, h, |mut packet| {
        let mut sequence = false;
        loop {
            let header = packet[0];
            assert_eq!(header & 0x83, 2, "expected sized OBU");
            packet = &packet[1 + usize::from(header & 4 != 0)..];
            let mut len = 0usize;
            for shift in (0..28).step_by(7) {
                let byte = packet[0];
                packet = &packet[1..];
                len |= usize::from(byte & 127) << shift;
                if byte < 128 {
                    break;
                }
                assert!(shift < 21);
            }
            let (payload, rest) = packet.split_at(len);
            match header >> 3 {
                1 => {
                    assert_eq!(payload[0] & 0xf8, 0, "expected non-still profile 0");
                    sequence = true;
                }
                3 | 6 => {
                    assert_eq!(
                        payload[0] & 0x90,
                        0x10,
                        "expected show_frame without show_existing_frame"
                    );
                    let key = payload[0] & 0x60 == 0;
                    assert!(!key || sequence, "keyframes require a sequence header");
                    return key;
                }
                _ => {}
            }
            packet = rest;
        }
    })
}
