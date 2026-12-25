// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-4 A03/B05: one hit pre-state across instant, projectile and forced-cell
//! inputs; tracking termination policies preserve generations and single hits.

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseSetup, Position, PresentationEvent,
    ScopeTarget, Sim,
};
use std::sync::Arc;

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..12)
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
        .unwrap(),
    )
}

fn at(x: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits(1 << 31),
    }
}

const RULES: &str = r#"
[Warhead:Hit]
[Tag:Targetable]
[Counter:ReachCount]
Scope=Global
Min=0
Max=10
Initial=0
[Counter:TimeoutCount]
Scope=Global
Min=0
Max=10
Initial=0
[SearchArea:Acquire]
Radius=12
[Filter:Enemy]
AllowRelation=Enemy
RequireTags=Targetable
[SearchArea:BlastArea]
Radius=0
Layer=Ground
SurfaceId=0
MaxTargets=8
[Effect:BlastHit]
Op=Eff_DealDamage(Target,25,Warhead=Hit)
[Ability:Instant]
TriggerMode=Auto
SearchArea=Acquire
TargetFilter=Enemy
Cooldown=100
Effects=Eff_DealDamage(Target,25,Warhead=Hit)
[Ability:Flight]
TriggerMode=Auto
SearchArea=Acquire
TargetFilter=Enemy
Cooldown=100
Effects=Eff_SpawnEntity(Shot)
[Ability:Ground]
TriggerMode=Auto
SearchArea=Acquire
TargetFilter=Enemy
Cooldown=100
Effects=Eff_SearchArea(TargetCell,BlastArea,BlastHit)
[Locomotor:Shell]
Mode=Ballistic
SpeedPerTick=0.5
Lifetime=30
[Entity:InstantShooter]
Vitality.MaxHP=100
Vision.Radius=12
Abilities=Instant
[Entity:FlightShooter]
Vitality.MaxHP=100
Vision.Radius=12
Abilities=Flight
[Entity:GroundShooter]
Vitality.MaxHP=100
Vision.Radius=12
Abilities=Ground
[Entity:Victim]
Vitality.MaxHP=100
Tags=Targetable
[Entity:Shot]
Locomotor=Shell
Events=Reach,Timeout
[Event:Reach]
Event=OnReachTarget
Effect=Eff_DealDamage(Target,25,Warhead=Hit),Eff_AddCounter(Global,ReachCount,1),Eff_DestroyEntity(Self)
[Event:Timeout]
Event=OnMotionTimeout
Effect=Eff_AddCounter(Global,TimeoutCount,1),Eff_DestroyEntity(Self)
"#;

fn setup() -> (Sim, Symbols) {
    let compiled = compile_ini("a03.ini", RULES).unwrap();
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
    (sim, compiled.symbols)
}

fn spawn(sim: &mut Sim, s: &Symbols, name: &str, house: u32, x: i32) -> EntityId {
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Spawn {
        template: s.template(name).unwrap(),
        house: HouseId(house),
        position: at(x),
    }])
    .unwrap();
    sim.entities().find(|id| !before.contains(id)).unwrap()
}

#[test]
fn instant_projectile_and_forced_cell_all_hit_the_same_target_once() {
    // Instant direct shot.
    {
        let (mut sim, s) = setup();
        sim.set_presentation_enabled(true);
        let shooter = spawn(&mut sim, &s, "InstantShooter", 0, 2);
        let victim = spawn(&mut sim, &s, "Victim", 1, 8);
        let mut fired = None;
        let mut hits = Vec::new();
        for _ in 0..20 {
            for event in sim.presentation_events() {
                match event {
                    PresentationEvent::WeaponFired {
                        source,
                        target,
                        aim,
                        ..
                    } if *source == shooter => {
                        fired = Some((*target, aim.position.cell_floor()));
                    }
                    PresentationEvent::DamageApplied {
                        entity,
                        previous,
                        current,
                        ..
                    } => hits.push((*entity, *previous, *current)),
                    _ => {}
                }
            }
            if sim.health(victim).unwrap().0 < 100 {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(fired, Some((Some(victim), CellCoord { x: 8, y: 0 })));
        assert_eq!(sim.health(victim), Some((75, 100)));
        assert_eq!(hits, vec![(victim, 100, 75)]);
    }
    // Flying projectile reports a real launch, arrival location and one hit.
    {
        let (mut sim, s) = setup();
        sim.set_presentation_enabled(true);
        let shooter = spawn(&mut sim, &s, "FlightShooter", 0, 2);
        let victim = spawn(&mut sim, &s, "Victim", 1, 8);
        let mut launched = None;
        let mut arrived = None;
        let mut hits = Vec::new();
        for _ in 0..80 {
            for event in sim.presentation_events() {
                match event {
                    PresentationEvent::ProjectileLaunched {
                        projectile,
                        source,
                        target,
                        aim,
                        ..
                    } if *source == shooter => {
                        launched = Some((*projectile, *target, aim.cell_floor()));
                    }
                    PresentationEvent::ProjectileArrived {
                        projectile,
                        pose,
                        target,
                        ..
                    } => {
                        arrived = Some((*projectile, *target, pose.position.cell_floor()));
                    }
                    PresentationEvent::DamageApplied {
                        entity,
                        previous,
                        current,
                        ..
                    } => hits.push((*entity, *previous, *current)),
                    _ => {}
                }
            }
            if sim.health(victim).unwrap().0 < 100 {
                break;
            }
            sim.step(&[]).unwrap();
        }
        let (projectile, target, aim) = launched.expect("projectile launched");
        assert_eq!(target, Some(victim));
        assert_eq!(aim, CellCoord { x: 8, y: 0 });
        let (arrived_projectile, arrived_target, arrived_cell) =
            arrived.expect("projectile arrived");
        assert_eq!(arrived_projectile, projectile);
        assert_eq!(arrived_target, Some(victim));
        assert_eq!(arrived_cell, CellCoord { x: 8, y: 0 });
        assert_eq!(sim.health(victim), Some((75, 100)));
        assert_eq!(hits, vec![(victim, 100, 75)]);
    }
    // Forced empty-cell attack uses the same splash target and damages once.
    {
        let (mut sim, s) = setup();
        sim.set_presentation_enabled(true);
        let shooter = spawn(&mut sim, &s, "GroundShooter", 0, 2);
        let victim = spawn(&mut sim, &s, "Victim", 1, 8);
        sim.step(&[Command::ForceAttack {
            house: HouseId(0),
            entities: vec![shooter],
            target: AbilityTarget::Cell(CellCoord { x: 8, y: 0 }),
        }])
        .unwrap();
        let mut hits = Vec::new();
        for _ in 0..10 {
            for event in sim.presentation_events() {
                if let PresentationEvent::DamageApplied {
                    entity,
                    previous,
                    current,
                    ..
                } = event
                {
                    hits.push((*entity, *previous, *current));
                }
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.health(victim), Some((75, 100)));
        assert_eq!(hits, vec![(victim, 100, 75)]);
    }
}

fn tracking_case(expire: bool) -> (Sim, Symbols, EntityId, EntityId, EntityId) {
    let rules = if expire {
        RULES.replace(
            "SpeedPerTick=0.5\nLifetime=30",
            "SpeedPerTick=0.5\nLifetime=30\nHoming=yes\nExpireOnTargetLoss=yes",
        )
    } else {
        RULES.replace(
            "SpeedPerTick=0.5\nLifetime=30",
            "SpeedPerTick=0.5\nLifetime=30\nHoming=yes",
        )
    };
    let compiled = compile_ini("b05.ini", &rules).unwrap();
    let s = compiled.symbols;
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
    let shooter = spawn(&mut sim, &s, "FlightShooter", 0, 2);
    let victim = spawn(&mut sim, &s, "Victim", 1, 8);
    let mut shot = None;
    for _ in 0..30 {
        sim.step(&[]).unwrap();
        if let Some(entity) = sim
            .entities()
            .find(|&id| sim.template(id) == s.template("Shot"))
        {
            shot = Some(entity);
            break;
        }
    }
    let shot = shot.expect("projectile spawned");
    (sim, s, shooter, victim, shot)
}

#[test]
fn target_loss_expires_or_freezes_without_hitting_a_reused_slot() {
    for expire in [true, false] {
        let (mut sim, s, _shooter, victim, shot) = tracking_case(expire);
        sim.step(&[Command::Despawn { entity: victim }]).unwrap();
        let replacement = spawn(&mut sim, &s, "Victim", 1, 8);
        let reach = s.counter("ReachCount").unwrap();
        let timeout = s.counter("TimeoutCount").unwrap();
        for _ in 0..80 {
            sim.step(&[]).unwrap();
            if !sim.is_alive(shot) {
                break;
            }
        }
        assert!(!sim.is_alive(shot), "expire={expire}");
        assert_eq!(sim.health(replacement), Some((100, 100)));
        if expire {
            assert_eq!(sim.counter(ScopeTarget::Global, timeout), Some(1));
            assert_eq!(sim.counter(ScopeTarget::Global, reach), Some(0));
        } else {
            assert_eq!(sim.counter(ScopeTarget::Global, timeout), Some(0));
        }
    }
}
