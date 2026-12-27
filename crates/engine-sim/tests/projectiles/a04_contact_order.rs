// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-4 A04: direct surface contact stays on its deck after the occupant leaves.

use engine_map::{CellCoord, StaticMap, SurfaceId, SurfaceNode, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseSetup, Position, Sim, SurfaceTarget,
};
use std::sync::Arc;

const Q: i64 = 1_i64 << 32;
const QUARTER: i64 = 1_i64 << 30;

const RULES: &str = r#"
[SurfaceSpan:Deck]
SurfaceId=7
From=2,2
To=4,2
Height=2
LandType=Clear
[Effect:Direct]
Op=Eff_DealDamage(Target,20)
[SearchArea:Here]
Radius=0.05
MaxTargets=1
[SearchArea:DeckRange]
Radius=20
Layer=Ground
SurfaceId=7
[Ability:FireDeck]
SearchArea=DeckRange
TriggerMode=Auto
Cooldown=100
Effects=Direct,Eff_SearchArea(TargetCell,Here,Direct)
[Entity:Tower]
Vision.Radius=10
Abilities=FireDeck
[Entity:Tank]
Vitality.MaxHP=100
[Entity:Boat]
Vitality.MaxHP=100
"#;

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..6)
                .flat_map(|y| {
                    (0..6).map(move |x| {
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

fn local(cell: CellCoord, qx: i64, qy: i64) -> Position {
    Position {
        x: SimFixed::from_bits(i64::from(cell.x) * Q + qx),
        y: SimFixed::from_bits(i64::from(cell.y) * Q + qy),
    }
}

fn spawn_surface(
    sim: &mut Sim,
    template: engine_schema::TemplateId,
    house: u32,
    position: Position,
    surface: u16,
) -> EntityId {
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[Command::SpawnOnSurface {
        template,
        house: HouseId(house),
        position,
        surface_id: surface,
    }])
    .unwrap();
    sim.entities().find(|id| !before.contains(id)).unwrap()
}

#[test]
fn emptied_bridge_deck_never_falls_through_to_a_boat_below() {
    let compiled = compile_ini("a04.ini", RULES).unwrap();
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
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Spawn {
        template: s.template("Tower").unwrap(),
        house: HouseId(0),
        position: local(CellCoord { x: 0, y: 0 }, 2 * QUARTER, 2 * QUARTER),
    }])
    .unwrap();
    let tower = sim.entities().find(|id| !before.contains(id)).unwrap();
    let deck_cell = CellCoord { x: 2, y: 2 };
    let deck_center = local(deck_cell, 2 * QUARTER, 2 * QUARTER);
    let tank = spawn_surface(&mut sim, s.template("Tank").unwrap(), 1, deck_center, 7);
    let boat = spawn_surface(&mut sim, s.template("Boat").unwrap(), 1, deck_center, 0);
    let target = AbilityTarget::Surface(SurfaceTarget {
        node: SurfaceNode {
            surface: SurfaceId(7),
            cell: deck_cell,
        },
        position: deck_center,
    });
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![tower],
        target,
    }])
    .unwrap();
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(tank), Some((80, 100)));
    assert_eq!(sim.health(boat), Some((100, 100)));

    sim.step(&[Command::Despawn { entity: tank }]).unwrap();
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![tower],
        target,
    }])
    .unwrap();
    for _ in 0..10 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.health(boat),
        Some((100, 100)),
        "empty deck remains the selected surface and the boat below is untouched"
    );
    assert!(sim.surface_enabled(SurfaceNode {
        surface: SurfaceId(7),
        cell: deck_cell,
    }));
}
