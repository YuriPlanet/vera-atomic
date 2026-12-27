// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_assets::{AssetError, SharedBytes};
use engine_map::{StaticMap, TerrainCell};
use engine_schema::RuleKind;
use engine_sim::Command;
use winit::keyboard::KeyCode;

pub(super) const BASE: &str = "[Locomotor:OverlayWalk]\nMode=Ground\nSpeedPerTick=0.5\n[Entity:Scout]\nLocomotor=OverlayWalk\n";
const HOUSE_COLORS: &str = concat!(
    "[House:0]\nColors=d1f2ff,afe9ff,8cdafe,6dcafa,4fbaf1,36a8e5,2496d5,1883c3,",
    "1271ae,0f6199,0d5184,0c4170,0a355c,082a4a,071f38,051528",
);
const LAB_SIDEBAR: &str =
    "[Sidebar]\nWidth=300\n[Panel:Lab]\nContext=House\nLabel=Tools\nLabelKey=UI:Lab\n";
const UNSUPPORTED: &str = concat!(
    "[Entity:Unsupported]\nLocomotor=Aerial\nFootprint=Rect(2,2)\n",
    "[Locomotor:Aerial]\nMode=Flight\nSpeedPerTick=1.5625\n",
);

struct NoAssets;

impl ArchiveSource for NoAssets {
    fn read(&self, _name: &str, _max: usize) -> Result<Option<SharedBytes>, AssetError> {
        Ok(None)
    }
}

pub(super) fn rule(text: &str) -> Option<RuleLayerFile> {
    Some(RuleLayerFile::new("scenario-rules.ini".into(), text.into()))
}

#[test]
fn included_rules_reload_and_keep_the_old_world_after_an_error() {
    use std::fs;

    struct Files(PathBuf);

    impl Drop for Files {
        fn drop(&mut self) {
            let _ = fs::remove_file(self.0.join("rules.ini"));
            let _ = fs::remove_file(self.0.join("units.ini"));
            let _ = fs::remove_dir(&self.0);
        }
    }

    let directory = std::env::temp_dir().join(format!("vera-f5-includes-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    let files = Files(directory);
    let root = files.0.join("rules.ini");
    let units = files.0.join("units.ini");
    fs::write(&root, "[#include]\nUnits=units.ini\n").unwrap();
    let write_speed = |speed| fs::write(&units, BASE.replace("0.5", speed)).unwrap();
    let (mut reload, active) = scenario();
    reload.paths.rules = Some(root);
    write_speed("0.5");
    reload.accepted = reload.paths.read().unwrap();
    let old_hash = active.host.sim().state_hash();

    write_speed("broken");
    let error = prepare(&reload, &active, reload.paths.read().unwrap())
        .err()
        .expect("bad included rule");
    assert!(error.to_string().contains("units.ini:3"));
    assert_eq!(active.host.sim().state_hash(), old_hash);

    write_speed("0.25");
    let replacement = prepare(&reload, &active, reload.paths.read().unwrap())
        .unwrap()
        .world
        .expect("included gameplay changes restart the scenario");
    assert_eq!(replacement.session.host.sim().frame(), 1);
    assert_ne!(replacement.session.host.sim().state_hash(), old_hash);
}

fn file(name: &str, text: &str) -> Option<IniFile> {
    Some(IniFile {
        name: name.into(),
        text: text.into(),
    })
}

#[test]
fn unavailable_observer_layout_is_rejected_before_replacing_canvas() {
    let (reload, active) = scenario();
    let host = &active.host;
    let mut current = hud::CanvasState::prepared(
        reload.accepted.canvas(host.symbols()).unwrap(),
        crate::ui_canvas::assets::CanvasAssets::default(),
        host,
        &BTreeSet::new(),
        [960, 640],
        None,
    )
    .unwrap();
    let previous_tactical = current.layout.as_ref().unwrap().tactical;
    let previous_hash = host.sim().state_hash();
    let files = ConfigFiles {
        ui_layout: file(
            "side-one.ini",
            "[UiLayouts]\nSide1=Other\n[UiLayout:Other]\nRoots=Field\nWidth=800\nHeight=600\n[UiRegion:Field]\nType=Tactical\nDock=Fill\n",
        ),
        ..Default::default()
    };
    let config = files.canvas(host.symbols()).unwrap();
    let replacement = hud::CanvasState::prepared(
        config,
        crate::ui_canvas::assets::CanvasAssets::default(),
        host,
        &BTreeSet::new(),
        [960, 640],
        None,
    );
    assert!(replacement.is_err());
    assert_eq!(
        current
            .resolve(host, &BTreeSet::new(), [960, 640])
            .unwrap()
            .tactical,
        previous_tactical
    );
    assert_eq!(host.sim().state_hash(), previous_hash);
}

pub(super) fn scenario() -> (ScenarioReload, ScenarioSession) {
    scenario_with_recording(false)
}

fn scenario_with_recording(persistent: bool) -> (ScenarioReload, ScenarioSession) {
    let scene = SceneFile::parse(
        "scenario-scene.ini",
        "[House:0]\nSide=0\nAlliance=0\n[Spawn:Start]\nHouse=0\nTemplate=Scout\nCell=0,0\n",
    )
    .unwrap();
    let map = StaticMap::from_cells(vec![(
        CellCoord { x: 0, y: 0 },
        TerrainCell {
            ramp: 0,
            land_type: 0,
            height: 0,
            blocked: false,
            edges: 15,
        },
    )])
    .unwrap();
    let initial = ConfigFiles {
        rules: rule(BASE),
        ..Default::default()
    };
    let mut session =
        ScenarioSession::from_map_with_scene(map, initial.rules.as_ref(), &scene).unwrap();
    if persistent {
        session.host.start_persistent_recording().unwrap();
    } else {
        session.host.start_recording().unwrap();
    }
    session.host.step(&[]).unwrap();
    session.host.step(&[]).unwrap();
    let reload = ScenarioReload {
        theater: None,
        paths: ConfigPaths::default(),
        accepted: initial,
        scene: Some(scene),
        count: 0,
        sources: None,
        retail_plan: None,
    };
    (reload, session)
}

pub(super) fn prepare(
    reload: &ScenarioReload,
    active: &ScenarioSession,
    files: ConfigFiles,
) -> Result<PreparedReload, Box<dyn Error>> {
    let host = &active.host;
    reload.prepare(
        files,
        CurrentScenario {
            terrain: None,
            host,
            frame: &host.snapshot(),

            visuals: &SceneVisuals::new(host.map().bounds()),
            sidebar: None,
            audio: None,
            selected: &BTreeSet::new(),
            viewport: Some([960, 640]),
            recording: true,
        },
        || Ok(NoAssets),
        || Ok(NoAssets),
    )
}

#[test]
fn presentation_and_rule_location_edits_keep_the_recording_frame() {
    let (reload, mut active) = scenario();
    let old_hash = active.host.sim().state_hash();
    let candidate = prepare(
        &reload,
        &active,
        ConfigFiles {
            rules: rule(&format!("; line moved\n{BASE}")),
            sidebar: file("scenario-sidebar.ini", LAB_SIDEBAR),
            visuals: file("scenario-visuals.ini", HOUSE_COLORS),
            hotkeys: file("scenario-hotkeys.ini", "[Hotkeys]\nStop=U\nHealth=S\n"),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(candidate.world.is_none());
    assert!(candidate.sidebar.is_some());
    assert!(
        candidate
            .visuals
            .is_some_and(|next| next.sprites.instances.len() == 1)
    );
    assert!(candidate.hotkeys.is_some_and(|next| {
        next.resolve(KeyCode::KeyU, &winit::keyboard::Key::Character("u".into()))
            .is_some()
    }));
    let symbol = candidate
        .symbols
        .unwrap()
        .iter()
        .find(|symbol| symbol.kind == RuleKind::Locomotor && symbol.name == "OverlayWalk")
        .map(|symbol| (symbol.location.source.clone(), symbol.location.line));
    assert_eq!(symbol, Some(("scenario-rules.ini".into(), 2)));
    assert_eq!(active.host.sim().frame(), 3);
    assert_eq!(active.host.sim().state_hash(), old_hash);
    active.host.step(&[]).unwrap();
    let replay = active.host.finish_recording().unwrap();
    assert_eq!(replay.frame_count(), 3);
    active.host.verify(&replay).unwrap();
}

#[test]
fn invalid_config_preserves_playable_world_and_reports_the_source() {
    let (reload, mut active) = scenario();
    let old_hash = active.host.sim().state_hash();
    let candidates = [
        (
            ConfigFiles {
                rules: rule("[Locomotor:Ground]\nSpeedPerTick=invalid\nMode=Ground"),
                ..Default::default()
            },
            "scenario-rules.ini:2",
        ),
        (
            ConfigFiles {
                rules: rule(UNSUPPORTED),
                ..Default::default()
            },
            "scenario-rules.ini:1 [Entity:Unsupported]",
        ),
        (
            ConfigFiles {
                rules: rule(
                    "[Locomotor:Ground]\nSpeedPerTick=1.171875\nMode=Ground\n[Entity:Scout]\nLocomotor=Ground",
                ),
                sidebar: file("scenario-sidebar.ini", "[Sidebar]\nWidth=broken"),
                ..Default::default()
            },
            "scenario-sidebar.ini:2",
        ),
        (
            ConfigFiles {
                rules: rule(BASE),
                visuals: file("scenario-visuals.ini", "[Visual:Absent]\nKind=SHP"),
                ..Default::default()
            },
            "scenario-visuals.ini:1",
        ),
        (
            ConfigFiles {
                rules: rule(BASE),
                visuals: file(
                    "scenario-visuals.ini",
                    "[Visual:Scout]\nKind=SHP\nImage=missing.shp\nPalette=missing.pal",
                ),
                ..Default::default()
            },
            "scenario-visuals.ini:4 [Visual:Scout]: Palette=missing.pal: asset not found",
        ),
        (
            ConfigFiles {
                rules: rule(BASE),
                hotkeys: file("scenario-hotkeys.ini", "[Hotkeys]\nStop=7"),
                ..Default::default()
            },
            "scenario-hotkeys.ini:2",
        ),
        (
            ConfigFiles {
                rules: rule(BASE),
                strings: file("scenario-strings.ini", "[Invalid]\nUI:Lab=Local\n"),
                ..Default::default()
            },
            "scenario-strings.ini:1",
        ),
        (
            ConfigFiles {
                rules: rule(BASE),
                audio: file(
                    "scenario-audio.ini",
                    "[Sound:Ping]\nAsset=ping.wav\nDuration=broken\n",
                ),
                ..Default::default()
            },
            "scenario-audio.ini:3",
        ),
    ];
    for (files, location) in candidates {
        let error = prepare(&reload, &active, files)
            .err()
            .expect("candidate must be rejected");
        assert!(error.to_string().contains(location), "{error}");
        assert_eq!(active.host.sim().frame(), 3);
        assert_eq!(active.host.sim().state_hash(), old_hash);
    }
    active.host.step(&[]).unwrap();
    let replay = active.host.finish_recording().unwrap();
    assert_eq!(replay.frame_count(), 3);
    active.host.verify(&replay).unwrap();
}

#[test]
fn renaming_rule_button_revalidates_sidebar_reference() {
    let (mut reload, old) = scenario();
    let source = format!("{BASE}[UiButton:Known]\n");
    let initial = rule(&source);
    let active = ScenarioSession::from_map_with_scene(
        old.host.map().clone(),
        initial.as_ref(),
        reload.scene.as_ref().unwrap(),
    )
    .unwrap();
    let sidebar = format!(
        "{}[Button:B]\nPanel=Lab\nRuleButton=Known\nAction=PreviewBlueprint\nLabel=B\n",
        LAB_SIDEBAR.replace("Context=House", "Context=Entity")
    );
    reload.accepted.rules = initial;
    reload.accepted.sidebar = file("scenario-sidebar.ini", &sidebar);
    let renamed = rule(&source.replace("[UiButton:Known]", "[UiButton:Other]"));
    let compiled = compile_scenario_rules(renamed.as_ref()).unwrap();
    assert_eq!(&compiled.rules, active.host.rules());
    let error = prepare(
        &reload,
        &active,
        ConfigFiles {
            rules: renamed,
            sidebar: file("scenario-sidebar.ini", &sidebar),
            ..Default::default()
        },
    )
    .err()
    .expect("stale sidebar button name must be rejected");
    assert!(
        error.to_string().contains("unknown UiButton Known"),
        "{error}"
    );
}

#[test]
fn equivalent_visual_text_updates_source_without_opening_the_archive() {
    let (mut reload, active) = scenario();
    reload.accepted.visuals = file("scenario-visuals.ini", HOUSE_COLORS);
    let host = &active.host;
    let config = reload
        .accepted
        .visual_config(host.rules(), host.symbols())
        .unwrap()
        .unwrap();
    let visuals = SceneVisuals::load(config, &NoAssets, host.map().bounds()).unwrap();
    let changed = format!("; keep the colors\n{HOUSE_COLORS}");
    let candidate = reload
        .prepare(
            ConfigFiles {
                rules: rule(BASE),
                visuals: file("scenario-visuals.ini", &changed),
                ..Default::default()
            },
            CurrentScenario {
                terrain: None,
                host,
                frame: &host.snapshot(),

                visuals: &visuals,
                sidebar: None,
                audio: None,
                selected: &BTreeSet::new(),
                viewport: None,
                recording: true,
            },
            || -> Result<NoAssets, Box<dyn Error>> { panic!("equivalent visuals reopened assets") },
            || Ok(NoAssets),
        )
        .unwrap();
    assert_eq!(candidate.files.visuals.unwrap().text, changed);
    assert!(candidate.visuals.is_none());
    assert!(candidate.world.is_none());
}

#[test]
fn replacing_strings_and_audio_keeps_the_active_capture() {
    let (mut reload, mut active) = scenario();
    reload.accepted.sidebar = file("scenario-sidebar.ini", LAB_SIDEBAR);
    let old_hash = active.host.sim().state_hash();
    let next = prepare(
        &reload,
        &active,
        ConfigFiles {
            rules: rule(BASE),
            sidebar: file("scenario-sidebar.ini", LAB_SIDEBAR),
            strings: file("scenario-strings.ini", "[Strings]\nUI:Lab=Local lab\n"),
            audio: file(
                "scenario-audio.ini",
                "[Sound:Ping]\nAsset=ping.wav\nDuration=3\n",
            ),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(next.world.is_none());
    assert!(next.audio.is_some());
    let panels = next.sidebar.unwrap().panel_info();
    assert!(panels.iter().any(|panel| panel.label == "Local lab"));
    assert_eq!(old_hash, active.host.sim().state_hash());
    active.host.step(&[]).unwrap();
    let replay = active.host.finish_recording().unwrap();
    assert_eq!(replay.frame_count(), 3);
    active.host.verify(&replay).unwrap();
}

#[test]
fn an_inherited_anchor_follows_visual_reload_without_restarting() {
    struct Sprites;
    impl ArchiveSource for Sprites {
        fn read(&self, name: &str, _max: usize) -> Result<Option<SharedBytes>, AssetError> {
            let bytes = match name {
                "dot.pal" => vec![0; 768],
                "dot.shp" => {
                    let mut data: Vec<u8> = [0_u16, 1, 1, 1, 0, 0, 1, 1]
                        .into_iter()
                        .flat_map(u16::to_le_bytes)
                        .collect();
                    data.extend_from_slice(&[0; 12]);
                    data.extend_from_slice(&32_u32.to_le_bytes());
                    data.push(1);
                    data
                }
                _ => return Ok(None),
            };
            Ok(Some(SharedBytes::from(Arc::<[u8]>::from(bytes))))
        }
    }
    let visual_ini = |anchor| {
        format!(
            "[Visual:Scout]\nKind=SHP\nImage=dot.shp\nPalette=dot.pal\nAnchor={anchor}\nDepthMode=Flat\nDepthBias=2\n[Layer:Scout:Panel]\nKind=SHP\nImage=dot.shp\nPalette=dot.pal\nDepthMode=Flat\nDepthOffset=1\n"
        )
    };
    let (mut reload, active) = scenario();
    reload.accepted.visuals = file("scenario-visuals.ini", &visual_ini("1,0"));
    let host = &active.host;
    let old = reload
        .accepted
        .visual_config(host.rules(), host.symbols())
        .unwrap()
        .unwrap();
    let mut old = SceneVisuals::load(old, &Sprites, host.map().bounds()).unwrap();
    let frame = host.snapshot();
    let alpha = Vec::<Option<i64>>::new();
    old.update(&frame, &[], &alpha).unwrap();
    let next = reload
        .prepare(
            ConfigFiles {
                rules: rule(BASE),
                visuals: file("scenario-visuals.ini", &visual_ini("3,-2")),
                ..Default::default()
            },
            CurrentScenario {
                terrain: None,
                host,
                frame: &frame,

                visuals: &old,
                sidebar: None,
                audio: None,
                selected: &BTreeSet::new(),
                viewport: None,
                recording: true,
            },
            || Ok(Sprites),
            || Ok(NoAssets),
        )
        .unwrap();
    assert!(next.world.is_none());
    let offset = |visuals: &SceneVisuals| {
        let layer = visuals
            .sprites
            .instances
            .iter()
            .find(|sprite| !sprite.primary)
            .unwrap();
        [layer.frame.offset_x, layer.frame.offset_y]
    };
    let [x, y] = offset(&old);
    assert_eq!(offset(&next.visuals.unwrap()), [x - 2, y + 2]);
    assert_eq!(host.sim().frame(), 3);
}

#[test]
fn gameplay_restart_resolves_scene_names_and_starts_an_independent_replay() {
    let (reload, mut active) = scenario();
    let candidate = prepare(
        &reload,
        &active,
        ConfigFiles {
            rules: rule("[Entity:A]\n[Locomotor:Ground]\nSpeedPerTick=1.171875\nMode=Ground\n[Entity:Scout]\nLocomotor=Ground\n"),
            ..Default::default()
        },
    )
    .unwrap();
    let mut next = candidate.world.expect("gameplay restart").session;
    assert!(!active.host.recording_is_persistent());
    assert!(!next.host.recording_is_persistent());
    assert!(Arc::ptr_eq(
        &active.host.shared_map(),
        &next.host.shared_map()
    ));
    assert_eq!(next.host.sim().frame(), 1);
    let scout = next.host.symbols().template("Scout").unwrap();
    assert_ne!(Some(scout), active.host.symbols().template("Scout"));
    assert!(
        matches!(next.host.setup_commands(), [Command::Spawn { template, .. }] if *template == scout)
    );
    let old_replay = active.host.finish_recording().unwrap();
    assert_eq!(old_replay.frame_count(), 2);
    active.host.verify(&old_replay).unwrap();
    next.host.step(&[]).unwrap();
    let new_replay = next.host.finish_recording().unwrap();
    assert_eq!(new_replay.frame_count(), 1);
    next.host.verify(&new_replay).unwrap();
    assert!(next.host.verify(&old_replay).is_err());
}

#[test]
fn gameplay_restart_preserves_background_recording_policy() {
    let (reload, mut active) = scenario_with_recording(true);
    assert!(active.host.recording_is_persistent());
    let mut next = prepare(
        &reload,
        &active,
        ConfigFiles {
            rules: rule("[Entity:A]\n[Locomotor:Ground]\nSpeedPerTick=1.171875\nMode=Ground\n[Entity:Scout]\nLocomotor=Ground\n"),
            ..Default::default()
        },
    )
    .unwrap()
    .world
    .expect("gameplay restart")
    .session;
    assert!(next.host.recording_is_persistent());
    next.host.step(&[]).unwrap();
    let new_replay = next.host.snapshot_recording().unwrap();
    assert_eq!(new_replay.frame_count(), 1);
    next.host.verify(&new_replay).unwrap();
    assert_eq!(active.host.finish_recording().unwrap().frame_count(), 2);
}

#[test]
fn strict_recording_after_empty_background_capture_stays_strict_on_restart() {
    let (reload, initial) = scenario();
    let mut active = ScenarioSession::from_compiled(
        initial.host.shared_map(),
        compile_scenario_rules(reload.accepted.rules.as_ref()).unwrap(),
        reload.count,
        reload.scene.as_ref(),
    )
    .unwrap();
    active.host.start_persistent_recording().unwrap();
    assert!(active.host.finish_recording().is_err());
    active.host.start_recording().unwrap();
    assert!(!active.host.recording_is_persistent());
    let mut next = prepare(
        &reload,
        &active,
        ConfigFiles {
            rules: rule("[Entity:A]\n[Locomotor:Ground]\nSpeedPerTick=1.171875\nMode=Ground\n[Entity:Scout]\nLocomotor=Ground\n"),
            ..Default::default()
        },
    )
    .unwrap()
    .world
    .expect("gameplay restart")
    .session;
    assert!(!next.host.recording_is_persistent());
    next.host.step(&[]).unwrap();
    let replay = next.host.finish_recording().unwrap();
    assert_eq!(replay.frame_count(), 1);
    next.host.verify(&replay).unwrap();
}

#[test]
fn ai_config_error_keeps_session_and_valid_policy_restarts_recording() {
    let text = format!(
        "{BASE}Abilities=Ready\n[Ability:Ready]\nTriggerMode=Active\nEffects=Eff_SetTag(Self,Scout,true)\n"
    );
    let (mut reload, initial) = scenario();
    reload.accepted.rules = rule(&text);
    let mut active = ScenarioSession::from_compiled(
        initial.host.shared_map(),
        compile_scenario_rules(reload.accepted.rules.as_ref()).unwrap(),
        0,
        reload.scene.as_ref(),
    )
    .unwrap();
    active.host.start_recording().unwrap();
    active.host.step(&[]).unwrap();
    let old_hash = active.host.sim().state_hash();
    let candidate = |ai| ConfigFiles {
        rules: rule(&text),
        ai: file("scenario-ai.ini", ai),
        ..Default::default()
    };
    let bad = "[Commander:0]\nPeriod=1\nWork=100\nOrders=Unknown\n";
    let error = prepare(&reload, &active, candidate(bad))
        .err()
        .expect("bad AI strategy");
    assert!(error.to_string().contains("scenario-ai.ini:4"));
    assert_eq!(active.host.sim().state_hash(), old_hash);
    let good = "[Commander:0]\nPeriod=1\nWork=100\nOrders=Order\n[Order:Order]\nKind=Request\nCaster=Scout\nAbility=Ready\n";
    let mut restarted = prepare(&reload, &active, candidate(good))
        .unwrap()
        .world
        .unwrap()
        .session;
    assert!(restarted.host.has_ai());
    assert_eq!(restarted.host.sim().frame(), 1);
    restarted.host.step(&[]).unwrap();
    assert_eq!(active.host.finish_recording().unwrap().frame_count(), 1);
    assert_eq!(restarted.host.finish_recording().unwrap().frame_count(), 1);
}

#[test]
fn retail_reload_reuses_initial_map_and_keeps_world_for_equivalent_rules() {
    use engine_map::{
        native::MapHeader,
        retail::{LoadedMap, OverlayRecord, RetailObjects, TerrainVisuals},
        theater::Theater,
    };
    use std::sync::Arc;
    let scene = SceneFile::parse("retail-scene.ini", "[Retail]\nNeutralHouse=1\nNeutralTemplate=NeutralMarker\nOreResource=OreField\nGemResource=GemField\nOreAmount=1\nGemAmount=1\nOreOverlays=TIB01\nGemOverlays=GEM01\n[House:0]\nSide=0\nAlliance=0\n[House:1]\nSide=1\nAlliance=1\n[Spawn:Scout]\nTemplate=Scout\nHouse=0\nCell=0,0\n").unwrap();
    let text = "[Entity:Scout]\n[Entity:NeutralMarker]\nBlueprint=yes\nFootprint=Rect(1,1)\nEvents=Neutralize\n[Event:Neutralize]\nEvent=OnSpawn\nEffect=Eff_DefeatHouse(OwnerHouse),Eff_DestroyEntity(Self)\n[TileResource:OreField]\nCapacity=10\nInterval=10\n[TileResource:GemField]\nCapacity=10\nInterval=10\n";
    let map = StaticMap::from_cells(
        (0..4)
            .map(|x| {
                (
                    CellCoord { x, y: 0 },
                    TerrainCell {
                        ramp: 0,
                        land_type: 0,
                        height: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
            .collect(),
    )
    .unwrap();
    let imported = LoadedMap {
        lighting: None,
        map,
        header: MapHeader {
            theater: "TEMPERATE".into(),
            size: [0, 0, 4, 1],
            local_size: [0, 0, 4, 1],
        },
        visuals: TerrainVisuals {
            theater: Theater::from_ini("theater", b"", "tem").unwrap(),
            cells: vec![],
        },
        objects: RetailObjects {
            overlays: vec![OverlayRecord {
                cell: CellCoord { x: 1, y: 0 },
                id: 1,
                name: Some("tib01".into()),
                data: Some(7),
                wall: false,
                tiberium: true,
                crate_type: false,
                entity_selected: None,
            }],
            terrain: vec![],
            structures: vec![],
        },
    };
    let mut active =
        ScenarioSession::from_retail_scene(imported, rule(text).as_ref(), &scene).unwrap();
    active.host.start_recording().unwrap();
    active.host.step(&[]).unwrap();
    let reload = ScenarioReload {
        theater: None,
        paths: ConfigPaths::default(),
        accepted: ConfigFiles {
            rules: rule(text),
            ..Default::default()
        },
        scene: Some(scene),
        count: 0,
        sources: None,
        retail_plan: active.retail_plan(),
    };
    let equivalent = prepare(
        &reload,
        &active,
        ConfigFiles {
            rules: rule(&format!("; comment\n{text}")),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(equivalent.world.is_none());
    assert!(equivalent.symbols.is_some());
    let changed = prepare(
        &reload,
        &active,
        ConfigFiles {
            rules: rule(&format!(
                "{text}\n[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=0.390625\n"
            )),
            ..Default::default()
        },
    )
    .unwrap();
    let restarted = changed.world.expect("gameplay change must restart").session;
    assert!(Arc::ptr_eq(
        &active.host.shared_map(),
        &restarted.host.shared_map()
    ));
    let mut resources = Vec::new();
    restarted
        .host
        .sim()
        .visit_tile_resources(|cell| resources.push((cell.cell, cell.amount)));
    assert!(resources.contains(&(CellCoord { x: 1, y: 0 }, 1)));
}

#[test]
fn sidebar_without_cameos_does_not_open_language_archives() {
    let (reload, active) = scenario();
    let host = &active.host;
    let result = reload
        .prepare(
            ConfigFiles {
                rules: rule(BASE),
                sidebar: file("sidebar.ini", LAB_SIDEBAR),
                ..Default::default()
            },
            CurrentScenario {
                terrain: None,
                host,
                frame: &host.snapshot(),

                visuals: &SceneVisuals::new(host.map().bounds()),
                sidebar: None,
                audio: None,
                selected: &BTreeSet::new(),
                viewport: Some([960, 640]),
                recording: true,
            },
            || Ok(NoAssets),
            || -> Result<NoAssets, Box<dyn Error>> { panic!("unused cameo source opened") },
        )
        .unwrap();
    assert!(result.sidebar.is_some());
}

#[test]
fn enabling_outside_terrain_on_an_unretained_map_requires_reopening() {
    let (reload, active) = scenario();
    let files = ConfigFiles {
        rules: rule(&format!(
            "{BASE}\n[Tag:PermitOutside]\n[Pathfinding]\nOutsidePlayableTag=PermitOutside\n"
        )),
        ..Default::default()
    };
    let error = prepare(&reload, &active, files)
        .err()
        .expect("outside terrain was not retained");
    assert!(error.to_string().contains("reopening the scenario"));
}
