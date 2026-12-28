// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-3 C2: topology relationships, generation checks and approach control.
use std::{path::Path, sync::Arc};

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{AbilityId, IniLayer, RuleSources, TemplateId, compile_layers};
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseSetup, InitialScene, Position, Sim,
};

const LAYER: &str = r#"
[Ability:SlowUnload]
@PublicBinding=yes
TriggerMode=Active
StartCondition=Transport_MountedContents
Effects=Eff_VisitContents(Self,SlowDebark)
[Effect:SlowDebark]
Op=Eff_SignalAfter(Target,Transport_Disembark,40)
[Ability:ContendLoad]
TriggerMode=Active
CastSteps=ContendLoadStep
[CastStep:ContendLoadStep]
Input=Entity
Effects=Eff_AttachEntity(Target,Self),Eff_EnterContainer(Self,Target)
[Entity:SlowHost]
Vitality.MaxHP=300
Vitality.Armor=Light
Vision.Radius=7
@Preset=YRGroundVehicle(Motion=Motion_LiftHIND)
RankProgression.Counter=Rank_Experience
Counters=Economy_StandardPrice
Container.Capacity=10
Container.SizeLimit=2
Container.NestedFire=yes
Container.SlingCapacity=1
Container.SlingSizeLimit=6
Container.SlingRange=2
Container.SlingRequireTags=Transport_VehiclePassenger
Container.SlingOffset=0,0,0
Tags=Combat_AirTarget,Transport_TroopCarrier,Transport_VehiclePassenger
Abilities=Ability_PickUpSling,Ability_ExitCarrier,Ability_ExitSling,Ability_ExitPassengers,SlowUnload,ContendLoad
"#;

fn center(at: CellCoord) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(at.x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits((i64::from(at.y) << 32) + (1_i64 << 31)),
    }
}

fn scenario() -> (Sim, engine_schema::Symbols) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../engine-client/scenarios/skirmish-pack/rules.ini");
    let sources = RuleSources::read(&path).unwrap();
    let mut layers: Vec<_> = sources.layers().collect();
    layers.push(IniLayer {
        name: "c2-topology.ini",
        text: LAYER,
    });
    let compiled = compile_layers(&layers).unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..32)
                .flat_map(|y| (0..32).map(move |x| (CellCoord { x, y }, terrain)))
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
        &InitialScene::default(),
        &[],
    )
    .unwrap();
    sim.set_presentation_enabled(true);
    (sim, compiled.symbols)
}

fn spawn(sim: &mut Sim, template: TemplateId, at: CellCoord) -> EntityId {
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: center(at),
    }])
    .unwrap();
    sim.entities()
        .find(|id| !before.contains(id))
        .expect("spawned entity")
}

fn request_targeted(sim: &mut Sim, caster: EntityId, ability: AbilityId, target: EntityId) -> bool {
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability,
    }])
    .unwrap();
    let Some(cast) = sim
        .cast_sessions(caster)
        .into_iter()
        .find(|session| session.ability == ability)
        .map(|session| session.id)
    else {
        return false;
    };
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: caster.into(),
        cast,
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    true
}

fn has_cast(sim: &Sim, caster: EntityId, ability: AbilityId) -> bool {
    sim.cast_sessions(caster)
        .iter()
        .any(|session| session.ability == ability)
}

fn load(sim: &mut Sim, host: EntityId, passenger: EntityId) -> bool {
    if sim.position(passenger).is_none() {
        return true;
    }
    let Some(ability) = sim.context_cast(HouseId(0), passenger, host) else {
        return false;
    };
    if !request_targeted(sim, passenger, ability, host) {
        return false;
    }
    for _ in 0..90 {
        sim.step(&[]).unwrap();
        if sim.position(passenger).is_none() {
            return true;
        }
    }
    false
}

fn pick_up_sling(sim: &mut Sim, host: EntityId, vehicle: EntityId) -> bool {
    let Some(ability) = sim.context_cast(HouseId(0), host, vehicle) else {
        return false;
    };
    if !request_targeted(sim, host, ability, vehicle) {
        return false;
    }
    for _ in 0..240 {
        sim.step(&[]).unwrap();
        if sim.spatial_pose(vehicle).is_some()
            && sim.spatial_pose(vehicle) == sim.spatial_pose(host)
            && sim.cast_sessions(host).is_empty()
        {
            return true;
        }
    }
    false
}

fn slung(sim: &Sim, host: EntityId, vehicle: EntityId) -> bool {
    sim.spatial_pose(vehicle).is_some() && sim.spatial_pose(vehicle) == sim.spatial_pose(host)
}

fn settle(sim: &mut Sim, entities: &[(EntityId, CellCoord)]) {
    for _ in 0..240 {
        let landed = entities.iter().all(|(entity, at)| {
            sim.spatial_pose(*entity)
                .is_some_and(|pose| pose.position.cell_floor() == *at && pose.z.to_bits() == 0)
        });
        if landed {
            return;
        }
        sim.step(&[]).unwrap();
    }
    panic!("entities did not settle on the ground");
}

#[test]
fn delayed_disembark_checks_the_original_assembly_relation() {
    let (mut sim, symbols) = scenario();
    let host = symbols.template("SlowHost").unwrap();
    let gi = symbols.template("E1").unwrap();
    let a = spawn(&mut sim, host, CellCoord { x: 10, y: 10 });
    let b = spawn(&mut sim, host, CellCoord { x: 11, y: 10 });
    let passenger = spawn(&mut sim, gi, CellCoord { x: 10, y: 12 });
    settle(
        &mut sim,
        &[
            (a, CellCoord { x: 10, y: 10 }),
            (b, CellCoord { x: 11, y: 10 }),
        ],
    );
    assert!(load(&mut sim, a, passenger));
    let slow = symbols.ability("SlowUnload").unwrap();
    let start = sim.frame();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: a.into(),
        ability: slow,
    }])
    .unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: a.into(),
        ability: symbols.ability("Ability_ExitPassengers").unwrap(),
    }])
    .unwrap();
    for _ in 0..10 {
        sim.step(&[]).unwrap();
        if sim.position(passenger).is_some() {
            break;
        }
    }
    assert!(sim.position(passenger).is_some());
    assert!(load(&mut sim, b, passenger));
    assert!(sim.frame() < start + 40, "load happened before old timer");
    while sim.frame() <= start + 42 {
        sim.step(&[]).unwrap();
        assert!(sim.position(passenger).is_none(), "old host unloaded B");
    }
    assert!(sim.spatial_pose(b).is_some());
}

#[test]
fn delayed_disembark_ignores_a_reused_passenger_slot() {
    let (mut sim, symbols) = scenario();
    let host = symbols.template("SlowHost").unwrap();
    let gi = symbols.template("E1").unwrap();
    let a = spawn(&mut sim, host, CellCoord { x: 10, y: 10 });
    let b = spawn(&mut sim, host, CellCoord { x: 11, y: 10 });
    let old = spawn(&mut sim, gi, CellCoord { x: 10, y: 12 });
    settle(
        &mut sim,
        &[
            (a, CellCoord { x: 10, y: 10 }),
            (b, CellCoord { x: 11, y: 10 }),
        ],
    );
    assert!(load(&mut sim, a, old));
    let slow = symbols.ability("SlowUnload").unwrap();
    let start = sim.frame();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: a.into(),
        ability: slow,
    }])
    .unwrap();
    sim.step(&[Command::Despawn { entity: old }]).unwrap();
    let replacement = spawn(&mut sim, gi, CellCoord { x: 11, y: 12 });
    assert_ne!(old.to_wire(), replacement.to_wire());
    assert!(load(&mut sim, b, replacement));
    assert!(sim.frame() < start + 40, "load happened before old timer");
    while sim.frame() <= start + 42 {
        sim.step(&[]).unwrap();
        assert!(
            sim.position(replacement).is_none(),
            "stale timer unloaded replacement"
        );
    }
}

#[test]
fn slung_host_rejects_further_sling_keeps_nested_crew_and_cleans_chain() {
    let (mut sim, symbols) = scenario();
    let host = symbols.template("SlowHost").unwrap();
    let gi = symbols.template("E1").unwrap();
    let first = spawn(&mut sim, host, CellCoord { x: 10, y: 10 });
    let second = spawn(&mut sim, host, CellCoord { x: 11, y: 10 });
    let third = spawn(&mut sim, host, CellCoord { x: 9, y: 10 });
    let crew = spawn(&mut sim, gi, CellCoord { x: 11, y: 12 });
    settle(
        &mut sim,
        &[
            (first, CellCoord { x: 10, y: 10 }),
            (second, CellCoord { x: 11, y: 10 }),
            (third, CellCoord { x: 9, y: 10 }),
        ],
    );
    assert!(pick_up_sling(&mut sim, first, second));
    assert!(slung(&sim, first, second));
    let pick = symbols.ability("Ability_PickUpSling").unwrap();
    assert!(sim.context_cast(HouseId(0), second, first).is_none());
    let result = sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: second.into(),
        ability: pick,
    }]);
    assert!(result.is_ok());
    assert!(!has_cast(&sim, second, pick));
    if sim.context_cast(HouseId(0), third, second).is_some() {
        assert!(!pick_up_sling(&mut sim, third, second));
    }
    assert!(slung(&sim, first, second));
    assert!(sim.spatial_pose(third).is_some());
    assert!(load(&mut sim, second, crew));
    assert!(sim.position(crew).is_none());
    assert!(slung(&sim, first, second));
    assert_ne!(
        sim.spatial_pose(third).unwrap().position.cell_floor(),
        sim.spatial_pose(first).unwrap().position.cell_floor()
    );
    sim.step(&[Command::Despawn { entity: first }]).unwrap();
    let alive: Vec<_> = sim.entities().collect();
    assert!(!alive.contains(&first));
    assert!(!alive.contains(&second));
    assert!(!alive.contains(&crew));
}

#[test]
fn a_host_with_its_own_sling_child_cannot_be_slung_above_maximum_depth() {
    let (mut sim, symbols) = scenario();
    let host = symbols.template("SlowHost").unwrap();
    let top = spawn(&mut sim, host, CellCoord { x: 10, y: 10 });
    let middle = spawn(&mut sim, host, CellCoord { x: 11, y: 10 });
    let bottom = spawn(&mut sim, host, CellCoord { x: 9, y: 10 });
    settle(
        &mut sim,
        &[
            (top, CellCoord { x: 10, y: 10 }),
            (middle, CellCoord { x: 11, y: 10 }),
            (bottom, CellCoord { x: 9, y: 10 }),
        ],
    );
    assert!(pick_up_sling(&mut sim, middle, bottom));
    assert!(slung(&sim, middle, bottom));
    let top_before = sim.spatial_pose(top).unwrap();
    let middle_before = sim.spatial_pose(middle).unwrap();
    assert!(!pick_up_sling(&mut sim, top, middle));
    assert_eq!(sim.spatial_pose(top).unwrap(), top_before);
    assert_eq!(sim.spatial_pose(middle).unwrap(), middle_before);
    assert!(slung(&sim, middle, bottom));
    assert!(!slung(&sim, top, middle));
}

#[test]
fn a_same_bucket_host_and_child_contention_is_rejected_atomically() {
    let (mut sim, symbols) = scenario();
    let host = symbols.template("SlowHost").unwrap();
    let a = spawn(&mut sim, host, CellCoord { x: 10, y: 10 });
    let b = spawn(&mut sim, host, CellCoord { x: 11, y: 10 });
    settle(
        &mut sim,
        &[
            (a, CellCoord { x: 10, y: 10 }),
            (b, CellCoord { x: 11, y: 10 }),
        ],
    );
    let pose_a = sim.spatial_pose(a).unwrap();
    let pose_b = sim.spatial_pose(b).unwrap();
    let contend = symbols.ability("ContendLoad").unwrap();
    assert!(request_targeted(&mut sim, a, contend, b));
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.position(a).is_some());
    assert!(sim.position(b).is_some());
    assert_eq!(sim.spatial_pose(a).unwrap(), pose_a);
    assert_eq!(sim.spatial_pose(b).unwrap(), pose_b);
    assert!(!slung(&sim, a, b));
    assert!(!slung(&sim, b, a));
}

#[test]
fn new_order_cancels_an_unfinished_sling_approach() {
    let (mut sim, symbols) = scenario();
    let hind = symbols.template("HIND").unwrap();
    let fv = symbols.template("FV").unwrap();
    let hind_id = spawn(&mut sim, hind, CellCoord { x: 4, y: 10 });
    let fv_id = spawn(&mut sim, fv, CellCoord { x: 10, y: 10 });
    settle(&mut sim, &[(hind_id, CellCoord { x: 4, y: 10 })]);
    let pick = symbols.ability("Ability_PickUpSling").unwrap();
    let cast = sim
        .context_cast(HouseId(0), hind_id, fv_id)
        .expect("sling context cast");
    assert_eq!(cast, pick);
    assert!(request_targeted(&mut sim, hind_id, pick, fv_id));
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert!(has_cast(&sim, hind_id, pick));
    let before_cancel = sim.spatial_pose(hind_id).unwrap().position;
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![hind_id],
        target: CellCoord { x: 4, y: 5 },
        append: false,
    }])
    .unwrap();
    sim.step(&[]).unwrap();
    assert!(!has_cast(&sim, hind_id, pick));
    for _ in 0..160 {
        sim.step(&[]).unwrap();
    }
    assert!(!slung(&sim, hind_id, fv_id));
    assert_ne!(sim.spatial_pose(hind_id).unwrap().position, before_cancel);
    assert_eq!(
        sim.spatial_pose(fv_id).unwrap().position.cell_floor(),
        CellCoord { x: 10, y: 10 }
    );
}

#[test]
fn delayed_disembark_cannot_follow_the_original_passenger_to_a_reused_host_slot() {
    for replace in [false, true] {
        let (mut sim, symbols) = scenario();
        let template = symbols.template("SlowHost").unwrap();
        let site = CellCoord { x: 10, y: 10 };
        let old = spawn(&mut sim, template, site);
        let passenger = spawn(
            &mut sim,
            symbols.template("E1").unwrap(),
            CellCoord { x: 11, y: 10 },
        );
        settle(&mut sim, &[(old, site)]);
        assert!(load(&mut sim, old, passenger));
        let issue = |caster: EntityId, name: &str| Command::RequestAbility {
            house: HouseId(0),
            caster: caster.into(),
            ability: symbols.ability(name).unwrap(),
        };
        let start = sim.frame();
        sim.step(&[issue(old, "SlowUnload")]).unwrap();
        let host = if replace {
            sim.step(&[issue(old, "Ability_ExitPassengers")]).unwrap();
            sim.step(&[]).unwrap();
            assert!(sim.position(passenger).is_some());
            sim.step(&[Command::Despawn { entity: old }]).unwrap();
            let new_host = spawn(&mut sim, template, site);
            // Only one id was freed. Its next allocation has a new generation.
            assert_ne!(new_host, old);
            assert_eq!(sim.template(old), None);
            settle(&mut sim, &[(new_host, site)]);
            assert!(load(&mut sim, new_host, passenger));
            new_host
        } else {
            old
        };
        assert!(sim.frame() < start + 40);
        while sim.frame() < start + 40 {
            assert_eq!(sim.container_templates(host).count(), 1);
            sim.step(&[]).unwrap();
        }
        for _ in 0..3 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.position(passenger).is_none(), replace);
        assert_eq!(sim.container_templates(host).count(), usize::from(replace));
        if replace {
            sim.step(&[issue(host, "Ability_ExitPassengers")]).unwrap();
            sim.step(&[]).unwrap();
            assert!(
                sim.position(passenger).is_some(),
                "a live replacement can release its own passenger"
            );
        }
    }
}
