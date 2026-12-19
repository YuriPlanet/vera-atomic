// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded decoding of the canonical V46 rule stream.
use super::*;
use crate::{CounterId, TagId, TemplateId};

mod enums;
mod records;
mod tables;
#[cfg(test)]
mod tests;
mod validate;
pub(crate) use tables::decode_tables;

pub(super) struct Decoder<'a> {
    bytes: &'a [u8],
    offset: usize,
    allocation: usize,
    references: Vec<(&'static str, u32)>,
}

impl<'a> Decoder<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            offset: 0,
            allocation: 0,
            references: Vec::new(),
        }
    }
    fn take(&mut self, count: usize) -> Result<&'a [u8], &'static str> {
        let end = self.offset.checked_add(count).ok_or("length overflow")?;
        let result = self.bytes.get(self.offset..end).ok_or("truncated rules")?;
        self.offset = end;
        Ok(result)
    }
    fn reference(&mut self, name: &'static str, value: u32) -> Result<u32, &'static str> {
        self.charge(std::mem::size_of::<(&'static str, u32)>())?;
        self.references.push((name, value));
        Ok(value)
    }
    fn charge(&mut self, n: usize) -> Result<(), &'static str> {
        self.allocation = self
            .allocation
            .checked_add(n)
            .ok_or("allocation overflow")?;
        if self.allocation > 128 * 1024 * 1024 {
            return Err("rule allocation limit");
        }
        Ok(())
    }
}

pub(super) trait Decode: Sized {
    const MIN_SIZE: usize = 1;
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str>;
}

macro_rules! number { ($($t:ty),*) => { $(impl Decode for $t {
    const MIN_SIZE: usize = std::mem::size_of::<Self>();
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let bytes: [u8; std::mem::size_of::<Self>()] = r.take(std::mem::size_of::<Self>())?.try_into().map_err(|_| "invalid number")?;
        Ok(Self::from_le_bytes(bytes))
    }
})* }; }
number!(u8, u16, u32, u64, i16, i32, i64);
impl Decode for bool {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err("invalid boolean"),
        }
    }
}
impl<T: Decode> Decode for Option<T> {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            0 => Ok(None),
            1 => Ok(Some(T::decode(r)?)),
            _ => Err("invalid option"),
        }
    }
}
impl<T: Decode> Decode for Vec<T> {
    const MIN_SIZE: usize = 4;
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let count = u32::decode(r)? as usize;
        if count > 1_000_000 {
            return Err("rule sequence limit");
        }
        // Reject impossible counts before reserving; UiSlotDef has an empty V46 record.
        let minimum = count
            .checked_mul(T::MIN_SIZE)
            .ok_or("sequence length overflow")?;
        if minimum > r.bytes.len() - r.offset {
            return Err("truncated rule sequence");
        }
        r.charge(
            count
                .checked_mul(std::mem::size_of::<T>().max(1))
                .ok_or("allocation overflow")?,
        )?;
        let mut result = Vec::new();
        result
            .try_reserve_exact(count)
            .map_err(|_| "allocation failed")?;
        for _ in 0..count {
            result.push(T::decode(r)?);
        }
        Ok(result)
    }
}
impl<T: Decode, const N: usize> Decode for [T; N] {
    const MIN_SIZE: usize = N * T::MIN_SIZE;
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let mut v = Vec::with_capacity(N);
        for _ in 0..N {
            v.push(T::decode(r)?);
        }
        v.try_into().map_err(|_| "invalid array")
    }
}
impl<A: Decode, B: Decode> Decode for (A, B) {
    const MIN_SIZE: usize = A::MIN_SIZE + B::MIN_SIZE;
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        Ok((A::decode(r)?, B::decode(r)?))
    }
}
impl<A: Decode, B: Decode, C: Decode> Decode for (A, B, C) {
    const MIN_SIZE: usize = A::MIN_SIZE + B::MIN_SIZE + C::MIN_SIZE;
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        Ok((A::decode(r)?, B::decode(r)?, C::decode(r)?))
    }
}

macro_rules! ids { ($($t:ident => $kind:literal),* $(,)?) => { $(impl Decode for $t {
    const MIN_SIZE: usize = 4;
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> { let value = u32::decode(r)?; Ok(Self(r.reference($kind, value)?)) }
})* }; }
ids!(TagId => "tag", CounterId => "counter", TemplateId => "entity", EventId => "event", StatusId => "status", ConditionId => "condition", EffectId => "effect", AbilityId => "ability", FilterId => "filter", SearchAreaId => "search area", UiBindingId => "ui binding", CastStepId => "cast step", DataLinkId => "data link", QueueManagerId => "queue manager", UiButtonId => "ui button", LocomotorId => "locomotor", UiSlotId => "ui slot", ArmorId => "armor", CellFieldId => "cell field", TileEffectId => "tile effect", WarheadId => "warhead", ValueExprId => "value expression", TileResourceId => "tile resource", CellPlacementId => "cell placement", WeightedChoiceId => "weighted choice", CellQueryId => "cell query", SurfaceSpanId => "surface span");
