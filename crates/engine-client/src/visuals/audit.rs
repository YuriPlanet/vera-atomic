// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Opt-in, test-only records for the installed-pack action audit.
//! Declared slots, submitted sprite samples and event observations are separate.
mod inventory;
mod recorder;
pub(crate) use recorder::Recorder;

use super::{FrameLayout, VisualDef, VisualPose, config::infantry::ACTION_NAMES};
use engine_schema::{RuleKind, Symbols};
use std::path::PathBuf;

fn directory() -> Option<PathBuf> {
    let value = std::env::var_os("VERA_ANIMATION_AUDIT_DIR").filter(|v| !v.is_empty())?;
    let dir = PathBuf::from(value);
    assert!(
        dir.is_absolute(),
        "VERA_ANIMATION_AUDIT_DIR needs an absolute path"
    );
    std::fs::create_dir_all(&dir).expect("create animation audit folder");
    Some(dir)
}

fn symbol(symbols: &Symbols, kind: RuleKind, id: u32) -> &str {
    &symbols
        .iter()
        .find(|s| s.kind == kind && s.id == id)
        .unwrap_or_else(|| panic!("missing {kind:?} symbol {id}"))
        .name
}

fn pose_name(pose: VisualPose, symbols: &Symbols) -> String {
    match pose {
        VisualPose::Action { action, .. } => ACTION_NAMES[action as usize].into(),
        VisualPose::Frame { .. } => "Frame".into(),
        VisualPose::Idle { .. } => "Idle".into(),
        VisualPose::Moving { .. } => "Moving".into(),
        VisualPose::Firing { .. } => "Firing".into(),
        VisualPose::Connectivity { .. } => "Connectivity".into(),
        VisualPose::Death { .. } | VisualPose::DeathByWarhead { warhead: None, .. } => {
            "Death".into()
        }
        VisualPose::DeathByWarhead {
            warhead: Some(id), ..
        } => format!("Death.{}", symbol(symbols, RuleKind::Warhead, id)),
    }
}

fn strips(def: &VisualDef, symbols: &Symbols) -> Vec<(String, FrameLayout)> {
    let mut list = vec![];
    for (name, layout) in [
        ("Idle", Some(def.idle)),
        ("Moving", def.moving),
        ("Firing", def.fire),
        ("Death", def.inf_death),
    ] {
        if let Some(layout) = layout {
            list.push((name.into(), layout));
        }
    }
    if let Some(seq) = &def.infantry {
        for (&name, layout) in ACTION_NAMES.iter().zip(seq.actions) {
            if let Some(layout) = layout {
                list.push((name.into(), layout));
            }
        }
    }
    for (&id, &layout) in &def.inf_death_warheads {
        list.push((
            format!("Death.{}", symbol(symbols, RuleKind::Warhead, id)),
            layout,
        ));
    }
    if let Some(connection) = &def.connectivity {
        list.push(("Connectivity".into(), connection.layout()));
    }
    list
}

use super::{AnimationTrigger, VisualConfig};

fn subject_name(symbols: &Symbols, trigger: AnimationTrigger, id: u32) -> &str {
    let kind = match trigger {
        AnimationTrigger::WeaponFired => RuleKind::Ability,
        AnimationTrigger::TagEntered => RuleKind::Tag,
        _ => RuleKind::Entity,
    };
    symbol(symbols, kind, id)
}

// A binding is never credited because an unrelated subject uses the same clip.
fn binding_key(config: &VisualConfig, symbols: &Symbols, index: usize, subject: u32) -> String {
    let defs = &config.animations;
    let binding = &defs.bindings[index];
    if let Some(id) = binding.status
        && defs
            .attached_status
            .get(&id)
            .is_some_and(|ids| ids.contains(&index))
    {
        return format!("*.{}", symbol(symbols, RuleKind::Status, id.0));
    }
    if let Some(id) = binding.warhead
        && defs
            .by_damage_warhead
            .get(&id)
            .is_some_and(|ids| ids.contains(&index))
    {
        return format!("*.{}", symbol(symbols, RuleKind::Warhead, id));
    }
    subject_name(symbols, binding.trigger, subject).into()
}
