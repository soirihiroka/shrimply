//! Bounds-checked little-endian binary reader and string decoders.

use crate::Error;

pub(crate) type TlvRecord<'a> = ([u8; 4], &'a [u8]);

/// Bounds-checked cursor over a byte slice.
#[derive(Clone, Copy)]
pub(crate) struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    pub fn rest(&self) -> &'a [u8] {
        &self.data[self.pos..]
    }

    pub fn seek(&mut self, pos: usize) -> Result<(), Error> {
        if pos > self.data.len() {
            return Err(Error::UnexpectedEof);
        }
        self.pos = pos;
        Ok(())
    }

    pub fn skip(&mut self, n: usize) -> Result<(), Error> {
        let next = self.pos.checked_add(n).ok_or(Error::UnexpectedEof)?;
        if next > self.data.len() {
            return Err(Error::UnexpectedEof);
        }
        self.pos = next;
        Ok(())
    }

    pub fn read_bytes(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let end = self.pos.checked_add(n).ok_or(Error::UnexpectedEof)?;
        if end > self.data.len() {
            return Err(Error::UnexpectedEof);
        }
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    pub fn read_array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let slice = self.read_bytes(N)?;
        let mut out = [0u8; N];
        out.copy_from_slice(slice);
        Ok(out)
    }

    pub fn read_u8(&mut self) -> Result<u8, Error> {
        Ok(self.read_array::<1>()?[0])
    }

    pub fn read_u16_le(&mut self) -> Result<u16, Error> {
        Ok(u16::from_le_bytes(self.read_array::<2>()?))
    }

    pub fn read_u32_le(&mut self) -> Result<u32, Error> {
        Ok(u32::from_le_bytes(self.read_array::<4>()?))
    }

    pub fn read_i32_le(&mut self) -> Result<i32, Error> {
        Ok(i32::from_le_bytes(self.read_array::<4>()?))
    }

    pub fn read_u64_le(&mut self) -> Result<u64, Error> {
        Ok(u64::from_le_bytes(self.read_array::<8>()?))
    }

    pub fn read_f64_le(&mut self) -> Result<f64, Error> {
        Ok(f64::from_le_bytes(self.read_array::<8>()?))
    }

    pub fn read_fourcc(&mut self) -> Result<[u8; 4], Error> {
        self.read_array::<4>()
    }

    /// Read the next `(tag, payload)` TLV record terminated by a zero tag (`[0; 4]`).
    pub fn read_tlv(&mut self) -> Result<Option<TlvRecord<'a>>, Error> {
        if self.remaining() < 4 {
            return Ok(None);
        }
        let tag = self.read_fourcc()?;
        if tag == [0, 0, 0, 0] {
            return Ok(None);
        }
        let len = self.read_u32_le()? as usize;
        let payload = self.read_bytes(len)?;
        Ok(Some((tag, payload)))
    }
}

/// Decode a UTF-16LE byte slice (up to the first NUL code unit) into a `String`.
pub(crate) fn decode_utf16le(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .take_while(|&u| u != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

/// Decode a NUL-terminated ANSI/Shift-JIS/UTF-8 string from SAI 1.x files.
pub(crate) fn decode_sai1_str(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let slice = &bytes[..end];
    if let Ok(utf8) = std::str::from_utf8(slice) {
        return utf8.to_owned();
    }
    let (decoded, _, _) = encoding_rs::SHIFT_JIS.decode(slice);
    decoded.into_owned()
}
