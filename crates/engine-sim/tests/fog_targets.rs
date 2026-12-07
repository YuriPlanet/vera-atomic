// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{AbilityId, RuleKind, Symbols, compile_ini};
use engine_sim::{
    AbilityDiagnosticKind, AbilityTarget, Command, EntityId, FogCell, HouseId, HouseSetup,
    Position, RenderAimTarget, ScopeTarget, Sim, WeaponDiagnosticKind,
};
use std::sync::Arc;

const RULES: &str = "[FogOfWar]\nEnabled=yes\nShareAllianceVision=no\n\
[Counter:Credits]\nScope=House\nMin=0\nMax=100\nInitial=0\n[Tag:Marked]\n\
[Entity:Caster]\nComponents=Abilities\nAbilities=Cast,CellCast\n\
[Entity:Scout]\nVision.Radius=1\n[Entity:Victim]\nVitality.MaxHP=100\n\
[Entity:Shooter]\nWeapons.Slots=Gun\n\
[Ability:Cast]\nTriggerMode=Active\nCostMode=PayOnCast\nCost=Credits(10)\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Entity\nEffects=Eff_SetTag(Target,Marked,true)\n\
[Ability:CellCast]\nTriggerMode=Active\nCastSteps=Ground\n\
[CastStep:Ground]\nInput=Cell\nEffects=Eff_RevealArea(TargetCell,0,0)\n\
[SearchArea:Range]\nRadius=8\n[WeaponSlot:Gun]\nAbility=Fire\nSearchArea=Range\n\
[Ability:Fire]\nTriggerMode=Auto\nCooldown=30\nEffects=Eff_DealDamage(Target,1)\n";

fn setup(fog: bool) -> (Sim, Symbols, [EntityId; 4]) {
    setup_with(fog, false)
}

fn setup_with(fog: bool, cloak: bool) -> (Sim, Symbols, [EntityId; 4]) {
    let mut ini = if fog {
        RULES.to_owned()
    } else {
        RULES.replace("Enabled=yes", "Enabled=no")
    };
    if cloak {
        ini = ini.replace("[Entity:Victim]\n", "[Tag:Hidden]\n[Tag:Detector]\n[Entity:Victim]\nTags=Hidden\nVisibility.HiddenTag=Hidden\nVisibility.DetectorTag=Detector\n");
    }
    let compiled = compile_ini("fog-targets.ini", &ini).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..8)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            height: 0,
                            blocked: false,
                            edges: 15,
                            land_type: 0,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    );
    let houses = (0..2)
        .map(|alliance| HouseSetup { side: 0, alliance })
        .collect();
    let mut sim = Sim::try_new_on_map(compiled.rules, houses, map).unwrap();
    let spawn = |name, house, x: i64| Command::Spawn {
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((x << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    };
    sim.step(&[
        spawn("Caster", 0, 0),
        spawn("Shooter", 0, 1),
        spawn("Scout", 0, 4),
        spawn("Victim", 1, 5),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    (sim, compiled.symbols, ids.try_into().unwrap())
}

#[test]
fn cloaked_entity_in_visible_cell_is_not_an_authorized_explicit_target() {
    let (mut sim, symbols, [caster, shooter, _, victim]) = setup_with(true, true);
    assert_eq!(
        sim.fog_at(HouseId(0), CellCoord { x: 5, y: 0 }),
        Some(FogCell::Visible)
    );
    let cast = request(&mut sim, caster, ability_id(&symbols, "Cast"));
    select(&mut sim, caster, cast, AbilityTarget::Entity(victim));
    assert_eq!(
        sim.ability_diagnostics().last().unwrap().kind,
        AbilityDiagnosticKind::InvalidTarget
    );
    for force in [false, true] {
        let command = if force {
            Command::ForceAttack {
                house: HouseId(0),
                entities: vec![shooter],
                target: AbilityTarget::Entity(victim),
            }
        } else {
            Command::Attack {
                house: HouseId(0),
                entities: vec![shooter],
                target: victim,
            }
        };
        sim.step(&[command]).unwrap();
        assert_eq!(
            sim.weapon_diagnostics().last().unwrap().kind,
            WeaponDiagnosticKind::InvalidTarget
        );
    }
    let (mut sim, symbols, [caster, _, _, victim]) = setup_with(false, true);
    let cast = request(&mut sim, caster, ability_id(&symbols, "Cast"));
    select(&mut sim, caster, cast, AbilityTarget::Entity(victim));
    assert_eq!(
        sim.cast_sessions(caster)[0].selected,
        Some(AbilityTarget::Entity(victim))
    );
}

fn request(
    sim: &mut Sim,
    caster: EntityId,
    ability: engine_schema::AbilityId,
) -> engine_sim::CastId {
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster,
        ability,
    }])
    .unwrap();
    sim.cast_sessions(caster).into_iter().last().unwrap().id
}

fn ability_id(symbols: &Symbols, name: &str) -> AbilityId {
    AbilityId(
        symbols
            .iter()
            .find(|s| s.kind == RuleKind::Ability && s.name == name)
            .unwrap()
            .id,
    )
}

fn select(sim: &mut Sim, caster: EntityId, cast: engine_sim::CastId, target: AbilityTarget) {
    sim.step(&[Command::SelectAbilityTarget {
        house: HouseId(0),
        caster,
        cast,
        target,
    }])
    .unwrap();
}

fn aim(sim: &Sim, shooter: EntityId) -> Option<RenderAimTarget> {
    let mut result = None;
    sim.visit_render_entities(|entity| {
        if entity.entity == shooter {
            result = entity.aim_target();
        }
    });
    result
}

#[test]
fn ability_entity_selection_and_delayed_execution_stop_after_sight_loss() {
    let (mut sim, symbols, [caster, _, scout, victim]) = setup(true);
    let ability = ability_id(&symbols, "Cast");
    let credits = symbols.counter("Credits").unwrap();
    let mark = symbols.tag("Marked").unwrap();
    let cast = request(&mut sim, caster, ability);
    select(&mut sim, caster, cast, AbilityTarget::Entity(victim));
    assert_eq!(
        sim.cast_sessions(caster)[0].selected,
        Some(AbilityTarget::Entity(victim))
    );
    sim.step(&[
        Command::Despawn { entity: scout },
        Command::AddCounter {
            target: ScopeTarget::House(HouseId(0)),
            counter: credits,
            delta: 10,
        },
    ])
    .unwrap();
    assert_eq!(
        sim.fog_at(HouseId(0), CellCoord { x: 5, y: 0 }),
        Some(FogCell::Fog)
    );
    assert_eq!(sim.cast_sessions(caster)[0].selected, None);
    assert!(!sim.has_tag(ScopeTarget::Entity(victim), mark));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), credits),
        Some(10)
    );
    for target in [victim, EntityId::from_wire(999).unwrap()] {
        select(&mut sim, caster, cast, AbilityTarget::Entity(target));
        assert_eq!(sim.cast_sessions(caster)[0].selected, None);
        assert_eq!(
            sim.ability_diagnostics().last().unwrap().kind,
            AbilityDiagnosticKind::InvalidTarget
        );
    }
}

#[test]
fn attack_and_force_attack_reject_hidden_handles_but_allow_blind_cell() {
    for force in [false, true] {
        let (mut sim, _, [_, shooter, scout, victim]) = setup(true);
        let order = |target| {
            if force {
                Command::ForceAttack {
                    house: HouseId(0),
                    entities: vec![shooter],
                    target: AbilityTarget::Entity(target),
                }
            } else {
                Command::Attack {
                    house: HouseId(0),
                    entities: vec![shooter],
                    target,
                }
            }
        };
        sim.step(&[order(victim)]).unwrap();
        assert_eq!(aim(&sim, shooter), Some(RenderAimTarget::Entity(victim)));
        sim.step(&[Command::Despawn { entity: scout }]).unwrap();
        assert_ne!(aim(&sim, shooter), Some(RenderAimTarget::Entity(victim)));
        for target in [victim, EntityId::from_wire(999).unwrap()] {
            sim.step(&[order(target)]).unwrap();
            assert_eq!(
                sim.weapon_diagnostics().last().unwrap().kind,
                WeaponDiagnosticKind::InvalidTarget
            );
            assert_ne!(aim(&sim, shooter), Some(RenderAimTarget::Entity(victim)));
        }
        let cell = CellCoord { x: 6, y: 0 };
        sim.step(&[Command::ForceAttack {
            house: HouseId(0),
            entities: vec![shooter],
            target: AbilityTarget::Cell(cell),
        }])
        .unwrap();
        assert_eq!(aim(&sim, shooter), Some(RenderAimTarget::Cell(cell)));
    }
}

#[test]
fn blind_cell_ability_and_fog_disabled_entity_selection_still_work() {
    let (mut sim, symbols, [caster, _, scout, victim]) = setup(true);
    sim.step(&[Command::Despawn { entity: scout }]).unwrap();
    let ability = ability_id(&symbols, "CellCast");
    let cast = request(&mut sim, caster, ability);
    let cell = CellCoord { x: 6, y: 0 };
    assert_eq!(sim.fog_at(HouseId(0), cell), Some(FogCell::Unexplored));
    select(&mut sim, caster, cast, AbilityTarget::Cell(cell));
    assert_eq!(sim.fog_at(HouseId(0), cell), Some(FogCell::Fog));
    let (mut sim, symbols, [caster, _, scout, victim_disabled]) = setup(false);
    sim.step(&[Command::Despawn { entity: scout }]).unwrap();
    let ability = ability_id(&symbols, "Cast");
    let cast = request(&mut sim, caster, ability);
    select(
        &mut sim,
        caster,
        cast,
        AbilityTarget::Entity(victim_disabled),
    );
    assert_eq!(
        sim.cast_sessions(caster)[0].selected,
        Some(AbilityTarget::Entity(victim_disabled))
    );
    let _ = victim;
}
