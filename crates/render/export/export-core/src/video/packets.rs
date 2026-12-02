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

/// The final muxer receives the original encoded bytes, timestamps, flags and
/// side data. An intermediate container could round timestamps or change padding.
pub(super) struct PacketWriter {
    file: BufWriter<File>,
    side_types: HashMap<u32, sys::AVPacketSideDataType>,
    count: u64,
}

impl PacketWriter {
    pub fn new(directory: &Path) -> Result<Self, String> {
        let file = tempfile::tempfile_in(directory)
            .map_err(|error| format!("Could not create export staging file: {error}"))?;
        Ok(Self {
            file: BufWriter::new(file),
            side_types: HashMap::new(),
            count: 0,
        })
    }

    pub fn write(&mut self, packet: &Packet) -> Result<(), String> {
        self.write_packet(packet)
            .map_err(|error| format!("Could not stage encoded packet: {error}"))?;
        self.count += 1;
        Ok(())
    }

    fn write_packet(&mut self, packet: &Packet) -> io::Result<()> {
        let raw = unsafe { &*packet.as_ptr() };
        for value in [raw.pts, raw.dts, raw.duration, raw.pos] {
            self.file.write_all(&value.to_le_bytes())?;
        }
        for value in [
            raw.flags,
            raw.size,
            raw.side_data_elems,
            raw.time_base.num,
            raw.time_base.den,
        ] {
            self.file.write_all(&value.to_le_bytes())?;
        }
        if let Some(data) = packet.data() {
            self.file.write_all(data)?;
        }
        for side in packet.side_data() {
            let side = unsafe { &*side.as_ptr() };
            let kind = side.type_ as u32;
            self.side_types.insert(kind, side.type_);
            self.file.write_all(&kind.to_le_bytes())?;
            self.file.write_all(&(side.size as u64).to_le_bytes())?;
            if side.size != 0 {
                self.file
                    .write_all(unsafe { slice::from_raw_parts(side.data, side.size) })?;
            }
        }
        Ok(())
    }

    pub fn finish(self) -> Result<PacketReader, String> {
        let mut file = self
            .file
            .into_inner()
            .map_err(|error| format!("Could not flush staged packets: {error}"))?;
        file.rewind()
            .map_err(|error| format!("Could not rewind staged packets: {error}"))?;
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
        let pts = i64::from_le_bytes(self.read_bytes()?);
        let dts = i64::from_le_bytes(self.read_bytes()?);
        let duration = i64::from_le_bytes(self.read_bytes()?);
        let position = i64::from_le_bytes(self.read_bytes()?);
        let flags = i32::from_le_bytes(self.read_bytes()?);
        let size = i32::from_le_bytes(self.read_bytes()?);
        let side_count = i32::from_le_bytes(self.read_bytes()?);
        let time_base = sys::AVRational {
            num: i32::from_le_bytes(self.read_bytes()?),
            den: i32::from_le_bytes(self.read_bytes()?),
        };
        if size < 0 || side_count < 0 {
            return Err("Invalid staged packet size".into());
        }
        let mut packet = Packet::empty();
        if size > 0 {
            ffmpeg_check(
                unsafe { sys::av_new_packet(packet.as_mut_ptr(), size) },
                "Allocate staged packet",
            )?;
            let data = unsafe { (*packet.as_mut_ptr()).data };
            self.read_data(data, size as usize)?;
        }
        unsafe {
            let raw = &mut *packet.as_mut_ptr();
            raw.pts = pts;
            raw.dts = dts;
            raw.duration = duration;
            raw.pos = position;
            raw.flags = flags;
            raw.time_base = time_base;
        }
        for _ in 0..side_count {
            let kind = u32::from_le_bytes(self.read_bytes()?);
            let kind = *self
                .side_types
                .get(&kind)
                .ok_or("Unknown staged side data")?;
            let size = usize::try_from(u64::from_le_bytes(self.read_bytes()?))
                .map_err(|_| "Staged side data is too large")?;
            let data = unsafe { sys::av_packet_new_side_data(packet.as_mut_ptr(), kind, size) };
            if data.is_null() {
                return Err("Could not allocate staged packet side data".into());
            }
            self.read_data(data, size)?;
        }
        self.remaining -= 1;
        Ok(Some(packet))
    }

    fn read_bytes<const N: usize>(&mut self) -> Result<[u8; N], String> {
        let mut bytes = [0; N];
        self.file.read_exact(&mut bytes).map_err(read_error)?;
        Ok(bytes)
    }

    fn read_data(&mut self, data: *mut u8, size: usize) -> Result<(), String> {
        // FFmpeg allocates the buffer and its required padding. Initialize the
        // payload before borrowing it as a Rust slice for Read::read_exact.
        let bytes = unsafe {
            data.write_bytes(0, size);
            slice::from_raw_parts_mut(data, size)
        };
        self.file.read_exact(bytes).map_err(read_error)
    }
}

fn read_error(error: io::Error) -> String {
    format!("Could not read staged packet: {error}")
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
