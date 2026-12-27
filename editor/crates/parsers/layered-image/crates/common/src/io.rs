use flate2::read::{GzDecoder, ZlibDecoder};
use shrimply_asset::ReadSeek;
use std::io::{BufReader, Read};
use zip::ZipArchive;

pub const MAX_ZIP_ENTRY_BYTES: usize = 512 * 1024 * 1024;

pub type ZipArchiveReader = ZipArchive<BufReader<Box<dyn ReadSeek>>>;

pub fn read_exact_vec(reader: &mut (impl Read + ?Sized), len: usize) -> Result<Vec<u8>, String> {
    let mut bytes = crate::pixels::try_vec_zeroed(len)?;
    reader
        .read_exact(&mut bytes)
        .map_err(|e| format!("could not read {len} bytes: {e}"))?;
    Ok(bytes)
}

pub fn read_zip_file<R: Read>(
    file: zip::read::ZipFile<'_, R>,
    label: &str,
) -> Result<Vec<u8>, String> {
    let hint = usize::try_from(file.size())
        .unwrap_or(MAX_ZIP_ENTRY_BYTES)
        .min(MAX_ZIP_ENTRY_BYTES);
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(hint).map_err(|e| e.to_string())?;
    file.take(MAX_ZIP_ENTRY_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("could not read {label}: {error}"))?;
    if bytes.len() > MAX_ZIP_ENTRY_BYTES {
        return Err(format!("{label} exceeds maximum entry size"));
    }
    Ok(bytes)
}

pub fn read_zip_entry(archive: &mut ZipArchiveReader, name: &str) -> Result<Vec<u8>, String> {
    read_optional_zip_entry(archive, name)?.ok_or_else(|| format!("missing {name}"))
}

pub fn read_optional_zip_entry(
    archive: &mut ZipArchiveReader,
    name: &str,
) -> Result<Option<Vec<u8>>, String> {
    match archive.by_name(name) {
        Ok(file) => read_zip_file(file, name).map(Some),
        Err(zip::result::ZipError::FileNotFound) => Ok(None),
        Err(error) => Err(format!("could not open {name}: {error}")),
    }
}

pub fn parse_xml(bytes: &[u8]) -> Result<roxmltree::Document<'_>, String> {
    let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
    roxmltree::Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        },
    )
    .map_err(|e| e.to_string())
}

fn decompress_limited(reader: impl Read, max_len: usize, kind: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    reader
        .take((max_len as u64).saturating_add(1))
        .read_to_end(&mut out)
        .map_err(|e| format!("{kind} decompression failed: {e}"))?;
    if out.len() > max_len {
        return Err(format!("{kind} stream exceeds size limit"));
    }
    Ok(out)
}

fn decompress_exact(reader: impl Read, expected_len: usize, kind: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    out.try_reserve_exact(expected_len)
        .map_err(|e| e.to_string())?;
    reader
        .take((expected_len as u64).saturating_add(1))
        .read_to_end(&mut out)
        .map_err(|e| format!("{kind} decompression failed: {e}"))?;
    if out.len() != expected_len {
        return Err(format!(
            "{kind} output size mismatch: got {}, expected {expected_len}",
            out.len()
        ));
    }
    Ok(out)
}

pub fn zlib_decompress_exact(reader: impl Read, expected_len: usize) -> Result<Vec<u8>, String> {
    decompress_exact(ZlibDecoder::new(reader), expected_len, "zlib")
}

pub fn gzip_decompress(reader: impl Read, max_len: usize) -> Result<Vec<u8>, String> {
    decompress_limited(GzDecoder::new(reader), max_len, "gzip")
}

pub fn gzip_decompress_exact(reader: impl Read, expected_len: usize) -> Result<Vec<u8>, String> {
    decompress_exact(GzDecoder::new(reader), expected_len, "gzip")
}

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

    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    pub fn skip(&mut self, n: usize) -> Result<(), String> {
        let next = self.pos.checked_add(n).ok_or("offset overflow")?;
        if next > self.data.len() {
            return Err("unexpected end of data".into());
        }
        self.pos = next;
        Ok(())
    }

    pub fn read_bytes(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.pos.checked_add(n).ok_or("offset overflow")?;
        if end > self.data.len() {
            return Err("unexpected end of data".into());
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

    pub fn read_u8(&mut self) -> Result<u8, String> {
        Ok(self.read_array::<1>()?[0])
    }

    pub fn read_u32_be(&mut self) -> Result<u32, String> {
        Ok(u32::from_be_bytes(self.read_array()?))
    }

    pub fn read_u16_le(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.read_array()?))
    }

    pub fn read_i16_le(&mut self) -> Result<i16, String> {
        Ok(i16::from_le_bytes(self.read_array()?))
    }

    pub fn read_u32_le(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.read_array()?))
    }
}
