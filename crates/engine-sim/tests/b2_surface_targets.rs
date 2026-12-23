// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-3 B2: explicit layered surface targets, exact points, and span invalidation.

use engine_map::{CellCoord, StaticMap, SurfaceId, SurfaceNode, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{AbilityId, Symbols, compile_ini};
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseSetup, Position, PresentationEvent,
    RenderAimTarget, ScopeTarget, Sim, SurfaceTarget, WeaponDiagnosticKind,
};
use std::collections::BTreeSet;
use std::sync::Arc;

const Q: i64 = 1_i64 << 32;
const QUARTER: i64 = 1_i64 << 30;

fn map(width: i32, height: i32) -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..height)
                .flat_map(|y| {
                    (0..width).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                                land_type: 0,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    )
}

fn point(x: i64, y: i64) -> Position {
    Position {
        x: SimFixed::from_bits(x),
        y: SimFixed::from_bits(y),
    }
}

fn local(cell: CellCoord, qx: i64, qy: i64) -> Position {
    point(i64::from(cell.x) * Q + qx, i64::from(cell.y) * Q + qy)
}

fn deck_point() -> Position {
    local(CellCoord { x: 2, y: 2 }, QUARTER, 3 * QUARTER)
}

fn fire_tower(kind: &str, target: AbilityTarget) -> (Sim, EntityId, EntityId) {
    let (mut sim, symbols) = setup(WEAPONS, 6, 6, 2);
    let tower = spawn_cell(&mut sim, &symbols, kind, 0, 0, 0);
    let deck_victim = spawn_surface(&mut sim, &symbols, "Victim", 0, deck_center(), 7);
    let ground_victim = spawn_surface(&mut sim, &symbols, "Victim", 0, ground_center(), 0);
    sim.step(&[force(tower, target)]).unwrap();
    fire_until(&mut sim, 3);
    (sim, deck_victim, ground_victim)
}

fn deck_center() -> Position {
    local(CellCoord { x: 2, y: 2 }, 2 * QUARTER, 2 * QUARTER)
}

fn ground_center() -> Position {
    local(CellCoord { x: 1, y: 1 }, 2 * QUARTER, 2 * QUARTER)
}

fn target(surface: u16, cell: CellCoord, position: Position) -> AbilityTarget {
    AbilityTarget::Surface(SurfaceTarget {
        node: SurfaceNode {
            surface: SurfaceId(surface),
            cell,
        },
        position,
    })
}

fn spawn_at(
    sim: &mut Sim,
    symbols: &Symbols,
    template: &str,
    house: u32,
    position: Position,
) -> EntityId {
    let before: BTreeSet<_> = sim.entities().collect();
    sim.step(&[Command::Spawn {
        template: symbols.template(template).unwrap(),
        house: HouseId(house),
        position,
    }])
    .unwrap();
    sim.entities()
        .find(|id| !before.contains(id))
        .expect("spawned entity")
}

fn spawn_cell(
    sim: &mut Sim,
    symbols: &Symbols,
    template: &str,
    house: u32,
    x: i32,
    y: i32,
) -> EntityId {
    spawn_at(
        sim,
        symbols,
        template,
        house,
        point(
            i64::from(x) * Q + (1_i64 << 31),
            i64::from(y) * Q + (1_i64 << 31),
        ),
    )
}

fn spawn_surface(
    sim: &mut Sim,
    symbols: &Symbols,
    template: &str,
    house: u32,
    position: Position,
    surface: u16,
) -> EntityId {
    let before: BTreeSet<_> = sim.entities().collect();
    sim.step(&[Command::SpawnOnSurface {
        template: symbols.template(template).unwrap(),
        house: HouseId(house),
        position,
        surface_id: surface,
    }])
    .unwrap();
    sim.entities()
        .find(|id| !before.contains(id))
        .expect("spawned surface entity")
}

fn force(shooter: EntityId, target: AbilityTarget) -> Command {
    Command::ForceAttack {
        house: HouseId(0),
        entities: vec![shooter],
        target,
    }
}

fn aim(sim: &Sim, shooter: EntityId) -> Option<RenderAimTarget> {
    let mut result = None;
    sim.visit_render_entities(|view| {
        if view.entity == shooter {
            result = view.aim_target();
        }
    });
    result
}

fn setup(rules: &str, width: i32, height: i32, houses: u32) -> (Sim, Symbols) {
    let compiled = compile_ini("b2.ini", rules).unwrap();
    let setups = (0..houses)
        .map(|alliance| HouseSetup { side: 0, alliance })
        .collect();
    (
        Sim::try_new_on_map(compiled.rules, setups, map(width, height)).unwrap(),
        compiled.symbols,
    )
}

const WEAPONS: &str = "\
[SurfaceSpan:Deck]
SurfaceId=7
From=2,2
To=4,2
Height=2
LandType=Clear
[SurfaceSpan:Side]
SurfaceId=8
From=0,4
To=0,4
Height=1
LandType=Clear
[Counter:CloseDeck]
Scope=Entity
Min=0
Max=1
Initial=0
[Counter:OpenDeck]
Scope=Entity
Min=0
Max=1
Initial=0
[Counter:CloseSide]
Scope=Entity
Min=0
Max=1
Initial=0
[Counter:OpenSide]
Scope=Entity
Min=0
Max=1
Initial=0
[Event:CloseDeck]
Event=OnCounterChanged(CloseDeck)
Effect=Eff_SetSurfaceSpan(Deck,false,Reject)
[Event:OpenDeck]
Event=OnCounterChanged(OpenDeck)
Effect=Eff_SetSurfaceSpan(Deck,true,Reject)
[Event:CloseSide]
Event=OnCounterChanged(CloseSide)
Effect=Eff_SetSurfaceSpan(Side,false,Reject)
[Event:OpenSide]
Event=OnCounterChanged(OpenSide)
Effect=Eff_SetSurfaceSpan(Side,true,Reject)
[Entity:Switch]
OccupiesCell=no
Counters=CloseDeck,OpenDeck,CloseSide,OpenSide
Events=CloseDeck,OpenDeck,CloseSide,OpenSide
[Entity:Tower]
Abilities=FireAny
[Entity:DeckTower]
Abilities=FireDeck
[Entity:GroundTower]
Abilities=FireGround
[Entity:ShortTower]
Abilities=FireShort
[Entity:Victim]
Vitality.MaxHP=100
[Effect:Direct]
Op=Eff_DealDamage(Target,20)
[SearchArea:Here]
Radius=0.05
MaxTargets=1
[SearchArea:AnyRange]
Radius=20
[SearchArea:DeckRange]
Radius=20
Layer=Ground
SurfaceId=7
[SearchArea:GroundRange]
Radius=20
Layer=Ground
SurfaceId=0
[SearchArea:ShortRange]
Radius=1.2
[Ability:FireAny]
SearchArea=AnyRange
TriggerMode=Auto
Cooldown=100
Effects=Direct,Eff_SearchArea(TargetCell,Here,Direct)
[Ability:FireDeck]
SearchArea=DeckRange
TriggerMode=Auto
Cooldown=100
Effects=Direct,Eff_SearchArea(TargetCell,Here,Direct)
[Ability:FireGround]
SearchArea=GroundRange
TriggerMode=Auto
Cooldown=100
Effects=Direct,Eff_SearchArea(TargetCell,Here,Direct)
[Ability:FireShort]
SearchArea=ShortRange
TriggerMode=Auto
Cooldown=100
Effects=Direct,Eff_SearchArea(TargetCell,Here,Direct)
";

fn fire_until(sim: &mut Sim, frames: usize) {
    for _ in 0..frames {
        sim.step(&[]).unwrap();
    }
}

#[test]
fn surface_weapon_carries_exact_point_layer_and_zero_surface_is_not_null() {
    let (mut sim, symbols) = setup(WEAPONS, 6, 6, 2);
    let any = spawn_cell(&mut sim, &symbols, "Tower", 0, 0, 0);
    let deck_victim = spawn_surface(&mut sim, &symbols, "Victim", 0, deck_center(), 7);
    let ground_victim = spawn_surface(&mut sim, &symbols, "Victim", 0, ground_center(), 0);
    let deck_cell = CellCoord { x: 2, y: 2 };
    let deck_target = target(7, deck_cell, deck_point());
    let deck_middle = target(7, deck_cell, deck_center());
    let ground_target = target(0, CellCoord { x: 1, y: 1 }, ground_center());
    sim.step(&[force(any, deck_target)]).unwrap();
    assert_eq!(
        sim.surface_target_pose(SurfaceTarget {
            node: SurfaceNode {
                surface: SurfaceId(7),
                cell: deck_cell
            },
            position: deck_point(),
        })
        .map(|pose| pose.surface_id),
        Some(7)
    );
    assert_eq!(
        aim(&sim, any),
        Some(RenderAimTarget::Surface(SurfaceTarget {
            node: SurfaceNode {
                surface: SurfaceId(7),
                cell: deck_cell
            },
            position: deck_point(),
        }))
    );
    fire_until(&mut sim, 3);
    assert_eq!(
        sim.health(deck_victim),
        Some((100, 100)),
        "offset point must not collapse to cell center"
    );
    assert_eq!(sim.health(ground_victim), Some((100, 100)));

    let (sim, deck_victim, ground_victim) = fire_tower("Tower", deck_middle);
    assert_eq!(sim.health(deck_victim), Some((80, 100)));
    assert_eq!(sim.health(ground_victim), Some((100, 100)));

    // SurfaceId=7 refuses a surface-0 point but SurfaceId=0 genuinely accepts it.
    let (sim, deck_victim, ground_victim) = fire_tower("DeckTower", ground_target);
    assert_eq!(sim.health(deck_victim), Some((100, 100)));
    assert_eq!(sim.health(ground_victim), Some((100, 100)));
    let (sim, deck_victim, _) = fire_tower("DeckTower", deck_middle);
    assert_eq!(sim.health(deck_victim), Some((80, 100)));
    let (sim, deck_victim, _) = fire_tower("GroundTower", deck_middle);
    assert_eq!(sim.health(deck_victim), Some((100, 100)));
    let (sim, _, ground_victim) = fire_tower("GroundTower", ground_target);
    assert_eq!(sim.health(ground_victim), Some((80, 100)));

    // Range checks use the target surface point; a far point on the same deck is out of range.
    let (mut sim, symbols) = setup(WEAPONS, 6, 6, 2);
    let tower_cell = CellCoord { x: 3, y: 2 };
    let short = spawn_surface(
        &mut sim,
        &symbols,
        "ShortTower",
        0,
        local(tower_cell, 2 * QUARTER, 2 * QUARTER),
        7,
    );
    let deck_victim = spawn_surface(&mut sim, &symbols, "Victim", 0, deck_center(), 7);
    let far_cell = CellCoord { x: 4, y: 2 };
    let far = target(7, far_cell, local(far_cell, 3 * QUARTER, 2 * QUARTER));
    sim.step(&[force(short, far)]).unwrap();
    fire_until(&mut sim, 3);
    assert_eq!(sim.health(deck_victim), Some((100, 100)));
    sim.step(&[force(short, deck_middle)]).unwrap();
    fire_until(&mut sim, 3);
    assert_eq!(sim.health(deck_victim), Some((80, 100)));
}

#[test]
fn forged_or_disabled_surface_targets_are_rejected_without_ground_fallback() {
    let (mut sim, symbols) = setup(WEAPONS, 6, 6, 2);
    let tower = spawn_cell(&mut sim, &symbols, "Tower", 0, 0, 0);
    let switch = spawn_cell(&mut sim, &symbols, "Switch", 0, 5, 5);
    let deck_cell = CellCoord { x: 2, y: 2 };
    let forged = [
        target(
            7,
            deck_cell,
            local(CellCoord { x: 3, y: 2 }, QUARTER, QUARTER),
        ),
        target(9, deck_cell, deck_point()),
        target(
            7,
            CellCoord { x: 5, y: 5 },
            local(CellCoord { x: 5, y: 5 }, QUARTER, QUARTER),
        ),
    ];
    for bad in forged {
        sim.step(&[force(tower, bad)]).unwrap();
        assert!(aim(&sim, tower).is_none());
        assert_eq!(
            sim.weapon_diagnostics()
                .last()
                .map(|diagnostic| diagnostic.kind),
            Some(WeaponDiagnosticKind::InvalidTarget)
        );
    }
    sim.step(&[force(
        tower,
        AbilityTarget::Entity(EntityId::from_wire(999).unwrap()),
    )])
    .unwrap();
    assert!(aim(&sim, tower).is_none());
    assert_eq!(
        sim.weapon_diagnostics()
            .last()
            .map(|diagnostic| diagnostic.kind),
        Some(WeaponDiagnosticKind::InvalidTarget)
    );
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(switch),
        counter: symbols.counter("CloseDeck").unwrap(),
        delta: 1,
    }])
    .unwrap();
    sim.step(&[]).unwrap();
    sim.step(&[force(tower, target(7, deck_cell, deck_point()))])
        .unwrap();
    assert!(aim(&sim, tower).is_none());
    assert_eq!(
        sim.weapon_diagnostics()
            .last()
            .map(|diagnostic| diagnostic.kind),
        Some(WeaponDiagnosticKind::InvalidTarget)
    );
}

fn toggle(symbols: &Symbols, switch: EntityId, counter: &str) -> Command {
    Command::AddCounter {
        target: ScopeTarget::Entity(switch),
        counter: symbols.counter(counter).unwrap(),
        delta: 1,
    }
}

fn order_fixture() -> (Sim, Symbols, EntityId, EntityId) {
    let (mut sim, symbols) = setup(WEAPONS, 6, 6, 2);
    let tower = spawn_cell(&mut sim, &symbols, "Tower", 0, 0, 0);
    let switch = spawn_cell(&mut sim, &symbols, "Switch", 0, 5, 5);
    (sim, symbols, tower, switch)
}

fn deck_order(sim: &mut Sim, tower: EntityId) {
    sim.step(&[force(
        tower,
        target(7, CellCoord { x: 2, y: 2 }, deck_point()),
    )])
    .unwrap();
    assert!(matches!(aim(sim, tower), Some(RenderAimTarget::Surface(_))));
}

#[test]
fn committed_disable_cancels_point_order_and_repair_does_not_revive_it() {
    let (mut sim, symbols, tower, switch) = order_fixture();
    deck_order(&mut sim, tower);
    sim.step(&[toggle(&symbols, switch, "CloseDeck")]).unwrap();
    assert!(aim(&sim, tower).is_none());
    assert!(!sim.surface_enabled(SurfaceNode {
        surface: SurfaceId(7),
        cell: CellCoord { x: 2, y: 2 }
    }));
    sim.step(&[toggle(&symbols, switch, "OpenDeck")]).unwrap();
    assert!(sim.surface_enabled(SurfaceNode {
        surface: SurfaceId(7),
        cell: CellCoord { x: 2, y: 2 }
    }));
    fire_until(&mut sim, 4);
    assert!(
        aim(&sim, tower).is_none(),
        "repair must not revive the invalidated order"
    );
}

#[test]
fn same_frame_disable_and_repair_keeps_the_order_dead() {
    let (mut sim, symbols, tower, switch) = order_fixture();
    deck_order(&mut sim, tower);
    sim.step(&[
        toggle(&symbols, switch, "CloseDeck"),
        toggle(&symbols, switch, "OpenDeck"),
    ])
    .unwrap();
    assert!(aim(&sim, tower).is_none());
    fire_until(&mut sim, 6);
    assert!(
        aim(&sim, tower).is_none(),
        "same-frame repair must not revive the order"
    );
}

#[test]
fn noop_enable_and_other_span_disable_leave_the_order_alone() {
    let (mut sim, symbols, tower, switch) = order_fixture();
    deck_order(&mut sim, tower);
    sim.step(&[toggle(&symbols, switch, "OpenDeck")]).unwrap();
    assert!(matches!(
        aim(&sim, tower),
        Some(RenderAimTarget::Surface(_))
    ));
    sim.step(&[toggle(&symbols, switch, "CloseSide")]).unwrap();
    assert!(!sim.surface_enabled(SurfaceNode {
        surface: SurfaceId(8),
        cell: CellCoord { x: 0, y: 4 }
    }));
    assert!(matches!(
        aim(&sim, tower),
        Some(RenderAimTarget::Surface(_))
    ));
    sim.step(&[toggle(&symbols, switch, "OpenDeck")]).unwrap();
    assert!(matches!(
        aim(&sim, tower),
        Some(RenderAimTarget::Surface(_))
    ));
}

const PROJECTILE: &str = "\
[SurfaceSpan:Deck]
SurfaceId=7
From=2,2
To=4,2
Height=2
LandType=Clear
[Counter:CloseDeck]
Scope=Entity
Min=0
Max=1
Initial=0
[Event:CloseDeck]
Event=OnCounterChanged(CloseDeck)
Effect=Eff_SetSurfaceSpan(Deck,false,Reject)
[Entity:Switch]
OccupiesCell=no
Counters=CloseDeck
Events=CloseDeck
[Entity:Shooter]
Abilities=Fire
[Entity:Shot]
Locomotor=Shell
Events=Reach,Timeout
[Locomotor:Shell]
Mode=Ballistic
Arc.Height=1
Arc.Frames=8
[SearchArea:Range]
Radius=20
[Ability:Fire]
SearchArea=Range
TriggerMode=Auto
Cooldown=100
Effects=Eff_SpawnEntity(Shot)
[Event:Reach]
Event=OnReachTarget
Effect=Eff_DestroyEntity(Self)
[Event:Timeout]
Event=OnMotionTimeout
Effect=Eff_DestroyEntity(Self)
";

#[test]
fn an_already_launched_projectile_keeps_flying_after_its_deck_is_disabled() {
    let (mut sim, symbols) = setup(PROJECTILE, 6, 6, 2);
    sim.set_presentation_enabled(true);
    let shooter = spawn_cell(&mut sim, &symbols, "Shooter", 0, 0, 0);
    let switch = spawn_cell(&mut sim, &symbols, "Switch", 0, 5, 5);
    sim.step(&[force(
        shooter,
        target(7, CellCoord { x: 2, y: 2 }, deck_point()),
    )])
    .unwrap();
    let shot = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("Shot"))
        .expect("projectile launched");
    sim.step(&[toggle(&symbols, switch, "CloseDeck")]).unwrap();
    assert!(
        sim.entities().any(|id| id == shot),
        "fired projectile must not be cancelled"
    );
    let mut arrived = false;
    for _ in 0..20 {
        sim.step(&[]).unwrap();
        arrived |= sim
            .presentation_events()
            .iter()
            .any(|event| matches!(event, PresentationEvent::ProjectileArrived { projectile, .. } if *projectile == shot));
        if arrived {
            break;
        }
    }
    assert!(
        arrived,
        "projectile should still reach its original target point"
    );
    assert!(!sim.entities().any(|id| id == shot));
}

const MANUAL: &str = "\
[SurfaceSpan:Deck]
SurfaceId=7
From=2,2
To=4,2
Height=2
LandType=Clear
[Counter:CloseDeck]
Scope=Entity
Min=0
Max=1
Initial=0
[Counter:OpenDeck]
Scope=Entity
Min=0
Max=1
Initial=0
[Event:CloseDeck]
Event=OnCounterChanged(CloseDeck)
Effect=Eff_SetSurfaceSpan(Deck,false,Reject)
[Event:OpenDeck]
Event=OnCounterChanged(OpenDeck)
Effect=Eff_SetSurfaceSpan(Deck,true,Reject)
[Entity:Switch]
OccupiesCell=no
Counters=CloseDeck,OpenDeck
Events=CloseDeck,OpenDeck
[Entity:Caster]
Abilities=Strike
[Entity:Victim]
Vitality.MaxHP=100
[Effect:Direct]
Op=Eff_DealDamage(Target,15)
[SearchArea:Aim]
Radius=20
Layer=Ground
SurfaceId=7
[SearchArea:Here]
Radius=0.05
MaxTargets=1
[Ability:Strike]
TriggerMode=Active
SearchArea=Aim
ChargeTime=4
Cooldown=20
CastSteps=Pick
[CastStep:Pick]
Input=Cell
Effects=Eff_SearchArea(TargetCell,Here,Direct)
";

#[test]
fn manual_cell_cast_carries_surface_point_and_rejects_the_wrong_layer() {
    let (mut sim, symbols) = setup(MANUAL, 6, 6, 2);
    let caster = spawn_cell(&mut sim, &symbols, "Caster", 0, 0, 0);
    let victim = spawn_surface(&mut sim, &symbols, "Victim", 1, deck_center(), 7);
    let ability: AbilityId = symbols.ability("Strike").unwrap();
    let cast_once = |sim: &mut Sim, target: AbilityTarget| {
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: caster.into(),
            ability,
        }])
        .unwrap();
        for _ in 0..4 {
            sim.step(&[]).unwrap();
        }
        let Some(session) = sim.cast_sessions(caster).into_iter().next() else {
            return;
        };
        sim.step(&[Command::SelectAbilityTarget {
            stage: session.stage,
            attempt: session.attempt,
            house: HouseId(0),
            caster: caster.into(),
            cast: session.id,
            target,
        }])
        .unwrap();
        for _ in 0..30 {
            sim.step(&[]).unwrap();
        }
    };
    cast_once(&mut sim, target(7, CellCoord { x: 2, y: 2 }, deck_center()));
    assert_eq!(
        sim.health(victim),
        Some((85, 100)),
        "exact surface point should be hit"
    );
    cast_once(&mut sim, target(7, CellCoord { x: 2, y: 2 }, deck_point()));
    assert_eq!(
        sim.health(victim),
        Some((85, 100)),
        "offset point must not collapse to the cell center"
    );
    cast_once(
        &mut sim,
        target(
            0,
            CellCoord { x: 2, y: 2 },
            local(CellCoord { x: 2, y: 2 }, 2 * QUARTER, 2 * QUARTER),
        ),
    );
    assert_eq!(
        sim.health(victim),
        Some((85, 100)),
        "SurfaceId=7 must reject surface 0"
    );
}

#[test]
fn committed_disable_cancels_an_unfired_manual_surface_cast_and_repair_does_not_revive() {
    let (mut sim, symbols) = setup(MANUAL, 6, 6, 2);
    let caster = spawn_cell(&mut sim, &symbols, "Caster", 0, 0, 0);
    let switch = spawn_cell(&mut sim, &symbols, "Switch", 0, 5, 5);
    let ability: AbilityId = symbols.ability("Strike").unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability,
    }])
    .unwrap();
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    let cast = sim.cast_sessions(caster)[0].id;
    sim.step(&[
        Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(0),
            caster: engine_sim::AbilityCaster::Entity(caster),
            cast,
            target: target(7, CellCoord { x: 2, y: 2 }, deck_point()),
        },
        Command::AddCounter {
            target: ScopeTarget::Entity(switch),
            counter: symbols.counter("CloseDeck").unwrap(),
            delta: 1,
        },
    ])
    .unwrap();
    assert!(
        sim.cast_sessions(caster).is_empty(),
        "disabled surface cast must be cancelled: {:?}",
        sim.cast_sessions(caster)
    );
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(switch),
        counter: symbols.counter("OpenDeck").unwrap(),
        delta: 1,
    }])
    .unwrap();
    fire_until(&mut sim, 8);
    assert!(
        sim.cast_sessions(caster).is_empty(),
        "repair must not revive the cancelled cast"
    );
}

#[test]
fn repair_cannot_resurrect_a_disabled_previous_point_between_steps() {
    let rules = MANUAL
        .replace(
            "SearchArea=Aim\nChargeTime=4\nCooldown=20\nCastSteps=Pick",
            "CastSteps=First,Pick\n[CastStep:First]\nInput=Cell",
        )
        .replace(
            "Effects=Eff_SearchArea(TargetCell,Here,Direct)",
            "CaptureArea=Here\nCaptureOrigin=Previous\nEffects=Eff_DealDamage(TargetGroup,15)",
        );
    let (mut sim, symbols) = setup(&rules, 6, 6, 2);
    let caster = spawn_cell(&mut sim, &symbols, "Caster", 0, 0, 0);
    let switch = spawn_cell(&mut sim, &symbols, "Switch", 0, 5, 5);
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability: symbols.ability("Strike").unwrap(),
    }])
    .unwrap();
    let cast = sim.cast_sessions(caster)[0].id;
    let point = target(7, CellCoord { x: 2, y: 2 }, deck_center());
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: caster.into(),
        cast,
        target: point,
    }])
    .unwrap();
    assert_eq!(sim.cast_sessions(caster)[0].stage, 1);
    let toggle = |name| Command::AddCounter {
        target: ScopeTarget::Entity(switch),
        counter: symbols.counter(name).unwrap(),
        delta: 1,
    };
    sim.step(&[toggle("CloseDeck"), toggle("OpenDeck")])
        .unwrap();
    assert!(sim.cast_sessions(caster).is_empty());
    let victim = spawn_surface(&mut sim, &symbols, "Victim", 1, deck_center(), 7);
    sim.step(&[Command::SelectAbilityTarget {
        stage: 1,
        attempt: 0,
        house: HouseId(0),
        caster: caster.into(),
        cast,
        target: point,
    }])
    .unwrap();
    assert_eq!(sim.health(victim), Some((100, 100)));
}
