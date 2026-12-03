// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{CanvasState, selected_caster};
use engine_client::{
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
[Condition:Shown]\nOp=Cond_CounterGTE(OwnerHouse,Gate,1)\n\
[Entity:Bare]\n[Entity:Caster]\nAbilities=Act\nEvents=Grant\n\
[Event:Grant]\nEvent=OnSpawn\nEffect=Eff_ApplyStatus(Self,Window)\n\
[Status:Window]\nDuration=8\n\
[Ability:Act]\nTriggerMode=Active\nEffects=Eff_AddCounter(OwnerHouse,Gate,0)\n";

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
    let c = compile_ini("canvas-state-rules.ini", RULES).unwrap();
    let config = CanvasConfig::compile("canvas-state.ini", UI, &c.symbols).unwrap();
    let bare = c.symbols.template("Bare").unwrap();
    let caster = c.symbols.template("Caster").unwrap();
    let map = StaticMap::from_cells(
        (0..4)
            .map(|x| {
                (
                    CellCoord { x, y: 0 },
                    TerrainCell {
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
        .resolve_for_side(&host, &selection, [800, 600], 0)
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
        .resolve_for_side(&host, &selection, [800, 600], 0)
        .unwrap();
    assert!(!state.modal());
    assert_eq!(state.escape_overlay(), Some(lower));
    state.toggle(lower);
    state
        .resolve_for_side(&host, &selection, [800, 600], 0)
        .unwrap();
    assert_eq!(state.hit([10.0, 10.0]), Some(grid));
    host.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: host.symbols().counter("Gate").unwrap(),
        delta: 1,
    }])
    .unwrap();
    state
        .resolve_for_side(&host, &selection, [800, 600], 0)
        .unwrap();
    assert!(visible(&state, hidden) && visible(&state, child));
    state
        .resolve_for_side(&host, &selection, [800, 600], 1)
        .unwrap();
    assert!(visible(&state, other));
    assert!(!state.modal());
    assert_eq!(state.escape_overlay(), Some(other));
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
    assert_eq!(selected_caster(&host, &selection, Some(ability)), Some(own));
    let timed = id(&state, "Timed");
    state
        .resolve_for_side(&host, &selection, [800, 600], 0)
        .unwrap();
    assert!(visible(&state, timed));
    assert!(state.timers.contains_key(&timed));
    for _ in 0..10 {
        host.step(&[]).unwrap();
    }
    state
        .resolve_for_side(&host, &selection, [800, 600], 0)
        .unwrap();
    assert!(
        visible(&state, timed),
        "timer expiry alone must not hide the button"
    );
    assert!(!state.timers.contains_key(&timed));
}
