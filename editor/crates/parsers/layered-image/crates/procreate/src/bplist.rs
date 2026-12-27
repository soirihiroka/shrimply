use std::collections::HashMap;

pub type Dict = HashMap<String, PlistValue>;

#[derive(Debug, Clone)]
pub enum PlistValue {
    Null,
    Bool(bool),
    Int(i64),
    Real(f64),
    Data(Vec<u8>),
    String(String),
    Uid(u64),
    Array(Vec<PlistValue>),
    Dict(Dict),
}

impl PlistValue {
    pub fn as_dict(&self) -> Option<&Dict> {
        match self {
            Self::Dict(d) => Some(d),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[PlistValue]> {
        match self {
            Self::Array(a) => Some(a),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Self::Data(b) => Some(b),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            Self::Int(n) => Some(*n != 0),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Real(f) => Some(*f),
            Self::Int(n) => Some(*n as f64),
            _ => None,
        }
    }

    fn uid_index(&self) -> Option<usize> {
        match self {
            Self::Uid(u) => usize::try_from(*u).ok(),
            Self::Dict(d) if d.len() == 1 => d
                .get("CF$UID")
                .and_then(Self::as_i64)
                .and_then(|v| usize::try_from(v).ok()),
            _ => None,
        }
    }
}

const MAX_DEPTH: usize = 128;
const MAX_NODES: usize = 1_000_000;

struct Decoder<'a> {
    data: &'a [u8],
    offset_table_end: usize,
    ref_size: usize,
    offsets: Vec<usize>,
    visiting: Vec<usize>,
    nodes_decoded: usize,
}

impl<'a> Decoder<'a> {
    fn read_uint(slice: &[u8]) -> Result<u64, String> {
        if slice.is_empty() || slice.len() > 8 {
            return Err(format!("invalid bplist integer width {}", slice.len()));
        }
        let mut buf = [0u8; 8];
        buf[8 - slice.len()..].copy_from_slice(slice);
        Ok(u64::from_be_bytes(buf))
    }

    fn read_slice(&self, pos: &mut usize, len: usize) -> Result<&'a [u8], String> {
        let end = pos.checked_add(len).ok_or("bplist offset overflow")?;
        if end > self.offset_table_end {
            return Err("unexpected end of bplist object data".into());
        }
        let out = &self.data[*pos..end];
        *pos = end;
        Ok(out)
    }

    fn read_int_value(&self, info: u8, pos: &mut usize) -> Result<i64, String> {
        if info > 4 {
            return Err(format!("unsupported bplist integer size 2^{info}"));
        }
        let byte_len = 1usize << info;
        let bytes = self.read_slice(pos, byte_len)?;
        match byte_len {
            1 | 2 | 4 => Ok(Self::read_uint(bytes)? as i64),
            8 => Ok(i64::from_be_bytes(bytes.try_into().unwrap())),
            16 => {
                let v = i128::from_be_bytes(bytes.try_into().unwrap());
                i64::try_from(v).map_err(|_| "bplist 128-bit integer out of i64 range".into())
            }
            _ => unreachable!(),
        }
    }

    fn read_count(&self, info: u8, pos: &mut usize) -> Result<usize, String> {
        if info < 0x0F {
            return Ok(usize::from(info));
        }
        let marker = self.read_slice(pos, 1)?[0];
        if (marker >> 4) != 0x1 {
            return Err(format!(
                "expected integer count marker in bplist, found 0x{marker:02X}"
            ));
        }
        let count = self.read_int_value(marker & 0x0F, pos)?;
        usize::try_from(count).map_err(|_| "negative bplist object count".into())
    }

    fn read_ref(&self, pos: &mut usize) -> Result<usize, String> {
        let raw = Self::read_uint(self.read_slice(pos, self.ref_size)?)?;
        let idx = usize::try_from(raw).map_err(|_| "bplist object reference overflow")?;
        if idx >= self.offsets.len() {
            return Err(format!(
                "bplist object reference {idx} out of bounds ({})",
                self.offsets.len()
            ));
        }
        Ok(idx)
    }

    fn decode_object(&mut self, obj_idx: usize) -> Result<PlistValue, String> {
        if self.visiting.len() >= MAX_DEPTH {
            return Err("bplist nesting exceeds maximum depth".into());
        }
        if self.visiting.contains(&obj_idx) {
            return Err("cyclic bplist object reference".into());
        }
        self.nodes_decoded += 1;
        if self.nodes_decoded > MAX_NODES {
            return Err("bplist exceeds maximum decoded node budget".into());
        }

        let mut pos = self.offsets[obj_idx];
        let marker = self.read_slice(&mut pos, 1)?[0];
        let kind = marker >> 4;
        let info = marker & 0x0F;

        self.visiting.push(obj_idx);
        let result = match kind {
            0x0 => match info {
                0x00 | 0x0F => Ok(PlistValue::Null),
                0x08 => Ok(PlistValue::Bool(false)),
                0x09 => Ok(PlistValue::Bool(true)),
                _ => Err(format!(
                    "unsupported bplist primitive marker 0x{marker:02X}"
                )),
            },
            0x1 => self.read_int_value(info, &mut pos).map(PlistValue::Int),
            0x2 => match info {
                2 => {
                    let b = self.read_slice(&mut pos, 4)?;
                    Ok(PlistValue::Real(f64::from(f32::from_be_bytes(
                        b.try_into().unwrap(),
                    ))))
                }
                3 => {
                    let b = self.read_slice(&mut pos, 8)?;
                    Ok(PlistValue::Real(f64::from_be_bytes(b.try_into().unwrap())))
                }
                _ => Err(format!("unsupported bplist real size 2^{info}")),
            },
            0x3 => match info {
                3 => {
                    let b = self.read_slice(&mut pos, 8)?;
                    Ok(PlistValue::Real(f64::from_be_bytes(b.try_into().unwrap())))
                }
                _ => Err(format!("unsupported bplist date marker 0x{marker:02X}")),
            },
            0x4 => {
                let count = self.read_count(info, &mut pos)?;
                let bytes = self.read_slice(&mut pos, count)?;
                Ok(PlistValue::Data(bytes.to_vec()))
            }
            0x5 => {
                let count = self.read_count(info, &mut pos)?;
                let bytes = self.read_slice(&mut pos, count)?;
                let text = match std::str::from_utf8(bytes) {
                    Ok(s) => s.to_owned(),
                    Err(_) => bytes.iter().map(|&b| char::from(b)).collect(),
                };
                Ok(PlistValue::String(text))
            }
            0x6 => {
                let count = self.read_count(info, &mut pos)?;
                let byte_len = count
                    .checked_mul(2)
                    .ok_or("bplist UTF-16 string length overflow")?;
                let bytes = self.read_slice(&mut pos, byte_len)?;
                let units: Vec<u16> = bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&pair| u16::from_be_bytes(pair))
                    .collect();
                Ok(PlistValue::String(String::from_utf16_lossy(&units)))
            }
            0x8 => {
                let byte_len = usize::from(info) + 1;
                let bytes = self.read_slice(&mut pos, byte_len)?;
                Ok(PlistValue::Uid(Self::read_uint(bytes)?))
            }
            0xA | 0xC => {
                let count = self.read_count(info, &mut pos)?;
                let ref_bytes = count
                    .checked_mul(self.ref_size)
                    .ok_or("bplist array size overflow")?;
                if pos.saturating_add(ref_bytes) > self.offset_table_end {
                    return Err("truncated bplist array".into());
                }
                let mut refs = Vec::with_capacity(count);
                for _ in 0..count {
                    refs.push(self.read_ref(&mut pos)?);
                }
                let mut items = Vec::with_capacity(count);
                for idx in refs {
                    items.push(self.decode_object(idx)?);
                }
                Ok(PlistValue::Array(items))
            }
            0xD => {
                let count = self.read_count(info, &mut pos)?;
                let ref_bytes = count
                    .checked_mul(self.ref_size)
                    .and_then(|n| n.checked_mul(2))
                    .ok_or("bplist dict size overflow")?;
                if pos.saturating_add(ref_bytes) > self.offset_table_end {
                    return Err("truncated bplist dict".into());
                }
                let mut key_refs = Vec::with_capacity(count);
                for _ in 0..count {
                    key_refs.push(self.read_ref(&mut pos)?);
                }
                let mut val_refs = Vec::with_capacity(count);
                for _ in 0..count {
                    val_refs.push(self.read_ref(&mut pos)?);
                }
                let mut map = HashMap::with_capacity(count);
                for (kr, vr) in key_refs.into_iter().zip(val_refs) {
                    let key = match self.decode_object(kr)? {
                        PlistValue::String(s) => s,
                        other => {
                            return Err(format!("non-string key in bplist dict: {other:?}"));
                        }
                    };
                    let val = self.decode_object(vr)?;
                    map.insert(key, val);
                }
                Ok(PlistValue::Dict(map))
            }
            _ => Err(format!("unsupported bplist object marker 0x{marker:02X}")),
        };
        self.visiting.pop();
        result
    }
}

pub fn parse_bplist(data: &[u8]) -> Result<PlistValue, String> {
    if data.len() < 40 || &data[..8] != b"bplist00" {
        return Err("invalid binary plist header (expected bplist00)".into());
    }
    let trailer = &data[data.len() - 32..];
    let offset_size = usize::from(trailer[6]);
    let ref_size = usize::from(trailer[7]);
    if !(1..=8).contains(&offset_size) || !(1..=8).contains(&ref_size) {
        return Err(format!(
            "invalid bplist trailer sizes (offset={offset_size}, ref={ref_size})"
        ));
    }
    let num_objects = u64::from_be_bytes(trailer[8..16].try_into().unwrap());
    let top_object = u64::from_be_bytes(trailer[16..24].try_into().unwrap());
    let offset_table_offset = u64::from_be_bytes(trailer[24..32].try_into().unwrap());

    let num_objects = usize::try_from(num_objects).map_err(|_| "bplist object count overflow")?;
    let top_object = usize::try_from(top_object).map_err(|_| "bplist top object index overflow")?;
    let offset_table_offset =
        usize::try_from(offset_table_offset).map_err(|_| "bplist offset table overflow")?;

    if num_objects == 0 || top_object >= num_objects {
        return Err("invalid bplist object table bounds".into());
    }
    let trailer_start = data.len() - 32;
    let table_bytes = num_objects
        .checked_mul(offset_size)
        .ok_or("bplist offset table size overflow")?;
    if offset_table_offset < 8
        || offset_table_offset
            .checked_add(table_bytes)
            .is_none_or(|end| end > trailer_start)
    {
        return Err("bplist offset table out of range".into());
    }

    let mut offsets = Vec::with_capacity(num_objects);
    for i in 0..num_objects {
        let start = offset_table_offset + i * offset_size;
        let off = usize::try_from(Decoder::read_uint(&data[start..start + offset_size])?)
            .map_err(|_| "bplist object offset overflow")?;
        if off < 8 || off >= offset_table_offset {
            return Err(format!("bplist object {i} offset {off} out of range"));
        }
        offsets.push(off);
    }

    let mut decoder = Decoder {
        data,
        offset_table_end: offset_table_offset,
        ref_size,
        offsets,
        visiting: Vec::new(),
        nodes_decoded: 0,
    };
    decoder.decode_object(top_object)
}

pub struct KeyedArchive {
    objects: Vec<PlistValue>,
    root_uid: usize,
}

impl KeyedArchive {
    pub fn parse(data: &[u8]) -> Result<Self, String> {
        let top = parse_bplist(data)?;
        let PlistValue::Dict(mut root) = top else {
            return Err("Document.archive top-level plist is not a dictionary".into());
        };
        let objects = match root.remove("$objects") {
            Some(PlistValue::Array(objs)) => objs,
            _ => return Err("NSKeyedArchiver missing $objects array".into()),
        };
        let top_dict = match root.remove("$top") {
            Some(PlistValue::Dict(d)) => d,
            _ => return Err("NSKeyedArchiver missing $top dictionary".into()),
        };
        let root_uid = top_dict
            .get("root")
            .or_else(|| top_dict.values().next())
            .and_then(PlistValue::uid_index)
            .ok_or("NSKeyedArchiver missing $top.root reference")?;
        if root_uid >= objects.len() {
            return Err("NSKeyedArchiver root reference out of bounds".into());
        }
        Ok(Self { objects, root_uid })
    }

    pub fn root(&self) -> Result<&Dict, String> {
        self.objects
            .get(self.root_uid)
            .and_then(PlistValue::as_dict)
            .ok_or_else(|| "NSKeyedArchiver root object is not a dictionary".into())
    }

    pub fn resolve<'a>(&'a self, mut val: &'a PlistValue) -> Option<&'a PlistValue> {
        for _ in 0..8 {
            if let Some(idx) = val.uid_index() {
                if idx == 0 {
                    return None;
                }
                val = self.objects.get(idx)?;
            } else {
                break;
            }
        }
        if val.uid_index().is_some() {
            return None;
        }
        match val {
            PlistValue::Null => None,
            PlistValue::String(s) if s == "$null" => None,
            other => Some(other),
        }
    }

    pub fn get<'a>(&'a self, dict: &'a Dict, key: &str) -> Option<&'a PlistValue> {
        dict.get(key).and_then(|v| self.resolve(v))
    }

    pub fn class_name<'a>(&'a self, dict: &'a Dict) -> Option<&'a str> {
        let class_dict = self.get(dict, "$class")?.as_dict()?;
        self.get(class_dict, "$classname")?.as_str()
    }

    pub fn get_dict<'a>(&'a self, dict: &'a Dict, key: &str) -> Option<&'a Dict> {
        self.get(dict, key)?.as_dict()
    }

    pub fn get_str<'a>(&'a self, dict: &'a Dict, key: &str) -> Option<&'a str> {
        let val = self.get(dict, key)?;
        if let Some(s) = val.as_str() {
            return Some(s);
        }
        val.as_dict()
            .and_then(|d| self.get(d, "NS.string"))
            .and_then(PlistValue::as_str)
    }

    pub fn get_bytes<'a>(&'a self, dict: &'a Dict, key: &str) -> Option<&'a [u8]> {
        let val = self.get(dict, key)?;
        if let Some(b) = val.as_bytes() {
            return Some(b);
        }
        val.as_dict()
            .and_then(|d| self.get(d, "NS.data").or_else(|| self.get(d, "NS.bytes")))
            .and_then(PlistValue::as_bytes)
    }

    pub fn get_array<'a>(&'a self, dict: &'a Dict, key: &str) -> Option<Vec<&'a PlistValue>> {
        let val = self.get(dict, key)?;
        let raw = if let Some(arr) = val.as_array() {
            arr
        } else {
            val.as_dict()?
                .get("NS.objects")
                .and_then(|v| self.resolve(v))?
                .as_array()?
        };
        Some(raw.iter().filter_map(|v| self.resolve(v)).collect())
    }

    pub fn get_bool(&self, dict: &Dict, key: &str) -> Option<bool> {
        self.get(dict, key)?.as_bool()
    }

    pub fn get_i64(&self, dict: &Dict, key: &str) -> Option<i64> {
        self.get(dict, key)?.as_i64()
    }

    pub fn get_f64(&self, dict: &Dict, key: &str) -> Option<f64> {
        self.get(dict, key)?.as_f64()
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::PlistValue;

    /// Minimal `bplist00` serializer for unit tests (1- or 2-byte object refs and 4-byte offsets).
    pub(crate) fn encode_bplist(root: &PlistValue) -> Vec<u8> {
        let mut objects: Vec<Vec<u8>> = Vec::new();
        let ref_size = 2usize;

        fn push_count(buf: &mut Vec<u8>, high_nibble: u8, count: usize) {
            if count < 0x0F {
                buf.push((high_nibble << 4) | (count as u8));
            } else {
                buf.push((high_nibble << 4) | 0x0F);
                if count <= u8::MAX as usize {
                    buf.push(0x10);
                    buf.push(count as u8);
                } else if count <= u16::MAX as usize {
                    buf.push(0x11);
                    buf.extend_from_slice(&(count as u16).to_be_bytes());
                } else {
                    buf.push(0x12);
                    buf.extend_from_slice(&(count as u32).to_be_bytes());
                }
            }
        }

        fn emit(val: &PlistValue, objects: &mut Vec<Vec<u8>>) -> u16 {
            let idx = objects.len();
            objects.push(Vec::new());
            let mut buf = Vec::new();
            match val {
                PlistValue::Null => buf.push(0x00),
                PlistValue::Bool(false) => buf.push(0x08),
                PlistValue::Bool(true) => buf.push(0x09),
                PlistValue::Int(n) => {
                    if *n < 0 {
                        buf.push(0x13);
                        buf.extend_from_slice(&n.to_be_bytes());
                    } else if *n <= u8::MAX as i64 {
                        buf.push(0x10);
                        buf.push(*n as u8);
                    } else if *n <= u16::MAX as i64 {
                        buf.push(0x11);
                        buf.extend_from_slice(&(*n as u16).to_be_bytes());
                    } else if *n <= u32::MAX as i64 {
                        buf.push(0x12);
                        buf.extend_from_slice(&(*n as u32).to_be_bytes());
                    } else {
                        buf.push(0x13);
                        buf.extend_from_slice(&n.to_be_bytes());
                    }
                }
                PlistValue::Real(f) => {
                    buf.push(0x23);
                    buf.extend_from_slice(&f.to_be_bytes());
                }
                PlistValue::Data(bytes) => {
                    push_count(&mut buf, 0x4, bytes.len());
                    buf.extend_from_slice(bytes);
                }
                PlistValue::String(s) => {
                    if s.is_ascii() {
                        push_count(&mut buf, 0x5, s.len());
                        buf.extend_from_slice(s.as_bytes());
                    } else {
                        let units: Vec<u16> = s.encode_utf16().collect();
                        push_count(&mut buf, 0x6, units.len());
                        for u in units {
                            buf.extend_from_slice(&u.to_be_bytes());
                        }
                    }
                }
                PlistValue::Uid(u) => {
                    if *u <= u8::MAX as u64 {
                        buf.push(0x80);
                        buf.push(*u as u8);
                    } else {
                        buf.push(0x81);
                        buf.extend_from_slice(&(*u as u16).to_be_bytes());
                    }
                }
                PlistValue::Array(items) => {
                    let refs: Vec<u16> = items.iter().map(|v| emit(v, objects)).collect();
                    push_count(&mut buf, 0xA, refs.len());
                    for r in refs {
                        buf.extend_from_slice(&r.to_be_bytes());
                    }
                }
                PlistValue::Dict(map) => {
                    let mut entries: Vec<(&String, &PlistValue)> = map.iter().collect();
                    entries.sort_by_key(|(k, _)| *k);
                    let key_refs: Vec<u16> = entries
                        .iter()
                        .map(|(k, _)| emit(&PlistValue::String((*k).clone()), objects))
                        .collect();
                    let val_refs: Vec<u16> =
                        entries.iter().map(|(_, v)| emit(v, objects)).collect();
                    push_count(&mut buf, 0xD, entries.len());
                    for r in key_refs {
                        buf.extend_from_slice(&r.to_be_bytes());
                    }
                    for r in val_refs {
                        buf.extend_from_slice(&r.to_be_bytes());
                    }
                }
            }
            objects[idx] = buf;
            u16::try_from(idx).expect("test bplist object count fits in u16")
        }

        let top = emit(root, &mut objects) as u64;
        let mut out = b"bplist00".to_vec();
        let mut offsets = Vec::with_capacity(objects.len());
        for obj in &objects {
            offsets.push(out.len() as u32);
            out.extend_from_slice(obj);
        }
        let offset_table_offset = out.len() as u64;
        for off in offsets {
            out.extend_from_slice(&off.to_be_bytes());
        }
        // 32-byte trailer: 6 unused, offset_size=4, ref_size=2, num_objects, top_object, offset_table_offset
        out.extend_from_slice(&[0u8; 6]);
        out.push(4);
        out.push(ref_size as u8);
        out.extend_from_slice(&(objects.len() as u64).to_be_bytes());
        out.extend_from_slice(&top.to_be_bytes());
        out.extend_from_slice(&offset_table_offset.to_be_bytes());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::encode_bplist;
    use super::*;

    fn raw_bplist(objects: &[&[u8]], top: u64) -> Vec<u8> {
        let mut out = b"bplist00".to_vec();
        let mut offsets = Vec::with_capacity(objects.len());
        for obj in objects {
            offsets.push(out.len() as u8);
            out.extend_from_slice(obj);
        }
        let table_off = out.len() as u64;
        out.extend_from_slice(&offsets);
        out.extend_from_slice(&[0u8; 6]);
        out.push(1);
        out.push(1);
        out.extend_from_slice(&(objects.len() as u64).to_be_bytes());
        out.extend_from_slice(&top.to_be_bytes());
        out.extend_from_slice(&table_off.to_be_bytes());
        out
    }

    #[test]
    fn parses_ints_reals_utf16_surrogates_and_extended_lengths() {
        let mut root = Dict::new();
        root.insert("u8".into(), PlistValue::Int(200));
        root.insert("u16".into(), PlistValue::Int(40_000));
        root.insert("u32".into(), PlistValue::Int(3_000_000_000));
        root.insert("neg".into(), PlistValue::Int(-42));
        root.insert("min_i64".into(), PlistValue::Int(i64::MIN));
        root.insert("real".into(), PlistValue::Real(0.75));
        root.insert("flag_t".into(), PlistValue::Bool(true));
        root.insert("flag_f".into(), PlistValue::Bool(false));
        root.insert("null".into(), PlistValue::Null);
        root.insert("emoji".into(), PlistValue::String("Layer 🎨 日本語".into()));
        root.insert("long_ascii".into(), PlistValue::String("a".repeat(32)));
        root.insert("long_data".into(), PlistValue::Data(vec![0xAB; 24]));
        root.insert(
            "long_array".into(),
            PlistValue::Array((0..20).map(PlistValue::Int).collect()),
        );

        let encoded = encode_bplist(&PlistValue::Dict(root));
        let parsed = parse_bplist(&encoded).expect("valid bplist");
        let d = parsed.as_dict().expect("root dict");

        assert_eq!(d["u8"].as_i64(), Some(200));
        assert_eq!(d["u16"].as_i64(), Some(40_000));
        assert_eq!(d["u32"].as_i64(), Some(3_000_000_000));
        assert_eq!(d["neg"].as_i64(), Some(-42));
        assert_eq!(d["min_i64"].as_i64(), Some(i64::MIN));
        assert_eq!(d["real"].as_f64(), Some(0.75));
        assert_eq!(d["flag_t"].as_bool(), Some(true));
        assert_eq!(d["flag_f"].as_bool(), Some(false));
        assert!(matches!(d["null"], PlistValue::Null));
        assert_eq!(d["emoji"].as_str(), Some("Layer 🎨 日本語"));
        assert_eq!(d["long_ascii"].as_str().map(str::len), Some(32));
        assert_eq!(d["long_data"].as_bytes(), Some(&[0xAB; 24][..]));
        assert_eq!(d["long_array"].as_array().map(<[_]>::len), Some(20));
    }

    #[test]
    fn parses_f32_real_and_detects_bplist_cycle() {
        let mut f32_obj = vec![0x22];
        f32_obj.extend_from_slice(&1.5f32.to_be_bytes());
        let data = raw_bplist(&[&f32_obj], 0);
        let parsed = parse_bplist(&data).expect("f32 real");
        assert_eq!(parsed.as_f64(), Some(1.5));

        // Array 0 containing reference to itself -> cyclic error
        let cyclic = raw_bplist(&[&[0xA1, 0x00]], 0);
        let err = parse_bplist(&cyclic).unwrap_err();
        assert!(err.contains("cyclic"), "unexpected error: {err}");
    }

    #[test]
    fn keyed_archive_handles_nsarray_nsnull_and_uid_cycles() {
        let mut ns_arr = Dict::new();
        ns_arr.insert(
            "NS.objects".into(),
            PlistValue::Array(vec![PlistValue::Uid(0), PlistValue::Uid(3)]),
        );
        let mut ns_data = Dict::new();
        ns_data.insert("NS.bytes".into(), PlistValue::Data(vec![1, 2, 3, 4]));

        let mut root_obj = Dict::new();
        root_obj.insert("items".into(), PlistValue::Uid(2));
        root_obj.insert("blob".into(), PlistValue::Uid(4));
        root_obj.insert("cycle".into(), PlistValue::Uid(5));

        let mut top_dict = Dict::new();
        top_dict.insert("root".into(), PlistValue::Uid(1));

        let mut outer = Dict::new();
        outer.insert("$top".into(), PlistValue::Dict(top_dict));
        outer.insert(
            "$objects".into(),
            PlistValue::Array(vec![
                PlistValue::String("$null".into()), // 0
                PlistValue::Dict(root_obj),         // 1
                PlistValue::Dict(ns_arr),           // 2
                PlistValue::String("hello".into()), // 3
                PlistValue::Dict(ns_data),          // 4
                PlistValue::Uid(6),                 // 5 -> 6
                PlistValue::Uid(5),                 // 6 -> 5 (UID cycle)
            ]),
        );

        let bytes = encode_bplist(&PlistValue::Dict(outer));
        let keyed = KeyedArchive::parse(&bytes).expect("keyed archive");
        let root = keyed.root().expect("root dict");

        let items = keyed.get_array(root, "items").expect("NSArray");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].as_str(), Some("hello"));
        assert_eq!(keyed.get_bytes(root, "blob"), Some(&[1, 2, 3, 4][..]));
        assert!(keyed.get(root, "cycle").is_none());
    }
}
