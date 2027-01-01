//! PaintTool SAI 1.x encrypted Virtual File System (VFS) reader.
//!
//! Supports all four VFS revisions observed in PaintTool SAI 1.2.6 and SAI 2:
//! - [`Sai1VfsVersion::Vfs0002`] (`VFS-0002`, standard SAI 1.1 / 1.2 `.sai`)
//! - [`Sai1VfsVersion::Vfs0001`] (`VFS-0001`)
//! - [`Sai1VfsVersion::Vfs0000`] (`VFS-0000`)
//! - [`Sai1VfsVersion::LegacyV1`] (`SCDF` / `FSIF`, early SAI 1.0)

use std::collections::HashMap;

use crate::Error;
use crate::sai1::keys::{KEY_SAI, KEY_SSD, KEY_V1_DATA};

/// VFS container revision for SAI 1.x files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sai1VfsVersion {
    /// Early SAI 1.0 format (`SCDF` or `FSIF`).
    LegacyV1,
    /// `VFS-0000`.
    Vfs0000,
    /// `VFS-0001`.
    Vfs0001,
    /// `VFS-0002` (standard SAI 1.1 / 1.2 format).
    Vfs0002,
}

/// Entry type inside a SAI1 VFS directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    Directory,
    File,
}

/// Metadata for a single file or directory inside a SAI1 VFS.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VfsEntry {
    pub name: String,
    pub kind: EntryKind,
    pub first_block: u32,
    pub size: u32,
    pub filetime: u64,
}

/// Decrypted view over a SAI 1.x VFS container.
pub struct Vfs<'a> {
    data: &'a [u8],
    version: Sai1VfsVersion,
    use_ssd_key: bool,
    block_size: usize,
    fat_mask: u32,
    total_blocks: u32,
    root_block: u32,
    root_size: u32,
    fat_cache: HashMap<u32, Vec<u8>>,
}

#[inline]
fn sum4(table: &[u32; 256], key: u32) -> u32 {
    table[((key >> 24) & 0xff) as usize]
        .wrapping_add(table[((key >> 16) & 0xff) as usize])
        .wrapping_add(table[((key >> 8) & 0xff) as usize])
        .wrapping_add(table[(key & 0xff) as usize])
}

/// VFS-0002 (`param_2 == 4`) block decryption (`FUN_14012d0e0`).
pub(crate) fn decrypt_v4(table: &[u32; 256], buf: &mut [u8], block_idx: u32, seed: u32) {
    let mut state = block_idx.wrapping_add(seed);
    for chunk in buf.as_chunks_mut::<4>().0 {
        let word = u32::from_le_bytes(*chunk);
        let k = state ^ sum4(table, state);
        state = k.wrapping_add(word);
        *chunk = word.wrapping_sub(k).to_le_bytes();
    }
}

/// VFS v1/v2/v3 header & FAT block decryption (`FUN_14012d1d0`).
pub(crate) fn decrypt_v123_header(table: &[u32; 256], buf: &mut [u8], mut key: u32) {
    for chunk in buf.as_chunks_mut::<4>().0 {
        let orig = u32::from_le_bytes(*chunk);
        let mixed = sum4(table, key) ^ orig ^ key;
        *chunk = mixed.rotate_left(16).to_le_bytes();
        key = orig;
    }
}

/// VFS v1/v2/v3 data block decryption (`FUN_14012d2b0`).
pub(crate) fn decrypt_v123_data(table: &[u32; 256], buf: &mut [u8], mut key: u32) {
    for chunk in buf.as_chunks_mut::<4>().0 {
        let orig = u32::from_le_bytes(*chunk);
        let mask = sum4(table, key) ^ key;
        *chunk = orig.wrapping_sub(mask).to_le_bytes();
        key = orig;
    }
}

fn xor_rot_checksum(words: &[[u8; 4]], or_bit: u32) -> u32 {
    let mut acc = 0u32;
    for &chunk in words {
        acc = acc.rotate_left(1) ^ u32::from_le_bytes(chunk);
    }
    acc | or_bit
}

/// Compute data-block checksum (`FUN_14012cff0`).
pub(crate) fn data_checksum(buf: &[u8], or_bit: u32) -> u32 {
    xor_rot_checksum(buf.as_chunks::<4>().0, or_bit)
}

/// Compute FAT-block checksum (`FUN_14012cfb0`, skips word 0).
pub(crate) fn fat_checksum(buf: &[u8], or_bit: u32) -> u32 {
    let words = buf.as_chunks::<4>().0;
    xor_rot_checksum(words.get(1..).unwrap_or(&[]), or_bit)
}

#[inline]
fn u32_le(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(buf[off..off + 4].try_into().unwrap())
}

fn header_table(use_ssd_key: bool) -> &'static [u32; 256] {
    if use_ssd_key { &KEY_SSD } else { &KEY_SAI }
}

fn data_table(version: Sai1VfsVersion, use_ssd_key: bool) -> &'static [u32; 256] {
    match version {
        Sai1VfsVersion::LegacyV1 => &KEY_V1_DATA,
        Sai1VfsVersion::Vfs0000 | Sai1VfsVersion::Vfs0001 => header_table(use_ssd_key),
        Sai1VfsVersion::Vfs0002 => &KEY_SAI,
    }
}

fn decrypt_data_block_bytes(
    version: Sai1VfsVersion,
    use_ssd_key: bool,
    block_idx: u32,
    key: u32,
    buf: &mut [u8],
) {
    let hdr_tbl = header_table(use_ssd_key);
    let dat_tbl = data_table(version, use_ssd_key);
    match version {
        Sai1VfsVersion::LegacyV1 => {
            decrypt_v123_header(hdr_tbl, buf, block_idx);
            decrypt_v123_data(dat_tbl, buf, key);
        }
        Sai1VfsVersion::Vfs0000 | Sai1VfsVersion::Vfs0001 => {
            decrypt_v123_data(dat_tbl, buf, key);
        }
        Sai1VfsVersion::Vfs0002 => {
            decrypt_v4(dat_tbl, buf, block_idx, key);
        }
    }
}

fn probe_version(
    data: &[u8],
    version: Sai1VfsVersion,
    use_ssd_key: bool,
) -> Option<(usize, u32, u32, u32)> {
    if data.len() < 0x100 {
        return None;
    }
    let mut hdr = [0u8; 16];
    hdr.copy_from_slice(&data[0..16]);
    let hdr_tbl = header_table(use_ssd_key);
    match version {
        Sai1VfsVersion::Vfs0002 => decrypt_v4(&KEY_SAI, &mut hdr, 0, 0),
        _ => decrypt_v123_header(hdr_tbl, &mut hdr, 0),
    }

    let block_size = u32_le(&hdr, 4) as usize;
    if !block_size.is_power_of_two() || !(0x80..=0x1000).contains(&block_size) {
        return None;
    }
    let block1_seed = u32_le(&hdr, 8);
    let sb_end = block_size.checked_add(0x80)?;
    if data.len() < sb_end {
        return None;
    }
    let mut sb = [0u8; 0x80];
    sb.copy_from_slice(&data[block_size..sb_end]);
    decrypt_data_block_bytes(version, use_ssd_key, 1, block1_seed, &mut sb);

    let magic_ok = match version {
        Sai1VfsVersion::LegacyV1 => {
            let expected = if use_ssd_key { b"FSIF" } else { b"SCDF" };
            &sb[4..8] == expected
        }
        Sai1VfsVersion::Vfs0000 => &sb[8..16] == b"VFS-0000",
        Sai1VfsVersion::Vfs0001 => &sb[8..16] == b"VFS-0001",
        Sai1VfsVersion::Vfs0002 => &sb[8..16] == b"VFS-0002",
    };
    if !magic_ok {
        return None;
    }

    let total_blocks = match version {
        Sai1VfsVersion::LegacyV1 => u32_le(&sb, 0x0c),
        _ => u32_le(&sb, 0x14),
    };
    let root_block = u32_le(&sb, 0x68);
    let root_size = u32_le(&sb, 0x6c);
    Some((block_size, total_blocks, root_block, root_size))
}

impl<'a> Vfs<'a> {
    /// Detect the VFS revision and open a SAI 1.x container.
    pub fn open(data: &'a [u8]) -> Result<Self, Error> {
        let candidates = [
            (Sai1VfsVersion::Vfs0002, false),
            (Sai1VfsVersion::Vfs0001, false),
            (Sai1VfsVersion::Vfs0000, false),
            (Sai1VfsVersion::LegacyV1, false),
            (Sai1VfsVersion::Vfs0001, true),
            (Sai1VfsVersion::Vfs0000, true),
            (Sai1VfsVersion::LegacyV1, true),
        ];

        for (version, use_ssd_key) in candidates {
            if let Some((block_size, total_blocks, root_block, root_size)) =
                probe_version(data, version, use_ssd_key)
            {
                let blocks_per_fat = (block_size / 8) as u32;
                let fat_mask = blocks_per_fat - 1;
                let file_blocks = (data.len() / block_size) as u32;
                let effective_total = total_blocks.max(file_blocks);
                return Ok(Self {
                    data,
                    version,
                    use_ssd_key,
                    block_size,
                    fat_mask,
                    total_blocks: effective_total,
                    root_block,
                    root_size,
                    fat_cache: HashMap::new(),
                });
            }
        }
        Err(Error::InvalidMagic)
    }

    pub fn version(&self) -> Sai1VfsVersion {
        self.version
    }

    pub fn block_size(&self) -> usize {
        self.block_size
    }

    fn or_bit(&self) -> u32 {
        match self.version {
            Sai1VfsVersion::LegacyV1 => 0,
            _ => 1,
        }
    }

    fn read_raw_block(&self, block_idx: u32) -> Result<Vec<u8>, Error> {
        let off = (block_idx as usize)
            .checked_mul(self.block_size)
            .ok_or(Error::UnexpectedEof)?;
        let end = off
            .checked_add(self.block_size)
            .ok_or(Error::UnexpectedEof)?;
        if end > self.data.len() {
            return Err(Error::UnexpectedEof);
        }
        Ok(self.data[off..end].to_vec())
    }

    fn read_fat_entry(&mut self, block_idx: u32) -> Result<(u32, u32), Error> {
        let fat_block_idx = block_idx & !self.fat_mask;
        if !self.fat_cache.contains_key(&fat_block_idx) {
            let mut raw = self.read_raw_block(fat_block_idx)?;
            let hdr_tbl = header_table(self.use_ssd_key);
            match self.version {
                Sai1VfsVersion::Vfs0002 => decrypt_v4(&KEY_SAI, &mut raw, fat_block_idx, 0),
                Sai1VfsVersion::Vfs0001 => {
                    if (fat_block_idx & 0x1ff) == 0 {
                        decrypt_v123_header(hdr_tbl, &mut raw, fat_block_idx);
                    }
                }
                Sai1VfsVersion::Vfs0000 => {
                    if (fat_block_idx & 0xfff) == 0 {
                        decrypt_v123_header(hdr_tbl, &mut raw, fat_block_idx);
                    }
                }
                Sai1VfsVersion::LegacyV1 => {
                    decrypt_v123_header(hdr_tbl, &mut raw, fat_block_idx);
                }
            }
            let stored = u32_le(&raw, 0);
            if stored != 0 {
                let computed = fat_checksum(&raw, self.or_bit());
                if stored != computed {
                    return Err(Error::CorruptData(format!(
                        "SAI1 FAT block {fat_block_idx} checksum mismatch"
                    )));
                }
            }
            self.fat_cache.insert(fat_block_idx, raw);
        }
        let fat_buf = &self.fat_cache[&fat_block_idx];
        let slot = (block_idx & self.fat_mask) as usize * 8;
        let key = u32_le(fat_buf, slot);
        let next = u32_le(fat_buf, slot + 4);
        Ok((key, next))
    }

    fn read_data_block(&mut self, block_idx: u32) -> Result<(Vec<u8>, u32), Error> {
        if (block_idx & self.fat_mask) == 0 || block_idx >= self.total_blocks {
            return Err(Error::CorruptData(format!(
                "invalid SAI1 VFS block index {block_idx}"
            )));
        }
        let (key, next) = self.read_fat_entry(block_idx)?;
        let mut buf = self.read_raw_block(block_idx)?;
        decrypt_data_block_bytes(self.version, self.use_ssd_key, block_idx, key, &mut buf);
        if self.version == Sai1VfsVersion::Vfs0002 {
            let computed = data_checksum(&buf, self.or_bit());
            if computed != key {
                return Err(Error::CorruptData(format!(
                    "SAI1 data block {block_idx} checksum mismatch"
                )));
            }
        }
        Ok((buf, next))
    }

    fn read_stream(&mut self, first_block: u32, size: u32) -> Result<Vec<u8>, Error> {
        let size = size as usize;
        if size == 0 {
            return Ok(Vec::new());
        }
        if size > self.data.len() {
            return Err(Error::UnexpectedEof);
        }
        let mut out = Vec::with_capacity(size);
        let mut visited = std::collections::HashSet::new();
        let mut cur = first_block;
        while out.len() < size {
            if cur == 0 {
                return Err(Error::UnexpectedEof);
            }
            if !visited.insert(cur) {
                return Err(Error::CorruptData("SAI1 VFS block chain loop".into()));
            }
            let (block, next) = self.read_data_block(cur)?;
            let take = (size - out.len()).min(self.block_size);
            out.extend_from_slice(&block[..take]);
            cur = next;
        }
        Ok(out)
    }

    fn parse_dir_entries(buf: &[u8]) -> Vec<VfsEntry> {
        let mut entries = Vec::new();
        for slot in buf.as_chunks::<0x40>().0 {
            let flags = u32_le(slot, 0);
            if flags == 0 {
                continue;
            }
            let name_bytes = &slot[4..36];
            let end = name_bytes
                .iter()
                .position(|&b| b == 0)
                .unwrap_or(name_bytes.len());
            let name = String::from_utf8_lossy(&name_bytes[..end]).into_owned();
            let entry_type = u16::from_le_bytes([slot[0x26], slot[0x27]]);
            let kind = if (entry_type & 0x10) != 0 {
                EntryKind::Directory
            } else {
                EntryKind::File
            };
            let first_block = u32_le(slot, 0x28);
            let size = u32_le(slot, 0x2c);
            let filetime = u64::from_le_bytes(slot[0x30..0x38].try_into().unwrap());
            entries.push(VfsEntry {
                name,
                kind,
                first_block,
                size,
                filetime,
            });
        }
        entries
    }

    /// List entries inside a directory path (e.g. `"/"`, `"/layers"`).
    pub fn list_dir(&mut self, path: &str) -> Result<Vec<VfsEntry>, Error> {
        let trimmed = path.trim_matches('/');
        if trimmed.is_empty() {
            let buf = self.read_stream(self.root_block, self.root_size)?;
            return Ok(Self::parse_dir_entries(&buf));
        }
        let entry = self.find_entry(trimmed)?;
        if entry.kind != EntryKind::Directory {
            return Err(Error::CorruptData(format!("{path} is not a directory")));
        }
        let buf = self.read_stream(entry.first_block, entry.size)?;
        Ok(Self::parse_dir_entries(&buf))
    }

    fn find_entry(&mut self, trimmed_path: &str) -> Result<VfsEntry, Error> {
        let mut dir_block = self.root_block;
        let mut dir_size = self.root_size;
        let parts: Vec<&str> = trimmed_path.split('/').filter(|s| !s.is_empty()).collect();
        for (idx, part) in parts.iter().enumerate() {
            let buf = self.read_stream(dir_block, dir_size)?;
            let entries = Self::parse_dir_entries(&buf);
            let found = entries
                .into_iter()
                .find(|e| e.name == *part)
                .ok_or_else(|| Error::MissingEntry(format!("/{trimmed_path}")))?;
            if idx + 1 == parts.len() {
                return Ok(found);
            }
            if found.kind != EntryKind::Directory {
                return Err(Error::MissingEntry(format!("/{trimmed_path}")));
            }
            dir_block = found.first_block;
            dir_size = found.size;
        }
        Err(Error::MissingEntry(format!("/{trimmed_path}")))
    }

    /// Read the complete bytes of a virtual file (e.g. `"/canvas"`, `"/laytbl"`).
    pub fn read_file(&mut self, path: &str) -> Result<Vec<u8>, Error> {
        let trimmed = path.trim_matches('/');
        let entry = self.find_entry(trimmed)?;
        if entry.kind != EntryKind::File {
            return Err(Error::CorruptData(format!("{path} is a directory")));
        }
        self.read_stream(entry.first_block, entry.size)
    }

    /// Read a virtual file if present, returning `Ok(None)` when absent.
    pub fn read_file_optional(&mut self, path: &str) -> Result<Option<Vec<u8>>, Error> {
        match self.read_file(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(Error::MissingEntry(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }
}
