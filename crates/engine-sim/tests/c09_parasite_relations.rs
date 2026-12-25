// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-4 C09: a foreign parasite keeps its own owner and life cycle while attached.

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{AbilityId, TemplateId, compile_ini};
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseSetup, Position, ScopeTarget, Sim,
};

const INI: &str = r#"
[Locomotor:Drive]
Mode=Ground
SpeedPerTick=0.25
[Tag:Vehicle]
[Filter:HostTargets]
AllowRelation=Enemy
RequireTags=Vehicle
[Ability:Infect]
TriggerMode=Active
CastSteps=InfectStep
[CastStep:InfectStep]
Input=Entity
Effects=Eff_ApplyStatus(Self,Parasitic),Eff_AttachEntity(Self,Target)
[Ability:Bite]
TriggerMode=Active
CastSteps=BiteStep
[CastStep:BiteStep]
Input=Entity
Effects=Eff_DealDamage(Target,10)
[Ability:Unhook]
TriggerMode=Active
Effects=Eff_DetachEntity(Self),Eff_RemoveStatus(Self,Parasitic)
[Ability:ShakeOff]
TriggerMode=Active
Effects=Eff_VisitAttachments(Self,ClearParasitic),Eff_VisitAttachments(Self,DetachOnDeath)
[Counter:Kill]
Scope=Entity
Min=0
Max=1
Initial=0
[Entity:Blocker]
OccupiesCell=yes
Vitality.MaxHP=100
[Entity:Host]
Vitality.MaxHP=100
Locomotor=Drive
Vision.Radius=6
Tags=Vehicle
Attachment.Exclusive=yes
Abilities=ShakeOff
Counters=Kill
Events=HostDeath,KillHost
[Entity:Parasite]
Vitality.MaxHP=50
Locomotor=Drive
Vision.Radius=6
Attachment.Offset=Offset3(0,0,0)
Attachment.Foreign=yes
Abilities=Infect,Unhook
Counters=Kill
Events=KillSelf
[Event:HostDeath]
Event=OnDeath
Effect=Eff_VisitAttachments(Self,ClearParasitic),Eff_VisitAttachments(Self,DetachOnDeath)
[Effect:ClearParasitic]
Op=Eff_RemoveStatus(Target,Parasitic)
[Effect:DetachOnDeath]
Op=Eff_DetachEntity(Target)
[Status:Parasitic]
Period=30
Pulse=BitePulse
[Event:BitePulse]
Event=OnCustomSignal(BitePulse)
Effect=Eff_VisitAttachmentHost(Self,BiteTarget)
[Effect:BiteTarget]
Op=Eff_DealDamage(Target,10)
[Event:KillHost]
Event=OnCounterChanged(Kill)
Effect=Eff_DealDamage(Self,1000)
[Event:KillSelf]
Event=OnCounterChanged(Kill)
Effect=Eff_DealDamage(Self,1000)
"#;

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..16)
                .flat_map(|y| {
                    (0..16).map(move |x| {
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

fn pos(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn setup() -> (Sim, engine_schema::Symbols) {
    let compiled = compile_ini("c09.ini", INI).unwrap();
    let s = compiled.symbols;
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
    (sim, s)
}

fn spawn(sim: &mut Sim, template: TemplateId, house: u32, at: (i32, i32)) -> EntityId {
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(house),
        position: pos(at.0, at.1),
    }])
    .unwrap();
    sim.entities().find(|id| !before.contains(id)).unwrap()
}

fn request_targeted(
    sim: &mut Sim,
    house: HouseId,
    caster: EntityId,
    ability: AbilityId,
    target: EntityId,
) -> bool {
    sim.step(&[Command::RequestAbility {
        house,
        caster: caster.into(),
        ability,
    }])
    .unwrap();
    let Some(cast) = sim
        .cast_sessions(caster)
        .into_iter()
        .find(|s| s.ability == ability)
        .map(|s| s.id)
    else {
        return false;
    };
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house,
        caster: caster.into(),
        cast,
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    true
}

#[test]
fn foreign_parasite_stays_exclusive_and_ejects_on_host_death() {
    let (mut sim, s) = setup();
    let host = spawn(&mut sim, s.template("Host").unwrap(), 0, (5, 5));
    let a = spawn(&mut sim, s.template("Parasite").unwrap(), 1, (6, 5));
    let b = spawn(&mut sim, s.template("Parasite").unwrap(), 1, (8, 8));
    let infect = s.ability("Infect").unwrap();
    assert!(request_targeted(&mut sim, HouseId(1), a, infect, host));
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.spatial_pose(a),
        sim.spatial_pose(host),
        "parasite follows host"
    );
    let _ = request_targeted(&mut sim, HouseId(1), b, infect, host);
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_ne!(
        sim.spatial_pose(b),
        sim.spatial_pose(host),
        "host exclusive"
    );
    assert_ne!(sim.owner(a), sim.owner(host));
    let hp = sim.health(host).unwrap().0;
    for _ in 0..64 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.health(host).unwrap().0 < hp, "parasite damages host");
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![host],
        target: CellCoord { x: 9, y: 5 },
        append: false,
    }])
    .unwrap();
    for _ in 0..40 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.spatial_pose(a), sim.spatial_pose(host));
    assert!(sim.is_alive(a));
    assert_eq!(sim.health(a), Some((50, 50)), "host damage stays on host");
    let unhook = s.ability("Unhook").unwrap();
    let before_diag = sim.ability_diagnostics().len();
    sim.step(&[Command::RequestAbility {
        house: HouseId(1),
        caster: a.into(),
        ability: unhook,
    }])
    .unwrap();
    assert_eq!(
        sim.spatial_pose(a),
        sim.spatial_pose(host),
        "attached actor cannot cast"
    );
    assert!(
        sim.ability_diagnostics()[before_diag..]
            .iter()
            .any(|d| format!("{:?}", d.kind).contains("InvalidCaster"))
    );
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: host.into(),
        ability: s.ability("ShakeOff").unwrap(),
    }])
    .unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_ne!(
        sim.spatial_pose(a),
        sim.spatial_pose(host),
        "host clears attached relation"
    );
    assert_eq!(
        sim.status_count(a),
        Some(0),
        "clearing removes the attached status"
    );
    let spot = sim.spatial_pose(a).unwrap().position.cell_floor();
    sim.step(&[Command::Move {
        house: HouseId(1),
        entities: vec![a],
        target: CellCoord {
            x: spot.x - 2,
            y: spot.y,
        },
        append: false,
    }])
    .unwrap();
    for _ in 0..10 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.owner(a) == Some(HouseId(1)));
    let _ = request_targeted(&mut sim, HouseId(1), a, infect, host);
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.spatial_pose(a),
        sim.spatial_pose(host),
        "cleared host can be infected again"
    );
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(host),
        counter: s.counter("Kill").unwrap(),
        delta: 1,
    }])
    .unwrap();
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.is_alive(host));
    assert!(sim.is_alive(a), "parasite ejects when host dies");
    assert_eq!(
        sim.owner(a),
        Some(HouseId(1)),
        "parasite keeps its original owner"
    );
    let pose = sim
        .spatial_pose(a)
        .expect("ejected parasite occupies a cell");
    assert_ne!(pose.position.cell_floor(), CellCoord { x: 9, y: 5 });
    assert_eq!(
        sim.status_count(a),
        Some(0),
        "host death clears the attached status"
    );
    let replacement = spawn(&mut sim, s.template("Host").unwrap(), 0, (9, 5));
    assert_ne!(replacement, host, "reused slot carries a fresh generation");
    assert!(
        sim.is_alive(a),
        "old parasite is not bound to the reused host"
    );
    let c = spawn(&mut sim, s.template("Parasite").unwrap(), 1, (9, 6));
    let _ = request_targeted(&mut sim, HouseId(1), c, infect, replacement);
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.spatial_pose(c),
        sim.spatial_pose(replacement),
        "new host accepts a fresh relation"
    );
    assert_ne!(sim.spatial_pose(a), sim.spatial_pose(replacement));
}

#[test]
fn host_and_parasite_dying_in_one_frame_retire_cleanly() {
    let (mut sim, s) = setup();
    let host = spawn(&mut sim, s.template("Host").unwrap(), 0, (5, 5));
    let a = spawn(&mut sim, s.template("Parasite").unwrap(), 1, (6, 5));
    let _ = request_targeted(&mut sim, HouseId(1), a, s.ability("Infect").unwrap(), host);
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    let kill = s.counter("Kill").unwrap();
    sim.step(&[
        Command::AddCounter {
            target: ScopeTarget::Entity(host),
            counter: kill,
            delta: 1,
        },
        Command::AddCounter {
            target: ScopeTarget::Entity(a),
            counter: kill,
            delta: 1,
        },
    ])
    .unwrap();
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.is_alive(host));
    assert!(!sim.is_alive(a));
}

#[test]
fn trapped_parasite_dies_with_host_when_no_exit_exists() {
    let (mut sim, s) = setup();
    let host = spawn(&mut sim, s.template("Host").unwrap(), 0, (0, 0));
    let blocker = s.template("Blocker").unwrap();
    let _ = spawn(&mut sim, blocker, 0, (1, 0));
    let _ = spawn(&mut sim, blocker, 0, (0, 1));
    let _ = spawn(&mut sim, blocker, 0, (1, 1));
    let a = spawn(&mut sim, s.template("Parasite").unwrap(), 1, (5, 5));
    let infect = s.ability("Infect").unwrap();
    let _ = request_targeted(&mut sim, HouseId(1), a, infect, host);
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(host),
        counter: s.counter("Kill").unwrap(),
        delta: 1,
    }])
    .unwrap();
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.is_alive(host));
    assert!(
        !sim.is_alive(a),
        "without an exit the attached parasite shares host death"
    );
}

#[test]
fn foreign_without_offset_is_rejected_at_initialization() {
    let mut ini = INI.to_string();
    ini.push_str("\n[Entity:BadForeign]\nAttachment.Foreign=yes\n");
    let bad = compile_ini("c09-bad.ini", &ini).unwrap();
    // The bad template is still declared, so runtime initialization must reject it.
    let res = Sim::try_new_on_map(
        bad.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    );
    assert!(res.is_err());
}
