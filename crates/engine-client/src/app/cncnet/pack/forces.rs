// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve opening rosters against the same typed products and base prices
//! as production. No client-side price table or unit category inference.
use super::{Pack, Side};
use crate::ini::Fields;
use engine_schema::{CounterId, TemplateId};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};

#[derive(Clone)]
struct Offer {
    ability: String,
    level: u8,
    reserve: bool,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Recruit {
    pub template: TemplateId,
    pub price: i64,
    pub reserve: bool,
}

#[derive(Clone, Default)]
pub(crate) struct Forces {
    groups: BTreeMap<String, Vec<Offer>>,
    pub default_count: u32,
    pub default_credits: Option<u32>,
    pub start_radius: u32,
    pub base_start_radius: u32,
    pub max_radius: u32,
    pub retry_limit: u32,
    pub reserve_divisor: u32,
}
fn value(fields: &mut Fields, key: &str, min: u32, max: u32) -> io::Result<u32> {
    fields
        .remove(key)
        .and_then(|(_, text)| text.parse().ok())
        .filter(|n| (min..=max).contains(n))
        .ok_or_else(|| io::Error::other(format!("{key}: expected {min}..={max}")))
}

pub(super) fn max_radius(fields: &mut Fields) -> io::Result<Option<u32>> {
    fields
        .contains_key("MaxRadius")
        .then(|| value(fields, "MaxRadius", 1, 32))
        .transpose()
}

impl Forces {
    pub(super) fn settings(&mut self, fields: &mut Fields) -> io::Result<()> {
        self.default_count = value(fields, "DefaultCount", 0, engine_sim::MAX_ENTITIES as u32)?;
        self.default_credits = fields
            .contains_key("DefaultCredits")
            .then(|| value(fields, "DefaultCredits", 0, i32::MAX as u32))
            .transpose()?;
        self.max_radius = value(fields, "MaxRadius", 1, 32)?;
        self.start_radius = value(fields, "StartRadius", 1, self.max_radius)?;
        self.base_start_radius = value(fields, "BaseStartRadius", 1, self.max_radius)?;
        self.retry_limit = value(fields, "RetryLimit", 1, 256)?;
        self.reserve_divisor = value(fields, "ReserveDivisor", 1, 256)?;
        Ok(())
    }
    pub(super) fn group(&mut self, name: &str, fields: &mut Fields) -> io::Result<()> {
        if name.is_empty()
            || name.trim() != name
            || name.contains(',')
            || self.groups.contains_key(name)
        {
            return Err(io::Error::other(format!(
                "invalid or duplicate StartGroup:{name}"
            )));
        }
        let mut entries = Vec::new();
        for (field, reserve) in [("Main", false), ("Reserve", true)] {
            if let Some((_, text)) = fields.remove(field) {
                for item in text.split(',').map(str::trim) {
                    let Some((ability, level)) = item.split_once(':') else {
                        return Err(io::Error::other(format!(
                            "{name}.{field}: expected Ability:TechLevel"
                        )));
                    };
                    let level = level
                        .trim()
                        .parse::<u8>()
                        .ok()
                        .filter(|n| (1..=10).contains(n))
                        .ok_or_else(|| {
                            io::Error::other(format!("{name}.{field}: invalid TechLevel"))
                        })?;
                    if ability.trim().is_empty() || entries.len() >= 256 {
                        return Err(io::Error::other(format!(
                            "{name}: invalid or oversized roster"
                        )));
                    }
                    entries.push(Offer {
                        ability: ability.trim().to_owned(),
                        level,
                        reserve,
                    });
                }
            }
        }
        if entries.is_empty() {
            return Err(io::Error::other(format!("empty StartGroup:{name}")));
        }
        self.groups.insert(name.to_owned(), entries);
        Ok(())
    }
}

impl Pack {
    fn recruit(&self, offer: &Offer, money: CounterId) -> io::Result<Recruit> {
        let name = &offer.ability;
        let id = self
            .compiled
            .symbols
            .ability(name)
            .ok_or_else(|| io::Error::other(format!("unknown starting ability {name}")))?;
        let ability = &self.compiled.rules.abilities[id.0 as usize];
        let template = ability
            .produce_entity
            .ok_or_else(|| io::Error::other(format!("starting ability {name} has no product")))?;
        let price = ability
            .payment
            .costs()
            .iter()
            .find(|c| c.counter == money && c.amount > 0)
            .ok_or_else(|| {
                io::Error::other(format!(
                    "starting ability {name} needs a positive MoneyCounter cost"
                ))
            })?
            .amount;
        self.check_start(template)?;
        Ok(Recruit {
            template,
            price,
            reserve: offer.reserve,
        })
    }

    pub(super) fn validate_forces(&self) -> io::Result<()> {
        let money = self.money_counter()?;
        if (!self.forces.groups.is_empty() || !self.sides.is_empty())
            && self.forces.reserve_divisor == 0
        {
            return Err(io::Error::other("missing [StartingForces]"));
        }
        if let Some(credits) = self.forces.default_credits {
            crate::app::scenario::scene::initial_house_delta(
                &self.compiled.rules.counters()[money.0 as usize],
                i64::from(credits),
            )
            .map_err(|e| io::Error::other(format!("DefaultCredits: {e}")))?;
        }
        let mut by_product = BTreeMap::new();
        for (group_name, group) in &self.forces.groups {
            let mut seen = BTreeSet::new();
            for offer in group {
                let item = self.recruit(offer, money)?;
                if !seen.insert(item.template.0) {
                    return Err(io::Error::other(format!(
                        "duplicate starting product in StartGroup:{group_name}"
                    )));
                }
                let identity = (item.price, offer.level, item.reserve);
                if by_product
                    .insert(item.template.0, identity)
                    .is_some_and(|old| old != identity)
                {
                    return Err(io::Error::other(format!(
                        "conflicting starting offer {}",
                        offer.ability
                    )));
                }
            }
        }
        for (name, side) in &self.sides {
            let limit = side.max_radius.unwrap_or(self.forces.max_radius);
            if !side.base.is_empty() && self.forces.base_start_radius > limit
                || !side.forces.is_empty() && self.forces.start_radius > limit
                || side.base.len() > 1 && side.base_spacing > limit
            {
                return Err(io::Error::other(format!(
                    "Side:{name} MaxRadius is smaller than its search start or base spacing"
                )));
            }
            let mut unique = BTreeSet::new();
            for base in &side.base {
                let id = self.starting_template(base)?.0;
                if by_product.contains_key(&id) || !unique.insert(id) {
                    return Err(io::Error::other(format!(
                        "Side:{name} duplicate base or base offered as a starting product"
                    )));
                }
            }
            for item in self.roster(side, 10)? {
                if !unique.insert(item.template.0) {
                    return Err(io::Error::other(
                        "duplicate starting product or base in Forces",
                    ));
                }
            }
        }
        Ok(())
    }

    pub(crate) fn roster(&self, side: &Side, level: u8) -> io::Result<Vec<Recruit>> {
        let money = self.money_counter()?;
        let mut roster = Vec::new();
        for key in &side.forces {
            let entries = self
                .forces
                .groups
                .get(key)
                .ok_or_else(|| io::Error::other(format!("unknown StartGroup:{key}")))?;
            for entry in entries.iter().filter(|e| e.level <= level) {
                if roster.len() >= 256 {
                    return Err(io::Error::other("oversized side starting roster"));
                }
                roster.push(self.recruit(entry, money)?);
            }
        }
        Ok(roster)
    }
}
