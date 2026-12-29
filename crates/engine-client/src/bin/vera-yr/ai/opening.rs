// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn csv(text: &str) -> impl Iterator<Item = &str> {
    text.split(',').map(str::trim)
}

fn leptons(value: &str) -> Result<u32> {
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    if fraction.len() > 9 || !fraction.bytes().all(|c| c.is_ascii_digit()) {
        return Err("invalid team distance".into());
    }
    let part = if fraction.is_empty() {
        0
    } else {
        fraction.parse::<u64>()?
    };
    let cells = whole.parse::<u32>()?;
    let units = u64::from(cells) * 256 + part * 256 / 10u64.pow(fraction.len() as u32);
    if !(1..=65536).contains(&units) {
        return Err("team distance outside 1..65536 leptons".into());
    }
    Ok(units as u32)
}

pub(super) fn write(
    out: &mut String,
    r: &Source,
    p: &Profile,
    report: &mut Report,
    groups: teams::MemberGroups,
) -> Result<()> {
    let b = |key: &str| p.bind(key);
    let mut players = 0;
    for section in &p.0 {
        let Some(player) = section.name.strip_prefix("Player:") else {
            continue;
        };
        players += 1;
        let value = |key: &str| p.value(&section.name, key);
        let side = value("Faction")?
            .parse::<usize>()?
            .checked_sub(1)
            .ok_or("expected one-based Faction")?;
        let country = value("Country")?;
        let difficulty = value("Difficulty")?.parse::<usize>()?;
        let tech = value("Tech")?.parse::<u16>()?;
        let rank = 2usize.checked_sub(difficulty).ok_or("invalid Difficulty")?;
        let general = |key: &str| r.required("General", key);
        let level = |key: &str| -> Result<&str> {
            csv(general(key)?)
                .nth(rank)
                .ok_or_else(|| format!("missing difficulty in {key}").into())
        };
        let vehicle = csv(general("BaseUnit")?)
            .nth(side)
            .ok_or("no opening vehicle")?;
        let yard = csv(r.required("AI", "BuildConst")?)
            .nth(side)
            .ok_or("no construction provider")?;
        if !csv(r.required(vehicle, "Owner")?).any(|n| n == country) {
            return Err(format!("{country} cannot own {vehicle}").into());
        }
        let max_iq = r.required("IQ", "MaxIQLevels")?.parse::<u16>()?;
        for key in ["AIExtraRefineries", "HarvestersPerRefinery"] {
            report.record(
                r.field("General", key)?,
                "economy",
                format!("{player} {}", level(key)?),
            );
        }
        let iq = section
            .fields
            .get("IQ")
            .map(|(_, v)| v.parse::<u16>())
            .transpose()?
            .unwrap_or(max_iq);
        if iq > max_iq {
            return Err("commander IQ above MaxIQLevels".into());
        }
        let enables =
            |key: &str| -> Result<bool> { Ok(iq >= r.required("IQ", key)?.parse::<u16>()?) };
        let produce = enables("Production")?;
        for key in ["MaxIQLevels", "Production", "Harvester", "TogglePower"] {
            report.record(
                r.field("IQ", key)?,
                "permission",
                format!("{player} IQ {iq}"),
            );
        }
        let mut orders = Vec::new();
        let mut order = |body: String| -> Result<()> {
            let id = format!("P{player}_{}", orders.len());
            writeln!(
                out,
                "\n[Order:{id}]\nPriority={}\n{body}",
                i32::MAX - orders.len() as i32
            )?;
            orders.push(id);
            Ok(())
        };
        if enables("TogglePower")?
            && matches!(
                r.get("General", "TogglePowerAllowed"),
                Some("true" | "yes" | "1")
            )
        {
            let mut body = format!(
                "Kind=Balance\nAbility={}\nDelay={}",
                b("Balance")?,
                general("TogglePowerDelay")?
            );
            for field in ["Supply", "Demand", "Load", "Disabled"] {
                write!(body, "\n{field}={}", b(field)?)?;
            }
            order(body)?;
        }
        if produce {
            order(format!(
                "Kind=Request\nCaster={vehicle}\nAbility={vehicle}_Deploy\nWhen=OwnBelow({yard},1)"
            ))?;
            let miner = csv(general("HarvesterUnit")?).find(|name| {
                r.get(name, "Owner")
                    .is_some_and(|owners| csv(owners).any(|n| n == country))
            });
            let depot = csv(r.required("AI", "BuildRefinery")?).find(|name| {
                r.get(name, "AIBasePlanningSide")
                    .and_then(|v| v.parse().ok())
                    == Some(side)
            });
            let reserve = depot
                .zip(miner)
                .map(|(name, unit)| format!("\nReserveDock={name},{unit}"))
                .unwrap_or_default();
            let spacing = r.required("AI", "AIBaseSpacing")?;
            order(format!(
                "Kind=Place\nSubject={}\nAbility={}\nAnchor={}\nRadius={}\nSpacing={spacing}{reserve}",
                b("Blueprint")?,
                b("Placement")?,
                b("Anchor")?,
                b("BuildRadius")?
            ))?;
            let mut planned = BTreeMap::new();
            let mut factory = None;
            let mut opening = csv(b("Opening")?).collect::<Vec<_>>();
            let extra = level("AIExtraRefineries")?.parse::<usize>()?;
            if extra > 32 {
                return Err("AIExtraRefineries exceeds opening limit".into());
            }
            if miner.is_some()
                && let Some(first) = opening.iter().position(|&v| v == "BuildRefinery")
            {
                let mut seed = b("OpeningSeed")?.parse::<u64>()? ^ player.parse::<u64>()?;
                for _ in 0..extra {
                    seed = engine_math::mix_u64(seed);
                    let pos = first + 1 + (seed % (opening.len() - first) as u64) as usize;
                    opening.insert(pos, "BuildRefinery");
                }
            }
            let mut power = None;
            let surplus = r.required("AI", "PowerSurplus")?.parse::<i64>()?;
            for category in opening {
                let f = r.field("AI", category)?;
                for name in csv(&f.value) {
                    if r.get(name, "AIBasePlanningSide")
                        .and_then(|v| v.parse().ok())
                        != Some(side)
                        || !r
                            .get(name, "AIBuildThis")
                            .is_some_and(|v| v.eq_ignore_ascii_case("yes"))
                            && category != "BuildPower"
                        || r.get(name, "TechLevel")
                            .and_then(|v| v.parse::<u16>().ok())
                            .is_none_or(|v| v > tech)
                        || r.get(name, "ForbiddenHouses")
                            .is_some_and(|v| csv(v).any(|n| n == country))
                        || r.get(name, "RequiredHouses")
                            .is_some_and(|v| !csv(v).any(|n| n == country))
                    {
                        continue;
                    }
                    let output = r.get(name, "Power").unwrap_or("0").parse::<i32>()?;
                    let count = planned.entry(name).or_insert(0);
                    *count += 1;
                    let mut gate = format!("OwnBelow({name},{count})");
                    if category == "BuildPower" && output > 0 {
                        power = Some(name);
                    } else if let Some(source) = power
                        && output < 0
                    {
                        let reserve = surplus
                            .checked_sub(i64::from(output))
                            .ok_or("invalid required power")?;
                        let supply = b("Supply")?;
                        let demand = b("Demand")?;
                        order(format!(
                            "Kind=Request\nCaster={yard}\nAbility={source}_Build\nWhen={gate},PowerBelow({supply},{demand},{reserve})"
                        ))?;
                        write!(gate, ",PowerAtLeast({supply},{demand},{reserve})")?;
                        report.record(
                            r.field("AI", "PowerSurplus")?,
                            "power",
                            format!("{player} {name} {reserve}"),
                        );
                    }
                    order(format!(
                        "Kind=Request\nCaster={yard}\nAbility={name}_Build\nWhen={gate}"
                    ))?;
                    if category == "BuildWeapons" {
                        factory = Some(name)
                    }
                    report.record(f, "construction", format!("{player} {name} {count}"));
                    break;
                }
            }
            if let Some(factory) = factory
                && let Some(miner) = miner
                && enables("Harvester")?
            {
                let quota = level("HarvestersPerRefinery")?.parse::<u32>()?;
                if quota > 0
                    && let Some(depot) = depot
                {
                    for count in 1..=planned.get(depot).copied().unwrap_or(0) {
                        let wanted = quota.checked_mul(count).ok_or("worker quota overflow")?;
                        order(format!(
                            "Kind=Request\nCaster={factory}\nAbility={miner}_Train\nWhen=OwnAtLeast({depot},{count}),OwnBelow({miner},{wanted})"
                        ))?;
                    }
                }
                order(format!(
                    "Kind=Gather\nUnit={miner}\nResource={}",
                    b("Resource")?
                ))?;
            }
        }
        writeln!(
            out,
            "\n[Commander:{player}]\nFaction={}\nCountry={country}\nDifficulty={difficulty}\nTech={tech}\nTactics=*\nOrders={}",
            side + 1,
            orders.join(",")
        )?;
        writeln!(out, "Produce={}", if produce { "yes" } else { "no" })?;
        let delay = level("TeamDelays")?
            .parse::<u64>()?
            .checked_add(
                b("TeamStagger")?
                    .parse::<u64>()?
                    .checked_mul(player.parse()?)
                    .ok_or("invalid team stagger")?,
            )
            .ok_or("invalid initial team delay")?;
        writeln!(out, "InitialDelay={delay}")?;
        teams::capture(out, r, p, report)?;
        for name in ["Stray", "RelaxedStray"] {
            let field = r.field("General", name)?;
            writeln!(out, "{name}={}", leptons(&field.value)?)?;
            report.record(field, "distance", format!("{player} {name}"));
        }
        if !groups.threat.is_empty() {
            writeln!(
                out,
                "ThreatGrid={}\nThreatWeights={}",
                b("ThreatGrid")?,
                groups.threat
            )?;
        }
        if groups.flight {
            writeln!(out, "LagScale=FlightMembers,{}", b("AircraftMultiplier")?)?;
        }
        if groups.exclude_anchor {
            writeln!(out, "ExcludeAnchor=WaterTransports")?;
        }
        for key in [
            "Period",
            "Work",
            "Retry",
            "StallTimeout",
            "Reach",
            "AirMoveScale",
            "Neutral",
            "Interactions",
            "AttackStock",
            "Scout",
            "Remember",
            "Providers",
            "Structures",
            "Sell",
            "QuietTime",
            "Hunt",
        ] {
            writeln!(out, "{key}={}", b(key)?)?;
        }
        for (key, source) in [
            ("TeamInterval", "TeamDelays"),
            ("TeamLimit", "TotalAITeamCap"),
            ("FillEarliest", "FillEarliestTeamProbability"),
            ("DefenseLimit", "MaximumAIDefensiveTeams"),
            ("DefenseMinimum", "MinimumAIDefensiveTeams"),
        ] {
            writeln!(out, "{key}={}", level(source)?)?;
            report.record(
                r.field("General", source)?,
                "difficulty",
                format!("{player} {key}"),
            );
        }
        for (key, source) in [
            ("SuccessDelta", "AITriggerSuccessWeightDelta"),
            ("FailureDelta", "AITriggerFailureWeightDelta"),
            ("HistoryFactor", "AITriggerTrackRecordCoefficient"),
            ("EmptyTimeout", "DissolveUnfilledTeamDelay"),
        ] {
            writeln!(out, "{key}={}", general(source)?)?;
            report.record(r.field("General", source)?, "commander", key);
        }
    }
    if players == 0 {
        return Err("missing [Player:*] in AI profile".into());
    }
    Ok(())
}
