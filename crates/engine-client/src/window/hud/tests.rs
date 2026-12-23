// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::CanvasState;
use crate::{
    session::SessionHost,
    ui_canvas::{CanvasConfig, NodeId, assets::CanvasAssets},
};
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_render_proto::Handle;
use engine_schema::compile_ini;
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, ScopeTarget};
use std::collections::BTreeSet;

const RULES: &str = "\
[Counter:Gate]\nScope=House\nMin=0\nMax=1\nInitial=0\n\
[Condition:Shown]\nOp=Cond_ValueGTE(Counter(OwnerHouse,Gate),1)\n\
[Entity:Bare]\n[Entity:Caster]\nAbilities=Act\nEvents=Grant\n\
[Event:Grant]\nEvent=OnSpawn\nEffect=Eff_ApplyStatus(Self,Window)\n\
[Status:Window]\nDuration=8\n\
[Ability:Act]\nTriggerMode=Active\nEffects=Eff_AddCounter(OwnerHouse,Gate,0)\n\
";

const UI: &str = "\
[UiLayouts]\nDefault=Main\nSide1=Other\nScaleMode=Fixed\n\
[UiLayout:Main]\nRoots=Grid,Hidden,Lower,Upper,Timed\nWidth=800\nHeight=600\n\
[UiLayout:Other]\nRoots=OtherDialog\nWidth=800\nHeight=600\n\
[UiWidget:Grid]\nType=SlotGrid\nPanel=Active\nCellSize=60,48\nW=120\nH=96\n\
[UiContainer:Hidden]\nVisibleWhen=Condition(Shown)\nChildren=HiddenChild\nW=40\nH=40\n\
[UiWidget:HiddenChild]\nType=Button\nAction=CommandAction(Continue)\nW=20\nH=20\n\
[UiWidget:Lower]\nType=Overlay\nModal=no\nEscape=yes\nInitiallyOpen=yes\nW=100\nH=100\n\
[UiWidget:Upper]\nType=Overlay\nModal=yes\nEscape=no\nInitiallyOpen=yes\nChildren=Resume\nW=100\nH=100\n\
[UiWidget:Resume]\nType=Button\nAction=CommandAction(Continue)\nX=50\nW=20\nH=20\n\
[UiWidget:Timed]\nType=Button\nAction=RequestAbility(Act)\nTimerStatus=Window\nX=200\nW=60\nH=48\n\
[UiWidget:OtherDialog]\nType=Overlay\nModal=no\nEscape=yes\nInitiallyOpen=yes\nW=50\nH=50\n";

fn setup() -> (SessionHost, CanvasState, Vec<EntityId>) {
    with_rules(RULES, UI)
}

fn with_rules(rules: &str, ui: &str) -> (SessionHost, CanvasState, Vec<EntityId>) {
    let c = compile_ini("canvas-state-rules.ini", rules).unwrap();
    let config = CanvasConfig::compile("canvas-state.ini", ui, &c.symbols).unwrap();
    let bare = c.symbols.template("Bare").unwrap();
    let caster = c.symbols.template("Caster").unwrap();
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
    let spawn = |template, house, x: i64| Command::Spawn {
        template,
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((x << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    };
    let host = SessionHost::new(
        map,
        c,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        vec![spawn(caster, 1, 0), spawn(bare, 0, 1), spawn(caster, 0, 2)],
    )
    .unwrap();
    let ids = host.sim().entities().collect();
    (
        host,
        CanvasState::new(config, CanvasAssets::default()).unwrap(),
        ids,
    )
}

fn id(state: &CanvasState, name: &str) -> NodeId {
    state
        .config
        .nodes
        .iter()
        .find(|node| node.name == name)
        .unwrap()
        .id
}

#[test]
fn group_commands_are_validated_from_ini() {
    let rules = compile_ini("canvas-state-rules.ini", RULES).unwrap();
    for (name, valid) in [
        ("Group1", true),
        ("Group2", true),
        ("Group0", true),
        ("Group10", false),
    ] {
        let text = format!(
            "[UiLayouts]\nDefault=Main\n[UiLayout:Main]\nRoots=Group\n[UiWidget:Group]\nType=Button\nAction=CommandAction({name})\nW=30\nH=30\n"
        );
        let config = CanvasConfig::compile("group.ini", &text, &rules.symbols).unwrap();
        assert_eq!(
            CanvasState::new(config, CanvasAssets::default()).is_ok(),
            valid,
            "{name}"
        );
    }
}

#[test]
fn skirmish_pack_group_buttons_compile_and_are_hittable() {
    use crate::ui_canvas::{Action, Widget, layout::CanvasLayout};
    use engine_schema::{RuleSources, compile_layers};
    use std::path::PathBuf;

    let pack = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&pack.join("rules.ini")).unwrap();
    let rules = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let source = crate::ini::read_bundle(&pack.join("ui-layout.ini"), 1024 * 1024).unwrap();
    let config = CanvasConfig::compile("ui-layout.ini", &source, &rules.symbols).unwrap();
    CanvasState::new(config.clone(), CanvasAssets::default()).unwrap();
    for side in [0, 5] {
        let layout = CanvasLayout::resolve_filtered(&config, [1160, 620], side, |id| {
            !matches!(&config.node(id).unwrap().widget, Widget::Overlay(overlay) if !overlay.initially_open)
        }).unwrap();
        for name in ["Group1", "Group2"] {
            let matches: Vec<_> = layout.nodes.iter().filter(|placed| {
                let [left, top, right, bottom] = placed.rect;
                let [clip_left, clip_top, clip_right, clip_bottom] = placed.clip;
                right.min(clip_right) > left.max(clip_left)
                    && bottom.min(clip_bottom) > top.max(clip_top)
                    && matches!(&config.node(placed.id).unwrap().widget,
                        Widget::Button(button) if button.action == Action::CommandAction(name.into()))
            }).collect();
            assert_eq!(matches.len(), 1, "side {side} must have one visible {name}");
            let placed = matches[0];
            let rect = placed.rect;
            let center = [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0];
            assert_eq!(
                layout.hit(center, |id| matches!(
                    config.node(id).unwrap().widget,
                    Widget::Button(_)
                )),
                Some(placed.id)
            );
        }
    }
}

fn visible(state: &CanvasState, id: NodeId) -> bool {
    state
        .layout
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .any(|node| node.id == id)
}

#[test]
fn optional_switch_panel_tracks_loaded_sidebar_and_reload_candidate() {
    use crate::sidebar::StringTable;
    use crate::window::sidebar::WindowSidebar;

    let (host, _, _) = setup();
    let source = "[UiLayouts]\nDefault=Main\nScaleMode=Fixed\n\
[UiLayout:Main]\nRoots=Present,Missing,Unknown\nWidth=800\nHeight=600\n\
[UiWidget:Present]\nType=Button\nOptional=yes\nAction=SwitchPanel(Available)\nW=60\nH=30\n\
[UiWidget:Missing]\nType=Button\nOptional=yes\nAction=SwitchPanel(Absent)\nX=60\nW=60\nH=30\n\
[UiWidget:Unknown]\nType=Button\nOptional=yes\nAction=SwitchPanel(Unknown)\nX=120\nW=60\nH=30\n";
    let config = CanvasConfig::compile("optional-panels.ini", source, host.symbols()).unwrap();
    let strings = StringTable::default();
    let sidebar = |name: &str| {
        let text = format!("[Sidebar]\nWidth=240\n[Panel:{name}]\nContext=House\nLabel={name}\n");
        WindowSidebar::compile_with_strings(
            "sidebar.ini",
            &text,
            host.rules(),
            host.symbols(),
            None,
            &strings,
        )
        .unwrap()
    };
    let available = sidebar("Available");
    let absent = sidebar("Absent");
    let panels = available.panel_info();
    assert!(config.validate_context(host.rules(), Some(&panels)).is_ok());
    let required = source.replace(
        "Optional=yes\nAction=SwitchPanel(Absent)",
        "Action=SwitchPanel(Absent)",
    );
    let required = CanvasConfig::compile("required.ini", &required, host.symbols()).unwrap();
    let error = required
        .validate_context(host.rules(), Some(&panels))
        .unwrap_err();
    assert_eq!(error.source, "required.ini");
    assert_eq!(error.section, "UiWidget:Missing");
    assert_eq!(
        error.line,
        source
            .lines()
            .position(|line| line == "Action=SwitchPanel(Absent)")
            .unwrap()
    );

    let selection = BTreeSet::new();
    let mut state = CanvasState::prepared(
        config,
        CanvasAssets::default(),
        &host,
        &selection,
        [800, 600],
        Some(&available),
    )
    .unwrap();
    let present = id(&state, "Present");
    let missing = id(&state, "Missing");
    let unknown = id(&state, "Unknown");
    assert!(!state.eligible_now(&host, &selection, present, None));
    assert!(!state.disabled.contains(&present));
    assert!(state.disabled.contains(&missing));
    assert!(state.disabled.contains(&unknown));
    assert!(state.eligible_now(&host, &selection, present, Some(&available)));
    assert!(!state.eligible_now(&host, &selection, missing, Some(&available)));
    assert!(!state.eligible_now(&host, &selection, unknown, Some(&available)));
    state.commit_presented(false);
    assert!(!state.presented_disabled(present));

    // A release from the old frame must use the new sidebar, before the next draw.
    assert!(!state.eligible_now(&host, &selection, present, Some(&absent)));
    // F5 builds an independent candidate against the replacement sidebar.
    let config = CanvasConfig::compile("optional-panels.ini", source, host.symbols()).unwrap();
    let candidate = CanvasState::prepared(
        config,
        CanvasAssets::default(),
        &host,
        &selection,
        [800, 600],
        Some(&absent),
    )
    .unwrap();
    assert!(candidate.disabled.contains(&present));
    assert!(!candidate.disabled.contains(&missing));
    assert!(candidate.capture.is_none());
    assert!(candidate.presented_hit([10.0, 10.0]).is_none());
    let config = CanvasConfig::compile("optional-panels.ini", source, host.symbols()).unwrap();
    let no_sidebar = CanvasState::prepared(
        config,
        CanvasAssets::default(),
        &host,
        &selection,
        [800, 600],
        None,
    )
    .unwrap();
    assert!(
        [present, missing, unknown]
            .iter()
            .all(|id| no_sidebar.disabled.contains(id))
    );
}

#[test]
fn default_frame_uses_sidebar_resources_and_localized_low_power() {
    use crate::window::hud::{FrameContext, draw_for_frame};
    use crate::window::sidebar::WindowSidebar;
    use crate::{
        Camera,
        sidebar::{SidebarDraw, StringTable},
    };
    let rules = "[Counter:Gold]\nScope=House\nMin=0\nMax=100\nInitial=70\n\
[Counter:Ore]\nScope=House\nMin=0\nMax=100\nInitial=35\n\
[Counter:Supply]\nScope=House\nMin=0\nMax=100\nInitial=5\n\
[Counter:Demand]\nScope=House\nMin=0\nMax=100\nInitial=20\n\
[Counter:Money]\nScope=Entity\nMin=0\nMax=100\nInitial=0\n\
[Entity:Caster]\nAbilities=Act\n\
[Ability:Act]\nTriggerMode=Active\nCastSteps=Choose\n\
[CastStep:Choose]\nInput=Cell\nEffects=Eff_AddCounter(OwnerHouse,Gold,1)\n\
";
    let compiled = compile_ini("resources-rules.ini", rules).unwrap();
    let caster_template = compiled.symbols.template("Caster").unwrap();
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
    let mut host = SessionHost::new(
        map,
        compiled,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        vec![Command::Spawn {
            template: caster_template,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits(1 << 31),
                y: SimFixed::from_bits(1 << 31),
            },
        }],
    )
    .unwrap();
    let caster = host.sim().entities().next().unwrap();
    let ability = host.symbols().ability("Act").unwrap();
    let mut cast = crate::window::canvas_cast::CanvasCast::default();
    let request = cast.request(&host, caster, ability).unwrap();
    let receipt = host
        .step_with_ability_receipts(std::slice::from_ref(&request))
        .unwrap()
        .single(0);
    cast.submitted(&request, receipt);
    let target = (0..6)
        .find_map(|_| {
            if let Some(target) = cast.refresh(&host) {
                return Some(target);
            }
            host.step(&[]).unwrap();
            None
        })
        .expect("active target must be visible");
    let layout = "[Sidebar]\nWidth=240\n[Panel:Main]\nContext=House\nLabel=Main\n\
[Resource:Gold]\nCounter=Gold\nLabel=Gold\n[Resource:Ore]\nCounter=Ore\nLabel=Ore\n\
[PowerMeter]\nSupplyCounter=Supply\nDemandCounter=Demand\n";
    let strings = StringTable::compile(
        None,
        Some(("strings.ini", "[Strings]\nUI:LOWPOWER=LOW ENERGY\n")),
    )
    .unwrap();
    let mut sidebar = WindowSidebar::compile_with_strings(
        "sidebar.ini",
        layout,
        host.rules(),
        host.symbols(),
        None,
        &strings,
    )
    .unwrap();
    let config = CanvasConfig::compile(
        "ui-modern-default.ini",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/window/hud/ui-modern-default.ini"
        )),
        host.symbols(),
    )
    .unwrap();
    let panels = sidebar.panel_info();
    config
        .validate_context(host.rules(), Some(&panels))
        .unwrap();
    let mut state = CanvasState::new(config, CanvasAssets::default()).unwrap();
    let frame = host.snapshot();
    for size in [[800.0, 600.0], [800.0, 598.0]] {
        let camera = Camera {
            center: [0.0, 0.0],
            size,
            zoom: 1.0,
        };
        let draws = draw_for_frame(
            &mut state,
            FrameContext {
                host: &host,
                frame: &frame,
                selection: &BTreeSet::new(),
                camera: &camera,
                sidebar: Some(&mut sidebar),
                minimap: None,
                visuals: None,
                cursor: [-1.0, -1.0],
                volumes: [100; 3],
                side: 0,
                target: Some(target.into()),
                tactical: None,
            },
        )
        .unwrap();
        for expected in [
            "Gold: 70",
            "Ore: 35",
            "LOW ENERGY",
            "SELECT TARGET",
            "CLICK A MAP CELL",
            "ESC TO CANCEL",
        ] {
            assert!(
                draws.iter().any(
                    |draw| matches!(draw, SidebarDraw::ClippedText { origin, text, clip, scale, .. }
                if text.contains(expected) && origin[0] >= clip[0] && origin[1] >= clip[1]
                    && origin[1] + 11.0 * *scale <= clip[3] + 0.001)
                ),
                "missing or clipped {expected} at {size:?}"
            );
        }
    }
}

#[test]
fn active_side_visibility_modal_escape_and_grid_hit() {
    let (mut host, mut state, _) = setup();
    let selection = BTreeSet::new();
    let (grid, hidden, child, lower, upper, other) = (
        id(&state, "Grid"),
        id(&state, "Hidden"),
        id(&state, "HiddenChild"),
        id(&state, "Lower"),
        id(&state, "Upper"),
        id(&state, "OtherDialog"),
    );
    state
        .resolve_for_side(&host, &selection, [800, 600], 0, None)
        .unwrap();
    assert!(!visible(&state, hidden) && !visible(&state, child));
    assert!(!visible(&state, other));
    assert!(state.modal());
    assert_eq!(
        state.escape_overlay(),
        None,
        "Escape cannot pass through a modal that rejects it"
    );
    assert_eq!(state.containing_overlay(id(&state, "Resume")), Some(upper));
    assert_eq!(
        state.hit([10.0, 10.0]),
        Some(upper),
        "modal covers the lower grid"
    );
    state.toggle(upper);
    state
        .resolve_for_side(&host, &selection, [800, 600], 0, None)
        .unwrap();
    assert!(!state.modal());
    assert_eq!(state.escape_overlay(), Some(lower));
    state.toggle(lower);
    state
        .resolve_for_side(&host, &selection, [800, 600], 0, None)
        .unwrap();
    assert_eq!(state.hit([10.0, 10.0]), Some(grid));
    host.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: host.symbols().counter("Gate").unwrap(),
        delta: 1,
    }])
    .unwrap();
    state
        .resolve_for_side(&host, &selection, [800, 600], 0, None)
        .unwrap();
    assert!(visible(&state, hidden) && visible(&state, child));
    state
        .resolve_for_side(&host, &selection, [800, 600], 1, None)
        .unwrap();
    assert!(visible(&state, other));
    assert!(!state.modal());
    assert_eq!(state.escape_overlay(), Some(other));
}

#[test]
fn help_button_and_f1_share_overlay_opening_rule() {
    let (host, mut state, _) = setup();
    let selection = BTreeSet::new();
    let dialog = id(&state, "OtherDialog");
    state
        .resolve_for_side(&host, &selection, [800, 600], 1, None)
        .unwrap();
    assert_eq!(super::input::help_overlay_to_open(&state), None);
    state.toggle(dialog);
    state
        .resolve_for_side(&host, &selection, [800, 600], 1, None)
        .unwrap();
    assert_eq!(super::input::help_overlay_to_open(&state), Some(dialog));
    assert_eq!(
        super::LocalAction::parse("Help"),
        Some(super::LocalAction::Help)
    );
}

#[test]
fn timed_button_uses_owned_mounted_caster_and_survives_expiry() {
    let (mut host, mut state, ids) = setup();
    let ability = host.symbols().ability("Act").unwrap();
    let selection: BTreeSet<_> = ids.iter().map(|id| Handle(id.to_wire())).collect();
    let own = ids
        .iter()
        .copied()
        .find(|&id| {
            host.sim().owner(id) == Some(HouseId(0))
                && host.sim().template(id) == host.symbols().template("Caster")
        })
        .unwrap();
    assert_eq!(
        super::state::ability_button(&host, &selection, ability, &mut 100).focus,
        Some(own)
    );
    let timed = id(&state, "Timed");
    state
        .resolve_for_side(&host, &selection, [800, 600], 0, None)
        .unwrap();
    assert!(visible(&state, timed));
    assert!(state.timers.contains_key(&timed));
    for _ in 0..10 {
        host.step(&[]).unwrap();
    }
    state
        .resolve_for_side(&host, &selection, [800, 600], 0, None)
        .unwrap();
    assert!(
        visible(&state, timed),
        "timer expiry alone must not hide the button"
    );
    assert!(!state.timers.contains_key(&timed));
}

#[test]
fn dropped_candidate_keeps_last_presented_hit_until_commit_or_invalidation() {
    let (host, mut state, _) = setup();
    let selection = BTreeSet::new();
    let upper = id(&state, "Upper");
    let lower = id(&state, "Lower");
    let grid = id(&state, "Grid");
    state
        .resolve_for_side(&host, &selection, [800, 600], 0, None)
        .unwrap();
    state.commit_presented(false);
    assert_eq!(state.presented_hit([10.0, 10.0]), Some(upper));
    state.toggle(upper);
    state.toggle(lower);
    state
        .resolve_for_side(&host, &selection, [800, 600], 0, None)
        .unwrap();
    assert_eq!(state.hit([10.0, 10.0]), Some(grid));
    assert_eq!(state.presented_hit([10.0, 10.0]), Some(upper));
    state.commit_presented(false);
    assert_eq!(state.presented_hit([10.0, 10.0]), Some(grid));
    state.budget_exceeded = Some(grid);
    assert!(!state.presented_budget_exceeded());
    state.commit_presented(false);
    assert!(state.presented_budget_exceeded());
    state.budget_exceeded = None;
    assert!(
        state.presented_budget_exceeded(),
        "a dropped recovery frame cannot unblock input"
    );
    state.commit_presented(false);
    assert!(!state.presented_budget_exceeded());
    state.commit_presented(true);
    assert!(
        state.presented_budget_exceeded(),
        "GPU truncation blocks invisible controls"
    );
    state.invalidate_presented();
    assert_eq!(state.presented_hit([10.0, 10.0]), None);
}

#[test]
fn counter_text_ini_styles_scale_align_color_and_live_value() {
    use crate::{
        Camera,
        sidebar::SidebarDraw,
        window::hud::{FrameContext, draw_for_frame},
    };
    let (mut host, _, _) = setup();
    let ini = "[UiLayouts]\nDefault=Main\nScaleMode=Fixed\n[UiLayout:Main]\nRoots=Amount\nWidth=800\nHeight=600\n[UiWidget:Amount]\nType=CounterText\nValue=Counter(Gate)\nAlign=Center\nVAlign=Center\nTextScale=125\nColor=0,128,255,255\nX=10\nY=20\nW=100\nH=20\n";
    let config = CanvasConfig::compile("readout.ini", ini, host.symbols()).unwrap();
    let mut state = CanvasState::new(config, CanvasAssets::default()).unwrap();
    let camera = Camera {
        center: [0.0, 0.0],
        size: [800.0, 600.0],
        zoom: 1.0,
    };
    let selection = BTreeSet::new();
    for expected in ["0", "1"] {
        let frame = host.snapshot();
        let draws = draw_for_frame(
            &mut state,
            FrameContext {
                host: &host,
                frame: &frame,
                selection: &selection,
                camera: &camera,
                sidebar: None,
                minimap: None,
                visuals: None,
                cursor: [-1.0, -1.0],
                volumes: [100; 3],
                side: 0,
                target: None,
                tactical: None,
            },
        )
        .unwrap();
        assert!(draws.iter().any(|draw| matches!(draw, SidebarDraw::ClippedText { origin, text, color, scale, clip } if text == expected && *origin == [56.25, 25.0] && *scale == 1.25 && *color == [0.0, 128.0 / 255.0, 1.0, 1.0] && *clip == [10.0,25.0,110.0,40.0])), "{draws:?}");
        if expected == "0" {
            host.step(&[Command::AddCounter {
                target: ScopeTarget::House(HouseId(0)),
                counter: host.symbols().counter("Gate").unwrap(),
                delta: 1,
            }])
            .unwrap();
        }
    }
    for bad in [
        ini.replace("TextScale=125", "TextScale=0"),
        ini.replace("Color=0,128,255,255", "Color=0,128,256,255"),
        ini.replace("VAlign=Center", "VAlign=Invalid"),
    ] {
        assert!(CanvasConfig::compile("bad-readout.ini", &bad, host.symbols()).is_err());
    }
}

#[test]
fn minimap_mask_follows_radar_availability() {
    use crate::{
        Camera,
        sidebar::SidebarDraw,
        window::hud::{FrameContext, draw_for_frame},
        window::minimap::Minimap,
    };
    let (host, _, _) = setup();
    let ini = "[UiLayouts]\nDefault=Main\n[UiLayout:Main]\nRoots=Map\nWidth=800\nHeight=600\n[UiImage:Offline]\nFallbackColor=255,0,255,255\n[UiWidget:Map]\nType=Minimap\nMask=Offline\nW=100\nH=100\n";
    let config = CanvasConfig::compile("radar-mask.ini", ini, host.symbols()).unwrap();
    let mut state = CanvasState::new(config, CanvasAssets::default()).unwrap();
    let mut frame = host.snapshot();
    let selection = BTreeSet::new();
    let camera = Camera {
        center: [0.0, 0.0],
        size: [800.0, 600.0],
        zoom: 1.0,
    };
    let mut minimap = Minimap::new(host.terrain());
    for online in [false, true, false] {
        frame.radar_enabled = online;
        let draws = draw_for_frame(
            &mut state,
            FrameContext {
                host: &host,
                frame: &frame,
                selection: &selection,
                camera: &camera,
                sidebar: None,
                minimap: Some(&mut minimap),
                visuals: None,
                cursor: [-1.0, -1.0],
                volumes: [100; 3],
                side: 0,
                target: None,
                tactical: None,
            },
        )
        .unwrap();
        let has_mask = draws.iter().any(|draw| matches!(draw, SidebarDraw::Rect { color, .. } if *color == [1.0, 0.0, 1.0, 1.0]));
        assert_eq!(has_mask, !online);
    }
}

#[test]
fn authored_tiled_canvas_exhaustion_blocks_only_after_present() {
    use crate::{
        Camera,
        ui_canvas::assets::{CanvasAssetSource, CanvasAssets},
    };
    use engine_assets::{AssetError, SharedBytes};
    use std::sync::Arc;
    struct Source;
    impl CanvasAssetSource for Source {
        fn read(
            &self,
            _: Option<&str>,
            name: &str,
            _: usize,
        ) -> Result<Option<SharedBytes>, AssetError> {
            let bytes = if name == "test.pal" {
                vec![20; 768]
            } else if name == "test.shp" {
                let mut bytes = Vec::new();
                for value in [0u16, 1, 1, 1, 0, 0, 1, 1] {
                    bytes.extend(value.to_le_bytes());
                }
                bytes.extend([0u8; 12]);
                bytes.extend(32u32.to_le_bytes());
                bytes.push(1);
                bytes
            } else {
                return Ok(None);
            };
            Ok(Some(SharedBytes::from(Arc::<[u8]>::from(bytes))))
        }
    }
    let (host, _, _) = setup();
    let names = (0..120).map(|n| format!("I{n}")).collect::<Vec<_>>();
    let mut ini = format!(
        "[UiLayouts]\nDefault=Main\nScaleMode=Fixed\n[UiLayout:Main]\nWidth=800\nHeight=600\nRoots=Root\n[UiContainer:Root]\nW=Fill\nH=Fill\nChildren={}\n[UiImage:Art]\nImage=test.shp\nPalette=test.pal\nMode=TileY\n",
        names.join(",")
    );
    for name in names {
        ini.push_str(&format!(
            "[UiWidget:{name}]\nType=Image\nImageRef=Art\nW=20\nH=600\n"
        ));
    }
    let config = CanvasConfig::compile("budget.ini", &ini, host.symbols()).unwrap();
    let assets = CanvasAssets::preload(&config, &Source);
    let mut state = CanvasState::new(config, assets).unwrap();
    let selection = BTreeSet::new();
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [800.0, 600.0],
    };
    let frame = host.snapshot();
    super::draw_for_frame(
        &mut state,
        super::FrameContext {
            host: &host,
            frame: &frame,
            selection: &selection,
            camera: &camera,
            sidebar: None,
            minimap: None,
            visuals: None,
            cursor: [0.0, 0.0],
            volumes: [100; 3],
            side: 0,
            target: None,
            tactical: None,
        },
    )
    .unwrap();
    let exceeded = state
        .budget_exceeded
        .expect("a source node reports the exhausted budget");
    assert!(state.config.node(exceeded).unwrap().name.starts_with('I'));
    assert!(!state.presented_budget_exceeded());
    state.commit_presented(false);
    assert!(state.presented_budget_exceeded());
    state.budget_exceeded = None;
    assert!(
        state.presented_budget_exceeded(),
        "unpresented recovery cannot unblock input"
    );
    state.commit_presented(false);
    assert!(!state.presented_budget_exceeded());
}

mod dispatch;
