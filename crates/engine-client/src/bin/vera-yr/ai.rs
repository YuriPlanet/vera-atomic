// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! The sole boundary for AI source tables. Publish only after native compilation.
mod opening;
mod roster;
mod scripts;
mod teams;
use super::{Result, Stage, cncnet};
use crate::ini::{Field, Report, differences};
use engine_client::{ini, session::ai::AiPlan};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};

#[derive(Default)]
struct Source {
    entries: Vec<Field>,
    groups: BTreeMap<String, Vec<usize>>,
}
impl Source {
    fn read(dir: &Path, file: &str, report: &mut Report) -> Result<Self> {
        let entries = differences(dir, file, report)?;
        if entries.is_empty() {
            return Err(format!("empty or missing {file}").into());
        }
        let mut source = Self {
            entries,
            ..Default::default()
        };
        for (i, f) in source.entries.iter().enumerate() {
            source
                .groups
                .entry(f.section.to_ascii_uppercase())
                .or_default()
                .push(i);
        }
        Ok(source)
    }
    fn group(&self, name: &str) -> impl Iterator<Item = &Field> {
        self.groups
            .get(&name.to_ascii_uppercase())
            .into_iter()
            .flatten()
            .map(|&i| &self.entries[i])
    }
    fn get(&self, name: &str, key: &str) -> Option<&str> {
        self.group(name)
            .find(|f| f.key.eq_ignore_ascii_case(key))
            .map(|f| f.value.as_str())
    }
    fn field(&self, name: &str, key: &str) -> Result<&Field> {
        self.group(name)
            .find(|f| f.key.eq_ignore_ascii_case(key))
            .ok_or_else(|| format!("missing [{name}] {key}").into())
    }
    fn required(&self, name: &str, key: &str) -> Result<&str> {
        Ok(&self.field(name, key)?.value)
    }
    fn registry(&self, name: &str) -> Result<Vec<&str>> {
        let mut found = BTreeSet::new();
        let list: Vec<_> = self
            .group(name)
            .filter(|f| found.insert(f.value.to_ascii_uppercase()))
            .map(|f| f.value.as_str())
            .collect();
        if list.is_empty() {
            return Err(format!("missing registry [{name}]").into());
        }
        Ok(list)
    }
}

struct Profile(Vec<ini::Section>);
impl Profile {
    fn value(&self, section: &str, key: &str) -> Result<&str> {
        self.0
            .iter()
            .find(|s| s.name == section)
            .and_then(|s| s.fields.get(key))
            .map(|(_, v)| v.as_str())
            .ok_or_else(|| format!("missing [{section}] {key} in AI profile").into())
    }
    fn bind(&self, key: &str) -> Result<&str> {
        self.value("Bindings", key)
    }
}

fn integer(field: &str) -> Result<u32> {
    let (whole, fraction) = field.split_once('.').unwrap_or((field, ""));
    if !fraction.bytes().all(|v| v == b'0') {
        return Err(format!("non-integral AI weight {field}").into());
    }
    Ok(whole.parse()?)
}
fn percent(value: &str) -> Result<u32> {
    let (whole, part) = value.split_once('.').unwrap_or((value, ""));
    if part.len() > 4 || !part.bytes().all(|b| b.is_ascii_digit()) {
        return Err("invalid fraction".into());
    }
    let value = format!("{whole}{part:0<4}").parse::<u32>()?;
    if value > 10000 {
        return Err("ratio must be in 0..1".into());
    }
    Ok(value)
}
fn predicate(fields: &[&str], r: &Source, p: &Profile) -> Result<String> {
    let raw = fields[6];
    if raw.len() != 64
        || !raw.bytes().all(|b| b.is_ascii_hexdigit())
        || !raw[16..].bytes().all(|v| v == b'0')
    {
        return Err("unsupported AI comparator payload".into());
    }
    let required = u32::from_str_radix(&raw[..8], 16)?.swap_bytes();
    let op = u32::from_str_radix(&raw[8..16], 16)?.swap_bytes();
    let comparison = ["LT", "LE", "EQ", "GE", "GT", "NE"]
        .get(op as usize)
        .ok_or("invalid comparison")?;
    Ok(match fields[4] {
        "0" | "1" | "7" => {
            let scope = match fields[4] {
                "0" => "Hostile",
                "1" => "Own",
                _ => "Neutral",
            };
            format!("{scope},{},{comparison},{required}", fields[5])
        }
        "4" if *comparison == "GE" && required == 0 => "Opponent".into(),
        "5" | "6" => {
            let ability = p.bind(if fields[4] == "5" {
                "Curtain"
            } else {
                "Transit"
            })?;
            let percentage = percent(r.required("General", "AIMinorSuperReadyPercent")?)?;
            format!("Charged,{ability},{percentage}")
        }
        other => return Err(format!("unsupported or unobservable AI condition {other}").into()),
    })
}

fn convert(
    a: &Source,
    r: &Source,
    p: &Profile,
    report: &mut Report,
    symbols: &engine_schema::Symbols,
) -> Result<String> {
    let mut out = String::from(
        "; Generated native AI configuration. Edit this file or regenerate from source.\n",
    );
    let buildings = r.registry("BuildingTypes")?;
    scripts::targets(&mut out, r, symbols)?;
    let groups = teams::member_groups(&mut out, r, p, symbols)?;
    for &table in &["TaskForces", "ScriptTypes", "TeamTypes"] {
        let mut names = BTreeSet::new();
        for entry in a.group(table) {
            let name = entry.value.as_str();
            if !names.insert(name.to_ascii_uppercase()) {
                return Err(format!("duplicate registration {}", entry.at()).into());
            }
            let value = |key: &str| a.required(name, key);
            let kind = match table {
                "TaskForces" => "Force",
                "ScriptTypes" => "Script",
                _ => "Squad",
            };
            writeln!(out, "\n; {}\n[{kind}:{name}]", value("Name")?)?;
            report.record(entry, "mapped", format!("{kind}:{name}"));
            if table == "TeamTypes" {
                teams::compile(&mut out, a, name, p, report)?;
            } else {
                if table == "TaskForces"
                    && let Ok(group) = a.field(name, "Group")
                {
                    if group.value != "-1" && group.value != "-2" {
                        return Err(format!("{} non-default recruitment group", group.at()).into());
                    }
                    report.record(group, "checked", "no restrictive group assignment");
                }
                let mut lines: Vec<_> = a
                    .group(name)
                    .filter_map(|f| f.key.parse::<usize>().ok().map(|i| (i, f)))
                    .collect();
                lines.sort_by_key(|&(i, _)| i);
                let mut members = Vec::new();
                for (i, (source_index, f)) in lines.iter().enumerate() {
                    let (left, right) = f.value.split_once(',').ok_or_else(|| f.at())?;
                    if table == "TaskForces" {
                        let unit = right.trim();
                        if !["InfantryTypes", "VehicleTypes", "AircraftTypes"]
                            .iter()
                            .any(|s| r.group(s).any(|f| f.value == unit))
                        {
                            return Err(format!("{} unregistered member", f.at()).into());
                        }
                        let member = format!("Count({unit},{})", left.trim().parse::<u16>()?);
                        report.record(f, "member", &member);
                        members.push(member);
                    } else {
                        let step = scripts::action(
                            left.trim().parse()?,
                            right.trim().parse()?,
                            &buildings,
                            r,
                            p,
                        )
                        .map_err(|err| format!("{} {err}", f.at()))?;
                        report.record(f, "step", format!("{source_index} -> {i}={step}"));
                        writeln!(out, "{i}={step}")?;
                    }
                }
                if table == "TaskForces" {
                    writeln!(out, "Members={}", members.join(","))?
                }
            }
        }
        if names.is_empty() {
            return Err(format!("missing [{table}]").into());
        }
    }
    for f in a.group("AITriggerTypes") {
        let v: Vec<_> = f.value.split(',').map(str::trim).collect();
        if v.len() != 18 || v[10..12] != ["1", "0"] || v[13] != "0" {
            return Err(format!("unsupported trigger {}", f.at()).into());
        }
        let weight = integer(v[7])?;
        let require = predicate(&v, r, p).map_err(|e| format!("{} {e}", f.at()))?;
        writeln!(out, "\n; {}\n[Tactic:{}]\nPrimary={}", v[0], f.key, v[1])?;
        if v[14] != "<none>" {
            writeln!(out, "Secondary={}", v[14])?
        }
        if v[2] != "<all>" {
            writeln!(out, "Country={}", v[2])?
        }
        if v[12] != "0" {
            writeln!(out, "Faction={}", v[12])?
        }
        let mut mask = 0;
        for (i, flag) in v[15..].iter().enumerate() {
            match *flag {
                "1" => mask |= 1 << i,
                "0" => {}
                _ => return Err(f.at().into()),
            }
        }
        writeln!(
            out,
            "Tech={}\nDifficulties={mask}\nPriority={}\nWeight={weight}\nMinimum={}\nMaximum={}\nRequire={require}",
            v[3],
            u8::from(weight == 5000),
            integer(v[8])?,
            integer(v[9])?
        )?;
        report.record(f, "candidate", format!("{} {require}", f.key))
    }
    opening::write(&mut out, r, p, report, groups)?;
    Ok(out)
}

pub(super) fn run(mut args: impl Iterator<Item = String>) -> Result<()> {
    let mut opts = BTreeMap::new();
    while let Some(key) = args.next() {
        if !matches!(
            key.as_str(),
            "--input" | "--output" | "--base" | "--profile"
        ) || opts.contains_key(&key)
        {
            return Err(super::HELP.into());
        }
        opts.insert(key, PathBuf::from(args.next().ok_or(super::HELP)?));
    }
    let get = |key: &str| opts.get(key).ok_or(super::HELP);
    let (input, output, base) = (get("--input")?, get("--output")?, get("--base")?);
    let profile = opts
        .get("--profile")
        .cloned()
        .unwrap_or_else(|| base.join("ai/import.ini"));
    let stage = Stage::create(Some(output), &[input, base, &profile])?;
    let mut report = Report::default();
    let a = Source::read(input, "aimd.ini", &mut report)?;
    let mut r = Source::read(input, "rulesmd.ini", &mut report)?;
    for f in crate::ini::scoped_differences(input, "extenginerules.ini", &mut report, |s| {
        s.eq_ignore_ascii_case("General") || s.eq_ignore_ascii_case("IQ")
    })? {
        let used = matches!(
            (
                f.section.to_ascii_lowercase().as_str(),
                f.key.to_ascii_lowercase().as_str()
            ),
            ("general", "togglepowerallowed" | "togglepowerdelay") | ("iq", "togglepower")
        );
        if used {
            if let Ok(old) = r.field(&f.section, &f.key) {
                report.record(old, "overridden", f.at())
            }
            report.record(&f, "extension", "power management");
            r.groups
                .entry(f.section.to_ascii_uppercase())
                .or_default()
                .insert(0, r.entries.len());
            r.entries.push(f);
        }
    }
    let p = Profile(ini::sections(
        "AI profile",
        &ini::read(&profile, 256 * 1024)?,
        128,
    )?);
    let compiled = cncnet::read_pack_rules(base)?;
    let out = convert(&a, &r, &p, &mut report, &compiled.symbols)?;
    AiPlan::compile(
        "ai.ini",
        &out,
        &compiled.rules,
        &compiled.symbols,
        engine_sim::MAX_PLAYERS as usize,
    )?;
    if p.0.iter().any(|s| s.name == "Roster") {
        let roster = roster::compile(&r, &p, &compiled, &out)?;
        fs::write(stage.0.join("roster.ini"), roster)?;
    }
    fs::write(stage.0.join("ai.ini"), out)?;
    report.save(&stage.0)?;
    stage.publish(output)?;
    println!("AI compiled and published to {}", output.display());
    Ok(())
}
