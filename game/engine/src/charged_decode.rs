//! Strict positional decoding with a separate conservative allocation budget (moved here from the handover
//! checkpoint reader, which still uses it, so every `world.dat` decode can: the 2026-12 security review).
//! Sequence hints are suppressed BEFORE Vec allocation; every element is charged
//! at four times its inline size plus node overhead before its seed is run. Borrowed
//! strings/bytes are charged before an owned visitor copies them. This bounds
//! collection capacity growth and map/tree overhead, including zero-sized input.
use serde::Deserialize;
use serde::de::{
    self, DeserializeSeed, Deserializer, EnumAccess, MapAccess, SeqAccess, VariantAccess, Visitor,
};
use std::{cell::RefCell, fmt};

/// What one decode may still allocate, as charged.
pub(crate) struct Budget {
    pub(crate) remaining: usize,
    pub(crate) depth: usize,
    /// Each sequence, map or variant element is charged `scale` times its size in memory plus `node` bytes.
    pub(crate) scale: usize,
    pub(crate) node: usize,
}

impl Budget {
    /// The handover checkpoint's rates: four times an element's size plus 128 bytes, deliberately far above
    /// what it occupies.
    pub(crate) const CHECKPOINT: (usize, usize) = (4, 128);
    /// A `world.dat` open's rates: about what an element really occupies (twice its size, for a `Vec`
    /// that grew by doubling, plus 32 bytes of map or tree node), so the budget is close to the decoded
    /// save's own memory and a large world the game wrote is not refused.
    pub(crate) const WORLD: (usize, usize) = (2, 32);

    /// A budget of `bytes` at `(scale, node)` rates.
    pub(crate) fn new(bytes: usize, (scale, node): (usize, usize)) -> RefCell<Self> {
        RefCell::new(Self { remaining: bytes, depth: 0, scale, node })
    }

    /// Charge one element of `size` bytes in memory.
    pub(crate) fn charge_element<E: de::Error>(&mut self, size: usize) -> std::result::Result<(), E> {
        let bytes = size.saturating_mul(self.scale).saturating_add(self.node);
        self.charge(bytes)
    }
}

/// `T` from `d`, every element it holds charged to `budget` before it is made; past the budget the decode
/// fails before the allocation.
pub(crate) fn charged<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    d: D,
    budget: &RefCell<Budget>,
) -> std::result::Result<T, D::Error> {
    budget.borrow_mut().charge::<D::Error>(std::mem::size_of::<T>().saturating_mul(2))?;
    T::deserialize(B { d, b: budget })
}
impl Budget {
    pub(crate) fn charge<E: de::Error>(&mut self, bytes: usize) -> std::result::Result<(), E> {
        self.remaining = self
            .remaining
            .checked_sub(bytes)
            .ok_or_else(|| E::custom("decode allocation cap"))?;
        Ok(())
    }
}
pub(crate) struct B<'a, D> {
    pub(crate) d: D,
    pub(crate) b: &'a RefCell<Budget>,
}
struct V<'a, T> {
    v: T,
    b: &'a RefCell<Budget>,
}
struct Seed<'a, S> {
    s: S,
    b: &'a RefCell<Budget>,
}
impl<'de, S: DeserializeSeed<'de>> DeserializeSeed<'de> for Seed<'_, S> {
    type Value = S::Value;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> std::result::Result<Self::Value, D::Error> {
        self.s.deserialize(B { d, b: self.b })
    }
}
struct Depth<'a>(&'a RefCell<Budget>);
impl Drop for Depth<'_> {
    fn drop(&mut self) {
        self.0.borrow_mut().depth -= 1;
    }
}
impl<'a, D> B<'a, D> {
    fn enter<E: de::Error>(&self) -> std::result::Result<Depth<'a>, E> {
        let mut b = self.b.borrow_mut();
        if b.depth >= 128 {
            return Err(E::custom("checkpoint nesting cap"));
        }
        b.depth += 1;
        Ok(Depth(self.b))
    }
}
macro_rules! forward {
    ($($method:ident),* $(,)?) => {$ (
        fn $method<T:Visitor<'de>>(self,v:T)->std::result::Result<T::Value,Self::Error> {
            let _depth=self.enter()?;self.d.$method(V{v,b:self.b})
        }
    )*};
}
impl<'de, D: Deserializer<'de>> Deserializer<'de> for B<'_, D> {
    type Error = D::Error;
    forward!(
        deserialize_any,
        deserialize_bool,
        deserialize_i8,
        deserialize_i16,
        deserialize_i32,
        deserialize_i64,
        deserialize_i128,
        deserialize_u8,
        deserialize_u16,
        deserialize_u32,
        deserialize_u64,
        deserialize_u128,
        deserialize_f32,
        deserialize_f64,
        deserialize_char
    );
    fn deserialize_str<T: Visitor<'de>>(self, v: T) -> std::result::Result<T::Value, Self::Error> {
        let _depth = self.enter()?;
        self.d.deserialize_str(V { v, b: self.b })
    }
    fn deserialize_string<T: Visitor<'de>>(
        self,
        v: T,
    ) -> std::result::Result<T::Value, Self::Error> {
        let _depth = self.enter()?;
        self.d.deserialize_str(V { v, b: self.b })
    }
    fn deserialize_bytes<T: Visitor<'de>>(
        self,
        v: T,
    ) -> std::result::Result<T::Value, Self::Error> {
        let _depth = self.enter()?;
        self.d.deserialize_bytes(V { v, b: self.b })
    }
    fn deserialize_byte_buf<T: Visitor<'de>>(
        self,
        v: T,
    ) -> std::result::Result<T::Value, Self::Error> {
        let _depth = self.enter()?;
        self.d.deserialize_bytes(V { v, b: self.b })
    }
    fn deserialize_option<T: Visitor<'de>>(
        self,
        v: T,
    ) -> std::result::Result<T::Value, Self::Error> {
        let _depth = self.enter()?;
        self.d.deserialize_option(V { v, b: self.b })
    }
    fn deserialize_unit<T: Visitor<'de>>(self, v: T) -> std::result::Result<T::Value, Self::Error> {
        let _depth = self.enter()?;
        self.d.deserialize_unit(V { v, b: self.b })
    }
    fn deserialize_seq<T: Visitor<'de>>(self, v: T) -> std::result::Result<T::Value, Self::Error> {
        let _depth = self.enter()?;
        self.d.deserialize_seq(V { v, b: self.b })
    }
    fn deserialize_map<T: Visitor<'de>>(self, v: T) -> std::result::Result<T::Value, Self::Error> {
        let _depth = self.enter()?;
        self.d.deserialize_map(V { v, b: self.b })
    }
    fn deserialize_identifier<T: Visitor<'de>>(
        self,
        v: T,
    ) -> std::result::Result<T::Value, Self::Error> {
        let _depth = self.enter()?;
        self.d.deserialize_identifier(V { v, b: self.b })
    }
    fn deserialize_ignored_any<T: Visitor<'de>>(
        self,
        v: T,
    ) -> std::result::Result<T::Value, Self::Error> {
        let _depth = self.enter()?;
        self.d.deserialize_ignored_any(V { v, b: self.b })
    }
    fn deserialize_unit_struct<T: Visitor<'de>>(
        self,
        name: &'static str,
        v: T,
    ) -> std::result::Result<T::Value, Self::Error> {
        let _depth = self.enter()?;
        self.d.deserialize_unit_struct(name, V { v, b: self.b })
    }
    fn deserialize_newtype_struct<T: Visitor<'de>>(
        self,
        name: &'static str,
        v: T,
    ) -> std::result::Result<T::Value, Self::Error> {
        let _depth = self.enter()?;
        self.d.deserialize_newtype_struct(name, V { v, b: self.b })
    }
    fn deserialize_tuple<T: Visitor<'de>>(
        self,
        len: usize,
        v: T,
    ) -> std::result::Result<T::Value, Self::Error> {
        let _depth = self.enter()?;
        self.d.deserialize_tuple(len, V { v, b: self.b })
    }
    fn deserialize_tuple_struct<T: Visitor<'de>>(
        self,
        name: &'static str,
        len: usize,
        v: T,
    ) -> std::result::Result<T::Value, Self::Error> {
        let _depth = self.enter()?;
        self.d
            .deserialize_tuple_struct(name, len, V { v, b: self.b })
    }
    fn deserialize_struct<T: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        v: T,
    ) -> std::result::Result<T::Value, Self::Error> {
        let _depth = self.enter()?;
        self.d.deserialize_struct(name, fields, V { v, b: self.b })
    }
    fn deserialize_enum<T: Visitor<'de>>(
        self,
        name: &'static str,
        variants: &'static [&'static str],
        v: T,
    ) -> std::result::Result<T::Value, Self::Error> {
        let _depth = self.enter()?;
        self.d.deserialize_enum(name, variants, V { v, b: self.b })
    }
    fn is_human_readable(&self) -> bool {
        self.d.is_human_readable()
    }
}
impl<'de, T: Visitor<'de>> Visitor<'de> for V<'_, T> {
    type Value = T::Value;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.v.expecting(f)
    }
    fn visit_bool<E: de::Error>(self, x: bool) -> std::result::Result<Self::Value, E> {
        self.v.visit_bool(x)
    }
    fn visit_i8<E: de::Error>(self, x: i8) -> std::result::Result<Self::Value, E> {
        self.v.visit_i8(x)
    }
    fn visit_i16<E: de::Error>(self, x: i16) -> std::result::Result<Self::Value, E> {
        self.v.visit_i16(x)
    }
    fn visit_i32<E: de::Error>(self, x: i32) -> std::result::Result<Self::Value, E> {
        self.v.visit_i32(x)
    }
    fn visit_i64<E: de::Error>(self, x: i64) -> std::result::Result<Self::Value, E> {
        self.v.visit_i64(x)
    }
    fn visit_i128<E: de::Error>(self, x: i128) -> std::result::Result<Self::Value, E> {
        self.v.visit_i128(x)
    }
    fn visit_u8<E: de::Error>(self, x: u8) -> std::result::Result<Self::Value, E> {
        self.v.visit_u8(x)
    }
    fn visit_u16<E: de::Error>(self, x: u16) -> std::result::Result<Self::Value, E> {
        self.v.visit_u16(x)
    }
    fn visit_u32<E: de::Error>(self, x: u32) -> std::result::Result<Self::Value, E> {
        self.v.visit_u32(x)
    }
    fn visit_u64<E: de::Error>(self, x: u64) -> std::result::Result<Self::Value, E> {
        self.v.visit_u64(x)
    }
    fn visit_u128<E: de::Error>(self, x: u128) -> std::result::Result<Self::Value, E> {
        self.v.visit_u128(x)
    }
    fn visit_f32<E: de::Error>(self, x: f32) -> std::result::Result<Self::Value, E> {
        self.v.visit_f32(x)
    }
    fn visit_f64<E: de::Error>(self, x: f64) -> std::result::Result<Self::Value, E> {
        self.v.visit_f64(x)
    }
    fn visit_char<E: de::Error>(self, x: char) -> std::result::Result<Self::Value, E> {
        self.v.visit_char(x)
    }
    fn visit_str<E: de::Error>(self, x: &str) -> std::result::Result<Self::Value, E> {
        self.b.borrow_mut().charge(x.len().saturating_mul(2))?;
        self.v.visit_str(x)
    }
    fn visit_borrowed_str<E: de::Error>(self, x: &'de str) -> std::result::Result<Self::Value, E> {
        self.b.borrow_mut().charge(x.len().saturating_mul(2))?;
        self.v.visit_borrowed_str(x)
    }
    fn visit_string<E: de::Error>(self, x: String) -> std::result::Result<Self::Value, E> {
        self.b.borrow_mut().charge(x.capacity())?;
        self.v.visit_string(x)
    }
    fn visit_bytes<E: de::Error>(self, x: &[u8]) -> std::result::Result<Self::Value, E> {
        self.b.borrow_mut().charge(x.len().saturating_mul(2))?;
        self.v.visit_bytes(x)
    }
    fn visit_borrowed_bytes<E: de::Error>(
        self,
        x: &'de [u8],
    ) -> std::result::Result<Self::Value, E> {
        self.b.borrow_mut().charge(x.len().saturating_mul(2))?;
        self.v.visit_borrowed_bytes(x)
    }
    fn visit_byte_buf<E: de::Error>(self, x: Vec<u8>) -> std::result::Result<Self::Value, E> {
        self.b.borrow_mut().charge(x.capacity())?;
        self.v.visit_byte_buf(x)
    }
    fn visit_unit<E: de::Error>(self) -> std::result::Result<Self::Value, E> {
        self.v.visit_unit()
    }
    fn visit_none<E: de::Error>(self) -> std::result::Result<Self::Value, E> {
        self.v.visit_none()
    }
    fn visit_some<D: Deserializer<'de>>(self, d: D) -> std::result::Result<Self::Value, D::Error> {
        self.v.visit_some(B { d, b: self.b })
    }
    fn visit_newtype_struct<D: Deserializer<'de>>(
        self,
        d: D,
    ) -> std::result::Result<Self::Value, D::Error> {
        self.b
            .borrow_mut()
            .charge(std::mem::size_of::<T::Value>().saturating_mul(2))?;
        self.v.visit_newtype_struct(B { d, b: self.b })
    }
    fn visit_seq<A: SeqAccess<'de>>(self, a: A) -> std::result::Result<Self::Value, A::Error> {
        self.v.visit_seq(B { d: a, b: self.b })
    }
    fn visit_map<A: MapAccess<'de>>(self, a: A) -> std::result::Result<Self::Value, A::Error> {
        self.v.visit_map(B { d: a, b: self.b })
    }
    fn visit_enum<A: EnumAccess<'de>>(self, a: A) -> std::result::Result<Self::Value, A::Error> {
        self.v.visit_enum(B { d: a, b: self.b })
    }
}
impl<'de, A: SeqAccess<'de>> SeqAccess<'de> for B<'_, A> {
    type Error = A::Error;
    fn next_element_seed<S: DeserializeSeed<'de>>(
        &mut self,
        s: S,
    ) -> std::result::Result<Option<S::Value>, Self::Error> {
        self.b.borrow_mut().charge_element(std::mem::size_of::<S::Value>())?;
        self.d.next_element_seed(Seed { s, b: self.b })
    }
    fn size_hint(&self) -> Option<usize> {
        Some(0)
    }
}
impl<'de, A: MapAccess<'de>> MapAccess<'de> for B<'_, A> {
    type Error = A::Error;
    fn next_key_seed<S: DeserializeSeed<'de>>(
        &mut self,
        s: S,
    ) -> std::result::Result<Option<S::Value>, Self::Error> {
        self.b.borrow_mut().charge_element(std::mem::size_of::<S::Value>())?;
        self.d.next_key_seed(Seed { s, b: self.b })
    }
    fn next_value_seed<S: DeserializeSeed<'de>>(
        &mut self,
        s: S,
    ) -> std::result::Result<S::Value, Self::Error> {
        self.b.borrow_mut().charge_element(std::mem::size_of::<S::Value>())?;
        self.d.next_value_seed(Seed { s, b: self.b })
    }
    fn size_hint(&self) -> Option<usize> {
        Some(0)
    }
}
impl<'a, 'de, A: EnumAccess<'de>> EnumAccess<'de> for B<'a, A> {
    type Error = A::Error;
    type Variant = B<'a, A::Variant>;
    fn variant_seed<S: DeserializeSeed<'de>>(
        self,
        s: S,
    ) -> std::result::Result<(S::Value, Self::Variant), Self::Error> {
        let (x, d) = self.d.variant_seed(Seed { s, b: self.b })?;
        Ok((x, B { d, b: self.b }))
    }
}
impl<'de, A: VariantAccess<'de>> VariantAccess<'de> for B<'_, A> {
    type Error = A::Error;
    fn unit_variant(self) -> std::result::Result<(), Self::Error> {
        self.d.unit_variant()
    }
    fn newtype_variant_seed<S: DeserializeSeed<'de>>(
        self,
        s: S,
    ) -> std::result::Result<S::Value, Self::Error> {
        self.b.borrow_mut().charge_element(std::mem::size_of::<S::Value>())?;
        self.d.newtype_variant_seed(Seed { s, b: self.b })
    }
    fn tuple_variant<T: Visitor<'de>>(
        self,
        len: usize,
        v: T,
    ) -> std::result::Result<T::Value, Self::Error> {
        self.d.tuple_variant(len, V { v, b: self.b })
    }
    fn struct_variant<T: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        v: T,
    ) -> std::result::Result<T::Value, Self::Error> {
        self.d.struct_variant(fields, V { v, b: self.b })
    }
}
