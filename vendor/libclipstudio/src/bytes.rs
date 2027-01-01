use std::io::Read;

use flate2::read::{DeflateDecoder, ZlibDecoder};

#[derive(Clone, Copy)]
pub struct BytesReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> BytesReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    pub fn pos(&self) -> usize {
        self.pos
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    pub fn seek(&mut self, pos: usize) -> Result<(), String> {
        if pos > self.data.len() {
            return Err("unexpected end of CLIP data".into());
        }
        self.pos = pos;
        Ok(())
    }

    pub fn skip(&mut self, n: usize) -> Result<(), String> {
        let next = self.pos.checked_add(n).ok_or("CLIP offset overflow")?;
        self.seek(next)
    }

    pub fn read_bytes(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.pos.checked_add(n).ok_or("CLIP offset overflow")?;
        if end > self.data.len() {
            return Err("unexpected end of CLIP data".into());
        }
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    pub fn read_array<const N: usize>(&mut self) -> Result<[u8; N], String> {
        let slice = self.read_bytes(N)?;
        let mut arr = [0u8; N];
        arr.copy_from_slice(slice);
        Ok(arr)
    }

    pub fn read_u32_be(&mut self) -> Result<u32, String> {
        Ok(u32::from_be_bytes(self.read_array()?))
    }
}

fn decompress_exact<R: Read>(
    reader: R,
    expected_len: usize,
    label: &str,
) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    out.try_reserve_exact(expected_len)
        .map_err(|e| format!("could not allocate {label} buffer: {e}"))?;
    let mut limited = reader.take((expected_len as u64).saturating_add(1));
    limited
        .read_to_end(&mut out)
        .map_err(|e| format!("{label} decompression failed: {e}"))?;
    if out.len() != expected_len {
        return Err(format!(
            "{label} output size mismatch: got {}, expected {expected_len}",
            out.len()
        ));
    }
    Ok(out)
}

pub fn zlib_decompress_exact(data: &[u8], expected_len: usize) -> Result<Vec<u8>, String> {
    decompress_exact(ZlibDecoder::new(data), expected_len, "zlib")
}

pub fn deflate_decompress_exact(data: &[u8], expected_len: usize) -> Result<Vec<u8>, String> {
    decompress_exact(DeflateDecoder::new(data), expected_len, "raw deflate")
}
