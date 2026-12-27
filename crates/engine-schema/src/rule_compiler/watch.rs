// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Declarative subscriptions. Ordinary event records keep their original layout.

use super::decode::{Decode, Decoder};
use super::encode::Encode;
use super::parse::{Index, Parse, Reader, list};
use super::typed::*;

mod validate;
pub use validate::WatchDependency;

macro_rules! watch_enum {
    ($name:ident { $($variant:ident = $code:literal),+ }) => {
        #[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
        pub enum $name { $($variant),+ }
        impl Parse for $name {
            fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
                match s.trim() {
                    $(stringify!($variant) => Ok(Self::$variant),)+
                    _ => Err(format!("invalid {} value {s}", stringify!($name))),
                }
            }
        }
        impl Encode for $name {
            fn encode(&self, out: &mut Vec<u8>) {
                out.push(match self { $(Self::$variant => $code,)+ });
            }
        }
        impl Decode for $name {
            fn decode(reader: &mut Decoder<'_>) -> Result<Self, &'static str> {
                match u8::decode(reader)? {
                    $($code => Ok(Self::$variant),)+
                    _ => Err(concat!("invalid ", stringify!($name))),
                }
            }
        }
    };
}

watch_enum!(HouseTagEdge { Lost = 0, Any = 1 });
watch_enum!(WatchScope { Global = 0, House = 1, Entity = 2, Visible = 3, Identified = 4 });
watch_enum!(WatchEdge { Rise = 0, Fall = 1, Enter = 2, Leave = 3, Death = 4 });
watch_enum!(WatchInitial { Evaluate = 0, Baseline = 1 });
watch_enum!(WatchDisable { Reset = 0, Pause = 1 });
watch_enum!(WatchQuota { Instance = 0, House = 1, Global = 2 });
watch_enum!(WatchUntil { Dispatch = 0, Committed = 1, Released = 2 });
watch_enum!(ReceiptStage { Accepted = 0, Committed = 1, Released = 2, Cancelled = 3, Failed = 4, Rejected = 5 });

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct WatchDef {
    pub scope: WatchScope,
    pub house: Option<u8>,
    pub rect: Option<[i32; 4]>,
    pub surface: Option<u16>,
    pub filter: Option<FilterId>,
    pub edge: WatchEdge,
    pub hold: u32,
    pub initial: WatchInitial,
    pub enabled: Option<ConditionId>,
    pub disable: WatchDisable,
    pub limit: u32,
    pub quota: WatchQuota,
    pub cooldown: u32,
    pub until: WatchUntil,
    pub retry_delay: u32,
    pub retries: u16,
}

impl Parse for [i32; 4] {
    fn parse(s: &str, index: &mut Index) -> Result<Self, String> {
        let coordinates = list(s)?;
        let [x0, y0, x1, y1] = coordinates.as_slice() else {
            return Err("Watch.Rect requires x0,y0,x1,y1".into());
        };
        Ok([
            i32::parse(x0, index)?,
            i32::parse(y0, index)?,
            i32::parse(x1, index)?,
            i32::parse(y1, index)?,
        ])
    }
}

impl WatchDef {
    pub fn instantaneous(self) -> bool {
        matches!(
            self.edge,
            WatchEdge::Enter | WatchEdge::Leave | WatchEdge::Death
        )
    }

    pub fn observed(self) -> bool {
        matches!(self.scope, WatchScope::Visible | WatchScope::Identified)
    }

    pub fn spatial(self) -> bool {
        self.observed() || self.scope == WatchScope::Entity
    }

    pub(super) fn read(reader: &mut Reader<'_>) -> Self {
        let watch = Self {
            scope: reader.required("Watch.Scope").unwrap_or(WatchScope::Global),
            house: reader.optional("Watch.House"),
            rect: reader.optional("Watch.Rect"),
            surface: reader.optional("Watch.Surface"),
            filter: reader.optional("Watch.Filter"),
            edge: reader.optional("Watch.Edge").unwrap_or(WatchEdge::Rise),
            hold: reader.optional("Watch.Hold").unwrap_or(1),
            initial: reader
                .optional("Watch.Initial")
                .unwrap_or(WatchInitial::Evaluate),
            enabled: reader.optional("Watch.Enabled"),
            disable: reader
                .optional("Watch.Disable")
                .unwrap_or(WatchDisable::Reset),
            limit: reader.optional("Watch.Limit").unwrap_or(0),
            quota: reader
                .optional("Watch.Quota")
                .unwrap_or(WatchQuota::Instance),
            cooldown: reader.optional("Watch.Cooldown").unwrap_or(0),
            until: reader
                .optional("Watch.Until")
                .unwrap_or(WatchUntil::Dispatch),
            retry_delay: reader.optional("Watch.RetryDelay").unwrap_or(0),
            retries: reader.optional("Watch.Retries").unwrap_or(0),
        };
        if let Err((key, message)) = watch.validate_shape() {
            let field = reader
                .section
                .fields
                .get(key)
                .unwrap_or(&reader.section.fields["Event"]);
            reader.report(field, message);
        }
        watch
    }

    /// All local constraints are checked at the INI field and the binary event.
    /// The compiled table checks references and actor bindings afterwards.
    pub(super) fn validate_shape(self) -> Result<(), (&'static str, &'static str)> {
        let household = self.observed() || self.scope == WatchScope::House;
        if self.house.is_some_and(|h| h >= 32 || !household) {
            return Err((
                "Watch.House",
                "Watch.House (0..31) requires House, Visible or Identified",
            ));
        }
        if self.quota == WatchQuota::House && !household {
            return Err((
                "Watch.Quota",
                "House quota requires House, Visible or Identified",
            ));
        }
        if self.rect.is_some_and(|[x0, y0, x1, y1]| x1 < x0 || y1 < y0) {
            return Err((
                "Watch.Rect",
                "Watch.Rect must be an ordered, inclusive rectangle",
            ));
        }
        let region = self.rect.is_some() || self.surface.is_some();
        if region && !self.spatial() {
            let key = if self.rect.is_some() {
                "Watch.Rect"
            } else {
                "Watch.Surface"
            };
            return Err((
                key,
                "Watch.Rect and Watch.Surface require Entity, Visible or Identified",
            ));
        }
        if self.filter.is_some() && !self.observed() {
            return Err((
                "Watch.Filter",
                "Watch.Filter requires Visible or Identified",
            ));
        }
        if self.hold == 0 || self.instantaneous() && self.hold != 1 {
            return Err((
                "Watch.Hold",
                "Watch.Hold must be positive and exactly one for Enter, Leave or Death",
            ));
        }
        match self.edge {
            WatchEdge::Enter | WatchEdge::Leave if self.scope != WatchScope::Entity || !region => {
                return Err((
                    "Watch.Edge",
                    "Enter and Leave require Entity and a rectangle or surface",
                ));
            }
            WatchEdge::Death if !self.observed() => {
                return Err(("Watch.Edge", "Death requires Visible or Identified"));
            }
            _ => {}
        }
        if self.instantaneous() && self.initial != WatchInitial::Evaluate {
            return Err((
                "Watch.Initial",
                "Watch.Initial=Baseline requires a sustained edge",
            ));
        }
        if self.disable == WatchDisable::Pause && (self.enabled.is_none() || self.instantaneous()) {
            return Err((
                "Watch.Disable",
                "Watch.Disable=Pause requires Watch.Enabled and a sustained edge",
            ));
        }
        if (self.retry_delay == 0) != (self.retries == 0)
            || self.retries != 0 && (self.until == WatchUntil::Dispatch || self.instantaneous())
        {
            let key = if self.retries != 0 {
                "Watch.Retries"
            } else {
                "Watch.RetryDelay"
            };
            return Err((
                key,
                "Watch.RetryDelay and Watch.Retries must be positive together on a tracked request with a sustained edge",
            ));
        }
        Ok(())
    }
}
