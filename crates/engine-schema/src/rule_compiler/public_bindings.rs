// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! One public symbol registry for the text compiler and anonymous pack codec.
use crate::{RuleKind as K, Rules};

// This one table determines the stable wire code, reverse lookup and ID bound.
macro_rules! binding_kinds {
    ($( $variant:ident => ($number:literal, $bound:expr) ),* $(,)?) => {
        pub(crate) fn code(kind: K) -> Option<u8> {
            match kind { $(K::$variant => Some($number),)* _ => None }
        }
        pub(crate) fn kind(value: u8) -> Option<K> {
            match value { $($number => Some(K::$variant),)* _ => None }
        }
        pub(crate) fn count(rules: &Rules, kind: K) -> usize {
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
    DataLink => (14, |r: &Rules| r.data_links.len()),
    TileResource => (11, |r: &Rules| r.tile_resources.len()),
}
