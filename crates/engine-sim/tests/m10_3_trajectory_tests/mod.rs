// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-3 A1 baseline trajectory capture.
//!
//! Every scenario runs twice from identical inputs. Each frame records the
//! command stream, state hash, every live entity's handle/generation, owner,
//! pose, surface, velocity/speed, facing, control source, occupancy and
//! reservation, ability/queue progress, plus presentation events (weapon
//! fired, projectile launched/arrived, damage and destruction timings).
//! The two runs must match line for line; a mismatch reports the first
//! differing frame and field.

mod fixtures;
mod harness;
mod scenarios;

use engine_schema::Compilation;
use fixtures::pack;
use scenarios::*;
use std::fs;
use std::path::PathBuf;

fn first_difference(a: &[String], b: &[String]) -> Option<String> {
    for (line, (left, right)) in a.iter().zip(b.iter()).enumerate() {
        if left != right {
            let left_fields: Vec<&str> = left.split(' ').collect();
            let right_fields: Vec<&str> = right.split(' ').collect();
            let field = left_fields
                .iter()
                .zip(right_fields.iter())
                .position(|(x, y)| x != y)
                .unwrap_or(left_fields.len().min(right_fields.len()));
            let name = left_fields
                .get(field)
                .and_then(|f| f.split('=').next())
                .unwrap_or("<length>");
            return Some(format!(
                "line {} field `{name}`:\n  run1: {}\n  run2: {}",
                line + 1,
                left,
                right
            ));
        }
    }
    if a.len() != b.len() {
        return Some(format!("length differs: {} vs {}", a.len(), b.len()));
    }
    None
}

fn capture(name: &str, scenario: fn(&Compilation) -> Vec<String>) -> &'static str {
    capture_with(pack(), name, scenario)
}

fn capture_with(
    compiled: &Compilation,
    name: &str,
    scenario: fn(&Compilation) -> Vec<String>,
) -> &'static str {
    let first = scenario(compiled);
    let second = scenario(compiled);
    assert!(first.len() > 10, "{name}: trajectory is unexpectedly short");
    if let Some(difference) = first_difference(&first, &second) {
        panic!("{name}: repeated command stream diverged at {difference}");
    }
    if let Some(dir) = std::env::var_os("M10_3_TRAJECTORY_DIR") {
        let dir = PathBuf::from(dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(format!("{name}.jsonl")), first.join("\n") + "\n").unwrap();
        fs::write(dir.join(format!("{name}.repeat.txt")), "equal\n").unwrap();
    }
    "equal"
}

#[test]
fn a1_first_difference_locates_frame_and_field() {
    let a = [
        "seq=ent f=1 pos=1 face=0".to_string(),
        "seq=ent f=2 pos=2 face=4".to_string(),
    ];
    let b = [
        "seq=ent f=1 pos=1 face=0".to_string(),
        "seq=ent f=2 pos=9 face=4".to_string(),
    ];
    let difference = first_difference(&a, &b).expect("mutation must be detected");
    assert!(
        difference.contains("line 2") && difference.contains("field `pos`"),
        "{difference}"
    );
    assert!(first_difference(&a, &a).is_none());
    let short = [a[0].clone()];
    assert!(
        first_difference(&a, &short)
            .expect("length mismatch must be detected")
            .contains("length differs")
    );
}

#[test]
fn a1_trajectory_htnk_straight() {
    assert_eq!(capture("htnk_straight", htnk_straight), "equal");
}

#[test]
fn a1_trajectory_htnk_turn() {
    assert_eq!(capture("htnk_turn", htnk_turn), "equal");
}

#[test]
fn a1_trajectory_htnk_cannon_arc() {
    assert_eq!(capture("htnk_cannon_arc", htnk_cannon_arc), "equal");
}

#[test]
fn a1_trajectory_cmin_teleport() {
    assert_eq!(capture("cmin_teleport", cmin_teleport), "equal");
}

#[test]
fn a1_trajectory_fixedwing_entry() {
    assert_eq!(capture("fixedwing_entry", fixedwing_entry), "equal");
}

#[test]
fn a1_trajectory_flak_air_direct() {
    assert_eq!(capture("flak_air_direct", flak_air_direct), "equal");
}

#[test]
fn a1_trajectory_ifv_tracking() {
    assert_eq!(capture("ifv_tracking", ifv_tracking), "equal");
}

#[test]
fn a1_trajectory_fixed_time_arc() {
    let compiled = fixtures::compile_pack(Some(engine_schema::IniLayer {
        name: "projectiles.ini",
        text: include_str!(
            "../../../engine-client/scenarios/skirmish-pack/testing/projectiles.ini"
        ),
    }));
    assert_eq!(
        capture_with(&compiled, "fixed_time_arc", htnk_cannon_arc),
        "equal"
    );
}

#[test]
fn a1_trajectory_v3_launch() {
    assert_eq!(capture("v3_launch", |c| launcher(c, "V3", 3)), "equal");
}

#[test]
fn a1_trajectory_dred_launch() {
    assert_eq!(capture("dred_launch", |c| launcher(c, "DRED", 22)), "equal");
}

#[test]
fn a1_trajectory_slot_reuse() {
    assert_eq!(capture("slot_reuse", slot_reuse), "equal");
}
