use crate::keyword::KeywordId;
use serde::Serialize;
use serde::ser::{self, Serializer};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Variant {
    enum_name: &'static str,
    name: &'static str,
}

impl Variant {
    pub fn name(self) -> &'static str {
        self.name
    }

    pub fn of<T: Serialize>(value: &T) -> Self {
        let mut first = None;
        walk(value, &mut |variant| {
            first = Some(variant);
            true
        });
        first.expect("the value is an externally tagged enum")
    }
}

pub fn mentions<T: Serialize + ?Sized>(tree: &T, wanted: &[Variant]) -> bool {
    let mut found = false;
    walk(tree, &mut |variant| {
        found = wanted.contains(&variant);
        found
    });
    found
}

pub fn keywords_in<T: Serialize + ?Sized>(tree: &T, mut found: impl FnMut(KeywordId)) {
    let of_keywords = Variant::of(&KeywordId::Flying).enum_name;
    walk(tree, &mut |variant| {
        if variant.enum_name == of_keywords
            && let Some(kind) = KeywordId::ALL
                .iter()
                .find(|kind| Variant::of(*kind) == variant)
        {
            found(*kind);
        }
        false
    });
}

fn walk<T: Serialize + ?Sized>(tree: &T, stop_at: &mut dyn FnMut(Variant) -> bool) {
    let _stopped_early = tree.serialize(&mut Walker { stop_at });
}

struct Walker<'a> {
    stop_at: &'a mut dyn FnMut(Variant) -> bool,
}

impl Walker<'_> {
    fn visit(&mut self, enum_name: &'static str, name: &'static str) -> Result<(), Stop> {
        if (self.stop_at)(Variant { enum_name, name }) {
            Err(Stop)
        } else {
            Ok(())
        }
    }
}

#[derive(Debug)]
struct Stop;

impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("stopped walking")
    }
}

impl std::error::Error for Stop {}

impl ser::Error for Stop {
    fn custom<T: fmt::Display>(_: T) -> Self {
        Stop
    }
}

impl<'a, 'b> Serializer for &'a mut Walker<'b> {
    type Ok = ();
    type Error = Stop;
    type SerializeSeq = Self;
    type SerializeTuple = Self;
    type SerializeTupleStruct = Self;
    type SerializeTupleVariant = Self;
    type SerializeMap = Self;
    type SerializeStruct = Self;
    type SerializeStructVariant = Self;

    fn serialize_bool(self, _: bool) -> Result<(), Stop> {
        Ok(())
    }
    fn serialize_i8(self, _: i8) -> Result<(), Stop> {
        Ok(())
    }
    fn serialize_i16(self, _: i16) -> Result<(), Stop> {
        Ok(())
    }
    fn serialize_i32(self, _: i32) -> Result<(), Stop> {
        Ok(())
    }
    fn serialize_i64(self, _: i64) -> Result<(), Stop> {
        Ok(())
    }
    fn serialize_u8(self, _: u8) -> Result<(), Stop> {
        Ok(())
    }
    fn serialize_u16(self, _: u16) -> Result<(), Stop> {
        Ok(())
    }
    fn serialize_u32(self, _: u32) -> Result<(), Stop> {
        Ok(())
    }
    fn serialize_u64(self, _: u64) -> Result<(), Stop> {
        Ok(())
    }
    fn serialize_f32(self, _: f32) -> Result<(), Stop> {
        Ok(())
    }
    fn serialize_f64(self, _: f64) -> Result<(), Stop> {
        Ok(())
    }
    fn serialize_char(self, _: char) -> Result<(), Stop> {
        Ok(())
    }
    fn serialize_str(self, _: &str) -> Result<(), Stop> {
        Ok(())
    }
    fn serialize_bytes(self, _: &[u8]) -> Result<(), Stop> {
        Ok(())
    }
    fn serialize_none(self) -> Result<(), Stop> {
        Ok(())
    }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<(), Stop> {
        value.serialize(self)
    }
    fn serialize_unit(self) -> Result<(), Stop> {
        Ok(())
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result<(), Stop> {
        Ok(())
    }
    fn serialize_unit_variant(
        self,
        enum_name: &'static str,
        _: u32,
        name: &'static str,
    ) -> Result<(), Stop> {
        self.visit(enum_name, name)
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        value: &T,
    ) -> Result<(), Stop> {
        value.serialize(self)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        enum_name: &'static str,
        _: u32,
        name: &'static str,
        value: &T,
    ) -> Result<(), Stop> {
        self.visit(enum_name, name)?;
        value.serialize(self)
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Self, Stop> {
        Ok(self)
    }
    fn serialize_tuple(self, _: usize) -> Result<Self, Stop> {
        Ok(self)
    }
    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Self, Stop> {
        Ok(self)
    }
    fn serialize_tuple_variant(
        self,
        enum_name: &'static str,
        _: u32,
        name: &'static str,
        _: usize,
    ) -> Result<Self, Stop> {
        self.visit(enum_name, name)?;
        Ok(self)
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Self, Stop> {
        Ok(self)
    }
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Self, Stop> {
        Ok(self)
    }
    fn serialize_struct_variant(
        self,
        enum_name: &'static str,
        _: u32,
        name: &'static str,
        _: usize,
    ) -> Result<Self, Stop> {
        self.visit(enum_name, name)?;
        Ok(self)
    }
}

impl ser::SerializeSeq for &mut Walker<'_> {
    type Ok = ();
    type Error = Stop;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Stop> {
        value.serialize(&mut **self)
    }
    fn end(self) -> Result<(), Stop> {
        Ok(())
    }
}

impl ser::SerializeTuple for &mut Walker<'_> {
    type Ok = ();
    type Error = Stop;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Stop> {
        value.serialize(&mut **self)
    }
    fn end(self) -> Result<(), Stop> {
        Ok(())
    }
}

impl ser::SerializeTupleStruct for &mut Walker<'_> {
    type Ok = ();
    type Error = Stop;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Stop> {
        value.serialize(&mut **self)
    }
    fn end(self) -> Result<(), Stop> {
        Ok(())
    }
}

impl ser::SerializeTupleVariant for &mut Walker<'_> {
    type Ok = ();
    type Error = Stop;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Stop> {
        value.serialize(&mut **self)
    }
    fn end(self) -> Result<(), Stop> {
        Ok(())
    }
}

impl ser::SerializeMap for &mut Walker<'_> {
    type Ok = ();
    type Error = Stop;
    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), Stop> {
        key.serialize(&mut **self)
    }
    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Stop> {
        value.serialize(&mut **self)
    }
    fn end(self) -> Result<(), Stop> {
        Ok(())
    }
}

impl ser::SerializeStruct for &mut Walker<'_> {
    type Ok = ();
    type Error = Stop;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        _: &'static str,
        value: &T,
    ) -> Result<(), Stop> {
        value.serialize(&mut **self)
    }
    fn end(self) -> Result<(), Stop> {
        Ok(())
    }
}

impl ser::SerializeStructVariant for &mut Walker<'_> {
    type Ok = ();
    type Error = Stop;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        _: &'static str,
        value: &T,
    ) -> Result<(), Stop> {
        value.serialize(&mut **self)
    }
    fn end(self) -> Result<(), Stop> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Effect, Filter, ObjRef, PlayerRef, Value};

    #[test]
    fn finds_a_variant_deep_inside_and_tells_apart_variants_of_the_same_name() {
        let effects = vec![Effect::GainLife {
            amount: Value::Count(ObjRef::Triggering),
            player: PlayerRef::You,
        }];
        assert!(mentions(&effects, &[Variant::of(&ObjRef::Triggering)]));
        assert!(!mentions(&effects, &[Variant::of(&ObjRef::Source)]));
        assert!(!mentions(
            &effects,
            &[Variant::of(&PlayerRef::TriggeringPlayer)]
        ));
        assert!(!mentions(&effects, &[Variant::of(&Filter::SelfRef)]));
    }
}
