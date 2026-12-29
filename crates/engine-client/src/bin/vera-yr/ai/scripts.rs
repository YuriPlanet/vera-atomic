// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub(super) fn targets(out: &mut String, r: &Source, s: &engine_schema::Symbols) -> Result<()> {
    let buildings = r.registry("BuildingTypes")?;
    let infantry = r.registry("InfantryTypes")?;
    let mut vehicles = r.registry("VehicleTypes")?;
    vehicles.extend(r.registry("AircraftTypes")?);
    let mut economy = vec![];
    let mut factories = vec![];
    let mut defense = vec![];
    let mut power = vec![];
    for &name in buildings.iter().chain(&vehicles) {
        if r.get(name, "Storage")
            .and_then(|v| v.parse::<u32>().ok())
            .is_some_and(|v| v > 0)
        {
            economy.push(name)
        }
        if r.get(name, "Factory").is_some() {
            factories.push(name)
        }
        if r.get(name, "Primary").is_some() && buildings.contains(&name) {
            defense.push(name)
        }
        if r.get(name, "BuildCat")
            .is_some_and(|v| v.eq_ignore_ascii_case("Power"))
        {
            power.push(name)
        }
    }
    for (name, items) in [
        ("Vehicles", vehicles),
        ("Infantry", infantry),
        ("Economy", economy),
        ("Factories", factories),
        ("Defense", defense),
        ("Power", power),
    ] {
        let tags: Vec<_> = items.into_iter().filter(|&n| s.tag(n).is_some()).collect();
        if tags.is_empty() {
            return Err(format!("no native bindings for {name}").into());
        }
        writeln!(out, "[TargetSet:{name}]\nTags={}", tags.join(","))?;
    }
    Ok(())
}

pub(super) fn action(
    code: u32,
    param: u32,
    buildings: &[&str],
    r: &Source,
    p: &Profile,
) -> Result<String> {
    let b = |key: &str| p.bind(key);
    let quarry = || p.value("Quarry", &param.to_string());
    let reach = b("Reach")?;
    Ok(match (code, param) {
        (0, _) => format!("Attack,{},Near", quarry()?),
        (5, s) if s > 0 => format!("Guard,{}", s.checked_mul(15).ok_or("guard time overflow")?),
        (6, n) if n > 0 => format!("Jump,{}", n - 1),
        (8, 0 | 2) => format!(
            "Unload,{},{}",
            b("Unload")?,
            if param == 2 { "Release" } else { "Keep" }
        ),
        (9, 0) => format!("Deploy,{}", b("Deploy")?),
        (11, 11) => "Hold".into(),
        (14, 0) => format!("Board,{}", b("Board")?),
        (21, 0) => "Scatter".into(),
        (43, 0) => "AwaitCargo".into(),
        (46 | 47 | 58, _) => {
            let name = buildings
                .get((param & 0xffff) as usize)
                .ok_or("invalid building ordinal")?;
            let order = ["LeastThreat", "MostThreat", "Near", "Far"]
                .get((param >> 16) as usize)
                .ok_or("invalid building selector")?;
            match code {
                46 => format!("Attack,{name},{order}"),
                47 => format!("Approach,{name},{order},{reach}"),
                _ => format!("Regroup,{name},{order},{reach}"),
            }
        }
        (49, 0) => "Success".into(),
        (53, 0) => format!(
            "Approach,{},Near,{},Relaxed",
            b("Enemy")?,
            r.required("General", "AISafeDistance")?
        ),
        (54, 0) => format!("Regroup,{},Near,{reach},Relaxed", b("Front")?),
        (55, 0) => format!("Support,{}", b("Curtain")?),
        (57, _) => format!("Support,{},{}", b("Transit")?, quarry()?),
        (61..=63, 0) => {
            let key = ["ArmorHost", "PowerHost", "InfantryHost"][(code - 61) as usize];
            format!("Enter,{},{}", b("Board")?, b(key)?)
        }
        _ => return Err(format!("unsupported action {code},{param}").into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn building_selector_uses_source_order_and_first_registration() {
        let mut r = Source::default();
        for (key, value) in [("72", "A"), ("9", "A"), ("1", "B")] {
            r.entries.push(Field {
                file: "registry".into(),
                line: 1,
                section: "BuildingTypes".into(),
                key: key.into(),
                value: value.into(),
            });
            r.groups
                .entry("BUILDINGTYPES".into())
                .or_default()
                .push(r.entries.len() - 1);
        }
        let buildings = r.registry("BuildingTypes").unwrap();
        let p = Profile(ini::sections("profile", "[Bindings]\nReach=2", 2).unwrap());
        assert_eq!(
            action(58, 196609, &buildings, &r, &p).unwrap(),
            "Regroup,B,Far,2"
        );
        assert_eq!(
            action(46, 131073, &buildings, &r, &p).unwrap(),
            "Attack,B,Near"
        );
        for (code, n) in [(46, 2), (47, 262144), (6, 0), (5, u32::MAX), (99, 0)] {
            assert!(action(code, n, &buildings, &r, &p).is_err())
        }
    }
}

#[cfg(test)]
mod coverage {
    use super::*;
    #[test]
    fn m11_all_action_families_and_comparators_have_explicit_mappings() {
        let p = Profile(
            ini::sections(
                "profile",
                include_str!("../../../../scenarios/skirmish-pack/ai/import.ini"),
                128,
            )
            .unwrap(),
        );
        let mut r = Source::default();
        for (key, value) in [("AISafeDistance", "20"), ("AIMinorSuperReadyPercent", ".7")] {
            r.groups
                .entry("GENERAL".into())
                .or_default()
                .push(r.entries.len());
            r.entries.push(Field {
                file: "rules".into(),
                section: "General".into(),
                line: 1,
                key: key.into(),
                value: value.into(),
            });
        }
        for (code, param, kind) in [
            (0, 2, "Attack"),
            (5, 2, "Guard"),
            (6, 1, "Jump"),
            (8, 2, "Unload"),
            (9, 0, "Deploy"),
            (11, 11, "Hold"),
            (14, 0, "Board"),
            (21, 0, "Scatter"),
            (43, 0, "AwaitCargo"),
            (46, 0, "Attack"),
            (47, 0, "Approach"),
            (49, 0, "Success"),
            (53, 0, "Approach"),
            (54, 0, "Regroup"),
            (55, 0, "Support"),
            (57, 2, "Support"),
            (58, 0, "Regroup"),
            (61, 0, "Enter"),
            (62, 0, "Enter"),
            (63, 0, "Enter"),
        ] {
            let step = action(code, param, &["Depot"], &r, &p).unwrap();
            assert_eq!(step.split(',').next(), Some(kind));
        }
        for (op, name) in ["LT", "LE", "EQ", "GE", "GT", "NE"].iter().enumerate() {
            let raw = format!("01000000{op:02x}{}", "0".repeat(54));
            let fields = ["", "", "", "", "0", "Unit", raw.as_str()];
            assert_eq!(
                predicate(&fields, &r, &p).unwrap(),
                format!("Hostile,Unit,{name},1")
            );
        }
        let raw = format!("0000000003{}", "0".repeat(54));
        for (code, expect) in [
            ("0", "Hostile"),
            ("1", "Own"),
            ("4", "Opponent"),
            ("5", "Charged"),
            ("6", "Charged"),
            ("7", "Neutral"),
        ] {
            let fields = ["", "", "", "", code, "Unit", raw.as_str()];
            assert!(predicate(&fields, &r, &p).unwrap().starts_with(expect));
        }
        assert!(predicate(&["", "", "", "", "0", "Unit", "00"], &r, &p).is_err());
    }
}
