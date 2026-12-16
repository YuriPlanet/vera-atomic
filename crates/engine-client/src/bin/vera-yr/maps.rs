// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Offline-only legacy input adapter. stdout in pipe mode is a binary stream.
mod audit;
use super::Result;
use engine_assets::{
    ArchiveSource, AssetError, DirectorySource, SharedBytes, mix_archive::MixArchive,
};
use engine_client::app::{
    cncnet,
    map_package::{self, Mapping, Receipt, Scene, digest, publish},
    retail,
};
use engine_map::retail::project_for_conversion;
use serde_json::json;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    ffi::OsString,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const MAX_MAP: u64 = 16 * 1024 * 1024;

struct Reads<'a> {
    source: &'a retail::RetailSources,
    used: RefCell<BTreeMap<String, Option<String>>>,
}
impl ArchiveSource for Reads<'_> {
    fn read(&self, name: &str, max: usize) -> std::result::Result<Option<SharedBytes>, AssetError> {
        let bytes = self.source.read(name, max)?;
        self.used
            .borrow_mut()
            .entry(name.to_owned())
            .or_insert_with(|| bytes.as_ref().map(|b| digest(b)));
        Ok(bytes)
    }
}
struct Converter {
    assets: retail::RetailSources,
    mapping: Mapping,
    registry: audit::Registry,
    launch: Option<map_package::LaunchCheck>,
    visuals: Option<String>,
    profiles: RefCell<BTreeMap<String, super::VisualConfig>>,
}
impl Converter {
    fn convert(
        &self,
        name: &str,
        bytes: &[u8],
        out: Option<&Path>,
        inventory: bool,
    ) -> Result<serde_json::Value> {
        if bytes.len() as u64 > MAX_MAP {
            return Err("legacy map exceeds 16 MiB".into());
        }
        let parts = cncnet::map::extract(bytes)?;
        let reads = Reads {
            source: &self.assets,
            used: Default::default(),
        };
        let mut receipt = Receipt {
            source: digest(bytes),
            mapping: self.mapping.fingerprint.clone(),
            ..Default::default()
        };
        let mut replaced = Vec::new();
        let mut original = None;
        let loaded = project_for_conversion(
            name,
            bytes,
            &retail::ScenarioSources(&reads),
            &self.mapping.projection,
            !receipt.mapping.is_empty(),
            |map, theater, control| {
                original = Some(audit::Records::take(map));
                replaced = audit::normalize_tiles(map, theater, control, &reads)?;
                Ok(())
            },
        )?;
        if !replaced.is_empty() {
            receipt.warnings.insert(
                "unregistered or retired tiles resolved to ClearTile".into(),
                replaced.len(),
            );
        }
        let mut report = audit::report(
            bytes,
            original.unwrap(),
            &loaded,
            &self.mapping,
            &self.registry,
            &mut receipt,
            out.is_some(),
        )?;
        if out.is_some() {
            report.records.extend(replaced);
            if let Some(launch) = &self.launch
                && parts.typed_layer.trim().is_empty()
            {
                let rules = launch.base_rules();
                let mut profiles = self.profiles.borrow_mut();
                if let Some(text) = &self.visuals
                    && let std::collections::btree_map::Entry::Vacant(entry) =
                        profiles.entry(loaded.header.theater.clone())
                {
                    entry.insert(super::VisualConfig::compile_for_theater(
                        "visuals.ini",
                        text,
                        &rules.rules,
                        &rules.symbols,
                        Some(&loaded.header.theater),
                    )?);
                }
                report.bind(rules, profiles.get(&loaded.header.theater));
            }
        }
        let summary = json!({
            "name":name,"sha256":receipt.source,"theater":loaded.header.theater,
            "map":format!("{:016x}",loaded.map.fingerprint()),
            "stats":report.stats,"warnings":receipt.warnings
        });
        if let Some(root) = out {
            let path = root.join(format!("{name}.report.json"));
            publish(
                &path,
                &serde_json::to_vec(&json!({"summary":summary,"records":report.records}))?,
            )?;
        }
        retail::validate_materials(&loaded, &reads)?;
        receipt.dependencies = reads.used.into_inner();
        let packaged = Scene {
            loaded,
            parts,
            receipt,
        }
        .encode()?;
        // Check the published representation, including VAMAP and the spawn table.
        let decoded = Scene::decode(&packaged)?;
        if let Some(launch) = &self.launch {
            launch.check(decoded)?;
        }
        if !inventory {
            if let Some(root) = out {
                publish(&root.join(format!("{name}.vascene")), &packaged)?;
            } else {
                io::stdout().lock().write_all(&packaged)?;
            }
        }
        Ok(summary)
    }
}

pub(super) fn run(mut args: impl Iterator<Item = OsString>) -> Result<()> {
    let (mut assets, mut pack, mut input, mut out) = (None, None, None, None);
    let mut official = false;
    while let Some(key) = args.next() {
        let dst = match key.to_str() {
            Some("--assets") => &mut assets,
            Some("--pack") => &mut pack,
            Some("--input") => &mut input,
            Some("--output") => &mut out,
            Some("--official") if !official => {
                official = true;
                continue;
            }
            _ => return Err(super::HELP.into()),
        };
        if dst
            .replace(PathBuf::from(args.next().ok_or(super::HELP)?))
            .is_some()
        {
            return Err("duplicate map option".into());
        }
    }
    let root = assets.ok_or("--assets required")?;
    let pipe = input.as_deref() == Some(Path::new("-"));
    if official == input.is_some() || pipe == out.is_some() {
        return Err(super::HELP.into());
    }
    let assets = retail::open_visual_sources(&root)?;
    let registry = audit::Registry::load(&assets)?;
    let converter = Converter {
        assets,
        mapping: map_package::mapping(pack.as_deref())?,
        profiles: Default::default(),
        visuals: pack
            .as_ref()
            .map(|d| d.join("visuals.ini"))
            .filter(|p| !pipe && p.is_file())
            .map(super::VisualConfig::read)
            .transpose()?,
        registry,
        launch: if pipe {
            None
        } else {
            pack.as_deref()
                .map(map_package::LaunchCheck::open)
                .transpose()?
        },
    };
    if pipe {
        let mut bytes = Vec::new();
        io::stdin().take(MAX_MAP + 1).read_to_end(&mut bytes)?;
        converter.convert("captured", &bytes, None, false)?;
        return Ok(());
    }
    let dest = out.unwrap();
    let mut entries = Vec::new();
    let mut failures = 0;
    let mut process =
        |name: &str, data: &[u8]| match converter.convert(name, data, Some(&dest), official) {
            Ok(info) => entries.push(info),
            Err(e) => {
                failures += 1;
                eprintln!("{name}: {e}");
                entries.push(json!({"name":name,"sha256":digest(data),"error":e.to_string()}));
            }
        };
    if official {
        let directory = DirectorySource::open(&root)?;
        let names = audit::map_names(&converter.assets.cameo_source()?)?;
        for mix in ["multi.mix", "multimd.mix"] {
            let archive = MixArchive::from_shared(
                directory
                    .read(mix, 1024 * 1024 * 1024)?
                    .ok_or_else(|| format!("missing {mix}"))?,
            )?;
            for entry in archive.entries() {
                let name = names
                    .get(&entry.id)
                    .cloned()
                    .unwrap_or_else(|| format!("{:08X}", entry.id));
                let bytes = archive.get_by_id(entry.id).ok_or("broken MIX entry")?;
                process(&format!("{mix}-{name}"), bytes);
            }
        }
        let registry = converter
            .registry
            .catalog(&converter.assets, &converter.mapping, false)?;
        let overlays = converter
            .registry
            .catalog(&converter.assets, &converter.mapping, true)?;
        publish(
            &dest.join("overlay.json"),
            &serde_json::to_vec_pretty(&overlays)?,
        )?;
        publish(
            &dest.join("terrain.json"),
            &serde_json::to_vec_pretty(&registry)?,
        )?;
    } else {
        let path = input.unwrap();
        let mut files = if path.is_dir() {
            fs::read_dir(path)?
                .map(|f| f.map(|v| v.path()))
                .collect::<io::Result<Vec<_>>>()?
                .into_iter()
                .filter(|f| {
                    f.is_file()
                        && f.extension().and_then(|s| s.to_str()).is_some_and(|s| {
                            matches!(s.to_ascii_lowercase().as_str(), "map" | "yrm" | "mpr")
                        })
                })
                .collect()
        } else {
            vec![path]
        };
        files.sort();
        for file in files {
            let mut bytes = Vec::new();
            fs::File::open(&file)?
                .take(MAX_MAP + 1)
                .read_to_end(&mut bytes)?;
            process(
                file.file_name()
                    .and_then(|s| s.to_str())
                    .ok_or("invalid map filename")?,
                &bytes,
            );
        }
    }
    if entries.is_empty() {
        return Err("no maps found".into());
    }
    publish(
        &dest.join("index.json"),
        &serde_json::to_vec_pretty(&entries)?,
    )?;
    println!("maps={} failures={failures}", entries.len());
    if failures != 0 {
        return Err("some maps failed validation; see index.json".into());
    }
    Ok(())
}
