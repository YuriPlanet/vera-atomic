// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-4 C10: water-only grapple, periodic crush and sonar release primitives.

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{AbilityId, TemplateId, compile_ini};
use engine_sim::{AbilityTarget, Command, EntityId, HouseId, HouseSetup, Position, Sim};

const INI: &str = r#"
[Locomotor:Sea]
Mode=Ground
SpeedPerTick=0.25
Surfaces=Water
SpeedByLand=Water(1)
[Tag:Ship]
[Tag:Organic]
[Tag:Machine]
[Tag:Sonar]
[Counter:Kill]
Scope=Entity
Min=0
Max=1
Initial=0
[Filter:EnemyShips]
AllowRelation=Enemy
RequireTags=Ship
[Filter:OrganicShips]
AllowRelation=Enemy
RequireTags=Ship,Organic
[Filter:MachineShips]
AllowRelation=Enemy
RequireTags=Ship,Machine
[Filter:EnemySquids]
AllowRelation=Enemy
RequireTags=Squid
[SearchArea:ContactOrganic]
Radius=0.25
MaxTargets=1
TargetFilter=OrganicShips
[SearchArea:ContactMachine]
Radius=0.25
MaxTargets=1
TargetFilter=MachineShips
[SearchArea:SonarClear]
Radius=3
MaxTargets=16
TargetFilter=EnemySquids
[SearchArea:SonarDetach]
Radius=3
MaxTargets=16
TargetFilter=EnemySquids
[Effect:CrushOrganic]
Op=Eff_DealDamage(Target,20)
[Effect:CrushMachine]
Op=Eff_DealDamage(Target,10)
[Effect:ClearSquid]
Op=Eff_RemoveStatus(Target,Grappling)
[Effect:DetachSquid]
Op=Eff_DetachEntity(Target)
[Ability:Grapple]
TriggerMode=Active
CastSteps=GrappleStep
[CastStep:GrappleStep]
Input=Entity
TargetFilter=EnemyShips
Effects=Eff_ApplyStatus(Self,Grappling),Eff_AttachEntity(Self,Target)
[Ability:SonarBlast]
TriggerMode=Active
CastSteps=SonarStep
[CastStep:SonarStep]
Input=Cell
Effects=Eff_SearchArea(TargetCell,SonarClear,ClearSquid),Eff_SearchArea(TargetCell,SonarDetach,DetachSquid)
[Status:Grappling]
Period=30
Pulse=CrushPulse
[Event:CrushPulse]
Event=OnCustomSignal(CrushPulse)
Effect=Eff_SearchArea(Self,ContactOrganic,CrushOrganic),Eff_SearchArea(Self,ContactMachine,CrushMachine)
[Entity:Squid]
Vitality.MaxHP=40
Locomotor=Sea
Vision.Radius=2
Attachment.Offset=Offset3(0,0,0)
Attachment.Foreign=yes
Tags=Squid
Counters=Kill
Events=KillSelf
Abilities=Grapple
[Entity:OrganicShip]
Vitality.MaxHP=100
Locomotor=Sea
Vision.Radius=4
Tags=Ship,Organic
Counters=Kill
Events=HostDeath,KillHost
[Entity:MetalShip]
Vitality.MaxHP=100
Locomotor=Sea
Vision.Radius=4
Tags=Ship,Machine
Counters=Kill
Events=HostDeath,KillHost
[Entity:Dolphin]
Vitality.MaxHP=60
Locomotor=Sea
Vision.Radius=4
Tags=Sonar
Abilities=SonarBlast
[Event:HostDeath]
Event=OnDeath
Effect=Eff_VisitAttachments(Self,ClearSquid),Eff_VisitAttachments(Self,DetachSquid)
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
                                land_type: 3,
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
    let compiled = compile_ini("c10.ini", INI).unwrap();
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

fn request_entity(
    sim: &mut Sim,
    house: HouseId,
    caster: EntityId,
    ability: AbilityId,
    target: EntityId,
) {
    sim.step(&[Command::RequestAbility {
        house,
        caster: caster.into(),
        ability,
    }])
    .unwrap();
    let cast = sim
        .cast_sessions(caster)
        .into_iter()
        .find(|s| s.ability == ability)
        .expect("cast")
        .id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house,
        caster: caster.into(),
        cast,
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
}

fn request_cell(
    sim: &mut Sim,
    house: HouseId,
    caster: EntityId,
    ability: AbilityId,
    cell: CellCoord,
) {
    sim.step(&[Command::RequestAbility {
        house,
        caster: caster.into(),
        ability,
    }])
    .unwrap();
    let cast = sim
        .cast_sessions(caster)
        .into_iter()
        .find(|s| s.ability == ability)
        .expect("cast")
        .id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house,
        caster: caster.into(),
        cast,
        target: AbilityTarget::Cell(cell),
    }])
    .unwrap();
}

fn ticks(sim: &mut Sim, n: usize) {
    for _ in 0..n {
        sim.step(&[]).unwrap();
    }
}

#[test]
fn squid_crushes_organic_harder_and_sonar_releases_only_enemy_grapples() {
    let (mut sim, s) = setup();
    let organic = spawn(&mut sim, s.template("OrganicShip").unwrap(), 0, (5, 5));
    let metal = spawn(&mut sim, s.template("MetalShip").unwrap(), 0, (6, 5));
    let squid = spawn(&mut sim, s.template("Squid").unwrap(), 1, (8, 8));
    let squid2 = spawn(&mut sim, s.template("Squid").unwrap(), 1, (9, 8));
    let grapple = s.ability("Grapple").unwrap();
    request_entity(&mut sim, HouseId(1), squid, grapple, organic);
    request_entity(&mut sim, HouseId(1), squid2, grapple, metal);
    ticks(&mut sim, 3);
    assert_eq!(sim.spatial_pose(squid), sim.spatial_pose(organic));
    assert_eq!(sim.spatial_pose(squid2), sim.spatial_pose(metal));
    ticks(&mut sim, 31);
    let organic_hp = sim.health(organic).unwrap().0;
    let metal_hp = sim.health(metal).unwrap().0;
    assert_eq!(organic_hp, 80, "one pulse crushes organic hull for 20");
    assert_eq!(metal_hp, 90, "one pulse crushes machine hull for 10");

    let dolphin = spawn(&mut sim, s.template("Dolphin").unwrap(), 0, (5, 6));
    request_cell(
        &mut sim,
        HouseId(0),
        dolphin,
        s.ability("SonarBlast").unwrap(),
        CellCoord { x: 5, y: 5 },
    );
    ticks(&mut sim, 3);
    assert_eq!(sim.status_count(squid), Some(0));
    assert_eq!(sim.status_count(squid2), Some(0));
    assert_ne!(sim.spatial_pose(squid), sim.spatial_pose(organic));
    assert!(sim.is_alive(squid) && sim.is_alive(squid2));
    let after = (sim.health(organic).unwrap().0, sim.health(metal).unwrap().0);
    ticks(&mut sim, 70);
    assert_eq!(
        (sim.health(organic).unwrap().0, sim.health(metal).unwrap().0),
        after,
        "released squid stop crushing"
    );
    let at = sim.spatial_pose(squid).unwrap().position.cell_floor();
    sim.step(&[Command::Move {
        house: HouseId(1),
        entities: vec![squid],
        target: CellCoord {
            x: at.x - 2,
            y: at.y,
        },
        append: false,
    }])
    .unwrap();
    ticks(&mut sim, 12);
    assert_ne!(
        sim.spatial_pose(squid).unwrap().position.cell_floor(),
        at,
        "released squid moves again"
    );
}

#[test]
fn friendly_sonar_does_not_release_and_sinking_host_ejects_squid() {
    let (mut sim, s) = setup();
    let ship = spawn(&mut sim, s.template("OrganicShip").unwrap(), 0, (5, 5));
    let squid = spawn(&mut sim, s.template("Squid").unwrap(), 1, (8, 8));
    request_entity(
        &mut sim,
        HouseId(1),
        squid,
        s.ability("Grapple").unwrap(),
        ship,
    );
    ticks(&mut sim, 3);
    let friendly = spawn(&mut sim, s.template("Dolphin").unwrap(), 1, (5, 6));
    request_cell(
        &mut sim,
        HouseId(1),
        friendly,
        s.ability("SonarBlast").unwrap(),
        CellCoord { x: 5, y: 5 },
    );
    ticks(&mut sim, 3);
    assert_eq!(
        sim.status_count(squid),
        Some(1),
        "friendly sonar leaves grapple intact"
    );
    assert_eq!(sim.spatial_pose(squid), sim.spatial_pose(ship));
    sim.step(&[Command::AddCounter {
        target: engine_sim::ScopeTarget::Entity(ship),
        counter: s.counter("Kill").unwrap(),
        delta: 1,
    }])
    .unwrap();
    ticks(&mut sim, 4);
    assert!(!sim.is_alive(ship));
    assert!(sim.is_alive(squid), "sinking host ejects attached squid");
    assert_eq!(sim.status_count(squid), Some(0));
    assert_eq!(sim.owner(squid), Some(HouseId(1)));
}
