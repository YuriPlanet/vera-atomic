// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! The commander supplies the weighted default. A squad may override it.
use super::*;

impl Parser<'_> {
    pub(super) fn threat_grid(&mut self) -> Result<Option<ThreatGrid>> {
        let Some((line, raw)) = self.section.fields.remove("ThreatGrid") else {
            return Ok(None);
        };
        let bad = || {
            self.error(
                line,
                "expected ThreatGrid=width,edgeDivisor,cornerDivisor (1..256)",
            )
        };
        let [width, edge, corner] = raw
            .split(',')
            .map(|s| {
                s.trim()
                    .parse::<u32>()
                    .ok()
                    .filter(|v| (1..=256).contains(v))
                    .ok_or_else(bad)
            })
            .collect::<Result<Vec<_>>>()?
            .try_into()
            .map_err(|_| bad())?;
        let (at, text) = self.take("ThreatWeights")?;
        let mut values = vec![0; self.rules.templates().len()];
        let mut seen = BTreeSet::new();
        for pair in text.split(',') {
            let invalid = || {
                self.error(
                    at,
                    "expected distinct template:weight pairs in ThreatWeights, range 0..65535",
                )
            };
            let (name, value) = pair.split_once(':').ok_or_else(invalid)?;
            let id = self
                .symbols
                .template(name.trim())
                .filter(|id| seen.insert(*id))
                .ok_or_else(invalid)?;
            values[id.0 as usize] = u32::from(value.trim().parse::<u16>().map_err(|_| invalid())?);
        }
        Ok(Some(ThreatGrid {
            width: width as i32,
            edge,
            corner,
            values,
        }))
    }

    pub(super) fn spacing(
        &mut self,
        sets: &BTreeMap<String, usize>,
        reach: u32,
    ) -> Result<crate::session::ai::program::behavior::Spacing> {
        let mut radius = |key: &str, default| {
            if self.section.fields.contains_key(key) {
                self.bounded(key, 1, 65536)
            } else {
                Ok(default)
            }
        };
        let normal = radius("Stray", reach * 256)?;
        let relaxed = radius("RelaxedStray", normal)?;
        let scale = if let Some((at, raw)) = self.section.fields.remove("LagScale") {
            let bad = || self.error(at, "expected LagScale=targetSet,multiplier (1..256)");
            let (name, value) = raw.split_once(',').ok_or_else(bad)?;
            Some((
                *sets.get(name.trim()).ok_or_else(bad)?,
                value
                    .trim()
                    .parse::<u32>()
                    .ok()
                    .filter(|v| (1..=256).contains(v))
                    .ok_or_else(bad)?,
            ))
        } else {
            None
        };
        let excluded = if self.section.fields.contains_key("ExcludeAnchor") {
            Some(self.reference("ExcludeAnchor", sets)?)
        } else {
            None
        };
        Ok(crate::session::ai::program::behavior::Spacing {
            air_move: if self.section.fields.contains_key("AirMoveScale") {
                self.bounded("AirMoveScale", 1, 256)?
            } else {
                1
            },
            normal,
            relaxed,
            scale,
            excluded,
        })
    }

    pub(super) fn fate(&mut self) -> Result<Fate> {
        let Some((at, s)) = self.section.fields.remove("OnControl") else {
            return Ok(Fate::Choose);
        };
        match s.as_str() {
            "Choose" => Ok(Fate::Choose),
            "Join" => Ok(Fate::Join),
            "Process" => Ok(Fate::Process),
            "Garrison" => Ok(Fate::Garrison),
            "Hunt" => Ok(Fate::Hunt),
            "Hold" => Ok(Fate::Hold),
            _ => Err(self.error(at, "unknown OnControl action")),
        }
    }

    pub(super) fn cohesion(&mut self, sets: &BTreeMap<String, usize>) -> Result<Option<Cohesion>> {
        let Some((at, s)) = self.section.fields.remove("Cohesion") else {
            return Ok(None);
        };
        let bad = || self.error(at, "expected Cohesion=targetSet,weight,divisor (1..256)");
        let parts = s.split(',').map(str::trim).collect::<Vec<_>>();
        let [name, weight, divisor] = parts.as_slice() else {
            return Err(bad());
        };
        let positive = |text: &str| {
            text.parse::<u32>()
                .ok()
                .filter(|n| (1..=256).contains(n))
                .ok_or_else(bad)
        };
        Ok(Some(Cohesion {
            group: *sets.get(*name).ok_or_else(bad)?,
            weight: positive(weight)?,
            divisor: positive(divisor)?,
        }))
    }

    fn weights(&mut self, key: &str) -> Result<[u32; 5]> {
        let (at, text) = self.take(key)?;
        let mut result = [0; 5];
        let parts = text.split(',').collect::<Vec<_>>();
        let bad = || {
            self.error(
                at,
                format!("expected four or five nonnegative {key} percentages totalling 100"),
            )
        };
        if !(4..=5).contains(&parts.len()) {
            return Err(bad());
        }
        for (weight, item) in result.iter_mut().zip(parts) {
            *weight = item
                .trim()
                .parse()
                .ok()
                .filter(|&n| n <= 100)
                .ok_or_else(bad)?;
        }
        if result.iter().sum::<u32>() != 100 {
            return Err(bad());
        }
        Ok(result)
    }

    fn destination(&mut self, key: &str) -> Result<(AbilityId, TagId)> {
        let (at, s) = self.take(key)?;
        let (ability, host) = s
            .split_once(',')
            .ok_or_else(|| self.error(at, format!("expected {key}=ability,host")))?;
        let id = self.active(at, ability.trim())?;
        let def = &self.rules.abilities[id.0 as usize];
        if def.queue_manager.is_some()
            || def.cast_steps.len() != 1
            || self.rules.cast_steps[def.cast_steps[0].0 as usize].input != Some(CastInput::Entity)
        {
            return Err(self.error(at, "control destination needs one entity input"));
        }
        Ok((id, self.tag_at(at, host.trim())?))
    }

    pub(super) fn control_policy(&mut self) -> Result<Option<ControlPolicy>> {
        if !self.section.fields.contains_key("ControlUnits") {
            return Ok(None);
        }
        let (line, credit) = self.take("ControlFunds")?;
        let (at, power) = self.take("ControlPower")?;
        let (supply, demand) = power
            .split_once(',')
            .ok_or_else(|| self.error(at, "expected ControlPower=supply,demand"))?;
        Ok(Some(ControlPolicy {
            units: self.tag("ControlUnits")?,
            funds: self.counter(line, &credit)?,
            supply: self.counter(at, supply.trim())?,
            demand: self.counter(at, demand.trim())?,
            low_funds: self.bounded("ControlLowFunds", 0, i64::MAX)?,
            low_health: self.bounded("ControlLowHealth", 0, 10000)?,
            weights: [
                self.weights("ControlPoor")?,
                self.weights("ControlShortage")?,
                self.weights("ControlWounded")?,
                self.weights("ControlNormal")?,
            ],
            process: self.destination("ControlProcess")?,
            garrison: self.destination("ControlGarrison")?,
            hunt: self.tag("ControlHunt")?,
        }))
    }
}
