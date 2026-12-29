// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#![forbid(unsafe_code)]
mod ai;
mod ini;
mod maps;
mod media;
mod publish;
mod rules;
mod templates;

use engine_client::{
    app::{cncnet, retail},
    presentation::audio::AudioConfig,
    sidebar::SidebarConfig,
    ui_canvas::CanvasConfig,
    visuals::{VisualAssets, VisualConfig},
};
use engine_schema::vrules::{StripMode, export_runtime_rules};
use ini::{Doc, Report, differences};
use publish::{Stage, copy_assets};
use std::{
    env, fs,
    path::{Path, PathBuf},
};
use templates::Index;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const HELP:&str="vera-yr ai --input DIR --base PACK --output DIR [--profile FILE]\nvera-yr map (--input FILE|DIR|- | --official) --assets DIR [--pack DIR] [--output DIR]\nvera-yr build --input DIR --output DIR [--base DIR] [--format ini|vrules] [--strict] [--assets DIR]
vera-yr check --input DIR [--base DIR] [--format ini|vrules] [--strict] [--assets DIR]";
struct Options {
    input: PathBuf,
    output: Option<PathBuf>,
    base: PathBuf,
    assets: Option<PathBuf>,
    binary: bool,
    strict: bool,
}
fn run() -> Result<()> {
    let mut args = env::args().skip(1);
    let check = match args.next().as_deref() {
        Some("--help" | "-h") => {
            println!("{HELP}");
            return Ok(());
        }
        Some("--version" | "-V") => {
            println!(
                "vera-yr {} · Copyright (c) 2026 VERA Atomic Contributors · GPL-3.0-only",
                env!("CARGO_PKG_VERSION")
            );
            return Ok(());
        }
        Some("ai") => return ai::run(args),
        Some("map") => return maps::run(args.map(Into::into)),
        Some("check") => true,
        Some("build") => false,
        _ => return Err(HELP.into()),
    };
    let mut input = None;
    let mut output = None;
    let mut base = None;
    let mut assets = None;
    let mut strict = false;
    let mut binary = false;
    let mut seen = std::collections::BTreeSet::new();
    while let Some(arg) = args.next() {
        if !seen.insert(arg.clone()) {
            return Err(format!("duplicate {arg}").into());
        }
        if arg == "--strict" {
            strict = true;
            continue;
        }
        let value = args
            .next()
            .filter(|v| !v.starts_with("--"))
            .ok_or_else(|| format!("expected argument for {arg}"))?;
        match arg.as_str() {
            "--input" => input = Some(PathBuf::from(value)),
            "--output" if !check => output = Some(PathBuf::from(value)),
            "--base" => base = Some(PathBuf::from(value)),
            "--assets" => assets = Some(PathBuf::from(value)),
            "--format" => {
                binary = match value.as_str() {
                    "ini" => false,
                    "vrules" => true,
                    _ => return Err("expected ini or vrules".into()),
                }
            }
            _ => return Err(format!("unknown option {arg}\n{HELP}").into()),
        }
    }
    if !check && output.is_none() {
        return Err("missing --output".into());
    }
    let input = input.filter(|p| p.is_dir()).ok_or("expected --input DIR")?;
    let base = base.unwrap_or_else(|| {
        env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|p| p.join("skirmish-pack")))
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| {
                Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack")
            })
    });
    let opts = Options {
        input,
        output,
        base,
        assets,
        binary,
        strict,
    };
    let mut report = Report::default();
    compile(&opts, &mut report)?;
    println!(
        "{} ({} warnings)",
        opts.output.map_or("check passed".into(), |d| format!(
            "published {}",
            d.display()
        )),
        report.warnings
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("vera-yr: {e}");
        std::process::exit(1)
    }
}

struct Pack {
    rules: Doc,
    sidebar: Doc,
    visuals: Doc,
    audio: Doc,
    layout: Doc,
}
fn compile(opts: &Options, report: &mut Report) -> Result<()> {
    let input = &opts.input;
    let mut protected = vec![input.as_path(), opts.base.as_path()];
    protected.extend(opts.assets.as_deref());
    let stage = Stage::create(opts.output.as_deref(), &protected)?;
    let root = &stage.0;
    let read = |entry: &str| Doc::load(&opts.base, entry);
    let mut pack = Pack {
        rules: read("rules.ini")?,
        sidebar: read("sidebar.ini")?,
        visuals: read("visuals.ini")?,
        audio: read("audio.ini")?,
        layout: read("ui-layout.ini")?,
    };
    let mut index = Index::new(&pack)?;
    let fields = differences(input, "rulesmd.ini", report)?;
    index.register(&mut pack, &fields, report)?;
    pack.sounds(&differences(input, "soundmd.ini", report)?, report)?;
    pack.rules_diff(&index, &fields, report)?;
    pack.art(&index, &differences(input, "artmd.ini", report)?, report)?;
    for doc in [
        &mut pack.rules,
        &mut pack.visuals,
        &mut pack.sidebar,
        &mut pack.audio,
        &mut pack.layout,
    ] {
        doc.patch(input, report)?;
        doc.save(root)?;
    }
    for file in ["skirmish.ini", "hotkeys.ini", "strings.ini"] {
        let src = opts.base.join(file);
        if src.is_file() {
            fs::copy(src, root.join(file))?;
        }
    }
    for source in [&opts.base, input] {
        copy_assets(&source.join("assets"), &root.join("assets"))?;
    }
    if root.join("assets").exists() {
        engine_assets::DirectorySource::open(root.join("assets"))?;
    }
    if opts.strict && report.warnings != 0 {
        return Err("warnings rejected by --strict".into());
    }
    let mut compiled = cncnet::read_pack_rules(root)?;
    if opts.binary {
        let bytes = export_runtime_rules(&compiled, StripMode::Bindings)?;
        fs::write(root.join("runtime.vrules"), bytes)?;
        let runtime = cncnet::read_pack_rules(root)?;
        if runtime.rules.fingerprint() != compiled.rules.fingerprint() {
            return Err("runtime rule mismatch".into());
        }
        compiled = runtime;
        for name in &pack.rules.files {
            if !pack.visuals.files.contains(name) {
                fs::remove_file(root.join(name))?
            }
        }
        if root.join("rules").is_dir() && fs::read_dir(root.join("rules"))?.next().is_none() {
            fs::remove_dir(root.join("rules"))?
        }
    }
    let text = |name: &str| engine_client::ini::read_bundle(&root.join(name), 1024 * 1024);
    let sidebar = SidebarConfig::compile(
        "sidebar.ini",
        &text("sidebar.ini")?,
        &compiled.rules,
        &compiled.symbols,
    )?;
    let audio = AudioConfig::compile("audio.ini", &text("audio.ini")?, &compiled.symbols)?;
    CanvasConfig::compile("ui-layout.ini", &text("ui-layout.ini")?, &compiled.symbols)?;
    let visuals = VisualConfig::read(root.join("visuals.ini"))?;
    let mut assets = opts
        .assets
        .as_deref()
        .map(retail::open_visual_sources)
        .transpose()?;
    if let Some(source) = &mut assets {
        source.mount_pack(root)?;
        let mut hud = engine_client::sidebar::Sidebar::new(sidebar);
        hud.load_cameos(&source.cameo_source()?);
        let missing = hud.missing_cameos().collect::<Vec<_>>();
        if !missing.is_empty() {
            return Err(format!("unavailable cameos: {}", missing.join(", ")).into());
        }
        let samples = engine_client::session::audio_bank::unavailable(root, source, &audio);
        if !samples.is_empty() {
            return Err(format!("unavailable sound samples: {}", samples.join(", ")).into());
        }
    }
    for theater in ["TEMPERATE", "SNOW", "URBAN", "NEWURBAN", "DESERT", "LUNAR"] {
        let config = VisualConfig::compile_for_theater(
            "visuals.ini",
            &visuals,
            &compiled.rules,
            &compiled.symbols,
            Some(theater),
        )?;
        if let Some(source) = &assets {
            VisualAssets::load(&config, source, Default::default())
                .map_err(|e| format!("{theater}: {e}"))?;
        }
    }
    report.save(root)?;
    if let Some(path) = &opts.output {
        stage.publish(path)?
    }
    Ok(())
}
