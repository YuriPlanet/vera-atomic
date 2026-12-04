// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Typed configuration for bounded cell placement and weighted effects.

use super::parse::{Index, Parse, Reader, call};
use super::typed::{EffectId, WeightedChoiceId};
use super::{LandTypeMask, error};
use crate::{TagId, TemplateId};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CellOccupancy {
    #[default]
    Exclusive,
    NonExclusive,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CellPlacementOrder {
    RowMajor,
    DeterministicRandom,
}

impl Parse for CellPlacementOrder {
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        match s.trim() {
            "RowMajor" => Ok(Self::RowMajor),
            "DeterministicRandom" => Ok(Self::DeterministicRandom),
            _ => Err(format!("invalid cell placement order {s}")),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CellPlacementDef {
    pub template: TemplateId,
    pub house: u8,
    pub land_types: LandTypeMask,
    pub count_tag: TagId,
    pub max_existing: u32,
    pub max_candidates: u32,
    pub seed: u64,
    pub order: CellPlacementOrder,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WeightedChoice {
    pub weight: u64,
    pub effect: EffectId,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WeightedChoiceDef {
    pub seed: u64,
    pub choices: Vec<WeightedChoice>,
}

pub(super) fn compile(r: &mut Reader<'_>) -> CellPlacementDef {
    let template = r.required("Template").unwrap_or(TemplateId(0));
    let house = r.required::<u16>("House").unwrap_or(0);
    let max_existing = r.required::<u32>("MaxExisting").unwrap_or(0);
    let max_candidates = r.required::<u32>("MaxCandidates").unwrap_or(0);
    for (key, valid, message) in [
        ("House", house < 32, "House must be between 0 and 31"),
        (
            "MaxExisting",
            max_existing <= 20_000,
            "MaxExisting must be at most 20000",
        ),
        (
            "MaxCandidates",
            (1..=65_536).contains(&max_candidates),
            "MaxCandidates must be between 1 and 65536",
        ),
    ] {
        if !valid && let Some(field) = r.section.fields.get(key) {
            r.report(field, message);
        }
    }
    CellPlacementDef {
        template,
        house: u8::try_from(house).unwrap_or(0),
        land_types: r.required("LandTypes").unwrap_or_default(),
        count_tag: r.required("CountTag").unwrap_or(TagId(0)),
        max_existing,
        max_candidates,
        seed: r.required("Seed").unwrap_or(0),
        order: r.required("Order").unwrap_or(CellPlacementOrder::RowMajor),
    }
}

pub(super) fn weighted(args: &[&str], index: &mut Index) -> Result<WeightedChoiceId, String> {
    let Some((seed, choices)) = args.split_first() else {
        return Err("Eff_ChooseWeighted requires a seed and choices".into());
    };
    if choices.is_empty() || choices.len() > 256 {
        return Err("Eff_ChooseWeighted requires 1 to 256 choices".into());
    }
    let seed = u64::parse(seed, index)?;
    let mut result = Vec::with_capacity(choices.len());
    let mut total = 0u64;
    for choice in choices {
        let (name, args) = call(choice)?;
        let ("Choice", [weight, effect]) = (name, args.as_slice()) else {
            return Err("expected Choice(weight,effect)".into());
        };
        let weight = u64::parse(weight, index)?;
        total = total
            .checked_add(weight)
            .ok_or("weighted choice total overflows u64")?;
        result.push(WeightedChoice {
            weight,
            effect: EffectId::parse(effect, index)?,
        });
    }
    if total == 0 {
        return Err("weighted choice total must be positive".into());
    }
    let id = u32::try_from(index.inline_weighted_choices.len())
        .map_err(|_| "too many weighted choices")?;
    index.inline_weighted_choices.push(WeightedChoiceDef {
        seed,
        choices: result,
    });
    Ok(WeightedChoiceId(id))
}

pub(super) fn check(
    t: &super::typed::TypedTables,
    sections: &std::collections::BTreeMap<(String, String), super::Section>,
    errors: &mut Vec<super::Diagnostic>,
) {
    for (def, section) in t
        .cell_placements
        .iter()
        .zip(sections.values().filter(|s| s.kind == "CellPlacement"))
    {
        if !t.entities[def.template.0 as usize]
            .tags
            .contains(&def.count_tag)
        {
            let loc = &section.fields["CountTag"].location;
            errors.push(error(
                &loc.source,
                &loc.section,
                loc.line,
                "CountTag must be present on Template",
            ));
        }
    }
}
