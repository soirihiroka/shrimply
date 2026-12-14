use super::ffmpeg_check;
use ffmpeg_next::{
    Packet,
    packet::{Mut as _, Ref as _},
    sys,
};
use std::{
    collections::HashMap,
    fs::File,
    io::{self, BufReader, BufWriter, Read, Seek, Write},
    path::Path,
    slice,
};

const HDR_LEN: usize = 4 * 8 + 5 * 4;

/// Stages original encoded bytes, timestamps, flags, and side data verbatim.
pub(super) struct PacketWriter {
    file: BufWriter<File>,
    side_types: HashMap<u32, sys::AVPacketSideDataType>,
    count: u64,
}

impl PacketWriter {
    pub fn new(directory: &Path) -> Result<Self, String> {
        let file = tempfile::tempfile_in(directory)
            .map_err(|e| format!("Could not create export staging file: {e}"))?;
        Ok(Self {
            file: BufWriter::new(file),
            side_types: HashMap::new(),
            count: 0,
        })
    }

    pub fn write(&mut self, packet: &Packet) -> Result<(), String> {
        self.write_io(packet)
            .map_err(|e| format!("Could not stage encoded packet: {e}"))?;
        self.count += 1;
        Ok(())
    }

    fn write_io(&mut self, packet: &Packet) -> io::Result<()> {
        let raw = unsafe { &*packet.as_ptr() };
        let mut hdr = [0u8; HDR_LEN];
        for (i, v) in [raw.pts, raw.dts, raw.duration, raw.pos]
            .into_iter()
            .enumerate()
        {
            hdr[i * 8..i * 8 + 8].copy_from_slice(&v.to_le_bytes());
        }
        let ints = [
            raw.flags,
            raw.size,
            raw.side_data_elems,
            raw.time_base.num,
            raw.time_base.den,
        ];
        for (i, v) in ints.into_iter().enumerate() {
            hdr[32 + i * 4..36 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        self.file.write_all(&hdr)?;
        if let Some(data) = packet.data() {
            self.file.write_all(data)?;
        }
        for side in packet.side_data() {
            let s = unsafe { &*side.as_ptr() };
            let kind = s.type_ as u32;
            self.side_types.insert(kind, s.type_);
            let mut sh = [0u8; 12];
            sh[..4].copy_from_slice(&kind.to_le_bytes());
            sh[4..].copy_from_slice(&(s.size as u64).to_le_bytes());
            self.file.write_all(&sh)?;
            if s.size != 0 {
                self.file
                    .write_all(unsafe { slice::from_raw_parts(s.data, s.size) })?;
            }
        }
        Ok(())
    }

    pub fn finish(self) -> Result<PacketReader, String> {
        let mut file = self
            .file
            .into_inner()
            .map_err(|e| format!("Could not flush staged packets: {e}"))?;
        file.rewind()
            .map_err(|e| format!("Could not rewind staged packets: {e}"))?;
        Ok(PacketReader {
            file: BufReader::new(file),
            side_types: self.side_types,
            remaining: self.count,
        })
    }
}

pub(super) struct PacketReader {
    file: BufReader<File>,
    side_types: HashMap<u32, sys::AVPacketSideDataType>,
    pub(super) remaining: u64,
}

impl PacketReader {
    pub fn next(&mut self) -> Result<Option<Packet>, String> {
        if self.remaining == 0 {
            return Ok(None);
        }
        let mut hdr = [0u8; HDR_LEN];
        self.read_exact(&mut hdr)?;
        let i64_at = |i: usize| i64::from_le_bytes(hdr[i * 8..i * 8 + 8].try_into().unwrap());
        let i32_at = |i: usize| i32::from_le_bytes(hdr[32 + i * 4..36 + i * 4].try_into().unwrap());
        let (flags, size, side_count) = (i32_at(0), i32_at(1), i32_at(2));
        if size < 0 || side_count < 0 {
            return Err("Invalid staged packet size".into());
        }
        let mut packet = Packet::empty();
        if size > 0 {
            ffmpeg_check(
                unsafe { sys::av_new_packet(packet.as_mut_ptr(), size) },
                "Allocate staged packet",
            )?;
            self.read_raw(unsafe { (*packet.as_mut_ptr()).data }, size as usize)?;
        }
        unsafe {
            let raw = &mut *packet.as_mut_ptr();
            (raw.pts, raw.dts, raw.duration, raw.pos) =
                (i64_at(0), i64_at(1), i64_at(2), i64_at(3));
            raw.flags = flags;
            raw.time_base = sys::AVRational {
                num: i32_at(3),
                den: i32_at(4),
            };
        }
        for _ in 0..side_count {
            let mut sh = [0u8; 12];
            self.read_exact(&mut sh)?;
            let kind = u32::from_le_bytes(sh[..4].try_into().unwrap());
            let kind = *self
                .side_types
                .get(&kind)
                .ok_or("Unknown staged side data")?;
            let len = usize::try_from(u64::from_le_bytes(sh[4..].try_into().unwrap()))
                .map_err(|_| "Staged side data is too large")?;
            let data = unsafe { sys::av_packet_new_side_data(packet.as_mut_ptr(), kind, len) };
            if data.is_null() {
                return Err("Could not allocate staged packet side data".into());
            }
            self.read_raw(data, len)?;
        }
        self.remaining -= 1;
        Ok(Some(packet))
    }

    fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), String> {
        self.file
            .read_exact(buf)
            .map_err(|e| format!("Could not read staged packet: {e}"))
    }

    fn read_raw(&mut self, data: *mut u8, size: usize) -> Result<(), String> {
        let bytes = unsafe {
            data.write_bytes(0, size);
            slice::from_raw_parts_mut(data, size)
        };
        self.read_exact(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffmpeg_next::packet::{Flags, side_data::Type};

    #[test]
    fn staging_preserves_reordered_timestamps_and_audio_padding() {
        let directory = tempfile::tempdir().unwrap();
        let mut writer = PacketWriter::new(directory.path()).unwrap();
        let mut packet = Packet::copy(&[1, 2, 3]);
        packet.set_pts(Some(2));
        packet.set_dts(Some(-1));
        packet.set_duration(1);
        packet.set_flags(Flags::KEY);
        writer.write(&packet).unwrap();

        let mut priming = Packet::copy(&[4, 5]);
        priming.set_pts(Some(-1024));
        priming.set_dts(Some(-1024));
        priming.set_duration(1024);
        let padding = [0, 4, 0, 0, 13, 0, 0, 0, 0, 0];
        unsafe {
            let data = sys::av_packet_new_side_data(
                priming.as_mut_ptr(),
                sys::AVPacketSideDataType::AV_PKT_DATA_SKIP_SAMPLES,
                padding.len(),
            );
            assert!(!data.is_null());
            data.copy_from_nonoverlapping(padding.as_ptr(), padding.len());
        }
        writer.write(&priming).unwrap();

        let mut reader = writer.finish().unwrap();
        let actual = reader.next().unwrap().unwrap();
        assert_eq!(actual.data(), packet.data());
        assert_eq!((actual.pts(), actual.dts()), (Some(2), Some(-1)));
        assert_eq!(actual.duration(), 1);
        assert_eq!(actual.flags(), Flags::KEY);
        assert!(actual.side_data().next().is_none());

        let actual = reader.next().unwrap().unwrap();
        assert_eq!(actual.data(), priming.data());
        assert_eq!((actual.pts(), actual.dts()), (Some(-1024), Some(-1024)));
        assert_eq!(actual.duration(), 1024);
        let side = actual.side_data().next().unwrap();
        assert_eq!(side.kind(), Type::SkipSamples);
        assert_eq!(side.data(), padding);
        assert!(reader.next().unwrap().is_none());
    }
}
