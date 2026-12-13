//! Bounded structural accounting through serde, without JSON formatting or a second AST walk.
use serde::{Serialize, Serializer, ser};

pub(super) fn retained(value: &impl Serialize, roots: usize, limit: usize) -> Option<usize> {
    let mut size = Size {
        bytes: roots,
        remaining: limit.checked_sub(roots)?,
    };
    value.serialize(&mut size).ok()?;
    Some(size.bytes)
}
struct Size {
    bytes: usize,
    remaining: usize,
}
impl Size {
    fn value(&mut self, payload: usize) -> Result<(), serde_json::Error> {
        // Reserve spare vector slots as well as enum capacity and tree links.
        const NODE_BYTES: usize =
            if std::mem::size_of::<crate::ast::Expr>() > std::mem::size_of::<ebi_core::Type>() {
                std::mem::size_of::<crate::ast::Expr>()
            } else {
                std::mem::size_of::<ebi_core::Type>()
            } * 2
                + 4 * std::mem::size_of::<usize>();
        // Compiler Strings grow geometrically; their capacity can exceed len.
        let bytes = payload
            .checked_mul(2)
            .and_then(|payload| NODE_BYTES.checked_add(payload))
            .ok_or_else(|| ser::Error::custom("compiler cache estimate overflow"))?;
        self.remaining = self
            .remaining
            .checked_sub(bytes)
            .ok_or_else(|| ser::Error::custom("compiler cache byte budget reached"))?;
        self.bytes += bytes;
        Ok(())
    }
}
struct Compound<'a>(&'a mut Size);
macro_rules! unit_ops {
    ($($name:ident($($ty:ty),*)),* $(,)?) => {$(
        fn $name(self $(, _: $ty)*) -> Result<(), Self::Error> { self.value(0) }
    )*};
}
macro_rules! newtype_ops {
    ($($name:ident($($ty:ty),*)),* $(,)?) => {$(
        fn $name<T: ?Sized + Serialize>(self $(, _: $ty)*, value: &T) -> Result<(), Self::Error> {
            self.value(0)?;
            value.serialize(self)
        }
    )*};
}
macro_rules! seq_ops {
    ($($name:ident($($ty:ty),*)),* $(,)?) => {$(
        fn $name(self $(, _: $ty)*) -> Result<Self::SerializeSeq, Self::Error> {
            self.serialize_seq(None)
        }
    )*};
}
impl<'a> Serializer for &'a mut Size {
    type Ok = ();
    type Error = serde_json::Error;
    type SerializeSeq = Compound<'a>;
    type SerializeTuple = Compound<'a>;
    type SerializeTupleStruct = Compound<'a>;
    type SerializeTupleVariant = Compound<'a>;
    type SerializeMap = Compound<'a>;
    type SerializeStruct = Compound<'a>;
    type SerializeStructVariant = Compound<'a>;
    unit_ops!(
        serialize_bool(bool),
        serialize_i8(i8),
        serialize_i16(i16),
        serialize_i32(i32),
        serialize_i64(i64),
        serialize_i128(i128),
        serialize_u8(u8),
        serialize_u16(u16),
        serialize_u32(u32),
        serialize_u64(u64),
        serialize_u128(u128),
        serialize_f32(f32),
        serialize_f64(f64),
        serialize_char(char),
        serialize_none(),
        serialize_unit(),
        serialize_unit_struct(&'static str),
        serialize_unit_variant(&'static str, u32, &'static str),
    );
    newtype_ops!(
        serialize_some(),
        serialize_newtype_struct(&'static str),
        serialize_newtype_variant(&'static str, u32, &'static str),
    );
    fn serialize_str(self, value: &str) -> Result<(), Self::Error> {
        self.value(value.len())
    }
    fn serialize_bytes(self, value: &[u8]) -> Result<(), Self::Error> {
        self.value(value.len())
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Compound<'a>, Self::Error> {
        self.value(0)?;
        Ok(Compound(self))
    }
    seq_ops!(
        serialize_tuple(usize),
        serialize_tuple_struct(&'static str, usize),
        serialize_tuple_variant(&'static str, u32, &'static str, usize),
        serialize_map(Option<usize>),
        serialize_struct(&'static str, usize),
        serialize_struct_variant(&'static str, u32, &'static str, usize),
    );
}
macro_rules! forward_compound {
    ($($trait:ident { $(fn $method:ident($($arg:ident: $ty:ty),*);)* })*) => {$(
        impl ser::$trait for Compound<'_> {
            type Ok = ();
            type Error = serde_json::Error;
            $(fn $method<T: ?Sized + Serialize>(&mut self $(, $arg: $ty)*, value: &T) -> Result<(), Self::Error> {
                value.serialize(&mut *self.0)
            })*
            fn end(self) -> Result<(), Self::Error> { Ok(()) }
        }
    )*};
}
forward_compound! {
    SerializeSeq { fn serialize_element(); }
    SerializeTuple { fn serialize_element(); }
    SerializeTupleStruct { fn serialize_field(); }
    SerializeTupleVariant { fn serialize_field(); }
    SerializeMap { fn serialize_key(); fn serialize_value(); }
    SerializeStruct { fn serialize_field(_k: &'static str); }
    SerializeStructVariant { fn serialize_field(_k: &'static str); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tuple_map_keys_and_nested_payloads_are_bounded_without_json() {
        let value =
            std::collections::BTreeMap::from([((1usize, 2usize), vec!["hello".to_string(); 4])]);
        let bytes = retained(&value, 32, usize::MAX).unwrap();
        assert!(bytes > std::mem::size_of_val(&value) + 20);
        assert_eq!(retained(&value, 32, bytes), Some(bytes));
        assert_eq!(retained(&value, 32, bytes - 1), None);
        assert_eq!(retained(&value, usize::MAX, 100), None);
    }
}
