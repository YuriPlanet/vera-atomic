// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::fs;
use std::path::Path;

fn ini_lines(input: &str) -> Vec<&str> {
    input
        .lines()
        .map(|line| line.split(';').next().unwrap().trim())
        .filter(|line| !line.is_empty())
        .collect()
}

#[test]
fn manual_examples_match_their_sources() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/manual");
    let mut files: Vec<_> = fs::read_dir(&root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "md"))
        .collect();
    files.sort();
    let mut contact_example = false;
    let mut failures = Vec::new();
    for path in files {
        let text = fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        let name = path.file_name().unwrap().to_str().unwrap();
        for (offset, _) in text.match_indices("```ini\n") {
            let before = text[..offset].trim_end();
            let line = text[..offset].lines().count() + 1;
            let marker = before.lines().next_back().unwrap_or_default();
            let (block, _) = text[offset + "```ini\n".len()..]
                .split_once("\n```")
                .unwrap_or_else(|| panic!("{name}:{line}: unclosed INI example"));
            if marker == "<!-- ini:rules -->" {
                if let Err(errors) = engine_schema::compile_ini(name, block) {
                    failures.push(format!("{name}:{line}: {errors:?}"));
                }
                contact_example |= ini_lines(block).contains(&"Event=OnContact");
            } else if let Some(source) = marker
                .strip_prefix("<!-- ini:source ")
                .and_then(|s| s.strip_suffix(" -->"))
            {
                let label = before.lines().rev().skip(1).find(|s| !s.trim().is_empty());
                if !label.is_some_and(|s| s.contains(&format!("]({source})"))) {
                    failures.push(format!("{name}:{line}: expected a link to {source}"));
                }
                let original = fs::read_to_string(root.join(source))
                    .unwrap_or_else(|err| panic!("{name}:{line}: {source}: {err}"));
                let excerpt = ini_lines(block);
                if excerpt.is_empty()
                    || !ini_lines(&original)
                        .windows(excerpt.len())
                        .any(|w| w == excerpt)
                {
                    failures.push(format!("{name}:{line}: excerpt differs from {source}"));
                }
            } else {
                failures.push(format!("{name}:{line}: missing INI example marker"));
            }
        }
    }
    assert!(contact_example, "missing contact rule example");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn removed_contact_fields_are_rejected() {
    for ini in [
        "[Tag:Target]\n[Locomotor:Move]\nMode=Ground\nCrushTags=Target\n",
        "[Filter:F]\n[Locomotor:Move]\nMode=Ground\nCrushFilter=F\n",
        "[Pathfinding]\nCrushableCost=1\n",
    ] {
        assert!(engine_schema::compile_ini("removed-contact.ini", ini).is_err());
    }
}
