// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Explicit external binding kinds; never serialize internal source locations.
use super::*;
use crate::{
    AbilityId, CounterId, RuleKind as K, RuleSymbol, SourceLocation, Symbols, TagId, TemplateId,
};
use std::collections::BTreeSet;

// This one table determines the stable wire code, reverse lookup and ID bound.
macro_rules! binding_kinds {
    ($( $variant:ident => ($number:literal, $bound:expr) ),* $(,)?) => {
        fn code(kind: K) -> Option<u8> {
            if !crate::rule_compiler::externally_bindable_kind(kind) { return None; }
            match kind { $(K::$variant => Some($number),)* _ => None }
        }
        fn kind(value: u8) -> Option<K> {
            match value { $($number => Some(K::$variant),)* _ => None }
        }
        fn count(rules: &Rules, kind: K) -> usize {
            match kind { $(K::$variant => ($bound)(rules),)* _ => 0 }
        }
    };
}
binding_kinds! {
    Tag => (1, |r: &Rules| r.tag_count),
    Counter => (2, |r: &Rules| r.counters.len()),
    Entity => (3, |r: &Rules| r.entities.len()),
    Condition => (5, |r: &Rules| r.conditions.len()),
    Ability => (6, |r: &Rules| r.abilities.len()),
    UiButton => (7, |r: &Rules| r.ui_buttons.len()),
    UiBinding => (13, |r: &Rules| r.ui_bindings.len()),
    UiSlot => (8, |r: &Rules| r.ui_slots.len()),
    Warhead => (9, |r: &Rules| r.warheads.len()),
    Status => (10, |r: &Rules| r.statuses.len()),
    CellField => (12, |r: &Rules| r.cell_fields.len()),
    TileResource => (11, |r: &Rules| r.tile_resources.len()),
}
fn reserved_anonymous(name: &str) -> bool {
    let Some(suffix) = name.strip_prefix("__Vrp") else {
        return false;
    };
    let Some((namespace, _)) = suffix.split_once('_') else {
        return false;
    };
    !namespace.is_empty() && namespace.bytes().all(|byte| byte.is_ascii_digit())
}

pub(super) fn write(
    out: &mut Vec<u8>,
    symbols: &Symbols,
    strip: StripMode,
    selected: &[(K, &str)],
) -> Result<(), PackError> {
    let mut pending: BTreeSet<_> = selected.iter().copied().collect();
    if pending.iter().any(|(kind, _)| code(*kind).is_none()) {
        return Err(PackError::InvalidReference("unsupported binding kind"));
    }
    let mut entries = Vec::new();
    for s in symbols.iter() {
        let explicitly_selected = pending.remove(&(s.kind, s.name.as_str()));
        if explicitly_selected && (s.private_to_preset_pack || reserved_anonymous(&s.name)) {
            return Err(PackError::InvalidReference("private preset symbol"));
        }
        if strip == StripMode::Bindings
            && code(s.kind).is_some()
            && !s.private_to_preset_pack
            && !reserved_anonymous(&s.name)
            && (s.externally_bindable || explicitly_selected)
        {
            entries.push(s);
        }
    }
    if !pending.is_empty() {
        return Err(PackError::InvalidReference("binding name not found"));
    }
    entries.sort_unstable_by_key(|s| (code(s.kind), s.id));
    out.extend_from_slice(
        &u32::try_from(entries.len())
            .map_err(|_| PackError::TooLarge)?
            .to_le_bytes(),
    );
    for s in entries {
        let len = u32::try_from(s.name.len()).map_err(|_| PackError::TooLarge)?;
        out.push(code(s.kind).expect("filtered kind"));
        out.extend_from_slice(&s.id.to_le_bytes());
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(s.name.as_bytes());
    }
    Ok(())
}
fn take<'a>(bytes: &mut &'a [u8], n: usize) -> Result<&'a [u8], PackError> {
    let (head, tail) = bytes
        .split_at_checked(n)
        .ok_or(PackError::InvalidPayload("truncated bindings"))?;
    *bytes = tail;
    Ok(head)
}
fn number(bytes: &mut &[u8]) -> Result<u32, PackError> {
    Ok(u32::from_le_bytes(
        take(bytes, 4)?.try_into().expect("four bytes"),
    ))
}
pub(super) fn read(
    mut bytes: &[u8],
    strip: StripMode,
    rules: &Rules,
) -> Result<Symbols, PackError> {
    let n = number(&mut bytes)? as usize;
    if n > 1_000_000 || n > bytes.len() / 9 || (strip == StripMode::All && n != 0) {
        return Err(PackError::InvalidPayload("invalid binding count"));
    }
    let mut symbols = Symbols::default();
    let mut names = BTreeSet::new();
    let mut previous = None;
    for _ in 0..n {
        let kcode = take(&mut bytes, 1)?[0];
        let k = kind(kcode).ok_or(PackError::InvalidPayload("unknown binding kind"))?;
        let id = number(&mut bytes)?;
        let length = number(&mut bytes)? as usize;
        let name = std::str::from_utf8(take(&mut bytes, length)?)
            .map_err(|_| PackError::InvalidPayload("invalid binding name"))?;
        if !crate::named(name)
            || !names.insert((kcode, name.to_owned()))
            || previous.is_some_and(|x| x >= (kcode, id))
        {
            return Err(PackError::InvalidPayload("duplicate or invalid binding"));
        }
        if id as usize >= count(rules, k) {
            return Err(PackError::InvalidReference("binding ID"));
        }
        previous = Some((kcode, id));
        let name = name.to_owned();
        match k {
            K::Tag => {
                symbols.tags.insert(name.clone(), TagId(id));
            }
            K::Counter => {
                symbols.counters.insert(name.clone(), CounterId(id));
            }
            K::Entity => {
                symbols.templates.insert(name.clone(), TemplateId(id));
            }
            K::Ability => {
                symbols.abilities.insert(name.clone(), AbilityId(id));
            }
            _ => {}
        }
        symbols.entries.push(RuleSymbol {
            kind: k,
            id,
            name,
            externally_bindable: true,
            private_to_preset_pack: false,
            location: SourceLocation {
                source: String::new(),
                section: String::new(),
                line: 0,
            },
        });
    }
    if !bytes.is_empty() {
        return Err(PackError::InvalidPayload("trailing bindings"));
    }
    Ok(symbols)
}
