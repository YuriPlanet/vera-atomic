// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-3 B4: pure INI contact-sourced ground area across a bridge seam.

use engine_map::{CellCoord, StaticMap, SurfaceId, SurfaceNode, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseSetup, Position, Sim, SurfaceTarget,
};
use std::sync::Arc;

const RULES: &str = "\
[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=2,1\nTo=4,1\nHeight=4\nLandType=Clear\n\
[SurfaceLink:WestDown]\nFrom=1,1,0\nTo=2,1,7\nEntryDirections=E\n\
[SurfaceLink:WestUp]\nFrom=2,1,7\nTo=1,1,0\nEntryDirections=W\n\
[SurfaceLink:EastDown]\nFrom=5,1,0\nTo=4,1,7\nEntryDirections=W\n\
[SurfaceLink:EastUp]\nFrom=4,1,7\nTo=5,1,0\nEntryDirections=E\n\
[Warhead:Blast]\n\
[SearchArea:ContactArea]\nRadius=2.5\nSurfaceSource=Contact\nMaxTargets=64\nSampleFootprints=yes\n\
[Effect:Blast]\nOp=Eff_DealDamage(Target,40,Warhead=Blast)\n\
[Entity:Caster]\nVitality.MaxHP=100\nAbilities=Pulse\n\
[Entity:DeckVictim]\nVitality.MaxHP=100\n\
[Entity:ShoreVictim]\nVitality.MaxHP=100\n\
[Entity:UnderVictim]\nVitality.MaxHP=100\n\
[Ability:Pulse]\nTriggerMode=Active\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Cell\nEffects=Eff_SearchArea(TargetCell,ContactArea,Blast)\n";

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..3)
                .flat_map(|y| {
                    (0..7).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                height: if x <= 1 || x >= 5 { 4 } else { 0 },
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

fn center(cell: CellCoord) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(cell.x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(cell.y) << 32) + (1 << 31)),
    }
}

fn spawn_base(sim: &mut Sim, symbols: &Symbols, template: &str, cell: CellCoord) -> EntityId {
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Spawn {
        template: symbols.template(template).unwrap(),
        house: HouseId(0),
        position: center(cell),
    }])
    .unwrap();
    sim.entities().find(|id| !before.contains(id)).unwrap()
}

fn spawn_deck(sim: &mut Sim, symbols: &Symbols, template: &str, cell: CellCoord) -> EntityId {
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[Command::SpawnOnSurface {
        template: symbols.template(template).unwrap(),
        house: HouseId(0),
        position: center(cell),
        surface_id: 7,
    }])
    .unwrap();
    sim.entities().find(|id| !before.contains(id)).unwrap()
}

struct Fixture {
    sim: Sim,
    symbols: Symbols,
    caster: EntityId,
    deck: EntityId,
    shore: EntityId,
    under: EntityId,
}

fn fixture() -> Fixture {
    let compiled = compile_ini("b4-contact-area.ini", RULES).unwrap();
    let symbols = compiled.symbols;
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    let caster = spawn_base(&mut sim, &symbols, "Caster", CellCoord { x: 1, y: 1 });
    let deck = spawn_deck(&mut sim, &symbols, "DeckVictim", CellCoord { x: 3, y: 1 });
    let shore = spawn_base(&mut sim, &symbols, "ShoreVictim", CellCoord { x: 5, y: 1 });
    let under = spawn_base(&mut sim, &symbols, "UnderVictim", CellCoord { x: 3, y: 1 });
    Fixture {
        sim,
        symbols,
        caster,
        deck,
        shore,
        under,
    }
}

fn cast(f: &mut Fixture, target: AbilityTarget) {
    f.sim
        .step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: f.caster,
            ability: f.symbols.ability("Pulse").unwrap(),
        }])
        .unwrap();
    let cast = f.sim.cast_sessions(f.caster)[0].id;
    f.sim
        .step(&[Command::SelectAbilityTarget {
            house: HouseId(0),
            caster: f.caster,
            cast,
            target,
        }])
        .unwrap();
}

#[test]
fn contact_area_casts_from_bridge_surface_and_reaches_connected_shore() {
    let mut f = fixture();
    let deck_cell = CellCoord { x: 3, y: 1 };
    cast(
        &mut f,
        AbilityTarget::Surface(SurfaceTarget {
            node: SurfaceNode {
                surface: SurfaceId(7),
                cell: deck_cell,
            },
            position: center(deck_cell),
        }),
    );
    assert_eq!(f.sim.health(f.deck), Some((60, 100)), "deck target hit");
    assert_eq!(
        f.sim.health(f.shore),
        Some((60, 100)),
        "shore reached across seam"
    );
    assert_eq!(
        f.sim.health(f.under),
        Some((100, 100)),
        "underbridge isolated"
    );
}

#[test]
fn contact_area_casts_from_shore_cell_and_reaches_connected_bridge() {
    let mut f = fixture();
    cast(&mut f, AbilityTarget::Cell(CellCoord { x: 5, y: 1 }));
    assert_eq!(
        f.sim.health(f.deck),
        Some((60, 100)),
        "bridge reached from shore"
    );
    assert_eq!(f.sim.health(f.shore), Some((60, 100)), "shore target hit");
    assert_eq!(
        f.sim.health(f.under),
        Some((100, 100)),
        "underbridge isolated"
    );
}
