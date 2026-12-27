// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-4 D15: persistent exploration and full-map sight are separate fog states.

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{
    Command, DiagnosticKind, FogCell, HouseId, HouseSetup, Position, ScopeTarget, Sim,
};
use std::sync::Arc;

const RULES: &str = r#"
[FogOfWar]
Enabled=yes
ShareAllianceVision=no
[Counter:Online]
Scope=Entity
Min=0
Max=1
Initial=0
[Condition:OnlineOn]
Op=Cond_ValueGTE(Counter(Self,Online),1)
[Counter:Explore]
Scope=Entity
Min=0
Max=1
Initial=0
[Condition:OnlineOff]
Not=OnlineOn
[Entity:Satellite]
OccupiesCell=no
Vision.Radius=1
Events=SatOn,SatOff,SatExplore
[Event:SatOn]
Event=OnCounterChanged(Online)
Condition=OnlineOn
Effect=Eff_SetMapSight(Self,true)
[Event:SatOff]
Event=OnCounterChanged(Online)
Condition=OnlineOff
Effect=Eff_SetMapSight(Self,false)
[Event:SatExplore]
Event=OnCounterChanged(Explore)
Condition=OnlineOn
Effect=Eff_ExploreMap(Self,true)
[Entity:Jammer]
OccupiesCell=no
Vision.Radius=1
Events=JamOn,JamOff
[Event:JamOn]
Event=OnCounterChanged(Online)
Condition=OnlineOn
Effect=Eff_SetMapShroud(Self,2,true),Eff_ShroudArea(Self,2,Enemy)
[Event:JamOff]
Event=OnCounterChanged(Online)
Condition=OnlineOff
Effect=Eff_SetMapShroud(Self,2,false)
"#;

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..10)
                .flat_map(|y| {
                    (0..10).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    )
}

fn at(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn setup() -> (Sim, engine_schema::Symbols, engine_schema::CounterId) {
    let compiled = compile_ini("d15.ini", RULES).unwrap();
    let online = compiled.symbols.counter("Online").unwrap();
    let sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 1,
            },
        ],
        map(),
    )
    .unwrap();
    (sim, compiled.symbols, online)
}

fn spawn(
    sim: &mut Sim,
    symbols: &engine_schema::Symbols,
    name: &str,
    house: u32,
    x: i32,
    y: i32,
) -> engine_sim::EntityId {
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: at(x, y),
    }])
    .unwrap();
    sim.entities().find(|id| !before.contains(id)).unwrap()
}

fn set_online(
    sim: &mut Sim,
    online: engine_schema::CounterId,
    entity: engine_sim::EntityId,
    on: bool,
) {
    let current = i64::from(!on && true);
    let _ = current;
    let target = ScopeTarget::Entity(entity);
    let value = sim.counter(target, online).unwrap();
    let delta = if on { 1 } else { -1 };
    if (on && value == 0) || (!on && value == 1) {
        sim.step(&[Command::AddCounter {
            target,
            counter: online,
            delta,
        }])
        .unwrap();
    }
}

#[test]
fn persistent_map_sight_survives_overlap_and_ends_without_erasing_exploration() {
    let (mut sim, symbols, online) = setup();
    let remote = CellCoord { x: 8, y: 8 };
    let sat = spawn(&mut sim, &symbols, "Satellite", 0, 1, 1);
    assert_eq!(sim.fog_at(HouseId(0), remote), Some(FogCell::Unexplored));
    set_online(&mut sim, online, sat, true);
    assert_eq!(sim.fog_at(HouseId(0), remote), Some(FogCell::Visible));

    // A second source does not multiply the bit when the first source goes away.
    let sat2 = spawn(&mut sim, &symbols, "Satellite", 0, 1, 2);
    set_online(&mut sim, online, sat2, true);
    set_online(&mut sim, online, sat, false);
    assert_eq!(sim.fog_at(HouseId(0), remote), Some(FogCell::Visible));
    set_online(&mut sim, online, sat2, false);
    assert_ne!(sim.fog_at(HouseId(0), remote), Some(FogCell::Visible));

    // Exploration is a separate persistent bit from live full-map sight.
    set_online(&mut sim, online, sat2, true);
    set_online(&mut sim, online, sat, true);
    sim.step(&[
        Command::Despawn { entity: sat2 },
        Command::Despawn { entity: sat },
    ])
    .unwrap();
    assert_eq!(sim.fog_at(HouseId(0), remote), Some(FogCell::Unexplored));
    let sat = spawn(&mut sim, &symbols, "Satellite", 0, 1, 1);
    set_online(&mut sim, online, sat, true);
    let explore = symbols.counter("Explore").unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(sat),
        counter: explore,
        delta: 1,
    }])
    .unwrap();
    assert_eq!(sim.fog_at(HouseId(0), remote), Some(FogCell::Visible));
    sim.step(&[Command::Despawn { entity: sat }]).unwrap();
    assert_eq!(sim.fog_at(HouseId(0), remote), Some(FogCell::Fog));
}

#[test]
fn gap_shroud_overrides_map_sight_locally_and_release_restores_it() {
    let (mut sim, symbols, online) = setup();
    let sat = spawn(&mut sim, &symbols, "Satellite", 0, 0, 0);
    set_online(&mut sim, online, sat, true);
    let covered = CellCoord { x: 5, y: 5 };
    let outside = CellCoord { x: 9, y: 9 };
    assert_eq!(sim.fog_at(HouseId(0), covered), Some(FogCell::Visible));
    let jammer = spawn(&mut sim, &symbols, "Jammer", 1, 5, 5);
    set_online(&mut sim, online, jammer, true);
    assert_ne!(sim.fog_at(HouseId(0), covered), Some(FogCell::Visible));
    assert_eq!(sim.fog_at(HouseId(0), outside), Some(FogCell::Visible));
    assert_eq!(sim.fog_at(HouseId(1), covered), Some(FogCell::Visible));
    set_online(&mut sim, online, jammer, false);
    assert_eq!(sim.fog_at(HouseId(0), covered), Some(FogCell::Visible));
    assert!(sim.diagnostics().is_empty(), "{:?}", sim.diagnostics());
}

#[test]
fn alliance_change_recomputes_existing_shroud_sources() {
    let (mut sim, symbols, online) = setup();
    let sat = spawn(&mut sim, &symbols, "Satellite", 0, 0, 0);
    set_online(&mut sim, online, sat, true);
    let covered = CellCoord { x: 5, y: 5 };
    let jammer = spawn(&mut sim, &symbols, "Jammer", 1, 5, 5);
    set_online(&mut sim, online, jammer, true);
    assert_ne!(sim.fog_at(HouseId(0), covered), Some(FogCell::Visible));
    sim.step(&[Command::SetAlliance {
        house: HouseId(1),
        alliance: 0,
    }])
    .unwrap();
    assert_eq!(
        sim.fog_at(HouseId(0), covered),
        Some(FogCell::Visible),
        "allied jammer stops hiding the scene"
    );
    sim.step(&[Command::SetAlliance {
        house: HouseId(1),
        alliance: 2,
    }])
    .unwrap();
    assert_ne!(
        sim.fog_at(HouseId(0), covered),
        Some(FogCell::Visible),
        "enemy jammer hides it again"
    );
}

#[test]
fn invalid_map_shroud_radius_is_a_static_diagnostic() {
    let result = compile_ini(
        "bad.ini",
        "[FogOfWar]\nEnabled=yes\n[Entity:E]\nEvents=A\n[Event:A]\nEvent=OnSpawn\nEffect=Eff_SetMapShroud(Self,65,true)\n",
    );
    assert!(result.is_err());
    let result = compile_ini(
        "ok.ini",
        "[FogOfWar]\nEnabled=yes\n[Entity:E]\nEvents=A\n[Event:A]\nEvent=OnSpawn\nEffect=Eff_SetMapShroud(Self,64,true)\n",
    );
    assert!(result.is_ok());
    let _ = DiagnosticKind::FogWorkLimit;
}

#[test]
fn observer_permissions_separate_sight_identity_auto_attack_and_tracking() {
    let text = r#"[FogOfWar]
Enabled=yes
ShareAllianceVision=no
[Tag:Hidden]
[Tag:Detector]
[Entity:Scout]
Vision.Radius=1
OccupiesCell=no
[Entity:Sensor]
Tags=Detector
Visibility.DetectorArea=Detect
OccupiesCell=no
[Entity:Enemy]
Tags=Hidden
Visibility.HiddenTag=Hidden
Visibility.DetectorTag=Detector
OccupiesCell=no
[SearchArea:Detect]
Radius=2
"#;
    let compiled = compile_ini("d15-perms.ini", text).unwrap();
    let s = &compiled.symbols;
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 1,
            },
        ],
        map(),
    )
    .unwrap();
    let enemy = spawn(&mut sim, s, "Enemy", 1, 8, 8);
    let _scout = spawn(&mut sim, s, "Scout", 0, 7, 8);
    let mut budget = 10_000;
    let a = sim
        .visibility_access(HouseId(0), enemy, &mut budget)
        .unwrap();
    assert_eq!(
        sim.fog_at(HouseId(0), CellCoord { x: 8, y: 8 }),
        Some(FogCell::Visible)
    );
    assert!(!a.visible && !a.identified && !a.auto_attack);
    assert!(!a.tracking, "cloak without detector blocks tracking too");
    assert!(
        sim.visibility_access(HouseId(1), enemy, &mut budget)
            .unwrap()
            .visible
    );

    let a = sim
        .visibility_access(HouseId(0), enemy, &mut budget)
        .unwrap();
    assert!(!a.visible, "sight alone does not identify a cloaked enemy");
    let sensor = spawn(&mut sim, s, "Sensor", 0, 8, 8);
    let a = sim
        .visibility_access(HouseId(0), enemy, &mut budget)
        .unwrap();
    assert!(a.visible && a.identified && a.auto_attack && a.tracking);
    sim.step(&[Command::Despawn { entity: sensor }]).unwrap();
    let a = sim
        .visibility_access(HouseId(0), enemy, &mut budget)
        .unwrap();
    assert!(!a.visible && !a.identified && !a.auto_attack && !a.tracking);
}
