use std::collections::HashMap;
use std::io::SeekFrom;
use std::sync::Mutex;

use crate::ReadSeek;

const MAGIC_FILE: &[u8; 8] = b"CSFCHUNK";
const MAGIC_HEAD: &[u8; 8] = b"CHNKHead";
const MAGIC_EXTA: &[u8; 8] = b"CHNKExta";
const MAGIC_SQLI: &[u8; 8] = b"CHNKSQLi";
const MAGIC_FOOT: &[u8; 8] = b"CHNKFoot";

const MAX_SQLITE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_BLOCK_BYTES: u64 = 512 * 1024 * 1024;
const MAX_EXTERNAL_ID_LEN: u64 = 256;

#[derive(Clone, Copy, Debug)]
pub struct ExternalBlock {
    pub offset: u64,
    pub len: u64,
}

pub struct Envelope {
    pub sqli_bytes: Vec<u8>,
    pub external_blocks: HashMap<Vec<u8>, ExternalBlock>,
}

pub fn normalize_external_id(id: &[u8]) -> Vec<u8> {
    let end = id.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
    id[..end].to_vec()
}

fn stream_len(reader: &mut dyn ReadSeek) -> Result<u64, String> {
    reader
        .seek(SeekFrom::End(0))
        .map_err(|e| format!("failed to determine CLIP stream length: {e}"))
}

fn seek_to(reader: &mut dyn ReadSeek, pos: u64) -> Result<(), String> {
    reader
        .seek(SeekFrom::Start(pos))
        .map(|_| ())
        .map_err(|e| format!("failed to seek CLIP stream to {pos}: {e}"))
}

fn read_exact_bytes(reader: &mut dyn ReadSeek, buf: &mut [u8]) -> Result<(), String> {
    reader
        .read_exact(buf)
        .map_err(|e| format!("unexpected end of CLIP stream: {e}"))
}

fn read_array<const N: usize>(reader: &mut dyn ReadSeek) -> Result<[u8; N], String> {
    let mut buf = [0u8; N];
    read_exact_bytes(reader, &mut buf)?;
    Ok(buf)
}

fn read_u64_be(reader: &mut dyn ReadSeek) -> Result<u64, String> {
    Ok(u64::from_be_bytes(read_array::<8>(reader)?))
}

fn read_vec(
    reader: &mut dyn ReadSeek,
    len: u64,
    limit: u64,
    label: &str,
) -> Result<Vec<u8>, String> {
    if len > limit {
        return Err(format!("CLIP {label} exceeds size limit ({len} bytes)"));
    }
    let size = usize::try_from(len).map_err(|_| format!("CLIP {label} size overflow"))?;
    let mut out = Vec::new();
    out.try_reserve_exact(size)
        .map_err(|e| format!("could not allocate CLIP {label}: {e}"))?;
    out.resize(size, 0);
    read_exact_bytes(reader, &mut out)?;
    Ok(out)
}

fn checked_end(start: u64, len: u64, total_len: u64, label: &str) -> Result<u64, String> {
    let end = start
        .checked_add(len)
        .ok_or_else(|| format!("CLIP {label} offset overflow"))?;
    if end > total_len {
        return Err(format!(
            "CLIP {label} extends past end of file ({end} > {total_len})"
        ));
    }
    Ok(end)
}

fn parse_exta_payload(
    reader: &mut dyn ReadSeek,
    payload_start: u64,
    payload_len: u64,
    total_len: u64,
) -> Result<(Vec<u8>, ExternalBlock), String> {
    let payload_end = checked_end(payload_start, payload_len, total_len, "CHNKExta")?;
    if payload_len < 16 {
        return Err(format!(
            "truncated CLIP CHNKExta chunk ({payload_len} bytes)"
        ));
    }
    let id_len = read_u64_be(reader)?;
    if id_len == 0 || id_len > MAX_EXTERNAL_ID_LEN || id_len > payload_len - 16 {
        return Err(format!("invalid CLIP CHNKExta external ID length {id_len}"));
    }
    let raw_id = read_vec(reader, id_len, MAX_EXTERNAL_ID_LEN, "external ID")?;
    let data_len = read_u64_be(reader)?;
    let data_start = payload_start
        .checked_add(8)
        .and_then(|v| v.checked_add(id_len))
        .and_then(|v| v.checked_add(8))
        .ok_or("CLIP CHNKExta data offset overflow")?;
    let _ = checked_end(data_start, data_len, payload_end, "CHNKExta data")?;
    Ok((
        normalize_external_id(&raw_id),
        ExternalBlock {
            offset: data_start,
            len: data_len,
        },
    ))
}

pub fn read_external_at(
    reader: &mut dyn ReadSeek,
    chunk_offset: u64,
) -> Result<(Vec<u8>, ExternalBlock), String> {
    let total_len = stream_len(reader)?;
    if chunk_offset
        .checked_add(16)
        .is_none_or(|end| end > total_len)
    {
        return Err(format!("CLIP CHNKExta offset {chunk_offset} out of range"));
    }
    seek_to(reader, chunk_offset)?;
    let magic = read_array::<8>(reader)?;
    if &magic != MAGIC_EXTA {
        return Err("invalid CLIP CHNKExta signature at ExternalChunk offset".into());
    }
    let payload_len = read_u64_be(reader)?;
    parse_exta_payload(reader, chunk_offset + 16, payload_len, total_len)
}

pub fn scan_envelope(reader: &mut dyn ReadSeek) -> Result<Envelope, String> {
    let total_len = stream_len(reader)?;
    if total_len < 32 {
        return Err("not a Clip Studio Paint file (file too small)".into());
    }
    seek_to(reader, 0)?;

    let magic = read_array::<8>(reader)?;
    if &magic != MAGIC_FILE {
        return Err("not a Clip Studio Paint file (missing CSFCHUNK header)".into());
    }
    let _declared_size = read_u64_be(reader)?;
    let head_offset = read_u64_be(reader)?;
    if head_offset < 24
        || head_offset
            .checked_add(16)
            .is_none_or(|end| end > total_len)
    {
        return Err(format!("invalid CLIP CHNKHead offset {head_offset}"));
    }

    let mut pos = head_offset;
    let mut sqli_loc: Option<(u64, u64)> = None;
    let mut head_sqli_offset: Option<u64> = None;
    let mut external_blocks = HashMap::new();

    while pos.checked_add(16).is_some_and(|end| end <= total_len) {
        seek_to(reader, pos)?;
        let chunk_magic = read_array::<8>(reader)?;
        let chunk_len = read_u64_be(reader)?;
        let payload_start = pos + 16;
        let next_pos = checked_end(payload_start, chunk_len, total_len, "chunk")?;

        if &chunk_magic == MAGIC_HEAD {
            if chunk_len < 40 {
                return Err(format!("truncated CLIP CHNKHead chunk ({chunk_len} bytes)"));
            }
            let version = read_u64_be(reader)?;
            if (version & 0xff00) > 0x100 {
                return Err(format!("unsupported CLIP container version {version:#x}"));
            }
            let sqli_off = read_u64_be(reader)?;
            let uuid_len = read_u64_be(reader)?;
            if uuid_len != 16 {
                return Err(format!("unexpected CLIP header UUID length {uuid_len}"));
            }
            head_sqli_offset = Some(sqli_off);
        } else if &chunk_magic == MAGIC_EXTA {
            let (id, block) = parse_exta_payload(reader, payload_start, chunk_len, total_len)?;
            external_blocks.insert(id, block);
        } else if &chunk_magic == MAGIC_SQLI {
            sqli_loc = Some((payload_start, chunk_len));
        } else if &chunk_magic == MAGIC_FOOT {
            break;
        } else if !chunk_magic.starts_with(b"CHNK") {
            return Err(format!(
                "unexpected CLIP chunk marker {:?} at offset {pos}",
                String::from_utf8_lossy(&chunk_magic)
            ));
        }

        pos = next_pos;
    }

    let (sqli_start, sqli_len) = match sqli_loc {
        Some(loc) => loc,
        None => {
            let sqli_off = head_sqli_offset.ok_or("missing CLIP CHNKHead/CHNKSQLi chunks")?;
            if sqli_off.checked_add(16).is_none_or(|end| end > total_len) {
                return Err(format!("invalid CLIP CHNKSQLi offset {sqli_off}"));
            }
            seek_to(reader, sqli_off)?;
            let magic = read_array::<8>(reader)?;
            if &magic != MAGIC_SQLI {
                return Err("missing CLIP CHNKSQLi chunk at header offset".into());
            }
            let len = read_u64_be(reader)?;
            let _ = checked_end(sqli_off + 16, len, total_len, "CHNKSQLi")?;
            (sqli_off + 16, len)
        }
    };

    seek_to(reader, sqli_start)?;
    let sqli_bytes = read_vec(reader, sqli_len, MAX_SQLITE_BYTES, "SQLite database")?;

    Ok(Envelope {
        sqli_bytes,
        external_blocks,
    })
}

pub fn read_block(
    reader: &Mutex<Box<dyn ReadSeek>>,
    block: ExternalBlock,
) -> Result<Vec<u8>, String> {
    let mut guard = reader
        .lock()
        .map_err(|_| "CLIP reader mutex poisoned".to_string())?;
    let total_len = stream_len(guard.as_mut())?;
    let _ = checked_end(block.offset, block.len, total_len, "external block")?;
    seek_to(guard.as_mut(), block.offset)?;
    read_vec(guard.as_mut(), block.len, MAX_BLOCK_BYTES, "external block")
}
