use std::collections::HashMap;
use std::io::Read;
use std::sync::Arc;

const MAX_NESTING_DEPTH: usize = 64;
const MAX_COLLECTION_LEN: usize = 1 << 24;
const MAX_BYTE_ARRAY_LEN: usize = 512 * 1024 * 1024;
const MAX_STRING_LEN: usize = 16 * 1024 * 1024;

pub struct NrbfDocument {
    pub root_id: i32,
    pub objects: HashMap<i32, Value>,
    pub deferred_memory_blocks: Vec<(i32, u64)>,
}

impl NrbfDocument {
    pub fn resolve<'a>(&'a self, mut val: &'a Value) -> Result<&'a Value, String> {
        for _ in 0..MAX_NESTING_DEPTH {
            match val {
                Value::Ref(id) => {
                    val = self
                        .objects
                        .get(id)
                        .ok_or_else(|| format!("unresolved NRBF object reference {id}"))?;
                }
                _ => return Ok(val),
            }
        }
        Err("NRBF object reference cycle detected".into())
    }

    pub fn resolve_object<'a>(&'a self, val: &'a Value) -> Result<&'a Object, String> {
        match self.resolve(val)? {
            Value::Object(obj) => Ok(obj),
            _ => Err("expected NRBF object".into()),
        }
    }

    pub fn get_object(&self, id: i32) -> Result<&Object, String> {
        match self.objects.get(&id) {
            Some(Value::Object(obj)) => Ok(obj),
            _ => Err(format!("missing NRBF object {id}")),
        }
    }
}

pub struct Object {
    pub class_name: String,
    pub fields: Vec<(String, Value)>,
}

impl Object {
    pub fn field(&self, name: &str) -> Option<&Value> {
        if let Some((_, val)) = self.fields.iter().find(|(k, _)| k == name) {
            return Some(val);
        }
        self.fields
            .iter()
            .find(|(k, _)| {
                k.strip_suffix(name)
                    .is_some_and(|prefix| prefix.ends_with('+'))
            })
            .map(|(_, val)| val)
    }

    pub fn field_exact(&self, name: &str) -> Option<&Value> {
        self.fields.iter().find(|(k, _)| k == name).map(|(_, v)| v)
    }
}

pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    String(String),
    Ref(i32),
    ByteArray(Arc<[u8]>),
    Array(Vec<Value>),
    Object(Object),
    Other,
}

impl Value {
    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Self::Int(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match *self {
            Self::Bool(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_u8(&self) -> Option<u8> {
        match *self {
            Self::Int(v) => u8::try_from(v).ok(),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
enum PrimitiveType {
    Boolean,
    Byte,
    Char,
    Decimal,
    Double,
    Int16,
    Int32,
    Int64,
    SByte,
    Single,
    TimeSpan,
    DateTime,
    UInt16,
    UInt32,
    UInt64,
    Null,
    String,
}

impl PrimitiveType {
    fn from_u8(code: u8) -> Result<Self, String> {
        Ok(match code {
            1 => Self::Boolean,
            2 => Self::Byte,
            3 => Self::Char,
            5 => Self::Decimal,
            6 => Self::Double,
            7 => Self::Int16,
            8 => Self::Int32,
            9 => Self::Int64,
            10 => Self::SByte,
            11 => Self::Single,
            12 => Self::TimeSpan,
            13 => Self::DateTime,
            14 => Self::UInt16,
            15 => Self::UInt32,
            16 => Self::UInt64,
            17 => Self::Null,
            18 => Self::String,
            other => return Err(format!("unsupported NRBF primitive type {other}")),
        })
    }
}

#[derive(Clone, Copy)]
enum MemberType {
    Primitive(PrimitiveType),
    Record,
}

#[derive(Clone)]
struct ClassMetadata {
    name: String,
    member_names: Vec<String>,
    member_types: Vec<MemberType>,
}

struct Parser<R> {
    reader: R,
    classes: HashMap<i32, ClassMetadata>,
    objects: HashMap<i32, Value>,
    deferred_memory_blocks: Vec<(i32, u64)>,
}

pub fn parse<R: Read>(reader: R) -> Result<NrbfDocument, String> {
    let mut parser = Parser {
        reader,
        classes: HashMap::new(),
        objects: HashMap::new(),
        deferred_memory_blocks: Vec::new(),
    };

    let header_tag = parser.read_u8()?;
    if header_tag != 0 {
        return Err(format!(
            "expected NRBF SerializedStreamHeader (0), got {header_tag}"
        ));
    }
    let root_id = parser.read_i32()?;
    let _header_id = parser.read_i32()?;
    let _major = parser.read_i32()?;
    let _minor = parser.read_i32()?;

    loop {
        let tag = parser.read_u8()?;
        match tag {
            11 => break, // MessageEnd
            12 => {
                // BinaryLibrary
                let _lib_id = parser.read_i32()?;
                let _lib_name = parser.read_string()?;
            }
            other => {
                let _ = parser.read_record_body(other, 0)?;
            }
        }
    }

    Ok(NrbfDocument {
        root_id,
        objects: parser.objects,
        deferred_memory_blocks: parser.deferred_memory_blocks,
    })
}

impl<R: Read> Parser<R> {
    fn read_exact<const N: usize>(&mut self) -> Result<[u8; N], String> {
        let mut buf = [0u8; N];
        self.reader
            .read_exact(&mut buf)
            .map_err(|e| format!("unexpected end of NRBF stream: {e}"))?;
        Ok(buf)
    }

    fn read_u8(&mut self) -> Result<u8, String> {
        Ok(self.read_exact::<1>()?[0])
    }

    fn read_i8(&mut self) -> Result<i8, String> {
        Ok(self.read_u8()? as i8)
    }

    fn read_u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.read_exact()?))
    }

    fn read_i16(&mut self) -> Result<i16, String> {
        Ok(i16::from_le_bytes(self.read_exact()?))
    }

    fn read_u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.read_exact()?))
    }

    fn read_i32(&mut self) -> Result<i32, String> {
        Ok(i32::from_le_bytes(self.read_exact()?))
    }

    fn read_u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.read_exact()?))
    }

    fn read_i64(&mut self) -> Result<i64, String> {
        Ok(i64::from_le_bytes(self.read_exact()?))
    }

    fn read_7bit_len(&mut self) -> Result<usize, String> {
        let mut value = 0u32;
        let mut shift = 0u32;
        for _ in 0..5 {
            let b = self.read_u8()?;
            if shift == 28 && (b & 0xF0) != 0 {
                return Err("NRBF string length overflow".into());
            }
            value |= u32::from(b & 0x7F) << shift;
            if (b & 0x80) == 0 {
                return Ok(value as usize);
            }
            shift += 7;
        }
        Err("invalid NRBF 7-bit encoded length".into())
    }

    fn read_string(&mut self) -> Result<String, String> {
        let len = self.read_7bit_len()?;
        if len > MAX_STRING_LEN {
            return Err("NRBF string exceeds maximum supported length".into());
        }
        let buf = shrimply_layered_image_common::io::read_exact_vec(&mut self.reader, len)?;
        Ok(String::from_utf8_lossy(&buf).into_owned())
    }

    fn skip_char(&mut self) -> Result<(), String> {
        let b0 = self.read_u8()?;
        let width = if b0 < 0x80 {
            1
        } else if (0xC0..0xE0).contains(&b0) {
            2
        } else if (0xE0..0xF0).contains(&b0) {
            3
        } else if (0xF0..0xF8).contains(&b0) {
            4
        } else {
            return Err("invalid UTF-8 lead byte in NRBF Char".into());
        };
        let mut bytes = [0u8; 4];
        bytes[0] = b0;
        if width > 1 {
            self.reader
                .read_exact(&mut bytes[1..width])
                .map_err(|e| format!("unexpected end of NRBF Char: {e}"))?;
        }
        std::str::from_utf8(&bytes[..width])
            .map_err(|_| "invalid UTF-8 sequence in NRBF Char".to_string())?;
        Ok(())
    }

    fn read_primitive(&mut self, prim: PrimitiveType) -> Result<Value, String> {
        Ok(match prim {
            PrimitiveType::Boolean => Value::Bool(self.read_u8()? != 0),
            PrimitiveType::Byte => Value::Int(i64::from(self.read_u8()?)),
            PrimitiveType::Char => {
                self.skip_char()?;
                Value::Other
            }
            PrimitiveType::Decimal => Value::String(self.read_string()?),
            PrimitiveType::Double => {
                self.read_exact::<8>()?;
                Value::Other
            }
            PrimitiveType::Int16 => Value::Int(i64::from(self.read_i16()?)),
            PrimitiveType::Int32 => Value::Int(i64::from(self.read_i32()?)),
            PrimitiveType::Int64 | PrimitiveType::TimeSpan => Value::Int(self.read_i64()?),
            PrimitiveType::SByte => Value::Int(i64::from(self.read_i8()?)),
            PrimitiveType::Single => {
                self.read_exact::<4>()?;
                Value::Other
            }
            PrimitiveType::DateTime => {
                self.read_exact::<8>()?;
                Value::Other
            }
            PrimitiveType::UInt16 => Value::Int(i64::from(self.read_u16()?)),
            PrimitiveType::UInt32 => Value::Int(i64::from(self.read_u32()?)),
            PrimitiveType::UInt64 => i64::try_from(self.read_u64()?)
                .map(Value::Int)
                .unwrap_or(Value::Other),
            PrimitiveType::Null => Value::Null,
            PrimitiveType::String => Value::String(self.read_string()?),
        })
    }

    fn read_binary_type_additional(&mut self, binary_type: u8) -> Result<MemberType, String> {
        match binary_type {
            0 => Ok(MemberType::Primitive(PrimitiveType::from_u8(
                self.read_u8()?,
            )?)),
            1 | 2 | 5 | 6 => Ok(MemberType::Record),
            3 => {
                let _sys_class = self.read_string()?;
                Ok(MemberType::Record)
            }
            4 => {
                let _class_name = self.read_string()?;
                let _lib_id = self.read_i32()?;
                Ok(MemberType::Record)
            }
            7 => {
                let _prim = PrimitiveType::from_u8(self.read_u8()?)?;
                Ok(MemberType::Record)
            }
            other => Err(format!("unsupported NRBF binary type {other}")),
        }
    }

    fn read_class_info(&mut self) -> Result<(i32, String, Vec<String>), String> {
        let object_id = self.read_i32()?;
        let name = self.read_string()?;
        let count_raw = self.read_i32()?;
        let count = usize::try_from(count_raw)
            .map_err(|_| format!("invalid NRBF member count {count_raw}"))?;
        if count > MAX_COLLECTION_LEN {
            return Err("NRBF member count exceeds limit".into());
        }
        let mut names = Vec::with_capacity(count);
        for _ in 0..count {
            names.push(self.read_string()?);
        }
        Ok((object_id, name, names))
    }

    fn read_member_type_info(&mut self, count: usize) -> Result<Vec<MemberType>, String> {
        let mut raw_types = Vec::with_capacity(count);
        for _ in 0..count {
            raw_types.push(self.read_u8()?);
        }
        let mut types = Vec::with_capacity(count);
        for bt in raw_types {
            types.push(self.read_binary_type_additional(bt)?);
        }
        Ok(types)
    }

    fn read_next_tag_skipping_libraries(&mut self) -> Result<u8, String> {
        loop {
            let tag = self.read_u8()?;
            if tag == 12 {
                let _lib_id = self.read_i32()?;
                let _lib_name = self.read_string()?;
                continue;
            }
            return Ok(tag);
        }
    }

    fn read_record(&mut self, depth: usize) -> Result<Value, String> {
        let tag = self.read_next_tag_skipping_libraries()?;
        self.read_record_body(tag, depth)
    }

    fn read_class_members(
        &mut self,
        object_id: i32,
        meta: &ClassMetadata,
        depth: usize,
    ) -> Result<Value, String> {
        let mut fields = Vec::with_capacity(meta.member_names.len());
        for (name, &mtype) in meta.member_names.iter().zip(meta.member_types.iter()) {
            let val = match mtype {
                MemberType::Primitive(prim) => self.read_primitive(prim)?,
                MemberType::Record => self.read_record(depth + 1)?,
            };
            fields.push((name.clone(), val));
        }

        let obj = Object {
            class_name: meta.name.clone(),
            fields,
        };

        // Track deferred PaintDotNet.MemoryBlock instances in NRBF deserialization order.
        if obj.class_name == "PaintDotNet.MemoryBlock"
            || obj.class_name.ends_with(".MemoryBlock")
            || obj.class_name.ends_with("+MemoryBlock")
        {
            let has_parent = obj
                .field("hasParent")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let deferred = obj
                .field("deferred")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if !has_parent && deferred {
                let len_raw = obj
                    .field("length64")
                    .or_else(|| obj.field("length"))
                    .or_else(|| obj.field("length32"))
                    .and_then(Value::as_i64)
                    .ok_or("Paint.NET MemoryBlock missing length")?;
                let len = u64::try_from(len_raw)
                    .map_err(|_| format!("invalid Paint.NET MemoryBlock length {len_raw}"))?;
                self.deferred_memory_blocks.push((object_id, len));
            }
        }

        self.objects.insert(object_id, Value::Object(obj));
        Ok(Value::Ref(object_id))
    }

    fn read_primitive_array(&mut self, prim: PrimitiveType, count: usize) -> Result<Value, String> {
        if matches!(prim, PrimitiveType::Byte) {
            if count > MAX_BYTE_ARRAY_LEN {
                return Err("NRBF byte array exceeds limit".into());
            }
            let buf = shrimply_layered_image_common::io::read_exact_vec(&mut self.reader, count)?;
            return Ok(Value::ByteArray(Arc::from(buf)));
        }
        if count > MAX_COLLECTION_LEN {
            return Err("NRBF primitive array exceeds limit".into());
        }
        let mut items = Vec::with_capacity(count);
        for _ in 0..count {
            items.push(self.read_primitive(prim)?);
        }
        Ok(Value::Array(items))
    }

    fn read_record_array(&mut self, count: usize, depth: usize) -> Result<Value, String> {
        if count > MAX_COLLECTION_LEN {
            return Err("NRBF array exceeds limit".into());
        }
        let mut items = Vec::with_capacity(count);
        while items.len() < count {
            let tag = self.read_next_tag_skipping_libraries()?;
            match tag {
                13 => {
                    let nulls = usize::from(self.read_u8()?);
                    if items.len() + nulls > count {
                        return Err("NRBF ObjectNullMultiple256 overflows array".into());
                    }
                    for _ in 0..nulls {
                        items.push(Value::Null);
                    }
                }
                14 => {
                    let nulls_raw = self.read_i32()?;
                    let nulls = usize::try_from(nulls_raw)
                        .map_err(|_| format!("invalid NRBF null count {nulls_raw}"))?;
                    if items.len().checked_add(nulls).is_none_or(|n| n > count) {
                        return Err("NRBF ObjectNullMultiple overflows array".into());
                    }
                    for _ in 0..nulls {
                        items.push(Value::Null);
                    }
                }
                other => {
                    items.push(self.read_record_body(other, depth + 1)?);
                }
            }
        }
        Ok(Value::Array(items))
    }

    fn read_record_body(&mut self, tag: u8, depth: usize) -> Result<Value, String> {
        if depth > MAX_NESTING_DEPTH {
            return Err("NRBF nesting depth exceeded".into());
        }
        match tag {
            1 => {
                // ClassWithId
                let object_id = self.read_i32()?;
                let metadata_id = self.read_i32()?;
                let meta = self
                    .classes
                    .get(&metadata_id)
                    .cloned()
                    .ok_or_else(|| format!("unknown NRBF metadata ID {metadata_id}"))?;
                self.read_class_members(object_id, &meta, depth)
            }
            2 | 3 => {
                // SystemClassWithMembers / ClassWithMembers
                let (object_id, name, member_names) = self.read_class_info()?;
                if tag == 3 {
                    let _lib_id = self.read_i32()?;
                }
                let member_types = vec![MemberType::Record; member_names.len()];
                let meta = ClassMetadata {
                    name,
                    member_names,
                    member_types,
                };
                self.classes.insert(object_id, meta.clone());
                self.read_class_members(object_id, &meta, depth)
            }
            4 | 5 => {
                // SystemClassWithMembersAndTypes / ClassWithMembersAndTypes
                let (object_id, name, member_names) = self.read_class_info()?;
                let member_types = self.read_member_type_info(member_names.len())?;
                if tag == 5 {
                    let _lib_id = self.read_i32()?;
                }
                let meta = ClassMetadata {
                    name,
                    member_names,
                    member_types,
                };
                self.classes.insert(object_id, meta.clone());
                self.read_class_members(object_id, &meta, depth)
            }
            6 => {
                // BinaryObjectString
                let object_id = self.read_i32()?;
                let s = self.read_string()?;
                self.objects.insert(object_id, Value::String(s));
                Ok(Value::Ref(object_id))
            }
            7 => {
                // BinaryArray
                let object_id = self.read_i32()?;
                let array_type = self.read_u8()?;
                let rank_raw = self.read_i32()?;
                let rank = usize::try_from(rank_raw)
                    .map_err(|_| format!("invalid NRBF array rank {rank_raw}"))?;
                if rank == 0 || rank > 32 {
                    return Err(format!("unsupported NRBF array rank {rank}"));
                }
                let mut total = 1usize;
                for _ in 0..rank {
                    let dim_raw = self.read_i32()?;
                    let dim = usize::try_from(dim_raw)
                        .map_err(|_| format!("invalid NRBF array dimension {dim_raw}"))?;
                    total = total.checked_mul(dim).ok_or("NRBF array size overflow")?;
                }
                if matches!(array_type, 3..=5) {
                    for _ in 0..rank {
                        let _lower = self.read_i32()?;
                    }
                } else if array_type > 5 {
                    return Err(format!("unsupported NRBF BinaryArray type {array_type}"));
                }
                let elem_bt = self.read_u8()?;
                let elem_type = self.read_binary_type_additional(elem_bt)?;
                let val = match elem_type {
                    MemberType::Primitive(prim) => self.read_primitive_array(prim, total)?,
                    MemberType::Record => self.read_record_array(total, depth)?,
                };
                self.objects.insert(object_id, val);
                Ok(Value::Ref(object_id))
            }
            8 => {
                // MemberPrimitiveTyped
                let prim = PrimitiveType::from_u8(self.read_u8()?)?;
                self.read_primitive(prim)
            }
            9 => {
                // MemberReference
                let id_ref = self.read_i32()?;
                Ok(Value::Ref(id_ref))
            }
            10 => Ok(Value::Null), // ObjectNull
            13 => {
                let _ = self.read_u8()?;
                Ok(Value::Null)
            }
            14 => {
                let _ = self.read_i32()?;
                Ok(Value::Null)
            }
            15 => {
                // ArraySinglePrimitive
                let object_id = self.read_i32()?;
                let len_raw = self.read_i32()?;
                let len = usize::try_from(len_raw)
                    .map_err(|_| format!("invalid NRBF array length {len_raw}"))?;
                let prim = PrimitiveType::from_u8(self.read_u8()?)?;
                let val = self.read_primitive_array(prim, len)?;
                self.objects.insert(object_id, val);
                Ok(Value::Ref(object_id))
            }
            16 | 17 => {
                // ArraySingleObject / ArraySingleString
                let object_id = self.read_i32()?;
                let len_raw = self.read_i32()?;
                let len = usize::try_from(len_raw)
                    .map_err(|_| format!("invalid NRBF array length {len_raw}"))?;
                let val = self.read_record_array(len, depth)?;
                self.objects.insert(object_id, val);
                Ok(Value::Ref(object_id))
            }
            other => Err(format!("unsupported NRBF record type {other}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn push_7bit(out: &mut Vec<u8>, mut v: usize) {
        loop {
            let mut b = (v & 0x7F) as u8;
            v >>= 7;
            if v != 0 {
                b |= 0x80;
            }
            out.push(b);
            if v == 0 {
                break;
            }
        }
    }

    fn push_str(out: &mut Vec<u8>, s: &str) {
        push_7bit(out, s.len());
        out.extend_from_slice(s.as_bytes());
    }

    #[test]
    fn nrbf_all_record_types_0_through_17() {
        let mut s = Vec::new();
        // 0: SerializedStreamHeader (rootId=1, headerId=-1, major=1, minor=0)
        s.push(0);
        s.extend_from_slice(&1i32.to_le_bytes());
        s.extend_from_slice(&(-1i32).to_le_bytes());
        s.extend_from_slice(&1i32.to_le_bytes());
        s.extend_from_slice(&0i32.to_le_bytes());

        // 12: BinaryLibrary (id=2, name="TestLib")
        s.push(12);
        s.extend_from_slice(&2i32.to_le_bytes());
        push_str(&mut s, "TestLib");

        // 5: ClassWithMembersAndTypes (root id=1, 8 fields)
        s.push(5);
        s.extend_from_slice(&1i32.to_le_bytes());
        push_str(&mut s, "Root");
        s.extend_from_slice(&8i32.to_le_bytes());
        for name in [
            "flag", "ch", "dec", "str_ref", "obj_arr", "str_arr", "byte_arr", "bin_arr",
        ] {
            push_str(&mut s, name);
        }
        // BinaryTypeEnumeration: 0=Prim, 0=Prim, 0=Prim, 1=String, 5=ObjArr, 6=StrArr, 7=PrimArr, 2=Object
        s.extend_from_slice(&[0, 0, 0, 1, 5, 6, 7, 2]);
        // Additional info: Prim(Bool=1), Prim(Char=3), Prim(Decimal=5), PrimArr(Byte=2)
        s.extend_from_slice(&[1, 3, 5, 2]);
        // LibraryId = 2
        s.extend_from_slice(&2i32.to_le_bytes());

        // Values:
        s.push(1); // flag = true
        s.extend_from_slice("é".as_bytes()); // multi-byte UTF-8 Char
        push_str(&mut s, "12.34"); // Decimal
        // 6: BinaryObjectString (id=10, "hello")
        s.push(6);
        s.extend_from_slice(&10i32.to_le_bytes());
        push_str(&mut s, "hello");
        // 9: MemberReference -> 20 (obj_arr)
        s.push(9);
        s.extend_from_slice(&20i32.to_le_bytes());
        // 9: MemberReference -> 21 (str_arr)
        s.push(9);
        s.extend_from_slice(&21i32.to_le_bytes());
        // 9: MemberReference -> 22 (byte_arr)
        s.push(9);
        s.extend_from_slice(&22i32.to_le_bytes());
        // 9: MemberReference -> 23 (bin_arr)
        s.push(9);
        s.extend_from_slice(&23i32.to_le_bytes());

        // 16: ArraySingleObject (id=20, len=7):
        // [ObjectNull(10), ObjectNullMultiple256(13, 2), ObjectNullMultiple(14, 2),
        //  MemberPrimitiveTyped(8, Int32=42), SystemClassWithMembers(2, id=30)]
        s.push(16);
        s.extend_from_slice(&20i32.to_le_bytes());
        s.extend_from_slice(&7i32.to_le_bytes());
        s.push(10); // Null #1
        s.push(13); // Null #2..#3
        s.push(2);
        s.push(14); // Null #4..#5
        s.extend_from_slice(&2i32.to_le_bytes());
        s.push(8); // MemberPrimitiveTyped: Int32 (8) = 42
        s.push(8);
        s.extend_from_slice(&42i32.to_le_bytes());
        // 2: SystemClassWithMembers (id=30, 1 field "x" as MemberPrimitiveTyped Int16=7)
        s.push(2);
        s.extend_from_slice(&30i32.to_le_bytes());
        push_str(&mut s, "SysRec");
        s.extend_from_slice(&1i32.to_le_bytes());
        push_str(&mut s, "x");
        s.push(8);
        s.push(7); // Int16
        s.extend_from_slice(&7i16.to_le_bytes());

        // 17: ArraySingleString (id=21, len=2): [Ref(10), ObjectNull]
        s.push(17);
        s.extend_from_slice(&21i32.to_le_bytes());
        s.extend_from_slice(&2i32.to_le_bytes());
        s.push(9);
        s.extend_from_slice(&10i32.to_le_bytes());
        s.push(10);

        // 15: ArraySinglePrimitive (id=22, len=4, Byte=2)
        s.push(15);
        s.extend_from_slice(&22i32.to_le_bytes());
        s.extend_from_slice(&4i32.to_le_bytes());
        s.push(2);
        s.extend_from_slice(&[1, 2, 3, 4]);

        // 7: BinaryArray (id=23, type=3 SingleOffset, rank=1, len=2, lowerBound=1, Prim Int32)
        s.push(7);
        s.extend_from_slice(&23i32.to_le_bytes());
        s.push(3); // SingleOffset
        s.extend_from_slice(&1i32.to_le_bytes()); // rank
        s.extend_from_slice(&2i32.to_le_bytes()); // len
        s.extend_from_slice(&1i32.to_le_bytes()); // lower bound
        s.push(0); // BinaryType::Primitive
        s.push(8); // PrimitiveType::Int32
        s.extend_from_slice(&100i32.to_le_bytes());
        s.extend_from_slice(&200i32.to_le_bytes());

        // 4: SystemClassWithMembersAndTypes (id=40) + 1: ClassWithId (id=41, meta=40)
        // + 3: ClassWithMembers (id=42)
        s.push(4);
        s.extend_from_slice(&40i32.to_le_bytes());
        push_str(&mut s, "Pair");
        s.extend_from_slice(&1i32.to_le_bytes());
        push_str(&mut s, "v");
        s.push(0); // Primitive
        s.push(8); // Int32
        s.extend_from_slice(&11i32.to_le_bytes());

        s.push(1); // ClassWithId
        s.extend_from_slice(&41i32.to_le_bytes());
        s.extend_from_slice(&40i32.to_le_bytes());
        s.extend_from_slice(&22i32.to_le_bytes());

        s.push(3); // ClassWithMembers
        s.extend_from_slice(&42i32.to_le_bytes());
        push_str(&mut s, "CustomRec");
        s.extend_from_slice(&1i32.to_le_bytes());
        push_str(&mut s, "n");
        s.extend_from_slice(&2i32.to_le_bytes()); // lib id
        s.push(8);
        s.push(15); // UInt32
        s.extend_from_slice(&99u32.to_le_bytes());

        // 11: MessageEnd
        s.push(11);

        let doc = parse(Cursor::new(s)).unwrap();
        let root = doc.get_object(1).unwrap();
        assert_eq!(root.field("flag").and_then(Value::as_bool), Some(true));
        assert!(matches!(
            doc.resolve(root.field("str_ref").unwrap()).unwrap(),
            Value::String(s) if s == "hello"
        ));
        let Value::Array(obj_arr) = doc.resolve(root.field("obj_arr").unwrap()).unwrap() else {
            panic!("expected Array");
        };
        assert_eq!(obj_arr.len(), 7);
        assert!(matches!(obj_arr[0], Value::Null));
        assert!(matches!(obj_arr[4], Value::Null));
        assert_eq!(obj_arr[5].as_i64(), Some(42));
        assert_eq!(
            doc.resolve_object(&obj_arr[6])
                .unwrap()
                .field("x")
                .and_then(Value::as_i64),
            Some(7)
        );
        let Value::ByteArray(bytes) = doc.resolve(root.field("byte_arr").unwrap()).unwrap() else {
            panic!("expected ByteArray");
        };
        assert_eq!(bytes.as_ref(), &[1, 2, 3, 4]);
        let Value::Array(bin_arr) = doc.resolve(root.field("bin_arr").unwrap()).unwrap() else {
            panic!("expected BinaryArray");
        };
        assert_eq!(bin_arr[0].as_i64(), Some(100));
        assert_eq!(bin_arr[1].as_i64(), Some(200));
        assert_eq!(
            doc.get_object(41)
                .unwrap()
                .field("v")
                .and_then(Value::as_i64),
            Some(22)
        );
        assert_eq!(
            doc.get_object(42)
                .unwrap()
                .field("n")
                .and_then(Value::as_i64),
            Some(99)
        );
    }

    #[test]
    fn nrbf_rejects_7bit_len_overflow() {
        // 5-byte 7-bit length with high bits set in 5th byte (0x10 > 0x0F)
        let mut s = vec![0];
        s.extend_from_slice(&1i32.to_le_bytes());
        s.extend_from_slice(&(-1i32).to_le_bytes());
        s.extend_from_slice(&1i32.to_le_bytes());
        s.extend_from_slice(&0i32.to_le_bytes());
        s.push(6); // BinaryObjectString
        s.extend_from_slice(&1i32.to_le_bytes());
        s.extend_from_slice(&[0x80, 0x80, 0x80, 0x80, 0x10]);
        assert!(parse(Cursor::new(s)).is_err());
    }
}
