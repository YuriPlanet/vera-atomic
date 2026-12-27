// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A contact cast must reach the selected occupied cell, not a neighbouring tile.
use engine_map::{CellCoord, StaticMap, SurfaceId, SurfaceNode, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{AbilityTarget, Command, EntityId, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

const INI: &str = r#"
[Locomotor:Walk]
Mode=Ground
SpeedPerTick=0.125
[Entity:Visitor]
SubCellSlots=3
Locomotor=Walk
Abilities=Enter
Vitality.MaxHP=40
[Entity:Host]
Footprint=Rect(2,2)
Vitality.MaxHP=100
[Filter:Facility]
AllowRelation=Enemy
RequireTags=Host
[Ability:Enter]
TriggerMode=Active
CastSteps=Contact
[CastStep:Contact]
Context=yes
Input=Entity
Approach=Enter
TargetFilter=Facility
Effects=Eff_TransferOwner(Target,CasterHouse),Eff_DestroyEntity(Self)
"#;
fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..8).map(move |x| {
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

fn pos(x: i64, y: i64) -> Position {
    Position {
        x: SimFixed::from_bits((x << 32) + (1 << 31)),
        y: SimFixed::from_bits((y << 32) + (1 << 31)),
    }
}

fn setup(ini: &str, x: i64, y: i64) -> (Sim, Symbols, EntityId, EntityId) {
    let c = compile_ini("contact", ini).unwrap();
    let s = c.symbols;
    let mut sim = Sim::try_new_on_map(
        c.rules,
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
        map(),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: s.template("Visitor").unwrap(),
            house: HouseId(0),
            position: pos(x, y),
        },
        Command::Spawn {
            template: s.template("Host").unwrap(),
            house: HouseId(1),
            position: pos(4, 3),
        },
    ])
    .unwrap();
    let actor = sim
        .entities()
        .find(|&e| sim.owner(e) == Some(HouseId(0)))
        .unwrap();
    let host = sim
        .entities()
        .find(|&e| sim.owner(e) == Some(HouseId(1)))
        .unwrap();
    (sim, s, actor, host)
}
fn begin(sim: &mut Sim, s: &Symbols, actor: EntityId, host: EntityId) {
    let house = HouseId(0);
    let ability = s.ability("Enter").unwrap();
    assert_eq!(sim.context_cast(house, actor, host), Some(ability));
    sim.step(&[Command::RequestAbility {
        house,
        caster: actor.into(),
        ability,
    }])
    .unwrap();
    let cast = sim.cast_sessions(actor)[0].id;
    sim.step(&[Command::SelectAbilityTarget {
        house,
        caster: actor.into(),
        cast,
        stage: 0,
        attempt: 0,
        target: AbilityTarget::Entity(host),
    }])
    .unwrap();
}
fn occupied(sim: &Sim, x: i32, y: i32) -> bool {
    sim.debug_node_occupied(SurfaceNode {
        surface: SurfaceId(0),
        cell: CellCoord { x, y },
    })
}
#[test]
fn enter_walks_through_near_footprint_before_committing_and_releases_the_visitor_lease() {
    for (x, y) in [(3, 3), (1, 4), (6, 5), (5, 6)] {
        let (mut sim, s, actor, host) = setup(INI, x, y);
        let mut last = sim.position(actor).unwrap();
        begin(&mut sim, &s, actor, host);
        let mut inside = false;
        for _ in 0..80 {
            let Some(p) = sim.position(actor) else { break };
            assert_eq!(sim.owner(host), Some(HouseId(1)));
            let cell = p.cell_floor();
            if (4..6).contains(&cell.x) && (3..5).contains(&cell.y) {
                assert!(occupied(&sim, cell.x, cell.y));
                inside = true;
            }
            assert!(p.x.to_bits().abs_diff(last.x.to_bits()) <= (1 << 29) + 1);
            assert!(p.y.to_bits().abs_diff(last.y.to_bits()) <= (1 << 29) + 1);
            last = p;
            sim.step(&[]).unwrap();
        }
        assert!(
            inside,
            "{x},{y} last={last:?} {:?} {:?}",
            sim.ability_diagnostics(),
            sim.cast_sessions(actor)
        );
        assert!(!sim.is_alive(actor));
        assert_eq!(sim.owner(host), Some(HouseId(0)));
        assert!(!occupied(&sim, x as i32, y as i32));
        assert!(occupied(&sim, 4, 3));
        sim.step(&[Command::Despawn { entity: host }]).unwrap();
        for x in 0..8 {
            for y in 0..8 {
                assert!(!occupied(&sim, x, y), "{x},{y}")
            }
        }
    }
}

#[test]
fn cancel_or_lose_host_mid_entry_returns_to_the_reserved_subcell_without_consumption() {
    for despawn in [false, true] {
        let (mut sim, s, actor, host) = setup(INI, 3, 3);
        let start = sim.position(actor).unwrap();
        begin(&mut sim, &s, actor, host);
        for _ in 0..16 {
            if sim.position(actor).unwrap().cell_floor().x == 4 {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.position(actor).unwrap().cell_floor().x, 4);
        assert!(occupied(&sim, 3, 3));
        sim.step(&[if despawn {
            Command::Despawn { entity: host }
        } else {
            Command::Stop {
                house: HouseId(0),
                entities: vec![actor],
            }
        }])
        .unwrap();
        for _ in 0..20 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.position(actor), Some(start));
        assert_eq!(sim.owner(host), (!despawn).then_some(HouseId(1)));
        assert!(sim.cast_sessions(actor).is_empty());
        assert!(occupied(&sim, 3, 3));
        assert_eq!(occupied(&sim, 4, 3), !despawn);
    }
}

#[test]
fn adjacent_action_does_not_enter_and_approach_is_strongly_typed() {
    let (mut sim, s, actor, host) =
        setup(&INI.replace("Approach=Enter", "Approach=Adjacent"), 3, 3);
    begin(&mut sim, &s, actor, host);
    assert_eq!(sim.owner(host), Some(HouseId(0)));
    assert!(!sim.is_alive(actor));
    for bad in ["ApproachAdjacent=yes", "Approach=Jump", "Approach=true"] {
        assert!(compile_ini("invalid", &INI.replace("Approach=Enter", bad)).is_err());
    }
}
