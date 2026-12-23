// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Pure INI. No hidden units or static buildings are placed for the player.
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{AbilityCaster, AbilityTarget, CastId};
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

fn map(land_type: u8) -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..144)
                .flat_map(|x| {
                    (0..144).map(move |y| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type,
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

fn setup_raw(ini: &str) -> (Sim, Symbols) {
    setup_alliance(ini, 1)
}
fn setup_alliance(ini: &str, other: u32) -> (Sim, Symbols) {
    let compiled = compile_ini("house.ini", ini).unwrap();
    let sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: other,
            },
        ],
        map(if ini.contains("KnownLandTypes=") {
            3
        } else {
            0
        }),
    )
    .unwrap();
    (sim, compiled.symbols)
}

const SCAN: &str = r#"
[FogOfWar]
Enabled=yes
ShareAllianceVision=no
[Counter:Grant]
Scope=House
Min=0
Max=1
Initial=1
[Ability:Scan]
Subject=House
TriggerMode=Active
StartCondition=Cond_ValueGTE(Counter(OwnerHouse,Grant),1)
Cost=Grant(1)
CostMode=PayOnCast
Cooldown=4
CastSteps=Pick
[CastStep:Pick]
Input=Cell
Effects=Eff_SendFlight(Carrier,Member,8)

[Locomotor:Transit]
Mode=Flight
SpeedPerTick=0.25
PreferredHeight=3
LiftRate=0.125
GroundContact=HoverClamp
[Entity:Carrier]
Locomotor=Transit
Container.Capacity=8
[Entity:Member]
Vitality.MaxHP=50
[Entity:Reserve]
OccupiesCell=no
"#;
fn issue(symbols: &Symbols, owner: u32, claim: u32) -> Command {
    Command::RequestAbility {
        house: HouseId(owner),
        caster: AbilityCaster::House(HouseId(claim)),
        ability: symbols.ability("Scan").unwrap(),
    }
}
fn select(owner: u32, claim: u32, cast: CastId) -> Command {
    Command::SelectAbilityTarget {
        house: HouseId(owner),
        caster: AbilityCaster::House(HouseId(claim)),
        cast,
        stage: 0,
        attempt: 0,
        target: AbilityTarget::Cell(CellCoord { x: 4, y: 4 }),
    }
}
fn cast_id(sim: &Sim, i: u32) -> CastId {
    let casts = sim.cast_sessions(AbilityCaster::House(HouseId(i)));
    assert_eq!(casts.len(), 1);
    casts[0].id
}

#[test]
fn one_group_uses_nine_slots_or_none() {
    for free in [8, 9] {
        let (mut sim, s) = setup_raw(SCAN);
        let fill = |i: usize| Command::Spawn {
            template: s.template("Reserve").unwrap(),
            house: HouseId(1),
            position: Position {
                x: SimFixed::from_bits((((i % 144) as i64) << 32) + (1 << 31)),
                y: SimFixed::from_bits((((i / 144) as i64) << 32) + (1 << 31)),
            },
        };
        for batch in (0..20000 - free).map(fill).collect::<Vec<_>>().chunks(250) {
            sim.step(batch).unwrap();
        }
        sim.step(&[issue(&s, 0, 0), issue(&s, 1, 1)]).unwrap();
        sim.step(&[
            select(0, 0, cast_id(&sim, 0)),
            select(1, 1, cast_id(&sim, 1)),
        ])
        .unwrap();
        let spawned = if free == 9 { 9 } else { 0 };
        assert_eq!(
            sim.entities().count(),
            20000 - free + spawned,
            "{:?}",
            sim.diagnostics()
        );
        let stock = |h| {
            sim.counter(ScopeTarget::House(HouseId(h)), s.counter("Grant").unwrap())
                .unwrap()
        };
        assert_eq!(stock(0) + stock(1), if free == 9 { 1 } else { 2 });
        if free == 9 {
            let host = sim
                .entities()
                .find(|&e| sim.template(e) == s.template("Carrier"))
                .unwrap();
            assert_eq!(sim.container_templates(host).count(), 8);
            assert!(
                sim.entities()
                    .filter(|&e| sim.template(e) == s.template("Member"))
                    .all(|e| sim.spatial_pose(e).is_none())
            );
        }
    }
}

#[test]
fn explored_water_rejects_without_disclosing_unseen_ground() {
    let ini = SCAN.replace(
        "Input=Cell",
        "Input=Cell\nKnownLandTypes=Clear,Road\nSearchRadius=4",
    );
    for all_known in [true, false] {
        let (mut sim, s) = setup_raw(&ini.replace(
            "Enabled=yes",
            if all_known {
                "Enabled=no"
            } else {
                "Enabled=yes"
            },
        ));
        sim.step(&[issue(&s, 0, 0)]).unwrap();
        let cast = cast_id(&sim, 0);
        sim.step(&[select(0, 0, cast)]).unwrap();
        assert_eq!(sim.entities().count(), if all_known { 0 } else { 9 });
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), s.counter("Grant").unwrap()),
            Some(i64::from(all_known))
        );
        if all_known {
            assert_eq!(cast_id(&sim, 0), cast);
        }
    }
}

#[test]
fn flyby_observes_from_aircraft_and_withdraws_at_playable_edge() {
    let script = SCAN
        .replace(
            "Eff_SendFlight(Carrier,Member,8)",
            "Eff_SendFlight(Carrier)",
        )
        .replace("Container.Capacity=8", "Events=TakeOff")
        + r#"
[Event:TakeOff]
Event=OnSpawn
Effect=Eff_ApplyStatus(Self,Lens)
[Status:Lens]
Pulse=Photo
Period=16
[Event:Photo]
Event=OnCustomSignal(Photo)
Condition=Cond_InPassRange(Self,20)
Effect=Eff_RevealArea(Self,6,16)
"#;
    let (mut sim, s) = setup_raw(&script);
    sim.step(&[issue(&s, 0, 0)]).unwrap();
    sim.step(&[select(0, 0, cast_id(&sim, 0))]).unwrap();
    let flight = sim.entities().next().unwrap();
    let from = sim.position(flight).unwrap().cell_floor();
    assert_eq!(from, CellCoord { x: 143, y: 4 });
    let goal = CellCoord { x: 4, y: 4 };
    let mut sampled = false;
    for _ in 0..650 {
        sim.step(&[]).unwrap();
        if let Some(p) = sim.position(flight) {
            let at = p.cell_floor();
            if sim.fog_at(HouseId(0), at) == Some(engine_sim::FogCell::Visible) {
                assert!(at.x <= 24);
                sampled = true;
            }
            assert_ne!(
                sim.fog_at(HouseId(1), at),
                Some(engine_sim::FogCell::Visible)
            );
        }
    }
    assert!(sampled);
    assert_eq!(sim.entities().count(), 0, "{:?}", sim.position(flight));
    assert_eq!(sim.fog_at(HouseId(0), goal), Some(engine_sim::FogCell::Fog));
}

fn drops(passes: u8) -> String {
    SCAN.replace(
        "Eff_SendFlight(Carrier,Member,8)",
        &format!("Eff_SendFlight(Carrier,Member,8,{passes})"),
    )
    .replace(
        "Container.Capacity=8",
        "Container.Capacity=8\nEvents=TakeOff",
    ) + r#"
[Locomotor:Float]
Mode=Ballistic
SpeedPerTick=0.03125
GroundContact=LandToGrid
LandingRadius=2
[Event:TakeOff]
Event=OnSpawn
Effect=Eff_ApplyStatus(Self,Discharge)
[Status:Discharge]
Pulse=Drop
Period=3
[Event:Drop]
Event=OnCustomSignal(Drop)
Condition=Cond_InPassRange(Self,4)
Effect=Eff_ReleaseAirborne(Self,Float,0.5)
[Entity:Block]
Footprint=Rect(10,4)
"#
}
#[test]
fn blocked_exits_consume_one_attempt_per_pass() {
    for unblock in [true, false] {
        let (mut sim, s) = setup_raw(&drops(5));
        sim.step(&[Command::Spawn {
            template: s.template("Block").unwrap(),
            house: HouseId(1),
            position: Position {
                x: SimFixed::from_bits(133 << 31),
                y: SimFixed::from_bits(139 << 31),
            },
        }])
        .unwrap();
        let block = sim.entities().next().unwrap();
        sim.step(&[issue(&s, 0, 0)]).unwrap();
        let mut request = select(0, 0, cast_id(&sim, 0));
        if let Command::SelectAbilityTarget { target, .. } = &mut request {
            *target = AbilityTarget::Cell(CellCoord { x: 71, y: 71 });
        }
        sim.step(&[request]).unwrap();
        let host = sim
            .entities()
            .find(|&e| sim.template(e) == s.template("Carrier"))
            .unwrap();
        let mut inside = false;
        let mut entries = 0;
        let mut removed = false;
        for _ in 0..3500 {
            let Some(position) = sim.position(host) else {
                break;
            };
            let near = (position.cell_floor().x - 71).abs() <= 4;
            if !inside && near {
                entries += 1;
            }
            inside = near;
            if unblock && !removed && entries == 4 {
                assert_eq!(sim.container_templates(host).count(), 8);
                sim.step(&[Command::Despawn { entity: block }]).unwrap();
                removed = true;
            } else {
                sim.step(&[]).unwrap();
            }
        }
        assert_eq!(
            entries,
            if unblock { 4 } else { 5 },
            "{:?} {:?}",
            sim.position(host),
            sim.diagnostics()
        );
        assert_eq!(
            sim.entities().count(),
            if unblock { 8 } else { 1 },
            "{:?}",
            sim.diagnostics()
        );
    }
}

#[test]
fn invalid_manifests_are_rejected_before_simulation() {
    for invalid in [
        SCAN.replace("Capacity=8", "Capacity=7"),
        SCAN.replace("Member,8", "Member,8,0"),
        SCAN.replace("Member,8", "Member,8,255"),
        SCAN.replace("Member,8", "Member,65"),
        SCAN.replace("Member,8", "Carrier,2"),
        drops(1).replace("Self,Float", "Self,Transit"),
        drops(1).replace("Float,0.5", "Float,-1"),
    ] {
        assert!(compile_ini("invalid.ini", &invalid).is_err(), "{invalid}");
    }
}

#[test]
fn shootdown_keeps_only_members_already_under_canopy() {
    let source = drops(5).replace("Events=TakeOff", "Vitality.MaxHP=50\nEvents=TakeOff,Fatal")
        + r#"
[Counter:Trigger]
Initial=0
Scope=Entity
Min=0
Max=1
[Event:Fatal]
Event=OnCounterChanged(Trigger)
Effect=Eff_DealDamage(Self,100)
"#;
    for released in [0, 1] {
        let (mut sim, s) = setup_raw(&source);
        sim.step(&[issue(&s, 0, 0)]).unwrap();
        sim.step(&[select(0, 0, cast_id(&sim, 0))]).unwrap();
        let host = sim
            .entities()
            .find(|&e| sim.template(e) == s.template("Carrier"))
            .unwrap();
        for _ in 0..650 {
            if sim.container_templates(host).count() == 8 - released {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.container_templates(host).count(), 8 - released);
        let survivors: Vec<_> = sim
            .entities()
            .filter(|&e| sim.delivery_age(e).is_some())
            .collect();
        assert_eq!(survivors.len(), released);
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::Entity(host),
            counter: s.counter("Trigger").unwrap(),
            delta: 1,
        }])
        .unwrap();
        assert_eq!(sim.entities().collect::<Vec<_>>(), survivors);
        for _ in 0..140 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.entities().collect::<Vec<_>>(), survivors);
        for id in survivors {
            assert_eq!(sim.delivery_age(id), None);
        }
    }
}
