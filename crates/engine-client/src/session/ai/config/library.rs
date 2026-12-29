// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve declarative forces, scripts, teams and tactical candidates once, in dependency order.
use super::super::program::*;
mod behavior;
use super::*;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Book {
    data: Arc<Library>,
    tactic_names: BTreeMap<String, usize>,
    sets: BTreeMap<String, usize>,
}

type Result<T> = std::result::Result<T, IniError>;

impl Parser<'_> {
    fn flag(&mut self, key: &str) -> Result<bool> {
        match self.section.fields.remove(key) {
            None => Ok(false),
            Some((_, v)) if v == "yes" => Ok(true),
            Some((_, v)) if v == "no" => Ok(false),
            Some((line, _)) => Err(self.error(line, format!("expected yes/no for {key}"))),
        }
    }
    fn optional_name(&mut self, key: &str) -> Result<Option<String>> {
        let Some((at, name)) = self.section.fields.remove(key) else {
            return Ok(None);
        };
        if !valid_name(&name) {
            return Err(self.error(at, format!("invalid {key}")));
        }
        Ok(Some(name))
    }
    fn reference<T: Clone>(&mut self, key: &str, items: &BTreeMap<String, T>) -> Result<T> {
        let (at, name) = self.take(key)?;
        items
            .get(&name)
            .cloned()
            .ok_or_else(|| self.error(at, format!("unknown {key} {name}")))
    }
    fn active(&self, at: usize, name: &str) -> Result<AbilityId> {
        self.symbols
            .ability(name)
            .filter(|id| {
                self.rules.abilities.get(id.0 as usize).is_some_and(|a| {
                    a.activation
                        .triggers
                        .is_some_and(TriggerMode::allows_active)
                })
            })
            .ok_or_else(|| self.error(at, format!("unknown or inactive ability {name}")))
    }
    fn action_list(&self, at: usize, text: &str) -> Result<Vec<AbilityId>> {
        text.split(',')
            .map(|item| self.active(at, item.trim()))
            .collect()
    }
    fn gate(&mut self) -> Result<Gate> {
        let (at, raw) = self.take("Require")?;
        let parts: Vec<_> = raw.split(',').map(str::trim).collect();
        let bad = || self.error(at, "invalid tactical requirement");
        Ok(match parts.as_slice() {
            ["Always"] => Gate::Always,
            ["Opponent"] => Gate::Opponent,
            ["Charged", name, value] => Gate::Charged(
                self.active(at, name)?,
                value
                    .parse::<u32>()
                    .ok()
                    .filter(|v| *v <= 10000)
                    .ok_or_else(bad)?,
            ),
            [scope, name, op, n] => {
                let tag = self.tag_at(at, name)?;
                let n = n.parse().map_err(|_| bad())?;
                let op = match *op {
                    "LT" => Comparison::Less,
                    "LE" => Comparison::AtMost,
                    "EQ" => Comparison::Equal,
                    "GE" => Comparison::AtLeast,
                    "GT" => Comparison::Greater,
                    "NE" => Comparison::Different,
                    _ => return Err(bad()),
                };
                match *scope {
                    "Own" => Gate::Own(tag, op, n),
                    "Hostile" => Gate::Hostile(tag, op, n),
                    "Neutral" => Gate::Neutral(tag, op, n),
                    _ => return Err(bad()),
                }
            }
            _ => return Err(bad()),
        })
    }
    fn script(&mut self, sets: &BTreeMap<String, usize>, lib: &mut Library) -> Result<Arc<[Step]>> {
        let count = self.section.fields.len();
        if count == 0 || count > 256 {
            return Err(self.error(self.section.line, "invalid script length"));
        }
        let mut steps = Vec::new();
        for i in 0..count {
            let (at, raw) = self.take(&i.to_string())?;
            let fields: Vec<_> = raw.split(',').map(str::trim).collect();
            let bad = || self.error(at, format!("invalid script step {raw}"));
            let target = |s: &str| -> Result<Target> {
                if let Some(name) = s.strip_prefix('@') {
                    sets.get(name).copied().map(Target::Set).ok_or_else(bad)
                } else {
                    Ok(Target::Tag(self.tag_at(at, s)?))
                }
            };
            let distance = |s: &str| -> Result<Distance> {
                match s {
                    "Near" => Ok(Distance::Near),
                    "Far" => Ok(Distance::Far),
                    "LeastThreat" => Ok(Distance::LeastThreat),
                    "MostThreat" => Ok(Distance::MostThreat),
                    _ => Err(bad()),
                }
            };
            let step = match fields.as_slice() {
                ["Attack", t, d] => Step::Attack(target(t)?, distance(d)?),
                [scope @ ("Approach" | "Regroup"), t, d, range, rest @ ..]
                    if matches!(rest, [] | ["Relaxed"]) =>
                {
                    Step::Approach(
                        target(t)?,
                        distance(d)?,
                        *scope == "Regroup",
                        range
                            .parse::<u32>()
                            .ok()
                            .filter(|n| *n <= 256)
                            .ok_or_else(bad)?,
                        !rest.is_empty(),
                    )
                }
                ["Guard", frames] => Step::Guard(
                    frames
                        .parse::<u64>()
                        .ok()
                        .filter(|n| (1..=MAX_TIME).contains(n))
                        .ok_or_else(bad)?,
                ),
                ["Jump", to] => Step::Jump(
                    to.parse::<usize>()
                        .ok()
                        .filter(|n| *n < count && *n != i)
                        .ok_or_else(bad)?,
                ),
                ["Hold"] => Step::Hold,
                ["Deploy", abilities @ ..] if !abilities.is_empty() => {
                    lib.actions
                        .push(self.action_list(at, &abilities.join(","))?);
                    Step::Deploy(lib.actions.len() - 1)
                }
                ["Scatter"] => Step::Scatter,
                ["Board", ability] => Step::Load(self.active(at, ability)?),
                ["AwaitCargo"] => Step::AwaitCargo,
                ["Unload", ability, mode @ ("Release" | "Keep")] => {
                    Step::Unload(self.active(at, ability)?, *mode == "Release")
                }
                ["Success"] => Step::Success,
                ["Enter", ability, tag] => {
                    Step::Enter(self.active(at, ability)?, self.tag_at(at, tag)?)
                }
                ["Support", ability] => Step::Support(self.active(at, ability)?, None),
                ["Support", ability, t] => {
                    Step::Support(self.active(at, ability)?, Some(target(t)?))
                }
                _ => return Err(bad()),
            };
            steps.push(step)
        }
        // A branch cycle which never yields an actual task cannot be scheduled.
        for i in 0..count {
            let mut cursor = i;
            for _ in 0..count {
                cursor = match steps.get(cursor) {
                    Some(Step::Jump(to)) => *to,
                    Some(Step::Success) => cursor + 1,
                    _ => break,
                };
                if cursor == i {
                    return Err(self.error(self.section.line, "unconditional jump cycle"));
                }
            }
        }
        Ok(steps.into())
    }
}

impl Book {
    pub(super) fn compile(
        source: &str,
        sections: Vec<Section>,
        rules: &Rules,
        symbols: &Symbols,
    ) -> Result<Self> {
        let mut book = Self::default();
        let data = Arc::make_mut(&mut book.data);
        let mut forces: BTreeMap<String, Arc<[(TagId, u16)]>> = BTreeMap::new();
        let mut scripts = BTreeMap::new();
        let mut teams = BTreeMap::new();
        let sets = &mut book.sets;
        let kinds = ["TargetSet", "Force", "Script", "Squad", "Tactic"];
        let mut sorted = Vec::new();
        for section in sections {
            let (kind, name) = section.name.split_once(':').unwrap_or_default();
            let Some(index) = kinds
                .iter()
                .position(|s| *s == kind)
                .filter(|_| valid_name(name))
            else {
                return Err(ini::diagnostic(
                    source,
                    &section.name,
                    section.line,
                    "unknown AI section or invalid name",
                ));
            };
            sorted.push((index, name.to_owned(), section));
        }
        sorted.sort_by_key(|(index, _, _)| *index);
        for (index, name, section) in sorted {
            let mut p = Parser::new(source, section, rules, symbols);
            match kinds[index] {
                "TargetSet" => {
                    let (at, raw) = p.take("Tags")?;
                    let tags = raw
                        .split(',')
                        .map(|s| p.tag_at(at, s.trim()))
                        .collect::<Result<Vec<_>>>()?;
                    sets.insert(name, data.targets.len());
                    data.targets.push(tags);
                }
                "Force" => {
                    let (at, raw) = p.take("Members")?;
                    let members = p.members(at, &raw)?;
                    for &(tag, _) in &members {
                        data.products.entry(tag).or_default();
                    }
                    forces.insert(name, members.into());
                }
                "Script" => {
                    scripts.insert(name, p.script(sets, data)?);
                }
                "Squad" => {
                    teams.insert(name.clone(), data.teams.len());
                    let team = Team {
                        name,
                        level: if p.section.fields.contains_key("Tech") {
                            p.bounded("Tech", 0, 65535)?
                        } else {
                            0
                        },
                        country: p.optional_name("Country")?,
                        engage: p.flag("EngageOnMove")?,
                        ignore_diversions: p.flag("IgnoreDiversions")?,
                        regroup: {
                            use super::super::program::behavior::Reaction;
                            let key = "RegroupOnHit";
                            if p.section
                                .fields
                                .get(key)
                                .is_some_and(|(_, value)| value.starts_with('@'))
                            {
                                let (at, raw) = p.take(key)?;
                                Reaction::Leader(
                                    *sets
                                        .get(&raw[1..])
                                        .ok_or_else(|| p.error(at, "unknown regroup leader set"))?,
                                )
                            } else if p.flag(key)? {
                                Reaction::Any
                            } else {
                                Reaction::None
                            }
                        },
                        focus: p.flag("FocusOpponent")?,
                        cohesion: p.cohesion(sets)?,
                        on_control: p.fate()?,
                        members: p.reference("Force", &forces)?,
                        steps: p.reference("Script", &scripts)?,
                        priority: p.bounded("Priority", i32::MIN, i32::MAX)?,
                        max: p.bounded("Max", 1, MAX_ORDERS)?,
                        recruiter: p.flag("Recruit")?,
                        transferable: p.flag("Transfer")?,
                        reinforce: p.flag("Reinforce")?,
                        defense: p.flag("Defense")?,
                        return_transport: p.flag("ReturnTransport")?,
                        avoidance: if p.section.fields.contains_key("ThreatAvoidanceCoefficient") {
                            std::num::NonZeroU32::new(p.bounded(
                                "ThreatAvoidanceCoefficient",
                                1,
                                u32::MAX,
                            )?)
                        } else {
                            None
                        },
                    };
                    data.teams.push(team)
                }
                "Tactic" => {
                    book.tactic_names.insert(name, data.tactics.len());
                    let min = p.bounded("Minimum", 0, 1_000_000)?;
                    let max = p.bounded("Maximum", min.max(1), 1_000_000)?;
                    let primary = p.reference("Primary", &teams)?;
                    let secondary = if p.section.fields.contains_key("Secondary") {
                        Some(p.reference("Secondary", &teams)?)
                    } else {
                        None
                    };
                    let t = Tactic {
                        primary,
                        secondary,
                        faction: p.optional_name("Faction")?,
                        country: p.optional_name("Country")?,
                        level: p.bounded("Tech", 0, 65535)?,
                        difficulties: p.bounded("Difficulties", 0, 7)?,
                        priority: p.bounded("Priority", i32::MIN, i32::MAX)?,
                        weight: p.bounded("Weight", min, max)?,
                        min,
                        max,
                        gate: p.gate()?,
                    };
                    data.tactics.push(t);
                }
                _ => unreachable!(),
            }
            p.finish()?
        }
        if !data.products.is_empty() {
            for (index, ability) in rules.abilities.iter().enumerate() {
                if ability.queue_manager.is_some()
                    && let Some(template) = ability.produce_entity
                    && ability
                        .activation
                        .triggers
                        .is_some_and(TriggerMode::allows_active)
                {
                    for tag in &rules.templates()[template.0 as usize].tags {
                        if let Some(entries) = data.products.get_mut(tag) {
                            entries.push(AbilityId(index as u32))
                        }
                    }
                }
            }
        }
        Ok(book)
    }

    pub(super) fn bind(&self, p: &mut Parser<'_>) -> Result<Option<Policy>> {
        if !p.section.fields.contains_key("Tactics") {
            return Ok(None);
        }
        let (at, raw) = p.take("Tactics")?;
        let faction = p.optional_name("Faction")?;
        let country = p.optional_name("Country")?;
        let level = p.bounded::<u16>("Tech", 0, 65535)?;
        let difficulty = p.bounded::<u8>("Difficulty", 0, 2)?;
        let mut candidates: Vec<usize> = if raw == "*" {
            (0..self.data.tactics.len()).collect()
        } else {
            let mut seen = BTreeSet::new();
            raw.split(',')
                .map(|s| {
                    self.tactic_names
                        .get(s.trim())
                        .copied()
                        .filter(|i| seen.insert(*i))
                        .ok_or_else(|| p.error(at, format!("unknown or duplicate tactic {s}")))
                })
                .collect::<Result<_>>()?
        };
        candidates.retain(|&i| {
            let t = &self.data.tactics[i];
            let eligible = |team: usize| {
                let def = &self.data.teams[team];
                def.level <= level && (def.country.is_none() || def.country == country)
            };
            eligible(t.primary)
                && t.secondary.is_none_or(eligible)
                && (t.faction.is_none() || t.faction == faction)
                && (t.country.is_none() || t.country == country)
                && t.level <= level
                && (t.difficulties & (1 << difficulty)) != 0
        });
        if candidates.is_empty() {
            return Err(p.error(at, "no tactics for commander"));
        }
        let neutral = if p.section.fields.contains_key("Neutral") {
            Some(p.tag("Neutral")?)
        } else {
            None
        };
        if neutral.is_none()
            && candidates
                .iter()
                .any(|&i| matches!(self.data.tactics[i].gate, Gate::Neutral(..)))
        {
            return Err(p.error(at, "neutral gate requires Neutral house tag"));
        }
        let interactions = if let Some((line, raw)) = p.section.fields.remove("Interactions") {
            p.action_list(line, &raw)?
        } else {
            vec![]
        };
        let defense_limit = if p.section.fields.contains_key("DefenseLimit") {
            p.bounded("DefenseLimit", 0, MAX_ORDERS)?
        } else {
            MAX_ORDERS
        };
        let fallback = if p.section.fields.contains_key("Providers") {
            let providers = p.reference("Providers", &self.sets)?;
            let (at, name) = p.take("Sell")?;
            let sell = p.active(at, &name)?;
            let ability = &p.rules.abilities[sell.0 as usize];
            if !ability.cast_steps.is_empty() || ability.queue_manager.is_some() {
                return Err(p.error(at, "Sell needs an untargeted active ability"));
            }
            Some(LossResponse {
                providers,
                sell,
                structures: p.tag("Structures")?,
                target: p.tag("Hunt")?,
                wait: p.bounded("QuietTime", 1, MAX_TIME)?,
            })
        } else {
            None
        };
        let control = p.control_policy()?;
        if control.is_none()
            && candidates.iter().any(|&i| {
                let t = &self.data.tactics[i];
                std::iter::once(t.primary)
                    .chain(t.secondary)
                    .any(|idx| self.data.teams[idx].on_control != Fate::Choose)
            })
        {
            return Err(p.error(at, "OnControl requires a commander control policy"));
        }
        let timeout = p.bounded("StallTimeout", 1, MAX_TIME)?;
        let reach = p.bounded("Reach", 1, 256)?;
        Ok(Some(Policy {
            spacing: p.spacing(&self.sets, reach)?,
            threat: p.threat_grid()?,
            attack_stock: if let Some((at, text)) = p.section.fields.remove("AttackStock") {
                let invalid = || p.error(at, "expected AttackStock=tag,entityCounter");
                let (tag, counter) = text.split_once(',').ok_or_else(invalid)?;
                let stock = p
                    .symbols
                    .counter(counter.trim())
                    .filter(|v| p.rules.counters[v.0 as usize].scope == Scope::Entity)
                    .ok_or_else(invalid)?;
                Some((p.tag_at(at, tag.trim())?, stock))
            } else {
                None
            },
            control,
            fallback,
            empty_timeout: if p.section.fields.contains_key("EmptyTimeout") {
                p.bounded("EmptyTimeout", 1, MAX_TIME)?
            } else {
                timeout
            },
            library: self.data.clone(),
            candidates,
            interval: p.bounded("TeamInterval", 1, MAX_TIME)?,
            initial_delay: if p.section.fields.contains_key("InitialDelay") {
                p.bounded("InitialDelay", 0, MAX_TIME)?
            } else {
                0
            },
            retry: p.bounded("Retry", 1, MAX_TIME)?,
            timeout,
            limit: p.bounded("TeamLimit", 1, MAX_ORDERS)?,
            defense_limit,
            defense_min: if p.section.fields.contains_key("DefenseMinimum") {
                p.bounded("DefenseMinimum", 0, defense_limit)?
            } else {
                0
            },
            auto_produce: !p.section.fields.contains_key("Produce") || p.flag("Produce")?,
            earliest: p.bounded("FillEarliest", 0, 100)?,
            success: p.bounded("SuccessDelta", -1_000_000, 1_000_000)?,
            failure: p.bounded("FailureDelta", -1_000_000, 1_000_000)?,
            history: p.bounded("HistoryFactor", 0, 1_000_000)?,
            reach,
            neutral,
            interactions,
            starts: Vec::new(),
            remember: if p.section.fields.contains_key("Remember") {
                Some(p.tag("Remember")?)
            } else {
                None
            },
            scout: if p.section.fields.contains_key("Scout") {
                Some(p.tag("Scout")?)
            } else {
                None
            },
        }))
    }
}
