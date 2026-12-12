//! Shared compressed stream index and GPU program descriptions.
#[derive(Clone, Copy, PartialEq)]
#[repr(u32)]
pub enum Codec {
    H264,
    Hevc,
    Vp8,
    Vp9,
    Av1,
}

impl Codec {
    pub fn needs_feedback(self) -> bool {
        matches!(self, Self::Hevc | Self::Vp8 | Self::Vp9)
    }
}

#[derive(Clone, Copy)]
pub struct Packet {
    pub offset: u32,
    pub len: u32,
    pub key: usize,
}

#[derive(Default)]
pub struct Stream {
    pub data: Vec<u8>,
    pub packets: Vec<Packet>,
}

impl Stream {
    pub fn push(&mut self, bytes: &[u8], keyframe: bool) {
        assert!(!bytes.is_empty() && self.data.len() + bytes.len() + 64 <= i32::MAX as usize);
        let key = if keyframe {
            self.packets.len()
        } else {
            self.packets.last().expect("initial keyframe").key
        };
        self.packets.push(Packet {
            offset: self.data.len() as u32,
            len: bytes.len() as u32,
            key,
        });
        self.data.extend_from_slice(bytes);
        self.data.extend([0; 64]); // AV_INPUT_BUFFER_PADDING_SIZE
    }

    // IVF v0, exactly one visible frame per packet in these fixtures.
    pub fn ivf(
        bytes: &[u8],
        fourcc: &[u8; 4],
        w: u32,
        h: u32,
        keyframe: impl Fn(&[u8]) -> bool,
    ) -> Self {
        assert!(bytes.starts_with(b"DKIF\0\0\x20\0"));
        assert_eq!(&bytes[8..12], fourcc);
        assert_eq!(&bytes[12..14], &(w as u16).to_le_bytes());
        assert_eq!(&bytes[14..16], &(h as u16).to_le_bytes());
        let mut frames = &bytes[32..];
        let mut stream = Stream::default();
        while !frames.is_empty() {
            let len = u32::from_le_bytes(frames[..4].try_into().unwrap()) as usize;
            let (frame, rest) = frames[12..].split_at(len);
            frames = rest;
            stream.push(frame, keyframe(frame));
        }
        let count = u32::from_le_bytes(bytes[24..28].try_into().unwrap()) as usize;
        assert!(!stream.packets.is_empty() && (count == 0 || count == stream.packets.len()));
        stream
    }

    // Both benchmark encoders delimit each access unit and repeat headers at IDRs.
    pub fn annex_b(bytes: &[u8], aud: u8, is_idr: fn(u8) -> bool) -> Self {
        let mut stream = Self::default();
        let mut start = 0;
        let mut key = false;
        assert!(bytes.starts_with(&[0, 0, 0, 1, aud]));
        for (i, v) in bytes.windows(4).enumerate() {
            if v[..3] != [0, 0, 1] {
                continue;
            }
            if v[3] == aud && i > 1 {
                assert_eq!(bytes[i - 1], 0);
                stream.push(&bytes[start..i - 1], key);
                key = false;
                start = i - 1;
            }
            key |= is_idr(v[3]);
        }
        stream.push(&bytes[start..], key);
        stream
    }
}

pub struct Program {
    pub shader: &'static str,
    pub stages: &'static [(&'static str, &'static [u32])],
    pub wave_block: Option<u32>,
}
