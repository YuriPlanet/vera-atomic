// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::LandType;

#[test]
fn mixed_beach_formation_fills_the_nearest_legal_slot_in_either_selection_order() {
    // src/unit.cpp::Can_Enter_Cell distinguishes Float and Hover on beaches.
    // Both start on water. Only the second mover can use the beach row.
    let c = compile_ini(
        "beach-formation.ini",
        "
[Pathfinding]
GroupFormation=PreserveOffset
[Locomotor:Boat]
Mode=Ground
SpeedPerTick=0.5
Surfaces=Water
[Locomotor:LandingCraft]
Mode=Ground
SpeedPerTick=0.5
Surfaces=Water|Beach
SpeedByLand=Beach(0.75)
[Entity:Ship]
Locomotor=Boat
[Entity:Transport]
Locomotor=LandingCraft
",
    )
    .unwrap();
    let map = StaticMap::from_cells(
        (0..2)
            .flat_map(|y| {
                (0..6).map(move |x| {
                    let land = if y == 0 && x > 0 {
                        LandType::Beach
                    } else {
                        LandType::Water
                    };
                    (
                        coord(x, y),
                        TerrainCell {
                            ramp: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                            land_type: land as u8,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let map = Arc::new(map);
    let house = HouseId(0);
    let spawn = |name, n| Command::Spawn {
        house,
        template: c.symbols.template(name).unwrap(),
        position: position(n, n),
    };
    let start = |reverse| {
        let mut sim = Sim::try_new_on_map(
            c.rules.clone(),
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map.clone(),
        )
        .unwrap();
        sim.step(&[spawn("Ship", 0), spawn("Transport", 1)])
            .unwrap();
        let mut entities: Vec<_> = sim.entities().collect();
        if reverse {
            entities.reverse();
        }
        // The anchor takes (5,1). The other unit's translated offset (6,2)
        // is off-map, forcing the formation matcher to offer (5,0) first.
        sim.step(&[Command::Move {
            house,
            entities,
            target: coord(5, 1),
            append: false,
        }])
        .unwrap();
        assert_eq!(sim.movement_work().orders_accepted, 1);
        sim
    };
    let (mut a, mut b) = (start(false), start(true));
    assert_eq!(a.state_hash(), b.state_hash());
    for _ in 0..64 {
        a.step(&[]).unwrap();
        b.step(&[]).unwrap();
        assert_eq!(a.state_hash(), b.state_hash());
    }
    for (name, row) in [("Ship", 1), ("Transport", 0)] {
        let id = a
            .entities()
            .find(|&id| a.template(id) == c.symbols.template(name))
            .unwrap();
        assert_eq!(a.position(id), Some(position(5, row)), "{name}");
        assert_eq!(a.movement_status(id).unwrap().arrivals, 1, "{name}");
    }
}
