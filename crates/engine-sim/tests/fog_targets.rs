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
[Entity:Caster]\nAbilities=Cast,CellCast\n\
[Entity:Scout]\nVision.Radius=1\n[Entity:Victim]\nVitality.MaxHP=100\n\
[Event:Expose]\nEvent=OnFire\nEffect=Eff_RevealArea(Self,3,1,Beneficiary=Target,IfHidden=yes)\n[Entity:Shooter]\nEvents=Expose\nAbilities=Fire\n\
[Ability:Cast]\nTriggerMode=Active\nCostMode=PayOnCast\nCost=Credits(10)\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Entity\nEffects=Eff_SetTag(Target,Marked,true)\n\
[Ability:CellCast]\nTriggerMode=Active\nCastSteps=Ground\n\
[CastStep:Ground]\nInput=Cell\nEffects=Eff_RevealArea(TargetCell,0,0)\n\
[SearchArea:Range]\nRadius=8\n\
[Ability:Fire]\nSearchArea=Range\nTriggerMode=Auto\nCooldown=30\nEffects=Eff_DealDamage(Target,1)\n";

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
    let (sim, symbols, ids) = scenario(&ini);
    (sim, symbols, ids.try_into().unwrap())
}

fn scenario(ini: &str) -> (Sim, Symbols, Vec<EntityId>) {
    let compiled = compile_ini("fog-targets.ini", ini).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..8)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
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
    let houses = [0, 1, 1, 2]
        .into_iter()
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
    (sim, compiled.symbols, ids)
}

#[test]
fn cloaked_entity_in_visible_cell_is_not_an_authorized_explicit_target() {
    for fog in [true, false] {
        let (mut sim, symbols, [caster, shooter, _, victim]) = setup_with(fog, true);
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
        assert_eq!(sim.cast_sessions(caster)[0].selected, None);
        assert!(!sim.visible_to(HouseId(0), victim, &mut 2048).unwrap());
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
    }
}

fn request(
    sim: &mut Sim,
    caster: EntityId,
    ability: engine_schema::AbilityId,
) -> engine_sim::CastId {
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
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
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: caster.into(),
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

#[test]
fn committed_shot_gives_the_target_one_frame_of_sight_and_then_memory() {
    let (mut sim, _, _) = setup(true);
    let at = |sim: &Sim, house, x| sim.fog_at(HouseId(house), CellCoord { x, y: 0 }).unwrap();
    assert_eq!(at(&sim, 1, 1), FogCell::Visible);
    assert_eq!(at(&sim, 1, 4), FogCell::Visible);
    assert_eq!(at(&sim, 1, 5), FogCell::Unexplored);
    assert_eq!(at(&sim, 0, 1), FogCell::Unexplored);
    sim.step(&[]).unwrap();
    assert_eq!(at(&sim, 1, 1), FogCell::Fog);
    for arg in ["Global", "OwnerHouse", "Target,Beneficiary=Self"] {
        assert!(
            compile_ini(
                "fog-invalid.ini",
                &RULES.replace("Beneficiary=Target", &format!("Beneficiary={arg}"))
            )
            .is_err()
        );
    }
}

#[test]
fn lethal_fire_retains_only_the_authorized_target_side() {
    for shared in [true, false] {
        let ini = RULES
            .replace("MaxHP=100", "MaxHP=1")
            .replace("Vision=no", if shared { "Vision=yes" } else { "Vision=no" });
        let (sim, _, _) = scenario(&ini);
        assert_eq!(sim.entities().count(), 3);
        for (owner, visible) in [(0, false), (1, true), (2, shared), (3, false)] {
            assert_eq!(
                sim.fog_at(HouseId(owner), CellCoord { x: 1, y: 0 }) == Some(FogCell::Visible),
                visible
            );
        }
    }
}

#[test]
fn fire_at_a_cell_has_no_recipient() {
    let ini = RULES
        .replace("Vision.Radius=1", "Vision.Radius=0")
        .replace("Eff_DealDamage(Target,1)", "Eff_Heal(Self,1)")
        .replace("Abilities=Fire", "Vitality.MaxHP=10\nAbilities=Fire");
    let (mut sim, _, ids) = scenario(&ini);
    let shooter = ids[1];
    let cell = CellCoord { x: 5, y: 0 };
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![shooter],
        target: AbilityTarget::Cell(cell),
    }])
    .unwrap();
    assert_eq!(aim(&sim, shooter), Some(RenderAimTarget::Cell(cell)));
    for owner in 0..4 {
        assert_eq!(
            sim.fog_at(HouseId(owner), CellCoord { x: 1, y: 0 }),
            Some(FogCell::Unexplored)
        );
    }
}

#[test]
fn visible_firing_position_does_not_grant_extra_sight() {
    let (sim, _, _) =
        scenario(&RULES.replace("Vitality.MaxHP=100", "Vision.Radius=4\nVitality.MaxHP=100"));
    assert_eq!(
        sim.fog_at(HouseId(1), CellCoord { x: 1, y: 0 }),
        Some(FogCell::Visible)
    );
    assert_eq!(
        sim.fog_at(HouseId(1), CellCoord { x: 0, y: 0 }),
        Some(FogCell::Unexplored)
    );
}

#[test]
fn repeated_disclosure_tracks_successful_shots_and_current_alliance_only() {
    let ini = RULES
        .replace("Cooldown=30", "Cooldown=1")
        .replace("Vision=no", "Vision=yes");
    let (mut sim, _, ids) = scenario(&ini);
    let at = |sim: &Sim, house| {
        sim.fog_at(HouseId(house), CellCoord { x: 1, y: 0 })
            .unwrap()
    };
    for n in 1..=5 {
        assert_eq!(sim.health(ids[3]).unwrap().0, 100 - n);
        assert_eq!(at(&sim, 1), FogCell::Visible);
        assert_eq!(
            at(&sim, 2),
            if n < 3 {
                FogCell::Visible
            } else {
                FogCell::Unexplored
            }
        );
        assert_eq!(at(&sim, 3), FogCell::Unexplored);
        if n == 5 {
            break;
        }
        if n == 2 {
            sim.step(&[Command::SetAlliance {
                house: HouseId(2),
                alliance: 2,
            }])
            .unwrap();
        } else {
            sim.step(&[]).unwrap();
        }
    }
    sim.step(&[Command::Despawn { entity: ids[1] }]).unwrap();
    assert_eq!(at(&sim, 1), FogCell::Fog);
    assert_eq!(at(&sim, 2), FogCell::Unexplored);
    assert_eq!(sim.entities().count(), 3);
}

#[test]
fn firing_reveals_terrain_but_does_not_override_concealment_or_a_later_shroud() {
    let ini = RULES.replace("[Entity:Shooter]\n", "[Tag:Hidden]\n[Tag:Detector]\n[Entity:Shooter]\nTags=Hidden\nVisibility.HiddenTag=Hidden\nVisibility.DetectorTag=Detector\n")
        + "\n[Entity:Mask]\nEvents=Mask\n[Event:Mask]\nEvent=OnSpawn\nEffect=Eff_ShroudArea(Self,3,Enemy)\n";
    let (mut sim, s, ids) = scenario(&ini);
    let seen = |sim: &Sim| sim.fog_at(HouseId(1), CellCoord { x: 1, y: 0 }).unwrap();
    assert_eq!(seen(&sim), FogCell::Visible);
    assert_eq!(sim.visible_to(HouseId(1), ids[1], &mut 1000), Ok(false));
    assert_eq!(sim.visible_to(HouseId(0), ids[1], &mut 1000), Ok(true));
    sim.step(&[]).unwrap();
    assert_eq!(seen(&sim), FogCell::Fog);
    sim.step(&[Command::Spawn {
        template: s.template("Mask").unwrap(),
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits((2 << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    }])
    .unwrap();
    assert_eq!(seen(&sim), FogCell::Unexplored);
    for _ in 0..27 {
        sim.step(&[]).unwrap();
        assert_eq!(seen(&sim), FogCell::Unexplored);
    }
    sim.step(&[]).unwrap();
    assert_eq!(seen(&sim), FogCell::Visible);
    assert_eq!(sim.visible_to(HouseId(1), ids[1], &mut 1000), Ok(false));
}
