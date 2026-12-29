// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Strict, bounded application-side skirmish AI configuration.

use std::collections::{BTreeMap, BTreeSet};

use engine_schema::{
    AbilityId, CastInput, ConditionId, CounterId, RuleKind, Rules, Scope, Symbols, TagId,
    TileResourceId, TriggerMode,
};
use engine_sim::HouseId;

mod library;
mod roster;
use crate::ini::{self, IniError, Section};

#[derive(Clone, Debug)]
pub struct AiPlan {
    pub(super) commanders: Vec<Commander>,
    pub(super) fingerprint: u64,
    pub(super) house_count: usize,
}

#[derive(Clone, Debug)]
pub(super) struct Commander {
    pub(super) house: HouseId,
    pub(super) period: u64,
    pub(super) work: usize,
    pub(super) orders: Vec<Operation>,
    pub(super) policy: Option<super::program::Policy>,
}

#[derive(Clone, Debug)]
pub(super) struct Operation {
    pub(super) priority: i32,
    pub(super) weight: u32,
    pub(super) conditions: Vec<Condition>,
    pub(super) order: Order,
}

#[derive(Clone, Debug)]
pub(super) enum Condition {
    Named(ConditionId),
    CounterAtLeast(CounterId, i64),
    CounterBelow(CounterId, i64),
    OwnAtLeast(TagId, u16),
    OwnBelow(TagId, u16),
    Power {
        below: bool,
        supply: CounterId,
        demand: CounterId,
        reserve: i64,
    },
}

#[derive(Clone, Debug)]
pub(super) enum Order {
    Request {
        caster: TagId,
        ability: AbilityId,
    },
    Place {
        subject: TagId,
        ability: AbilityId,
        anchor: TagId,
        radius: u16,
        toward: Option<TileResourceId>,
        spacing: u16,
        dock: Option<Dock>,
    },
    Balance {
        ability: AbilityId,
        supply: CounterId,
        demand: CounterId,
        load: CounterId,
        disabled: TagId,
        delay: u64,
    },
    Gather {
        unit: TagId,
        resource: TileResourceId,
    },
    Team {
        members: Vec<(TagId, u16)>,
        rally: TagId,
        target: TagId,
        replan: u64,
        threat_avoidance_coefficient: Option<std::num::NonZeroU32>,
    },
    Cast {
        caster: TagId,
        ability: AbilityId,
        target: TagId,
        aim: Aim,
    },
    Rally {
        caster: TagId,
        target: TagId,
        radius: u16,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Aim {
    Cell,
    Entity,
}

const MAX_SECTIONS: usize = 4096;
const MAX_ORDERS: usize = 64;
const MAX_LIST: usize = 16;
const MAX_TIME: u64 = 1_000_000;
const MAX_WORK: usize = 20_000;
const MAX_RADIUS: u16 = 256;

impl AiPlan {
    pub(crate) fn covers(&self, players: usize) -> bool {
        self.commanders.len() == players
            && self
                .commanders
                .iter()
                .enumerate()
                .all(|(i, c)| c.house.0 as usize == i)
    }
    pub fn compile(
        source: &str,
        text: &str,
        rules: &Rules,
        symbols: &Symbols,
        house_count: usize,
    ) -> Result<Self, IniError> {
        if text.len() > super::MAX_CONFIG_BYTES {
            return Err(ini::diagnostic(
                source,
                "",
                0,
                format!("AI configuration exceeds {} bytes", super::MAX_CONFIG_BYTES),
            ));
        }
        let sections = ini::sections(source, text, MAX_SECTIONS)?;
        Self::from_sections(source, sections, rules, symbols, house_count)
    }

    fn from_sections(
        source: &str,
        sections: Vec<Section>,
        rules: &Rules,
        symbols: &Symbols,
        house_count: usize,
    ) -> Result<Self, IniError> {
        let (sections, definitions): (Vec<_>, Vec<_>) = sections
            .into_iter()
            .partition(|s| s.name.starts_with("Commander:") || s.name.starts_with("Order:"));
        let book = library::Book::compile(source, definitions, rules, symbols)?;
        let mut operations = BTreeMap::new();
        let mut commanders = Vec::new();
        for section in sections {
            if let Some(name) = section.name.strip_prefix("Order:") {
                if !valid_name(name) {
                    return Err(ini::diagnostic(
                        source,
                        &section.name,
                        section.line,
                        "invalid order name",
                    ));
                }
                let name = name.to_owned();
                let operation = Parser::new(source, section, rules, symbols).operation()?;
                operations.insert(name, operation);
            } else if section.name.starts_with("Commander:") {
                commanders.push(section);
            } else {
                return Err(ini::diagnostic(
                    source,
                    &section.name,
                    section.line,
                    "unknown AI section",
                ));
            }
        }
        let mut houses = BTreeSet::new();
        let mut used = BTreeSet::new();
        let mut compiled = Vec::new();
        for section in commanders {
            let index = section.name.strip_prefix("Commander:").unwrap();
            let house: u32 = index.parse().map_err(|_| {
                ini::diagnostic(
                    source,
                    &section.name,
                    section.line,
                    "invalid commander house",
                )
            })?;
            if house as usize >= house_count
                || house >= engine_sim::MAX_PLAYERS
                || !houses.insert(house)
            {
                return Err(ini::diagnostic(
                    source,
                    &section.name,
                    section.line,
                    "invalid or duplicate commander house",
                ));
            }
            let mut p = Parser::new(source, section, rules, symbols);
            let period = p.bounded::<u64>("Period", 1, MAX_TIME)?;
            let work = p.bounded::<usize>("Work", 1, MAX_WORK)?;
            let policy = book.bind(&mut p)?;
            let (line, raw) = if policy.is_some() && !p.section.fields.contains_key("Orders") {
                (p.section.line, String::new())
            } else {
                p.take("Orders")?
            };
            let names = if raw.is_empty() {
                Vec::new()
            } else {
                simple_list(&raw).ok_or_else(|| p.error(line, "invalid Orders list"))?
            };
            if names.is_empty() && policy.is_none() {
                return Err(p.error(line, "empty commander"));
            }
            if names.len() > MAX_ORDERS {
                return Err(p.error(line, "too many orders"));
            }
            let mut seen = BTreeSet::new();
            let mut orders = Vec::new();
            for name in names {
                if !seen.insert(name) {
                    return Err(p.error(line, format!("duplicate order {name}")));
                }
                let op = operations
                    .get(name)
                    .ok_or_else(|| p.error(line, format!("unknown order {name}")))?;
                used.insert(name.to_owned());
                orders.push(op.0.clone());
            }
            p.finish()?;
            compiled.push(Commander {
                house: HouseId(house),
                period,
                work,
                orders,
                policy,
            });
        }
        if let Some((name, (_, section, line))) =
            operations.iter().find(|(name, _)| !used.contains(*name))
        {
            return Err(ini::diagnostic(
                source,
                section,
                *line,
                format!("unused order {name}"),
            ));
        }
        // The house number, rather than authored section order, determines scheduling.
        compiled.sort_by_key(|c| c.house.0);
        Ok(Self {
            commanders: compiled,
            fingerprint: rules.fingerprint(),
            house_count,
        })
    }
}

fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

fn simple_list(s: &str) -> Option<Vec<&str>> {
    let items: Vec<_> = s.split(',').map(str::trim).collect();
    if items.iter().all(|item| valid_name(item)) {
        Some(items)
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Dock {
    pub depot: TagId,
    pub service: (i32, i32),
    pub approach: (i32, i32),
}

struct Parser<'a> {
    source: &'a str,
    section: Section,
    rules: &'a Rules,
    symbols: &'a Symbols,
}

impl<'a> Parser<'a> {
    fn new(source: &'a str, section: Section, rules: &'a Rules, symbols: &'a Symbols) -> Self {
        Self {
            source,
            section,
            rules,
            symbols,
        }
    }
    fn error(&self, line: usize, message: impl Into<String>) -> IniError {
        ini::diagnostic(self.source, &self.section.name, line, message)
    }
    fn take(&mut self, key: &str) -> Result<(usize, String), IniError> {
        let (line, value) = self
            .section
            .fields
            .remove(key)
            .ok_or_else(|| self.error(self.section.line, format!("missing {key}")))?;
        if value.is_empty() {
            return Err(self.error(line, format!("empty {key}")));
        }
        Ok((line, value))
    }
    fn bounded<T: std::str::FromStr + PartialOrd + Copy>(
        &mut self,
        key: &str,
        min: T,
        max: T,
    ) -> Result<T, IniError> {
        let (line, raw) = self.take(key)?;
        let value = raw
            .parse::<T>()
            .map_err(|_| self.error(line, format!("invalid {key}")))?;
        if value < min || value > max {
            return Err(self.error(line, format!("{key} out of range")));
        }
        Ok(value)
    }
    fn tag_at(&self, line: usize, name: &str) -> Result<TagId, IniError> {
        self.symbols
            .tag(name)
            .ok_or_else(|| self.error(line, format!("unknown tag {name}")))
    }
    fn tag(&mut self, key: &str) -> Result<TagId, IniError> {
        let (line, name) = self.take(key)?;
        self.tag_at(line, &name)
    }
    fn counter(&self, line: usize, name: &str) -> Result<CounterId, IniError> {
        let id = self
            .symbols
            .counter(name)
            .ok_or_else(|| self.error(line, format!("unknown counter {name}")))?;
        if self.rules.counters.get(id.0 as usize).map(|c| c.scope) != Some(Scope::House) {
            return Err(self.error(line, format!("counter {name} must have House scope")));
        }
        Ok(id)
    }
    fn resource_at(&self, line: usize, name: &str) -> Result<TileResourceId, IniError> {
        self.symbols
            .iter()
            .find(|s| s.kind == RuleKind::TileResource && s.name == name)
            .map(|s| TileResourceId(s.id))
            .ok_or_else(|| self.error(line, format!("unknown tile resource {name}")))
    }
    fn resource(&mut self, key: &str) -> Result<TileResourceId, IniError> {
        let (line, name) = self.take(key)?;
        self.resource_at(line, &name)
    }
    fn ability(
        &mut self,
        required_input: Option<CastInput>,
        request: bool,
    ) -> Result<AbilityId, IniError> {
        let (line, name) = self.take("Ability")?;
        let id = self
            .symbols
            .ability(&name)
            .ok_or_else(|| self.error(line, format!("unknown ability {name}")))?;
        let def = self
            .rules
            .abilities
            .get(id.0 as usize)
            .ok_or_else(|| self.error(line, "ability outside rules"))?;
        if !def
            .activation
            .triggers
            .is_some_and(TriggerMode::allows_active)
        {
            return Err(self.error(line, "ability must be Active"));
        }
        if request {
            if !def.cast_steps.is_empty() {
                return Err(self.error(line, "Request requires an ability without cast steps"));
            }
        } else {
            let input = def
                .cast_steps
                .first()
                .and_then(|id| self.rules.cast_steps.get(id.0 as usize))
                .and_then(|step| step.input);
            if def.cast_steps.len() != 1 || input != required_input {
                return Err(self.error(line, "ability must have exactly one matching cast input"));
            }
        }
        Ok(id)
    }
    fn finish(&self) -> Result<(), IniError> {
        if let Some((key, (line, _))) = self.section.fields.iter().next() {
            return Err(self.error(*line, format!("unknown or unused field {key}")));
        }
        Ok(())
    }
    fn operation(mut self) -> Result<(Operation, String, usize), IniError> {
        let priority = match self.section.fields.remove("Priority") {
            Some((line, raw)) => raw
                .parse()
                .map_err(|_| self.error(line, "invalid Priority"))?,
            None => 0,
        };
        let weight = if self.section.fields.contains_key("Weight") {
            self.bounded("Weight", 1u32, 1_000_000)?
        } else {
            1
        };
        let conditions = if let Some((line, raw)) = self.section.fields.remove("When") {
            self.conditions(line, &raw)?
        } else {
            Vec::new()
        };
        let (line, kind) = self.take("Kind")?;
        let order = match kind.as_str() {
            "Request" => Order::Request {
                caster: self.tag("Caster")?,
                ability: self.ability(None, true)?,
            },
            "Balance" => {
                let (at, supply) = self.take("Supply")?;
                let supply = self.counter(at, &supply)?;
                let (at, demand) = self.take("Demand")?;
                let demand = self.counter(at, &demand)?;
                let (at, load) = self.take("Load")?;
                let load = self
                    .symbols
                    .counter(&load)
                    .filter(|id| self.rules.counters[id.0 as usize].scope == Scope::Entity)
                    .ok_or_else(|| self.error(at, "Load must be an Entity counter"))?;
                Order::Balance {
                    ability: self.ability(None, true)?,
                    supply,
                    demand,
                    load,
                    disabled: self.tag("Disabled")?,
                    delay: self.bounded("Delay", 1, MAX_TIME)?,
                }
            }
            "Place" => {
                let subject = self.tag("Subject")?;
                let ability = self.ability(Some(CastInput::Cell), false)?;
                let anchor = self.tag("Anchor")?;
                let radius = self.bounded("Radius", 0u16, MAX_RADIUS)?;
                let toward = match self.section.fields.remove("Toward") {
                    Some((at, name)) => Some(self.resource_at(at, &name)?),
                    None => None,
                };
                let spacing = if self.section.fields.contains_key("Spacing") {
                    self.bounded("Spacing", 0, radius)?
                } else {
                    0
                };
                let dock = if let Some((line, raw)) = self.section.fields.remove("ReserveDock") {
                    let (tag, template) = raw.split_once(',').ok_or_else(|| {
                        self.error(line, "expected depot tag and vehicle template")
                    })?;
                    let depot = self.tag_at(line, tag.trim())?;
                    let def = self
                        .symbols
                        .template(template.trim())
                        .and_then(|id| self.rules.templates()[id.0 as usize].route_cycle.as_ref())
                        .and_then(|route| route.dock.as_ref())
                        .ok_or_else(|| self.error(line, "ReserveDock needs a RouteCycle dock"))?;
                    let (x, y) = def.offset;
                    let (dx, dy) = def.reverse.unwrap_or_default();
                    Some(Dock {
                        depot,
                        service: (x, y),
                        approach: (x - dx, y - dy),
                    })
                } else {
                    None
                };
                Order::Place {
                    spacing,
                    dock,
                    subject,
                    ability,
                    anchor,
                    radius,
                    toward,
                }
            }
            "Gather" => Order::Gather {
                unit: self.tag("Unit")?,
                resource: self.resource("Resource")?,
            },
            "Team" => {
                let (at, raw) = self.take("Members")?;
                let members = self.members(at, &raw)?;
                let avoid_threats = match self.section.fields.remove("AvoidThreats") {
                    Some((_, raw)) if raw == "yes" => true,
                    Some((_, raw)) if raw == "no" => false,
                    Some((line, _)) => return Err(self.error(line, "invalid AvoidThreats")),
                    None => false,
                };
                let coefficient = if self
                    .section
                    .fields
                    .contains_key("ThreatAvoidanceCoefficient")
                {
                    self.bounded("ThreatAvoidanceCoefficient", 0u32, u32::MAX)?
                } else {
                    0
                };
                let threat_avoidance_coefficient = if avoid_threats {
                    std::num::NonZeroU32::new(coefficient)
                } else {
                    None
                };
                Order::Team {
                    members,
                    rally: self.tag("Rally")?,
                    target: self.tag("Target")?,
                    replan: self.bounded("Replan", 1u64, MAX_TIME)?,
                    threat_avoidance_coefficient,
                }
            }
            "Cast" => {
                let caster = self.tag("Caster")?;
                let target = self.tag("Target")?;
                let (at, raw) = self.take("Aim")?;
                let (aim, input) = match raw.as_str() {
                    "Cell" => (Aim::Cell, CastInput::Cell),
                    "Entity" => (Aim::Entity, CastInput::Entity),
                    _ => return Err(self.error(at, "invalid Aim")),
                };
                Order::Cast {
                    caster,
                    ability: self.ability(Some(input), false)?,
                    target,
                    aim,
                }
            }
            "Rally" => Order::Rally {
                caster: self.tag("Caster")?,
                target: self.tag("Target")?,
                radius: self.bounded("Radius", 0u16, MAX_RADIUS)?,
            },
            _ => return Err(self.error(line, format!("unknown order kind {kind}"))),
        };
        self.finish()?;
        Ok((
            Operation {
                priority,
                weight,
                conditions,
                order,
            },
            self.section.name,
            self.section.line,
        ))
    }
    fn conditions(&self, line: usize, raw: &str) -> Result<Vec<Condition>, IniError> {
        let calls = calls(raw).ok_or_else(|| self.error(line, "invalid When"))?;
        if calls.len() > MAX_LIST {
            return Err(self.error(line, "too many conditions"));
        }
        let mut result = Vec::new();
        for (name, args) in calls {
            let number = |s: &str| {
                s.parse::<i64>()
                    .map_err(|_| self.error(line, "invalid condition number"))
            };
            let count = |s: &str| {
                let n = s
                    .parse::<u16>()
                    .map_err(|_| self.error(line, "invalid condition count"))?;
                if usize::from(n) > MAX_WORK {
                    return Err(self.error(line, "condition count out of range"));
                }
                Ok(n)
            };
            let condition = match (name, args.as_slice()) {
                ("Condition", [name]) => Condition::Named(ConditionId(
                    self.symbols
                        .iter()
                        .find(|symbol| symbol.kind == RuleKind::Condition && symbol.name == *name)
                        .ok_or_else(|| self.error(line, format!("unknown condition {name}")))?
                        .id,
                )),
                ("CounterAtLeast", [c, n]) => {
                    Condition::CounterAtLeast(self.counter(line, c)?, number(n)?)
                }
                ("CounterBelow", [c, n]) => {
                    Condition::CounterBelow(self.counter(line, c)?, number(n)?)
                }
                ("OwnAtLeast", [tag, n]) => {
                    Condition::OwnAtLeast(self.tag_at(line, tag)?, count(n)?)
                }
                ("OwnBelow", [tag, n]) => Condition::OwnBelow(self.tag_at(line, tag)?, count(n)?),
                ("PowerAtLeast" | "PowerBelow", [supply, demand, n]) => Condition::Power {
                    below: name == "PowerBelow",
                    supply: self.counter(line, supply)?,
                    demand: self.counter(line, demand)?,
                    reserve: number(n)?,
                },
                _ => return Err(self.error(line, format!("unknown condition or arguments {name}"))),
            };
            result.push(condition);
        }
        Ok(result)
    }
    fn members(&self, line: usize, raw: &str) -> Result<Vec<(TagId, u16)>, IniError> {
        let calls = calls(raw).ok_or_else(|| self.error(line, "invalid Members"))?;
        if calls.len() > MAX_LIST {
            return Err(self.error(line, "too many member types"));
        }
        let mut seen = BTreeSet::new();
        let mut total = 0usize;
        let mut members = Vec::new();
        for (name, args) in calls {
            let (tag, n) = match (name, args.as_slice()) {
                ("Count", [tag, n]) => (*tag, *n),
                _ => return Err(self.error(line, "expected Count(tag,count)")),
            };
            let tag = self.tag_at(line, tag)?;
            let n: u16 = n
                .parse()
                .map_err(|_| self.error(line, "invalid member count"))?;
            total += usize::from(n);
            if n == 0 || total > MAX_WORK || !seen.insert(tag) {
                return Err(self.error(line, "invalid or duplicate member count"));
            }
            members.push((tag, n));
        }
        Ok(members)
    }
}

/// Parse a flat sequence of calls without accepting nested expressions or empty arguments.
fn calls(raw: &str) -> Option<Vec<(&str, Vec<&str>)>> {
    let mut rest = raw.trim();
    let mut result = Vec::new();
    while !rest.is_empty() {
        let open = rest.find('(')?;
        let name = rest[..open].trim();
        if !valid_name(name) {
            return None;
        }
        let close = rest[open + 1..].find(')')? + open + 1;
        let args: Vec<_> = rest[open + 1..close].split(',').map(str::trim).collect();
        if args.iter().any(|a| a.is_empty() || a.contains(['(', ')'])) {
            return None;
        }
        result.push((name, args));
        rest = rest[close + 1..].trim();
        if !rest.is_empty() {
            rest = rest.strip_prefix(',')?.trim();
            if rest.is_empty() {
                return None;
            }
        }
    }
    if result.is_empty() {
        None
    } else {
        Some(result)
    }
}

#[cfg(test)]
mod tests;
