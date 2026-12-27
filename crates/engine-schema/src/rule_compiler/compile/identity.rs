// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::super::parse::{Index, Parse, call};
use super::{IdentityDef, Reader};
use crate::{IntentSignal, TagId};

impl Parse for IntentSignal {
    fn parse(s: &str, index: &mut Index) -> Result<Self, String> {
        let (kind, args) = call(s)?;
        let [tag] = args.as_slice() else {
            return Err("expected one detector tag".into());
        };
        let tag = TagId::parse(tag, index)?;
        match kind {
            "Orders" => Ok(Self::Orders(tag)),
            "Impact" => Ok(Self::Impact(tag)),
            _ => Err("expected Orders(tag) or Impact(tag)".into()),
        }
    }
}

pub(super) fn parse(r: &mut Reader<'_>, sensors: u16) -> IdentityDef {
    let def = IdentityDef {
        detector_tag: r.optional("Visibility.IdentityDetectorTag"),
        exposed_tag: r.optional("Visibility.ExposedTag"),
        blink_tag: r.optional("Visibility.BlinkTag"),
        stationary_only: r.optional("Visibility.StationaryOnly").unwrap_or(false),
        manual_attack: r.optional("Visibility.ManualAttack").unwrap_or(false),
        radius: r.optional("Vision.IdentityRadius").unwrap_or(0),
        intent_radius: r.optional("Vision.IntentRadius").unwrap_or(0),
        intent: r.optional("Visibility.Intent"),
        active_condition: r.optional("Vision.ActiveCondition"),
    };
    if let Some((key, message)) = def.invalid(sensors)
        && let Some(field) = r.section.fields.get(key)
    {
        r.report(field, format!("{key} {message}"));
    }
    def
}
