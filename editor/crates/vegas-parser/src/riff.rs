//! VEGAS uses Wave64-style chunks. A list and a leaf can share the same GUID.
use uuid::{Uuid, uuid};

const RIFF: Uuid = uuid!("66666972-912e-11cf-a5d6-28db04c10000");
const LIST: Uuid = uuid!("7473696c-912f-11cf-a5d6-28db04c10000");
const VEGAS: Uuid = uuid!("46c429ef-904a-11d2-8722-00c04f8edb8a");
const INVALID: &str = "Truncated or invalid VEGAS project record";

pub fn bytes<const N: usize>(data: &[u8], offset: usize) -> Result<[u8; N], String> {
    data.get(offset..)
        .and_then(|d| d.first_chunk())
        .copied()
        .ok_or_else(|| INVALID.into())
}

pub fn word(data: &[u8], offset: usize) -> Result<u32, String> {
    Ok(u32::from_le_bytes(bytes(data, offset)?))
}

// Fixed headers begin with the offset of the following variable-length data.
pub fn payload(data: &[u8]) -> Result<&[u8], String> {
    data.get(word(data, 0)? as usize..)
        .ok_or_else(|| INVALID.into())
}

pub fn string(data: &[u8], length_offset: usize) -> Result<String, String> {
    let len = word(data, length_offset)? as usize;
    let text = payload(data)?.get(..len).ok_or(INVALID)?;
    let (units, remainder) = text.as_chunks::<2>();
    if !remainder.is_empty() {
        return Err(INVALID.into());
    }
    char::decode_utf16(
        units
            .iter()
            .copied()
            .map(u16::from_le_bytes)
            .take_while(|&c| c != 0),
    )
    .collect::<Result<_, _>>()
    .map_err(|_| "Invalid UTF-16 in VEGAS project".into())
}

fn size(data: &[u8]) -> Result<usize, String> {
    usize::try_from(u64::from_le_bytes(bytes(data, 16)?)).map_err(|_| INVALID.into())
}

pub fn project(data: &[u8]) -> Result<&[u8], String> {
    if !data.starts_with(&RIFF.to_bytes_le()) || Uuid::from_bytes_le(bytes(data, 24)?) != VEGAS {
        return Err("Expected a VEGAS Pro .veg project".into());
    }
    if size(data)? != data.len() {
        return Err("Incorrect VEGAS project length".into());
    }
    Ok(&data[40..])
}

#[derive(PartialEq)]
pub enum Tag {
    List(Uuid),
    Leaf(Uuid),
}

pub fn children(mut data: &[u8], wanted: Tag) -> Result<Vec<&[u8]>, String> {
    let mut matches = Vec::new();
    while !data.is_empty() {
        let id = Uuid::from_bytes_le(bytes(data, 0)?);
        // Length includes the GUID and length field. Siblings start on 8-byte boundaries.
        let length = size(data)?;
        let body = data.get(24..length).ok_or(INVALID)?;
        let (tag, payload) = if id == LIST {
            let (kind, payload) = body.split_first_chunk().ok_or(INVALID)?;
            (Tag::List(Uuid::from_bytes_le(*kind)), payload)
        } else {
            (Tag::Leaf(id), body)
        };
        if tag == wanted {
            matches.push(payload);
        }
        data = data.get(length.next_multiple_of(8)..).ok_or(INVALID)?;
    }
    Ok(matches)
}

pub fn required<'a>(data: &'a [u8], tag: Tag, name: &str) -> Result<&'a [u8], String> {
    match children(data, tag)?.as_slice() {
        [body] => Ok(body),
        _ => Err(format!("Expected one VEGAS {name} record")),
    }
}
