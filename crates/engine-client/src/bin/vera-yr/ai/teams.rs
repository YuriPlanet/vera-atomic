// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Compile TeamType fields at the migration boundary, including checked
//! scenario-only defaults. Never turn a dormant source flag into an order.
use super::*;

fn boolean(f: &Field) -> Result<bool> {
    match f.value.to_ascii_lowercase().as_str() {
        "yes" | "true" | "1" => Ok(true),
        "no" | "false" | "0" => Ok(false),
        _ => Err(format!("{} expected boolean", f.at()).into()),
    }
}

fn control(f: &Field) -> Result<&'static str> {
    match f.value.as_str() {
        "0" => Ok("Choose"),
        "1" => Ok("Join"),
        "2" => Ok("Process"),
        "3" => Ok("Garrison"),
        "4" => Ok("Hunt"),
        "5" => Ok("Hold"),
        _ => Err(format!("{} invalid capture decision", f.at()).into()),
    }
}

// These fields only affect map spawns, player interaction or reinforcement
// generation. A non-neutral value must not silently compile to a no-op.
fn boundary(f: &Field) -> Result<(&'static str, &'static str)> {
    let (neutral, reason) = match f.key.to_ascii_lowercase().as_str() {
        "name" => return Ok(("metadata", "squad comment")),
        "looserecruit" | "whiner" | "ionimmune" | "prebuild" => {
            boolean(f)?;
            return Ok((
                "inactive",
                match f.key.to_ascii_lowercase().as_str() {
                    "whiner" => {
                        "Foot::Take_Damage returns from the team branch before the base alarm"
                    }
                    "looserecruit" => {
                        "no skirmish consumer; priority and both transfer permissions still apply"
                    }
                    "ionimmune" => "no ion-strike consumer in skirmish team logic",
                    _ => "no prebuild consumer in trigger-created teams",
                },
            ));
        }
        "loadable" => (
            !boolean(f)?,
            "no human boarding into an AI team's mobile host",
        ),
        "veteranlevel" => (
            f.value == "1",
            "ordinary production uses the product's own veterancy",
        ),
        "full" | "droppod" | "usetransportorigin" => {
            (!boolean(f)?, "no scripted reinforcement delivery")
        }
        "ontransonly" => (!boolean(f)?, "no map trigger tag attached to these teams"),
        "autocreate" => (
            boolean(f)?,
            "autocreate recruitment; standard mobile products are eligible",
        ),
        "group" => (
            f.value == "-1" || f.value == "-2",
            "ungrouped or unrestricted recruitment",
        ),
        _ => return Err(format!("{} unrecognized team field {}", f.at(), f.key).into()),
    };
    if !neutral {
        return Err(format!(
            "{} unsupported skirmish setting {}={}",
            f.at(),
            f.key,
            f.value
        )
        .into());
    }
    Ok(("checked", reason))
}

pub(super) fn compile(
    out: &mut String,
    a: &Source,
    name: &str,
    p: &Profile,
    report: &mut Report,
) -> Result<()> {
    for key in ["TaskForce", "Script", "Max", "Priority"] {
        a.field(name, key)?;
    }
    let mut seen = BTreeSet::new();
    for f in a.group(name) {
        let key = f.key.to_ascii_lowercase();
        if !seen.insert(key.clone()) {
            return Err(format!("{} duplicate team field", f.at()).into());
        }
        let v = f.value.as_str();
        let (target, value) = match key.as_str() {
            "taskforce" => ("Force", v),
            "script" => ("Script", v),
            "priority" => ("Priority", v),
            "max" => ("Max", v),
            "techlevel" => ("Tech", v),
            "house" if v.eq_ignore_ascii_case("<none>") => {
                report.record(f, "checked", "inherit the triggering commander");
                continue;
            }
            "house" => ("Country", v),
            "mindcontroldecision" => ("OnControl", control(f)?),
            "annoyance" => (
                "RegroupOnHit",
                if boolean(f)? { "@ArmedLeaders" } else { "no" },
            ),
            "guardslower" => {
                if boolean(f)? {
                    writeln!(
                        out,
                        "Cohesion=SlowMembers,{},{}",
                        p.bind("CenterWeight")?,
                        p.bind("FastDivisor")?
                    )?;
                }
                report.record(f, "mapped", "Cohesion");
                continue;
            }
            "avoidthreats" => {
                if boolean(f)? {
                    writeln!(out, "ThreatAvoidanceCoefficient={}", p.bind("Avoidance")?)?
                }
                report.record(f, "mapped", "ThreatAvoidanceCoefficient");
                continue;
            }
            _ => {
                let target = match key.as_str() {
                    "recruiter" => "Recruit",
                    "areteammembersrecruitable" => "Transfer",
                    "reinforce" => "Reinforce",
                    "isbasedefense" => "Defense",
                    "transportsreturnonunload" => "ReturnTransport",
                    "aggressive" => "EngageOnMove",
                    "suicide" => "IgnoreDiversions",
                    "onlytargethouseenemy" => "FocusOpponent",
                    _ => {
                        let (status, hint) = boundary(f)?;
                        report.record(f, status, hint);
                        continue;
                    }
                };
                (target, if boolean(f)? { "yes" } else { "no" })
            }
        };
        writeln!(out, "{target}={value}")?;
        report.record(f, "mapped", target);
    }
    Ok(())
}

pub(super) struct MemberGroups {
    pub flight: bool,
    pub exclude_anchor: bool,
    pub threat: String,
}

pub(super) fn member_groups(
    out: &mut String,
    r: &Source,
    p: &Profile,
    s: &engine_schema::Symbols,
) -> Result<MemberGroups> {
    let speed = p.bind("FastAbove")?.parse::<u32>()?;
    let mut tags = Vec::new();
    let mut leaders = Vec::new();
    let mut aircraft = Vec::new();
    let mut carriers = Vec::new();
    for table in ["InfantryTypes", "VehicleTypes", "AircraftTypes"] {
        for name in r.registry(table)? {
            if s.tag(name).is_none() {
                continue;
            }
            let get = |key| {
                r.get(name, key).filter(|v| {
                    !v.eq_ignore_ascii_case("<none>") && !v.eq_ignore_ascii_case("none")
                })
            };
            if table == "AircraftTypes" {
                aircraft.push(name);
            }
            if get("Naval").is_some_and(|v| v.eq_ignore_ascii_case("yes"))
                && get("Passengers").unwrap_or("0").parse::<u32>()? > 0
            {
                carriers.push(name);
            }
            if table != "AircraftTypes" && get("Primary").is_some() {
                leaders.push(name);
            }
            if get("Primary").is_none()
                || get("TechLevel") == Some("-1")
                || get("DeploysInto").is_some()
                || get("Speed").unwrap_or("0").parse::<u32>()? <= speed
            {
                tags.push(name);
            }
        }
    }
    let mut weights = BTreeMap::new();
    for table in [
        "InfantryTypes",
        "VehicleTypes",
        "AircraftTypes",
        "BuildingTypes",
    ] {
        for name in r.registry(table)? {
            if s.template(name).is_some()
                && let Some(raw) = r.get(name, "ThreatPosed")
            {
                let risk = raw
                    .parse::<u16>()
                    .map_err(|_| format!("invalid ThreatPosed on {name}"))?;
                if risk > 0 {
                    weights.insert(name, risk);
                }
            }
        }
    }
    let groups = MemberGroups {
        threat: weights
            .into_iter()
            .map(|(name, risk)| format!("{name}:{risk}"))
            .collect::<Vec<_>>()
            .join(","),
        flight: !aircraft.is_empty(),
        exclude_anchor: !carriers.is_empty(),
    };
    for (name, members) in [("FlightMembers", aircraft), ("WaterTransports", carriers)] {
        if !members.is_empty() {
            writeln!(out, "[TargetSet:{name}]\nTags={}", members.join(","))?;
        }
    }
    if !leaders.is_empty() {
        writeln!(out, "[TargetSet:ArmedLeaders]\nTags={}", leaders.join(","))?;
    }
    if !tags.is_empty() {
        writeln!(out, "[TargetSet:SlowMembers]\nTags={}", tags.join(","))?;
    }
    Ok(groups)
}

pub(super) fn capture(
    out: &mut String,
    r: &Source,
    p: &Profile,
    report: &mut Report,
) -> Result<()> {
    let b = |k| p.bind(k);
    writeln!(
        out,
        "ControlUnits={}\nControlFunds={}\nControlPower={},{}\nControlHunt={}\nControlProcess={},{}\nControlGarrison={},{}",
        b("ControlUnits")?,
        b("Funds")?,
        b("Supply")?,
        b("Demand")?,
        b("Hunt")?,
        b("Process")?,
        b("Processor")?,
        b("Board")?,
        b("PowerHost")?
    )?;
    for (source, key) in [
        ("AICaptureLowMoneyMark", "ControlLowFunds"),
        ("AICaptureWoundedMark", "ControlLowHealth"),
        ("AICaptureLowMoney", "ControlPoor"),
        ("AICaptureLowPower", "ControlShortage"),
        ("AICaptureWounded", "ControlWounded"),
        ("AICaptureNormal", "ControlNormal"),
    ] {
        let f = r.field("General", source)?;
        let value = if key == "ControlLowHealth" {
            percent(&f.value)?.to_string()
        } else {
            f.value.clone()
        };
        writeln!(out, "{key}={value}")?;
        report.record(f, "commander", key);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(key: &str, value: &str) -> Field {
        Field {
            file: "team.ini".into(),
            line: 42,
            section: "Crew".into(),
            key: key.into(),
            value: value.into(),
        }
    }

    #[test]
    fn m11_dormant_flags_have_checked_domains_and_no_invented_orders() {
        for (key, neutral, bad) in [
            ("VeteranLevel", "1", "2"),
            ("Group", "-1", "7"),
            ("Autocreate", "yes", "no"),
            ("Full", "no", "yes"),
            ("Loadable", "no", "yes"),
            ("Droppod", "no", "yes"),
            ("OnTransOnly", "no", "yes"),
            ("UseTransportOrigin", "no", "yes"),
        ] {
            assert_eq!(boundary(&field(key, neutral)).unwrap().0, "checked");
            let error = boundary(&field(key, bad)).unwrap_err().to_string();
            assert!(error.contains("team.ini:42") && error.contains(key));
        }
        for key in ["Whiner", "LooseRecruit", "IonImmune", "Prebuild"] {
            for value in ["yes", "no"] {
                assert_eq!(boundary(&field(key, value)).unwrap().0, "inactive");
            }
            assert!(boundary(&field(key, "sometimes")).is_err());
        }
        assert!(boundary(&field("Unrecognized", "no")).is_err());
        for (n, fate) in ["Choose", "Join", "Process", "Garrison", "Hunt", "Hold"]
            .iter()
            .enumerate()
        {
            assert_eq!(
                control(&field("MindControlDecision", &n.to_string())).unwrap(),
                *fate
            );
        }
        assert!(control(&field("MindControlDecision", "6")).is_err());
    }

    #[test]
    fn m11_team_fields_bind_to_the_native_profile() {
        let mut source = Source::default();
        for (key, value) in [
            ("Name", "Escort"),
            ("House", "CountryA"),
            ("TechLevel", "3"),
            ("Priority", "7"),
            ("Max", "1"),
            ("TaskForce", "GroupA"),
            ("Script", "Fly"),
            ("MindControlDecision", "3"),
            ("Annoyance", "yes"),
            ("GuardSlower", "yes"),
            ("Aggressive", "yes"),
            ("Suicide", "no"),
            ("OnlyTargetHouseEnemy", "yes"),
            ("Whiner", "yes"),
            ("LooseRecruit", "yes"),
        ] {
            source
                .groups
                .entry("CREW".into())
                .or_default()
                .push(source.entries.len());
            source.entries.push(field(key, value));
        }
        let profile = Profile(
            ini::sections("profile", "[Bindings]\nCenterWeight=4\nFastDivisor=5", 4).unwrap(),
        );
        let mut text = String::new();
        compile(&mut text, &source, "Crew", &profile, &mut Report::default()).unwrap();
        assert_eq!(
            text,
            "Country=CountryA\nTech=3\nPriority=7\nMax=1\nForce=GroupA\nScript=Fly\nOnControl=Garrison\nRegroupOnHit=@ArmedLeaders\nCohesion=SlowMembers,4,5\nEngageOnMove=yes\nIgnoreDiversions=no\nFocusOpponent=yes\n"
        );
    }
}
