// SPDX-License-Identifier: LGPL-3.0-or-later

//! Compact O(1) / O(log N) sample-accurate packet index for fast random seeks.

/// Flag bit in `PacketEntry::offset` indicating the packet bytes live in `PacketIndex::side_data`
/// (used only for rare multi-page Ogg packets that aren't contiguous in the underlying file).
pub const SIDE_DATA_FLAG: u64 = 1 << 63;

/// Single indexed audio packet/frame in the stream.
#[derive(Clone, Copy, Debug)]
pub struct PacketEntry {
    /// Byte offset in `MediaSource` (or in `side_data` when `SIDE_DATA_FLAG` is set).
    pub offset: u64,
    /// Byte length of the encoded packet.
    pub len: u32,
    /// Raw decoded sample index (before subtracting encoder delay) at the start of this packet.
    pub sample_start: u64,
    /// Number of raw PCM frames produced by this packet.
    pub sample_count: u32,
}

impl PacketEntry {
    #[inline(always)]
    pub fn is_side_data(self) -> bool {
        (self.offset & SIDE_DATA_FLAG) != 0
    }

    #[inline(always)]
    pub fn byte_offset(self) -> u64 {
        self.offset & !SIDE_DATA_FLAG
    }
}

/// Sample-accurate seek index for either uniform PCM or packetized codecs.
pub enum PacketIndex {
    UniformPcm {
        data_offset: u64,
        block_align: u32,
        total_samples: u64,
    },
    Packets {
        entries: Vec<PacketEntry>,
        side_data: Vec<u8>,
        /// Total playable samples after trimming `encoder_delay` and `end_padding`.
        total_samples: u64,
        /// Leading encoder/priming samples to skip (e.g. Opus pre-skip, MP3 LAME delay, MP4 elst).
        encoder_delay: u32,
    },
}

impl PacketIndex {
    #[inline]
    pub fn total_samples(&self) -> u64 {
        match self {
            Self::UniformPcm { total_samples, .. } => *total_samples,
            Self::Packets { total_samples, .. } => *total_samples,
        }
    }

    #[inline]
    pub fn encoder_delay(&self) -> u32 {
        match self {
            Self::UniformPcm { .. } => 0,
            Self::Packets { encoder_delay, .. } => *encoder_delay,
        }
    }

    #[inline]
    pub fn packet_count(&self) -> usize {
        match self {
            Self::UniformPcm { .. } => 0,
            Self::Packets { entries, .. } => entries.len(),
        }
    }

    /// Find the packet index covering `raw_sample` in O(log N).
    #[inline]
    pub fn find_packet(&self, raw_sample: u64) -> Option<usize> {
        let Self::Packets { entries, .. } = self else {
            return None;
        };
        if entries.is_empty() {
            return None;
        }
        // `partition_point` returns the first entry with `sample_start > raw_sample`.
        let next = entries.partition_point(|e| e.sample_start <= raw_sample);
        if next == 0 {
            Some(0)
        } else {
            Some(next - 1)
        }
    }
}
