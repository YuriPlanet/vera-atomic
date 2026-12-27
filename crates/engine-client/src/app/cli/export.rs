// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::app::session::{RuleLayerFile, compile_scenario_rules};
use engine_schema::{RuleSources, vrules};
use std::{error::Error, ffi::OsString, io, path::PathBuf};

pub(super) fn run(args: Vec<OsString>) -> Result<(), Box<dyn Error>> {
    let mut args = args.into_iter();
    let kind = args.next().ok_or("expected export preset or rules")?;
    if kind == "skirmish" {
        let dir = PathBuf::from(args.next().ok_or("missing pack directory")?);
        let output = PathBuf::from(args.next().ok_or("missing output path")?);
        let mut paths = Vec::new();
        while let Some(flag) = args.next() {
            if flag != "--presets" {
                return Err("expected --presets PATH after skirmish output".into());
            }
            paths.push(PathBuf::from(
                args.next().ok_or("--presets requires a path")?,
            ));
        }
        let presets = RuleLayerFile::read_presets(&paths)?;
        let compiled = crate::app::cncnet::pack::compile_rules(&dir, "", &presets)?;
        std::fs::write(
            output,
            vrules::export_runtime_rules(&compiled, vrules::StripMode::Bindings)?,
        )?;
        return Ok(());
    }
    if kind == "scale" {
        let profile = args.next().ok_or("missing scale profile")?;
        let output = PathBuf::from(args.next().ok_or("missing output path")?);
        if args.next().is_some() {
            return Err(
                "scale export requires binding names and does not support --strip-all".into(),
            );
        }
        let bytes = crate::app::suites::scale::export_profile_rules(
            &profile.to_string_lossy(),
            vrules::StripMode::Bindings,
        )?;
        std::fs::write(output, bytes)?;
        return Ok(());
    }
    if kind == "preset" {
        let input = PathBuf::from(args.next().ok_or("missing preset INI")?);
        let output = PathBuf::from(args.next().ok_or("missing output path")?);
        if args.next().is_some() {
            return Err("unexpected trailing argument".into());
        }
        let sources =
            RuleSources::read(&input).map_err(|errors| io::Error::other(format!("{errors:?}")))?;
        let pack = vrules::compile_preset_library(&sources.layers().collect::<Vec<_>>())
            .map_err(|errors| io::Error::other(format!("{errors:?}")))?;
        std::fs::write(output, vrules::export_preset_pack(&pack)?)?;
        return Ok(());
    }
    if kind != "rules" {
        return Err("expected export preset or rules".into());
    }
    let mut rules = None;
    let mut presets = Vec::new();
    let mut strip = false;
    let mut output = None;
    while let Some(arg) = args.next() {
        if arg == "--strip-all" {
            strip = true;
        } else if arg == "--rules" {
            if rules.is_some() {
                return Err("duplicate --rules".into());
            }
            rules = Some(PathBuf::from(args.next().ok_or("--rules requires a path")?));
        } else if arg == "--presets" {
            presets.push(PathBuf::from(
                args.next().ok_or("--presets requires a path")?,
            ));
        } else if arg.to_string_lossy().starts_with('-') {
            return Err(format!("unknown option {}", arg.to_string_lossy()).into());
        } else if output.replace(PathBuf::from(arg)).is_some() {
            return Err("unexpected trailing argument".into());
        }
    }
    let path = rules.ok_or("--rules is required")?;
    let layer = RuleLayerFile::read_with_presets(&path, &presets)?;
    let compiled = compile_scenario_rules(Some(&layer))?;
    let mode = if strip {
        vrules::StripMode::All
    } else {
        vrules::StripMode::Bindings
    };
    std::fs::write(
        output.ok_or("missing output path")?,
        vrules::export_runtime_rules(&compiled, mode)?,
    )?;
    Ok(())
}
