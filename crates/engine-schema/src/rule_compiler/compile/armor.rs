// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub(super) fn check_armor_depth(
    tables: &TypedTables,
    ordered: &[&Section],
    errors: &mut Vec<Diagnostic>,
) {
    const MAX_DEPTH: u16 = 256;
    let sections = ordered.iter().filter(|section| section.kind == "Armor");
    let mut depths = vec![None; tables.armors.len()];
    let mut path = Vec::new();
    for (start, section) in sections.enumerate() {
        let mut cursor = Some(start);
        let mut depth = 0;
        while let Some(index) = cursor {
            if let Some(known) = depths[index] {
                depth = known;
                break;
            }
            path.push(index);
            cursor = tables.armors[index].parent.map(|parent| parent.0 as usize);
        }
        while let Some(index) = path.pop() {
            depth = (depth + 1).min(MAX_DEPTH + 1);
            depths[index] = Some(depth);
        }
        if depths[start].unwrap() > MAX_DEPTH {
            errors.push(error(
                &section.location.source,
                &section.location.section,
                section.location.line,
                "armor inheritance exceeds 256 definitions",
            ));
        }
    }
}
