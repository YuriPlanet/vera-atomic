// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Compilation, compile_ini};
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;
const INPUT: &str = include_str!("../fixtures/tile-effects.ini");
fn map(width: i32, height: i32) -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..height)
                .flat_map(|y| {
                    (0..width).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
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
fn pos(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}
fn spawn(c: &Compilation, name: &str, x: i32, y: i32) -> Command {
    Command::Spawn {
        template: c.symbols.template(name).unwrap(),
        house: HouseId(0),
        position: pos(x, y),
    }
}
fn sim(c: &Compilation, world: Arc<StaticMap>) -> Sim {
    Sim::try_new_on_map(
        c.rules.clone(),
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        world,
    )
    .unwrap()
}

#[test]
fn a_cell_pulse_can_drive_a_checkpoint_without_vitality() {
    let c = compile_ini(
        "checkpoint.ini",
        "
[Tag:Visited]
[Counter:Visits]
Scope=Entity
Min=0
Max=1
Initial=0
[TileEffect:Checkpoint]
Duration=3
Interval=1
Signal=CheckpointPulse
[Entity:Marker]
Events=Arm,CheckpointPulse
[Event:Arm]
Event=OnSpawn
Effect=Eff_ApplyTileEffect(Self,Checkpoint)
[Event:CheckpointPulse]
Event=OnCustomSignal(CheckpointPulse)
Condition=Cond_HasTag(Self,Visited,false)
Effect=Eff_SetTag(Self,Visited,true),Eff_AddCounter(Self,Visits,1)
",
    )
    .unwrap();
    let mut sim = sim(&c, map(8, 8));
    sim.step(&[spawn(&c, "Marker", 3, 3)]).unwrap();
    let entity = sim.entities().next().unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(entity), None);
    assert!(sim.has_tag(
        ScopeTarget::Entity(entity),
        c.symbols.tag("Visited").unwrap()
    ));
    assert_eq!(
        sim.counter(
            ScopeTarget::Entity(entity),
            c.symbols.counter("Visits").unwrap()
        ),
        Some(1)
    );
}
#[test]
fn field_hits_exposed_but_not_immune_and_expires_after_source_reuse() {
    let c = compile_ini("tile.ini", INPUT).unwrap();
    let mut sim = sim(&c, map(8, 8));
    sim.step(&[spawn(&c, "Emitter", 3, 3)]).unwrap();
    let source = sim.entities().next().unwrap();
    assert_eq!(sim.active_tile_effects(), 1);
    sim.step(&[
        Command::Despawn { entity: source },
        spawn(&c, "Exposed", 3, 3),
    ])
    .unwrap();
    let target = sim.entities().next().unwrap();
    assert_ne!(source, target);
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(target), Some((90, 100)));
    assert!(!sim.has_tag(
        ScopeTarget::Entity(target),
        c.symbols.tag("SourceSeen").unwrap()
    ));
    sim.step(&[
        Command::Despawn { entity: target },
        spawn(&c, "Protected", 3, 3),
    ])
    .unwrap();
    let immune = sim.entities().next().unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(immune), Some((100, 100)));
    sim.step(&[Command::Despawn { entity: immune }]).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.active_tile_effects(), 0);
    sim.step(&[spawn(&c, "Exposed", 3, 3)]).unwrap();
    let later = sim.entities().next().unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(later), Some((100, 100)));
}
#[test]
fn overlapping_refresh_extends_expiry_without_resetting_cadence() {
    let c = compile_ini("tile.ini", INPUT).unwrap();
    let mut sim = sim(&c, map(8, 8));
    sim.step(&[spawn(&c, "Emitter", 3, 3)]).unwrap();
    let emitter = sim.entities().next().unwrap();
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(emitter), Some((90, 100)));
    let counter = c.symbols.counter("Refresh").unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(emitter),
        counter,
        delta: 1,
    }])
    .unwrap();
    assert_eq!(sim.active_tile_effects(), 1);
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(emitter), Some((60, 100))); // hits at frames 3,5,7,9
    sim.step(&[]).unwrap();
    assert_eq!(sim.active_tile_effects(), 0);
    assert_eq!(sim.health(emitter), Some((60, 100)));
}
#[test]
fn no_map_or_invalid_parameters_are_diagnosed() {
    let c = compile_ini("tile.ini", INPUT).unwrap();
    assert!(Sim::try_new(c.rules, 1).is_err());
    for input in [
        INPUT.replace("Duration=6", "Duration=0"),
        INPUT.replace("Interval=2", "Interval=-1"),
        INPUT.replace("Signal=FieldPulse", "Signal=Missing"),
        INPUT.replace("Eff_DealDamage(Self,10)", "Eff_DealDamage(Self,x)"),
    ] {
        assert!(compile_ini("bad.ini", &input).is_err());
    }
}
#[test]
fn reserved_cell_does_not_count_until_position_crosses_into_it() {
    let input=INPUT.replace("\r\n","\n").replace("Interval=2","Interval=1").replace("Components=Transform,Vitality,EcaHost\nVitality.MaxHP=100\nEvents=SawSource","Components=Transform,Vitality,EcaHost,CommandQueue\nVitality.MaxHP=100\nLocomotor=Slow\nEvents=SawSource")+"\n[Locomotor:Slow]\nMode=GroundTrack\nSpeed=0.25\n";
    let c = compile_ini("moving.ini", &input).unwrap();
    let mut sim = sim(&c, map(8, 8));
    sim.step(&[spawn(&c, "Emitter", 3, 3)]).unwrap();
    let emitter = sim.entities().next().unwrap();
    sim.step(&[
        Command::Despawn { entity: emitter },
        spawn(&c, "Exposed", 2, 3),
    ])
    .unwrap();
    let target = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![target],
        target: CellCoord { x: 3, y: 3 },
        append: false,
    }])
    .unwrap();
    assert_eq!(
        sim.position(target).unwrap().cell_floor(),
        CellCoord { x: 2, y: 3 }
    );
    assert_eq!(sim.health(target), Some((100, 100)));
    sim.step(&[]).unwrap();
    assert_eq!(
        sim.position(target).unwrap().cell_floor(),
        CellCoord { x: 3, y: 3 }
    );
    assert_eq!(sim.health(target), Some((90, 100)));
}

#[test]
fn due_work_is_bounded_and_overdue_fields_resume_in_deadline_order() {
    use engine_sim::TILE_EFFECTS_PER_FRAME;
    let input = INPUT
        .replace("Duration=6", "Duration=20")
        .replace("Interval=2", "Interval=1")
        .replace("Eff_DealDamage(Self,10)", "Eff_DealDamage(Self,1)");
    let c = compile_ini("budget.ini", &input).unwrap();
    let mut sim = sim(&c, map(65, 64));
    let mut commands = Vec::new();
    for i in 0..=TILE_EFFECTS_PER_FRAME {
        commands.push(spawn(&c, "Emitter", (i % 65) as i32, (i / 65) as i32));
    }
    sim.step(&commands).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert_eq!(sim.active_tile_effects(), TILE_EFFECTS_PER_FRAME + 1);
    sim.step(&[]).unwrap();
    assert!(sim.tile_effect_diagnostic().is_some());
    assert_eq!(sim.health(ids[0]), Some((99, 100)));
    assert_eq!(sim.health(ids[TILE_EFFECTS_PER_FRAME]), Some((100, 100)));
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(ids[TILE_EFFECTS_PER_FRAME]), Some((99, 100)));
}

#[test]
fn field_damage_on_shield_due_frame_delays_shield_recovery() {
    use engine_schema::{IniLayer, compile_layers};
    let c = compile_layers(&[
        IniLayer {
            name: "shield.ini",
            text: include_str!("../../../engine-schema/tests/fixtures/rule_compiler/03_shield.ini"),
        },
        IniLayer {
            name: "tile-shield-overlay.ini",
            text: include_str!("../fixtures/tile-shield-overlay.ini"),
        },
    ])
    .unwrap();
    let mut sim = sim(&c, map(8, 8));
    sim.step(&[spawn(&c, "Shield_Unit", 3, 3)]).unwrap();
    let unit = sim.entities().next().unwrap();
    let scope = ScopeTarget::Entity(unit);
    let shield = c.symbols.counter("Shield_Unit_Shield").unwrap();
    assert_eq!(sim.health(unit), Some((250, 300)));
    assert_eq!(sim.counter(scope, shield), Some(0));
    while sim.frame() < 91 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(unit), Some((230, 300)));
    assert_eq!(sim.counter(scope, shield), Some(0));
    while sim.frame() < 181 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(scope, shield), Some(10));
}

#[test]
fn living_source_is_preserved_after_moving_away() {
    let input = INPUT
        .replace("\r\n", "\n")
        .replace(
            "Components=Transform,Vitality,EcaHost,Counters",
            "Components=Transform,Vitality,EcaHost,Counters,CommandQueue",
        )
        .replace(
            "Vitality.MaxHP=100\nCounters=Refresh",
            "Vitality.MaxHP=100\nLocomotor=Fast\nCounters=Refresh",
        )
        + "\n[Locomotor:Fast]\nMode=GroundTrack\nSpeed=1\n";
    let c = compile_ini("source.ini", &input).unwrap();
    let mut sim = sim(&c, map(8, 8));
    sim.step(&[spawn(&c, "Emitter", 3, 3)]).unwrap();
    let source = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![source],
        target: CellCoord { x: 4, y: 3 },
        append: false,
    }])
    .unwrap();
    assert_eq!(
        sim.position(source).unwrap().cell_floor(),
        CellCoord { x: 4, y: 3 }
    );
    sim.step(&[spawn(&c, "Exposed", 3, 3)]).unwrap();
    let target = sim.entities().find(|&id| id != source).unwrap();
    assert_eq!(sim.health(target), Some((90, 100)));
    assert!(sim.has_tag(
        ScopeTarget::Entity(target),
        c.symbols.tag("SourceSeen").unwrap()
    ));
}
#[test]
fn typed_warhead_uses_the_normal_armor_damage_pipeline() {
    let input = INPUT
        .replace(
            "Eff_DealDamage(Self,10)",
            "Eff_DealDamage(Self,10,Warhead=Half)",
        )
        .replace("Events=SawSource", "Vitality.Armor=Metal\nEvents=SawSource")
        + "\n[Armor:Metal]\n[Warhead:Half]\nVerses=Metal(50%)\n";
    let c = compile_ini("warhead.ini", &input).unwrap();
    let mut sim = sim(&c, map(8, 8));
    sim.step(&[spawn(&c, "Emitter", 3, 3)]).unwrap();
    let source = sim.entities().next().unwrap();
    sim.step(&[
        Command::Despawn { entity: source },
        spawn(&c, "Exposed", 3, 3),
    ])
    .unwrap();
    let target = sim.entities().next().unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(target), Some((95, 100)));
}

#[test]
fn refresh_state_changes_hash_even_when_entities_and_counters_match() {
    let c = compile_ini("tile.ini", INPUT).unwrap();
    let mut a = sim(&c, map(8, 8));
    let mut b = sim(&c, map(8, 8));
    a.step(&[spawn(&c, "Emitter", 3, 3)]).unwrap();
    b.step(&[spawn(&c, "Emitter", 3, 3)]).unwrap();
    let id = a.entities().next().unwrap();
    assert_eq!(Some(id), b.entities().next());
    for _ in 0..2 {
        a.step(&[]).unwrap();
        b.step(&[]).unwrap();
    }
    let counter = c.symbols.counter("Refresh").unwrap();
    let target = ScopeTarget::Entity(id);
    a.step(&[Command::AddCounter {
        target,
        counter,
        delta: 1,
    }])
    .unwrap();
    b.step(&[]).unwrap();
    a.step(&[Command::AddCounter {
        target,
        counter,
        delta: -1,
    }])
    .unwrap();
    b.step(&[]).unwrap();
    assert_eq!(a.health(id), b.health(id));
    assert_eq!(a.counter(target, counter), b.counter(target, counter));
    assert_eq!(a.active_tile_effects(), b.active_tile_effects());
    assert_ne!(a.state_hash(), b.state_hash());
}
#[test]
fn event_names_do_not_change_refresh_results() {
    fn run(input: &str) -> Vec<(Option<(i64, i64)>, usize)> {
        let c = compile_ini("rename.ini", input).unwrap();
        let mut sim = sim(&c, map(8, 8));
        sim.step(&[spawn(&c, "Emitter", 3, 3)]).unwrap();
        let id = sim.entities().next().unwrap();
        let counter = c.symbols.counter("Refresh").unwrap();
        let mut result = Vec::new();
        for frame in 2..=10 {
            let commands = if frame == 4 {
                vec![Command::AddCounter {
                    target: ScopeTarget::Entity(id),
                    counter,
                    delta: 1,
                }]
            } else {
                vec![]
            };
            sim.step(&commands).unwrap();
            result.push((sim.health(id), sim.active_tile_effects()));
        }
        result
    }
    let renamed = INPUT
        .replace("RefreshA", "ZZRefresh")
        .replace("RefreshB", "AARefresh");
    assert_eq!(run(INPUT), run(&renamed));
}

#[test]
fn different_types_on_one_tile_can_combine_damage_and_healing() {
    let input = INPUT.replace("\r\n", "\n").replace(
        "Effect=Eff_ApplyTileEffect(Self,Field)\n[Event:RefreshA]",
        "Effect=Eff_ApplyTileEffect(Self,Field),Eff_ApplyTileEffect(Self,Heal)\n[Event:RefreshA]",
    ) + "\n[ValueExpr:Heal]\nExpr=-5\n[TileEffect:Heal]\nDuration=6\nInterval=2\nSignal=HealPulse\n[Event:HealPulse]\nEvent=OnCustomSignal(HealPulse)\nGlobal=yes\n";
    for effect in [
        "Eff_DealDamage(Self,-5)",
        "Eff_DealDamage(Self,Heal)",
        "Eff_DealDamage(Self,Heal,Source=Self)",
    ] {
        let c = compile_ini("combined.ini", &format!("{input}Effect={effect}\n")).unwrap();
        let mut sim = sim(&c, map(8, 8));
        sim.step(&[spawn(&c, "Emitter", 3, 3)]).unwrap();
        let id = sim.entities().next().unwrap();
        assert_eq!(sim.active_tile_effects(), 2);
        sim.step(&[]).unwrap();
        sim.step(&[]).unwrap();
        assert_eq!(sim.health(id), Some((95, 100)));
    }
}

#[test]
fn same_frame_refresh_reorders_the_deadline_before_due_work() {
    let c = compile_ini(
        "deadline.ini",
        "[Counter:Refresh]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
         [TileEffect:Deferred]\nDuration=2\nInterval=10\nSignal=Pulse\n\
         [TileEffect:Due]\nDuration=3\nInterval=2\nSignal=Pulse\n\
         [Entity:Refreshed]\nEvents=TakeCell,RefreshCell\n\
         [Entity:InRange]\nComponents=Transform,Vitality\nVitality.MaxHP=100\nEvents=TakeDueCell\n\
         [Event:TakeCell]\nEvent=OnSpawn\nEffect=Eff_ApplyTileEffect(Self,Deferred)\n\
         [Event:TakeDueCell]\nEvent=OnSpawn\nEffect=Eff_ApplyTileEffect(Self,Due)\n\
         [Event:RefreshCell]\nEvent=OnCounterChanged(Refresh)\nEffect=Eff_ApplyTileEffect(Self,Deferred)\n\
         [Event:Pulse]\nEvent=OnCustomSignal(Pulse)\nGlobal=yes\nEffect=Eff_DealDamage(Self,10)\n",
    )
    .unwrap();
    let mut sim = sim(&c, map(64, 65));
    let mut setup: Vec<_> = (0..64)
        .flat_map(|y| (0..64).map(move |x| (x, y)))
        .map(|(x, y)| spawn(&c, "Refreshed", x, y))
        .collect();
    setup.push(spawn(&c, "InRange", 0, 64));
    sim.step(&setup).unwrap();
    let counter = c.symbols.counter("Refresh").unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let (target, emitters) = ids.split_last().unwrap();
    let refresh: Vec<_> = emitters
        .iter()
        .map(|&entity| Command::AddCounter {
            target: ScopeTarget::Entity(entity),
            counter,
            delta: 1,
        })
        .collect();
    sim.step(&[]).unwrap();
    sim.step(&refresh).unwrap();
    assert_eq!(sim.tile_effect_diagnostic(), None);
    assert_eq!(sim.health(*target), Some((90, 100)));
}

#[test]
fn tile_application_budget_rejects_the_entire_bucket() {
    let effects =
        ",Eff_ApplyTileEffect(Self,Field)".repeat(engine_sim::TILE_PLACEMENTS_PER_FRAME + 1);
    let input = format!(
        "[Tag:Committed]\n[TileEffect:Field]\nDuration=4\nInterval=2\nSignal=Pulse\n\
         [Entity:Large]\nEvents=Overload\n[Entity:Small]\nEvents=Apply\n\
         [Event:Overload]\nEvent=OnSpawn\nEffect=Eff_SetTag(Self,Committed,true){effects}\n\
         [Event:Apply]\nEvent=OnSpawn\nEffect=Eff_ApplyTileEffect(Self,Field)\n\
         [Event:Pulse]\nEvent=OnCustomSignal(Pulse)\nGlobal=yes\n"
    );
    let c = compile_ini("placement-budget.ini", &input).unwrap();
    let mut sim = sim(&c, map(2, 1));
    sim.step(&[spawn(&c, "Large", 0, 0)]).unwrap();
    let entity = sim.entities().next().unwrap();
    assert!(matches!(
        sim.diagnostics(),
        [engine_sim::Diagnostic {
            kind: engine_sim::DiagnosticKind::TilePlacementLimit,
            ..
        }]
    ));
    assert!(!sim.has_tag(
        ScopeTarget::Entity(entity),
        c.symbols.tag("Committed").unwrap()
    ));
    assert_eq!(sim.active_tile_effects(), 0);
    sim.step(&[spawn(&c, "Small", 1, 0)]).unwrap();
    assert!(sim.diagnostics().is_empty());
    assert_eq!(sim.active_tile_effects(), 1);
}

#[test]
fn tile_capacity_rejects_new_cells_but_accepts_refreshing_existing_cells() {
    let types: String = (0..4)
        .map(|id| format!("[TileEffect:Field{id}]\nDuration=50\nInterval=50\nSignal=Pulse\n"))
        .collect();
    let effects = (0..4)
        .map(|id| format!("Eff_ApplyTileEffect(Self,Field{id})"))
        .collect::<Vec<_>>()
        .join(",");
    let input = format!(
        "{types}[Tag:Committed]\n[Counter:Refresh]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
         [Entity:Holder]\nEvents=Fill,Again\n\
         [Event:Fill]\nEvent=OnSpawn\nEffect=Eff_SetTag(Self,Committed,true),{effects}\n\
         [Event:Again]\nEvent=OnCounterChanged(Refresh)\nEffect={effects}\n\
         [Event:Pulse]\nEvent=OnCustomSignal(Pulse)\nGlobal=yes\n"
    );
    let c = compile_ini("tile-capacity.ini", &input).unwrap();
    let mut sim = sim(&c, map(256, 65));
    const HOLDERS: usize = engine_sim::MAX_ACTIVE_TILE_EFFECTS / 4;
    const PER_FRAME: usize = engine_sim::TILE_PLACEMENTS_PER_FRAME / 4;
    for start in (0..HOLDERS).step_by(PER_FRAME) {
        let commands: Vec<_> = (start..start + PER_FRAME)
            .map(|i| spawn(&c, "Holder", (i % 256) as i32, (i / 256) as i32))
            .collect();
        sim.step(&commands).unwrap();
        assert!(sim.diagnostics().is_empty());
    }
    assert_eq!(
        sim.active_tile_effects(),
        engine_sim::MAX_ACTIVE_TILE_EFFECTS
    );
    let first = sim.entities().next().unwrap();
    sim.step(&[
        spawn(&c, "Holder", 0, 64),
        Command::AddCounter {
            target: ScopeTarget::Entity(first),
            counter: c.symbols.counter("Refresh").unwrap(),
            delta: 1,
        },
    ])
    .unwrap();
    assert!(matches!(
        sim.diagnostics(),
        [engine_sim::Diagnostic {
            kind: engine_sim::DiagnosticKind::TileCapacityLimit,
            ..
        }]
    ));
    let overflow = sim.entities().last().unwrap();
    assert!(!sim.has_tag(
        ScopeTarget::Entity(overflow),
        c.symbols.tag("Committed").unwrap()
    ));
    assert_eq!(
        sim.active_tile_effects(),
        engine_sim::MAX_ACTIVE_TILE_EFFECTS
    );
}
