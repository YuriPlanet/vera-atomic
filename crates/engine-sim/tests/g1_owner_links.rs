// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Ownership leases and irreversible transfer across existing entities.

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{AbilityTarget, Command, EntityId, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

const RULES: &str = "
[Entity:Agent]
Abilities=Lease,Claim,Release
Vitality.MaxHP=100
[Ability:Lease]
TriggerMode=Active
CastSteps=Pick
[CastStep:Pick]
Input=Entity
Effects=Eff_BindOwner(Target,Self,Replace)
[Ability:Claim]
TriggerMode=Active
CastSteps=Take
[CastStep:Take]
Input=Entity
Effects=Eff_ClaimOwner(Target,OwnerHouse)
[Ability:Release]
TriggerMode=Active
Effects=Eff_ReleaseOwners(Self)
";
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

fn spawn(sim: &mut Sim, symbols: &Symbols, h: u32, cell: CellCoord) -> EntityId {
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Spawn {
        template: symbols.template("Agent").unwrap(),
        house: HouseId(h),
        position: center(cell),
    }])
    .unwrap();
    sim.entities().find(|id| !before.contains(id)).unwrap()
}

fn setup(policy: &str) -> (Sim, Symbols, [EntityId; 4]) {
    let c = compile_ini("links.ini", &RULES.replace("Replace", policy)).unwrap();
    let mut sim = Sim::try_new_on_map(
        c.rules,
        (0..3)
            .map(|i| HouseSetup {
                side: i,
                alliance: i,
            })
            .collect(),
        map(),
    )
    .unwrap();
    let ids = std::array::from_fn(|i| {
        spawn(
            &mut sim,
            &c.symbols,
            [0, 1, 1, 2][i],
            CellCoord {
                x: i as i32 + 1,
                y: 1,
            },
        )
    });
    (sim, c.symbols, ids)
}
fn issue(sim: &mut Sim, s: &Symbols, caster: EntityId, name: &str, target: EntityId) {
    let house = sim.owner(caster).unwrap();
    sim.step(&[Command::RequestAbility {
        house,
        caster: caster.into(),
        ability: s.ability(name).unwrap(),
    }])
    .unwrap();
    if name != "Release" {
        let cast = sim
            .cast_sessions(caster)
            .into_iter()
            .find(|op| Some(op.ability) == s.ability(name))
            .unwrap()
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
}
#[test]
fn replace_and_release_preserve_the_previous_lease_on_invalid_input() {
    let (mut sim, s, [a, b, c, d]) = setup("Replace");
    issue(&mut sim, &s, a, "Lease", b);
    assert_eq!(sim.owner(b), Some(HouseId(0)), "{:?}", sim.diagnostics());
    issue(&mut sim, &s, d, "Lease", b);
    assert_eq!(sim.owner_link_count(d), 0);
    assert_eq!(sim.owner_link_count(a), 1, "{:?}", sim.diagnostics());
    issue(&mut sim, &s, a, "Lease", c);
    assert_eq!(sim.owner(b), Some(HouseId(1)));
    assert_eq!(sim.owner(c), Some(HouseId(0)));
    issue(&mut sim, &s, a, "Release", c);
    assert_eq!(sim.owner(c), Some(HouseId(1)));
    assert!(!sim.owner_bound(c));
}
#[test]
fn permanent_claim_replaces_the_lease_even_when_owner_is_unchanged() {
    for same in [true, false] {
        let (mut sim, s, [a, b, c, d]) = setup("2");
        issue(&mut sim, &s, a, "Lease", b);
        issue(&mut sim, &s, a, "Lease", c);
        issue(&mut sim, &s, a, "Lease", d);
        assert_eq!(sim.owner(d), Some(HouseId(2)));
        assert_eq!(sim.owner_link_count(a), 2);
        let permanent = if same { a } else { d };
        issue(&mut sim, &s, permanent, "Claim", b);
        assert_eq!(sim.owner_link_count(a), 1, "{:?}", sim.diagnostics());
        sim.step(&[Command::Despawn { entity: a }]).unwrap();
        assert_eq!(sim.owner(c), Some(HouseId(1)));
        assert_eq!(sim.owner(b), Some(HouseId(if same { 0 } else { 2 })));
        assert!(sim.owner_bound(b));
        sim.step(&[Command::Despawn { entity: b }]).unwrap();
        let new = spawn(&mut sim, &s, 1, CellCoord { x: 2, y: 1 });
        assert!(!sim.owner_bound(new));
        assert_eq!(sim.owner_link_count(new), 0);
    }
}
