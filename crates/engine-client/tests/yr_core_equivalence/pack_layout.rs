// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::collections::BTreeSet;

#[test]
fn every_pack_module_has_one_entry_and_no_orphaned_copies() {
    fn collect(root: &Path, files: &mut BTreeSet<PathBuf>) {
        for child in fs::read_dir(root).unwrap() {
            let file = child.unwrap().path();
            if file.is_dir() {
                collect(&file, files);
            } else if file.extension().is_some_and(|ext| ext == "ini") {
                files.insert(file);
            }
        }
    }
    let root = pack();
    let mut remaining = BTreeSet::new();
    for dir in ["rules", "yr-core", "audio", "visuals", "ui", "sidebar"] {
        collect(&root.join(dir), &mut remaining);
    }
    for entry in [
        "rules.ini",
        "visuals.ini",
        "sidebar.ini",
        "audio.ini",
        "ui-layout.ini",
    ] {
        let sources = RuleSources::read(&root.join(entry)).unwrap();
        for layer in sources.layers().skip(1) {
            assert!(
                remaining.remove(&root.join(layer.name)),
                "{entry}: unexpected module {}",
                layer.name
            );
        }
    }
    // Opt-in modules have a distinct entry in the staged pack only.
    for name in ["storage", "drivers", "ifv", "fence"] {
        let mut found = false;
        for kind in ["rules", "visuals", "audio", "sidebar"] {
            let path = root.join(format!("{kind}/profiles/{name}.ini"));
            if path.exists() {
                assert!(
                    remaining.remove(&path),
                    "profile leaked into default: {path:?}"
                );
                found = true;
            }
        }
        if found {
            assert!(root.join(format!("rules/profiles/{name}.ini")).is_file());
        }
    }
    assert!(
        remaining.is_empty(),
        "unreachable INI modules: {remaining:?}"
    );
}

#[test]
fn roster_matches_compiled_producers_and_sidebar_actions() {
    use engine_client::ini::{read_bundle, sections};
    let [compiled, ..] = inputs();
    let sidebar = read_bundle(&pack().join("sidebar.ini"), 1024 * 1024).unwrap();
    let cards = sections("sidebar.ini", &sidebar, 512).unwrap();
    let mut products = BTreeSet::new();
    let mut locked = BTreeSet::new();
    for card in &cards {
        let get = |name: &str| card.fields.get(name).map(|(_, value)| value.as_str());
        match get("Action") {
            Some("Unavailable") => {
                assert!(get("Ability").is_none());
                assert!(get("Note").is_some_and(|s| !s.is_empty()), "{}", card.name);
                assert!(locked.insert(get("RuleButton").unwrap().strip_prefix("Locked").unwrap()));
            }
            Some("RequestAbility") => {
                let id = compiled.symbols.ability(get("Ability").unwrap()).unwrap();
                let Some(product) = compiled.rules.abilities[id.0 as usize].produce_entity else {
                    continue;
                };
                assert!(
                    compiled
                        .rules
                        .entities
                        .iter()
                        .any(|e| e.abilities.contains(&id)),
                    "{} has no producer",
                    card.name
                );
                products.insert(product.0);
            }
            _ => {}
        }
    }
    let roster = include_str!("../../../../docs/reference/unit-registry.csv");
    let access = include_str!("../../../../docs/reference/production-access.csv");
    // Check each entry. The aggregate can still be correct when a playable
    // product is left under the locked heading.
    let guide = include_str!("../../../../docs/reference/skirmish-roster.md");
    let (_, guide_rows) = guide.split_once(r#"id="playable-roster""#).unwrap();
    let (playable, rest) = guide_rows.split_once(r#"id="locked-roster""#).unwrap();
    let (locked_rows, _) = rest.split_once(r#"id="neutral-and-forms""#).unwrap();
    let mut documented = std::collections::BTreeMap::new();
    for (section, preview) in [(playable, false), (locked_rows, true)] {
        for row in section.lines().filter(|row| row.starts_with("| `")) {
            let name = row.split('`').nth(1).unwrap();
            assert!(
                documented.insert(name, (row, preview)).is_none(),
                "duplicate {name}"
            );
        }
    }
    let mut totals = [0usize; 3];
    let mut registered = BTreeSet::new();
    for row in roster.lines().skip(1) {
        let mut fields = row.split(',');
        let kind = fields.next().unwrap();
        let name = fields.next().unwrap();
        let template = fields.next().unwrap();
        let key = format!("{kind},{name},");
        assert!(registered.insert(key.clone()));
        let status = access
            .lines()
            .find_map(|s| s.strip_prefix(&key))
            .unwrap_or_else(|| panic!("missing {name}"));
        let (state, declaration) = (
            status.split(',').next().unwrap(),
            status.rsplit(',').next().unwrap(),
        );
        let (row, preview) = documented
            .remove(name)
            .unwrap_or_else(|| panic!("undocumented {name}"));
        assert_eq!(preview, state == "待开放", "wrong section for {name}");
        assert!(
            preview || row.contains(&format!("**{state}**")),
            "{name}: expected {state}"
        );
        match state {
            "待开放" => {
                assert!(locked.remove(name), "{name}: missing preview");
                assert_eq!(declaration, "preview only");
                totals[2] += 1;
            }
            "基础可用" | "前置可用" => {
                let id = compiled
                    .symbols
                    .template(template)
                    .unwrap_or_else(|| panic!("unknown {template}"));
                assert!(
                    products.remove(&id.0),
                    "{template}: missing production button"
                );
                assert_eq!(declaration, "production declared");
                totals[usize::from(state == "前置可用")] += 1;
            }
            _ => panic!("invalid access state {state}"),
        }
    }
    assert!(documented.is_empty(), "unknown entries: {documented:?}");
    assert_eq!(registered.len(), access.lines().skip(1).count());
    assert!(
        products.is_empty() && locked.is_empty(),
        "{products:?} {locked:?}"
    );
    let summary = format!(
        "| **{}** | **{}** | **{}** | **{}** |",
        totals[0],
        totals[1],
        totals[2],
        registered.len()
    );
    assert!(
        guide
            .lines()
            .any(|l| l.starts_with("| **全表总计**") && l.ends_with(&summary)),
        "{summary}"
    );
}
