// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Typed configuration for bounded cell placement and weighted effects.

use super::parse::{Index, Parse, Reader, call};
use super::typed::{EffectId, EventId, EventOp, TypedTables, WeightedChoiceId};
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
    NearSubject,
    NearTarget,
    RowMajor,
    DeterministicRandom,
}

impl CellPlacementOrder {
    pub fn is_local(self) -> bool {
        matches!(self, Self::NearSubject | Self::NearTarget)
    }
}

impl Parse for CellPlacementOrder {
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        match s.trim() {
            "NearSubject" => Ok(Self::NearSubject),
            "NearTarget" => Ok(Self::NearTarget),
            "RowMajor" => Ok(Self::RowMajor),
            "DeterministicRandom" => Ok(Self::DeterministicRandom),
            _ => Err(format!("invalid cell placement order {s}")),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LandVariant {
    pub template: TemplateId,
    pub land_types: LandTypeMask,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum PlacementHouse {
    Fixed(u8),
    Owner,
    Caster,
}
impl Parse for PlacementHouse {
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        match s.trim() {
            "OwnerHouse" => Ok(Self::Owner),
            "CasterHouse" => Ok(Self::Caster),
            slot => slot
                .parse::<u8>()
                .ok()
                .filter(|v| *v < 32)
                .map(Self::Fixed)
                .ok_or_else(|| {
                    "House must be between 0 and 31 or OwnerHouse or CasterHouse".into()
                }),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SpanRule {
    pub axis_y: bool,
    pub endpoint: TagId,
    pub displace: Option<TagId>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CellPlacementDef {
    pub span: Option<SpanRule>,
    pub template: TemplateId,
    pub house: PlacementHouse,
    pub alternate: Option<LandVariant>,
    pub land_types: LandTypeMask,
    pub count_tag: TagId,
    pub max_existing: u32,
    pub max_candidates: u32,
    pub seed: u64,
    pub seed_counter: Option<crate::CounterId>,
    pub order: CellPlacementOrder,
    /// Signal addressed to the placement house after a proven empty search.
    pub no_cell_signal: Option<EventId>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WeightedChoice {
    pub weight: u64,
    pub effect: EffectId,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WeightedChoiceDef {
    pub seed: u64,
    pub min_draws: u16,
    pub max_draws: u16,
    pub choices: Vec<WeightedChoice>,
}

impl WeightedChoiceDef {
    pub fn valid_draws(&self) -> bool {
        self.min_draws <= self.max_draws && (1..=256).contains(&self.max_draws)
    }
}

#[derive(PartialEq)]
struct Axis(bool);
impl Parse for Axis {
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        match s.trim() {
            "X" => Ok(Self(false)),
            "Y" => Ok(Self(true)),
            _ => Err("expected X or Y".into()),
        }
    }
}

pub(super) fn compile(r: &mut Reader<'_>) -> CellPlacementDef {
    let template = r.required("Template").unwrap_or(TemplateId(0));
    let house = r.required("House").unwrap_or(PlacementHouse::Fixed(0));
    let land_types: LandTypeMask = r.required("LandTypes").unwrap_or_default();
    let alternate = if r.section.fields.contains_key("AlternateTemplate")
        || r.section.fields.contains_key("AlternateLandTypes")
    {
        let variant = LandVariant {
            template: r.required("AlternateTemplate").unwrap_or(TemplateId(0)),
            land_types: r.required("AlternateLandTypes").unwrap_or_default(),
        };
        if (variant.land_types.0 == 0
            || variant.land_types.0 & !land_types.0 != 0
            || variant.land_types == land_types)
            && let Some(f) = r.section.fields.get("AlternateLandTypes")
        {
            r.report(
                f,
                "AlternateLandTypes must be a non-empty proper subset of LandTypes",
            );
        }
        Some(variant)
    } else {
        None
    };
    let max_existing = r.required::<u32>("MaxExisting").unwrap_or(0);
    let max_candidates = r.required::<u32>("MaxCandidates").unwrap_or(0);
    for (key, valid, message) in [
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
    let span = r.section.fields.get("Span.Axis").map(|f| {
        let axis = r.required::<Axis>("Span.Axis").unwrap_or(Axis(false));
        if house != PlacementHouse::Owner || alternate.is_some() || !(2..=64).contains(&max_candidates) || max_existing==0 {
            r.report(f,"Span.Axis requires X or Y, OwnerHouse, one template, positive MaxExisting and MaxCandidates in 2..64");
        }
        SpanRule {axis_y:axis.0,endpoint:r.required("Span.Endpoint").unwrap_or(TagId(0)),displace:r.optional("Span.Displace")}
    });
    let (seed, seed_counter, order) = if span.is_some() {
        (0, None, CellPlacementOrder::RowMajor)
    } else {
        (
            r.required("Seed").unwrap_or(0),
            r.optional("SeedCounter"),
            r.required("Order").unwrap_or(CellPlacementOrder::RowMajor),
        )
    };
    CellPlacementDef {
        span,
        template,
        house,
        alternate,
        land_types,
        count_tag: r.required("CountTag").unwrap_or(TagId(0)),
        max_existing,
        max_candidates,
        seed,
        seed_counter,
        order,
        no_cell_signal: if span.is_none() {
            r.optional("NoCellSignal")
        } else {
            None
        },
    }
}

pub(super) fn weighted(args: &[&str], index: &mut Index) -> Result<WeightedChoiceId, String> {
    let Some((seed, choices)) = args.split_first() else {
        return Err("Eff_ChooseWeighted requires a seed and choices".into());
    };
    let (min_draws, max_draws, choices) = if let Some((first, rest)) = choices.split_first()
        && let ("Draws", range) = call(first)?
    {
        let [low, high] = range.as_slice() else {
            return Err("expected Draws(min,max)".into());
        };
        (u16::parse(low, index)?, u16::parse(high, index)?, rest)
    } else {
        (1, 1, choices)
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
    let definition = WeightedChoiceDef {
        seed,
        min_draws,
        max_draws,
        choices: result,
    };
    if !definition.valid_draws() {
        return Err("Draws requires 0 <= min <= max <= 256 and max > 0".into());
    }
    index.inline_weighted_choices.push(definition);
    Ok(WeightedChoiceId(id))
}

impl TypedTables {
    pub(crate) fn invalid_no_cell_signal(&self) -> Option<(usize, &'static str)> {
        let mut signals = std::collections::BTreeMap::new();
        for (i, placement) in self.cell_placements.iter().enumerate() {
            let Some(id) = placement.no_cell_signal else {
                continue;
            };
            if placement.span.is_some()
                || !self
                    .events
                    .get(id.0 as usize)
                    .is_some_and(|e| e.global && e.event == EventOp::CustomSignal(id))
            {
                return Some((
                    i,
                    "NoCellSignal requires a matching global OnCustomSignal outside a span",
                ));
            }
            signals.entry(id).or_insert(i);
        }
        if !signals.is_empty() {
            // All global listeners receive the same House context, not just the named one.
            for e in self.events.iter().filter(|e| e.global) {
                if let EventOp::CustomSignal(id) = e.event
                    && let Some(&i) = signals.get(&id)
                    && let Err(msg) = e.validate_house_signal(self)
                {
                    return Some((i, msg));
                }
            }
        }
        None
    }
}

pub(super) fn check(
    t: &TypedTables,
    sections: &std::collections::BTreeMap<(String, String), super::Section>,
    errors: &mut Vec<super::Diagnostic>,
) {
    if let Some((index, msg)) = t.invalid_no_cell_signal()
        && let Some(field) = sections
            .values()
            .filter(|s| s.kind == "CellPlacement")
            .nth(index)
            .and_then(|section| section.fields.get("NoCellSignal"))
    {
        let loc = &field.location;
        errors.push(error(&loc.source, &loc.section, loc.line, msg));
    }
    for (def, section) in t
        .cell_placements
        .iter()
        .zip(sections.values().filter(|s| s.kind == "CellPlacement"))
    {
        if def
            .seed_counter
            .is_some_and(|id| t.counters[id.0 as usize].scope != crate::Scope::Global)
        {
            let loc = &section.fields["SeedCounter"].location;
            errors.push(error(
                &loc.source,
                &loc.section,
                loc.line,
                "SeedCounter requires Global scope",
            ));
        }
        if [Some(def.template), def.alternate.map(|v| v.template)]
            .into_iter()
            .flatten()
            .any(|template| {
                !t.entities[template.0 as usize]
                    .tags
                    .contains(&def.count_tag)
            })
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
