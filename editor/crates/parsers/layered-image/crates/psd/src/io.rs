use std::io::{Read, Seek, SeekFrom};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Endian {
    Big,
    Little,
}

impl Endian {
    #[inline]
    pub(crate) fn flip(self) -> Self {
        match self {
            Self::Big => Self::Little,
            Self::Little => Self::Big,
        }
    }

    #[inline]
    pub(crate) fn u16_from_bytes(self, b: [u8; 2]) -> u16 {
        match self {
            Self::Big => u16::from_be_bytes(b),
            Self::Little => u16::from_le_bytes(b),
        }
    }

    #[inline]
    pub(crate) fn i16_from_bytes(self, b: [u8; 2]) -> i16 {
        match self {
            Self::Big => i16::from_be_bytes(b),
            Self::Little => i16::from_le_bytes(b),
        }
    }

    #[inline]
    pub(crate) fn u32_from_bytes(self, b: [u8; 4]) -> u32 {
        match self {
            Self::Big => u32::from_be_bytes(b),
            Self::Little => u32::from_le_bytes(b),
        }
    }

    #[inline]
    pub(crate) fn i32_from_bytes(self, b: [u8; 4]) -> i32 {
        match self {
            Self::Big => i32::from_be_bytes(b),
            Self::Little => i32::from_le_bytes(b),
        }
    }

    #[inline]
    pub(crate) fn u64_from_bytes(self, b: [u8; 8]) -> u64 {
        match self {
            Self::Big => u64::from_be_bytes(b),
            Self::Little => u64::from_le_bytes(b),
        }
    }

    #[inline]
    pub(crate) fn f32_from_bytes(self, b: [u8; 4]) -> f32 {
        match self {
            Self::Big => f32::from_be_bytes(b),
            Self::Little => f32::from_le_bytes(b),
        }
    }

    #[inline]
    pub(crate) fn u16_to_bytes(self, v: u16) -> [u8; 2] {
        match self {
            Self::Big => v.to_be_bytes(),
            Self::Little => v.to_le_bytes(),
        }
    }

    #[inline]
    pub(crate) fn u32_to_bytes(self, v: u32) -> [u8; 4] {
        match self {
            Self::Big => v.to_be_bytes(),
            Self::Little => v.to_le_bytes(),
        }
    }

    pub(crate) fn read_u16(self, r: &mut impl Read) -> Result<u16, String> {
        Ok(self.u16_from_bytes(read_array(r)?))
    }

    pub(crate) fn read_i16(self, r: &mut impl Read) -> Result<i16, String> {
        Ok(self.i16_from_bytes(read_array(r)?))
    }

    pub(crate) fn read_u32(self, r: &mut impl Read) -> Result<u32, String> {
        Ok(self.u32_from_bytes(read_array(r)?))
    }

    pub(crate) fn read_i32(self, r: &mut impl Read) -> Result<i32, String> {
        Ok(self.i32_from_bytes(read_array(r)?))
    }

    pub(crate) fn read_u64(self, r: &mut impl Read) -> Result<u64, String> {
        Ok(self.u64_from_bytes(read_array(r)?))
    }

    pub(crate) fn read_len(self, r: &mut impl Read, wide: bool) -> Result<u64, String> {
        if wide {
            self.read_u64(r)
        } else {
            Ok(u64::from(self.read_u32(r)?))
        }
    }
}

pub(crate) fn read_array<const N: usize>(r: &mut impl Read) -> Result<[u8; N], String> {
    let mut buf = [0u8; N];
    r.read_exact(&mut buf)
        .map_err(|e| format!("unexpected end of PSD data: {e}"))?;
    Ok(buf)
}

pub(crate) fn read_u8(r: &mut impl Read) -> Result<u8, String> {
    Ok(read_array::<1>(r)?[0])
}

pub(crate) use shrimply_layered_image_common::io::read_exact_vec as read_vec;

pub(crate) fn stream_pos(r: &mut impl Seek) -> Result<u64, String> {
    r.stream_position()
        .map_err(|e| format!("PSD seek error: {e}"))
}

pub(crate) fn seek_to(r: &mut impl Seek, pos: u64) -> Result<(), String> {
    r.seek(SeekFrom::Start(pos))
        .map_err(|e| format!("PSD seek error: {e}"))?;
    Ok(())
}

pub(crate) fn stream_len(r: &mut impl Seek) -> Result<u64, String> {
    let cur = stream_pos(r)?;
    let end = r
        .seek(SeekFrom::End(0))
        .map_err(|e| format!("PSD seek error: {e}"))?;
    seek_to(r, cur)?;
    Ok(end)
}

pub(crate) fn checked_end(start: u64, len: u64, limit: u64) -> Result<u64, String> {
    let end = start
        .checked_add(len)
        .ok_or_else(|| "PSD section offset overflow".to_string())?;
    if end > limit {
        return Err("PSD section extends past end of data".into());
    }
    Ok(end)
}

pub(crate) fn is_tagged_sig(sig: [u8; 4]) -> bool {
    matches!(&sig, b"8BIM" | b"8B64" | b"MIB8" | b"46B8")
}

/// Photoshop TIFFs can store each four-character code as a little-endian word.
pub(crate) fn tagged_key(sig: [u8; 4], mut key: [u8; 4]) -> [u8; 4] {
    if matches!(&sig, b"MIB8" | b"46B8") {
        key.reverse();
    }
    key
}

pub(crate) fn is_psb_64bit_block(key: [u8; 4]) -> bool {
    matches!(
        &key,
        b"LMsk"
            | b"Lr16"
            | b"Lr32"
            | b"Layr"
            | b"Mt16"
            | b"Mt32"
            | b"Mtrn"
            | b"Alph"
            | b"FMsk"
            | b"lnk2"
            | b"lnk3"
            | b"lnkE"
            | b"cinf"
            | b"extn"
            | b"FEid"
            | b"FXid"
            | b"PxSD"
            | b"Txt2"
            | b"pths"
            | b"anFX"
    )
}

pub(crate) fn is_wide_tagged_block(sig: [u8; 4], key: [u8; 4], is_psb: bool) -> bool {
    matches!(&sig, b"8B64" | b"46B8") || (is_psb && is_psb_64bit_block(key))
}

/// Advance past a tagged block's padding to reach the next `8BIM`/`8B64` signature (2- or 4-byte aligned).
pub(crate) fn align_tagged_block(
    r: &mut (impl Read + Seek),
    block_end: u64,
    block_len: u64,
    limit: u64,
    prefer_4byte: bool,
) -> Result<u64, String> {
    let pad2 = block_len & 1;
    let pad4 = (4 - (block_len & 3)) & 3;
    let try_order = if prefer_4byte {
        [pad4, pad2, 0]
    } else {
        [pad2, pad4, 0]
    };
    for pad in try_order {
        let Some(next) = block_end.checked_add(pad) else {
            continue;
        };
        if next == limit {
            seek_to(r, next)?;
            return Ok(next);
        }
        if next + 4 <= limit {
            seek_to(r, next)?;
            let sig = read_array::<4>(r)?;
            if is_tagged_sig(sig) {
                seek_to(r, next)?;
                return Ok(next);
            }
        }
    }
    let fallback = block_end
        .saturating_add(if prefer_4byte { pad4 } else { pad2 })
        .min(limit);
    seek_to(r, fallback)?;
    Ok(fallback)
}
