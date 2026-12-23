// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{
    AbilityDiagnosticKind, AbilityTarget, CastPhase, Command, HouseId, HouseSetup, Position,
    ScopeTarget, Sim,
};
use std::sync::Arc;

fn position(x: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits(1 << 31),
    }
}
fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..4)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    )
}

#[test]
fn stale_selected_entity_is_cleared_before_delayed_payment() {
    let ini = "[Counter:Credits]\nScope=House\nMin=0\nMax=100\nInitial=0\n[Tag:Marked]\n[Entity:Caster]\nAbilities=Cast\n[Entity:Victim]\n[Ability:Cast]\nTriggerMode=Active\nCostMode=PayOnCast\nCost=Credits(10)\nCooldown=10\nCastSteps=Pick\n[CastStep:Pick]\nInput=Entity\nEffects=Eff_SetTag(Target,Marked,true)\n";
    let compiled = compile_ini("target-stale.ini", ini).unwrap();
    let caster_template = compiled.symbols.template("Caster").unwrap();
    let victim_template = compiled.symbols.template("Victim").unwrap();
    let credits = compiled.symbols.counter("Credits").unwrap();
    let marked = compiled.symbols.tag("Marked").unwrap();
    let ability = compiled.rules.templates()[caster_template.0 as usize].abilities[0];
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: caster_template,
            house: HouseId(0),
            position: position(0),
        },
        Command::Spawn {
            template: victim_template,
            house: HouseId(0),
            position: position(1),
        },
    ])
    .unwrap();
    let entities: Vec<_> = sim.entities().collect();
    let (caster, victim) = (entities[0], entities[1]);
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability,
    }])
    .unwrap();
    let cast = sim.cast_sessions(caster).into_iter().next().unwrap().id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: caster.into(),
        cast,
        target: AbilityTarget::Entity(victim),
    }])
    .unwrap();
    assert!(
        sim.cast_sessions(caster)
            .into_iter()
            .next()
            .unwrap()
            .selected
            .is_some()
    );
    sim.step(&[
        Command::Despawn { entity: victim },
        Command::Spawn {
            template: victim_template,
            house: HouseId(0),
            position: position(1),
        },
        Command::AddCounter {
            target: ScopeTarget::House(HouseId(0)),
            counter: credits,
            delta: 10,
        },
    ])
    .unwrap();
    let replacement = sim
        .entities()
        .find(|&id| sim.position(id) == Some(position(1)))
        .unwrap();
    assert_ne!(victim, replacement);
    let session = sim.cast_sessions(caster).into_iter().next().unwrap();
    assert_eq!(session.phase, CastPhase::WaitingForTarget);
    assert!(session.selected.is_none());
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), credits),
        Some(10)
    );
    assert!(sim.ability_cooldown_until(caster, ability).is_none());
    assert!(!sim.has_tag(ScopeTarget::Entity(replacement), marked));
    assert!(
        sim.ability_diagnostics()
            .iter()
            .any(|d| d.kind == AbilityDiagnosticKind::InvalidTarget)
    );
}
