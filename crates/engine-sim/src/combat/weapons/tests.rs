// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::TerrainCell;
use engine_schema::compile_ini;

const RULES: &str = "\
[Entity:Tower]\nAbilities=Fire\n\
[Entity:Victim]\nVitality.MaxHP=100\n\
[Entity:Worker]\n\
[SearchArea:Range]\nRadius=8\n\
[Ability:Fire]\nSearchArea=Range\n\
TriggerMode=Auto\nCooldown=3\nEffects=Eff_DealDamage(Target,20)\n";

#[test]
fn fog_detector_budget_defers_fire_without_clearing_the_order() {
    let rules = "[FogOfWar]\nEnabled=yes\n[Tag:Hidden]\n[Tag:Detector]\n\
[Entity:Tower]\nAbilities=Fire\n[Entity:Decoy]\nTags=Detector\nOccupiesCell=no\n\
[Entity:Sensor]\nTags=Detector\nOccupiesCell=no\nVision.Radius=2\nVisibility.DetectorArea=Detection\n\
[Entity:Victim]\nOccupiesCell=no\nVitality.MaxHP=100\nTags=Hidden\nVisibility.HiddenTag=Hidden\nVisibility.DetectorTag=Detector\n\
[SearchArea:Detection]\nRadius=2\n[SearchArea:Range]\nRadius=4\n\
[Ability:Fire]\nSearchArea=Range\nTriggerMode=Auto\nCooldown=3\nEffects=Eff_DealDamage(Target,20)\n";
    let compiled = compile_ini("fog-weapon-budget.ini", rules).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..3)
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
        map,
    )
    .unwrap();
    let spawn = |name, house, x| Command::Spawn {
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position::at_cell_center(CellCoord { x, y: 0 }),
    };
    let mut commands = vec![spawn("Tower", 0, 0)];
    commands.extend((0..1_100).map(|_| spawn("Decoy", 1, 1)));
    commands.push(spawn("Sensor", 0, 1));
    commands.push(spawn("Victim", 1, 2));
    sim.step(&commands).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let shooter = sim.registry.get(ids[0]).unwrap();
    let victim = *ids.last().unwrap();
    sim.issue_force_attack(HouseId(0), &[shooter], AbilityTarget::Entity(victim));
    assert!(sim.force_attack_target(shooter).is_some());
    sim.weapons.diagnostics.clear();
    let health = sim.health(victim);
    sim.auto_weapons::<false, false>(
        &mut 0,
        &mut false,
        &mut crate::FrameStats::default(),
        &mut crate::frame_observer::NoFrameObserver,
    );
    assert!(sim.force_attack_target(shooter).is_some());
    assert_eq!(sim.health(victim), health);
    assert!(
        sim.weapon_diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.kind == WeaponDiagnosticKind::ShooterBudget)
    );
    let mut budget = crate::MAX_FRAME_AREA_WORK;
    assert_eq!(
        sim.ordered_attack_target_valid(
            shooter,
            sim.force_attack_target(shooter).unwrap(),
            &mut budget
        ),
        Ok(true)
    );
}

#[test]
fn empty_burst_effect_releases_the_slot_but_keeps_the_live_target() {
    let rules = "\
[Entity:Tower]\nAbilities=Fire\n\
[Entity:Victim]\nVitality.MaxHP=100\nEvents=Injury\n\
[Entity:Worker]\n\
[Event:Injury]\nEvent=OnSpawn\nEffect=Eff_DealDamage(Self,10)\n\
[SearchArea:Range]\nRadius=8\n\
[Ability:Fire]\nSearchArea=Range\nBurst=3\nBurstDelay=2\n\
TriggerMode=Auto\nCooldown=3\nEffects=Eff_Heal(Target,10)\n";
    let sequence_rules = rules.replace(
        "Effects=Eff_Heal(Target,10)",
        "Effects=Healing\n[Effect:Healing]\nSequence=Heal\n[Effect:Heal]\nOp=Eff_Heal(Target,10)",
    );
    for input in [rules, sequence_rules.as_str()] {
        let (mut sim, ids) = setup(input, false);
        let tower = sim.registry.get(ids[0]).unwrap();
        assert_eq!(sim.health(ids[1]), Some((100, 100)));
        assert!(sim.weapon_operation(tower, AbilityId(0)).is_some());
        sim.step(&[]).unwrap();
        sim.step(&[]).unwrap();
        assert_eq!(sim.health(ids[1]), Some((100, 100)));
        assert!(sim.is_alive_slot(sim.registry.get(ids[1]).unwrap()));
        assert!(sim.weapon_operation(tower, AbilityId(0)).is_none());
    }
}

mod axis;
mod cooperation;
fn setup(rules: &str, allied: bool) -> (Sim, Vec<EntityId>) {
    setup_at(rules, allied, 1)
}
fn setup_at(rules: &str, allied: bool, x: i32) -> (Sim, Vec<EntityId>) {
    let compiled = compile_ini("ordered-attack.ini", rules).unwrap();
    let tower = compiled.symbols.template("Tower").unwrap();
    let victim = compiled.symbols.template("Victim").unwrap();
    let worker = compiled.symbols.template("Worker").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..8)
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
    );
    let houses = vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 1,
            alliance: u32::from(!allied),
        },
    ];
    let mut sim = Sim::try_new_on_map(compiled.rules, houses, map).unwrap();
    let spawn = |template, house, x| Command::Spawn {
        template,
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    };
    sim.step(&[spawn(tower, 0, x), spawn(victim, 1, 3), spawn(worker, 0, 5)])
        .unwrap();
    let ids = sim.entities().collect();
    (sim, ids)
}

#[test]
fn ordered_attack_uses_hostility_and_static_tower_fires() {
    let (mut sim, ids) = setup(RULES, true);
    let tower = sim.registry.get(ids[0]).unwrap();
    let worker = sim.registry.get(ids[2]).unwrap();
    sim.issue_attack_order(HouseId(0), &[tower, worker], ids[1]);
    assert!(sim.force_attack_target(tower).is_none());
    assert!(sim.force_attack_target(worker).is_none());
    assert!(
        sim.weapon_diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.kind == WeaponDiagnosticKind::InvalidTarget)
    );
    sim.step(&[Command::SetAlliance {
        house: HouseId(1),
        alliance: 1,
    }])
    .unwrap();
    let before = sim.health(ids[1]).unwrap().0;
    sim.issue_attack_order(HouseId(0), &[tower, worker], ids[1]);
    assert!(matches!(
        sim.force_attack_target(tower),
        Some(ForceTarget::HostileEntity(_))
    ));
    assert!(
        sim.force_attack_target(worker).is_none(),
        "unarmed entities must not acquire attack or movement orders"
    );
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert!(
        sim.health(ids[1]).unwrap().0 < before,
        "immobile tower should fire at its ordered enemy"
    );
    sim.step(&[Command::SetAlliance {
        house: HouseId(1),
        alliance: 0,
    }])
    .unwrap();
    assert!(sim.force_attack_target(tower).is_none());
    let health = sim.health(ids[1]);
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(ids[1]), health);
}

#[test]
fn traced_automatic_weapon_explains_failed_select_condition() {
    let rules = RULES.replace(
        "SearchArea=Range\n",
        "SearchArea=Range\nSelectCondition=Cond_HasTag(Self,Allowed)\n",
    ) + "[Tag:Allowed]\n";
    let (mut sim, ids) = setup(&rules, false);
    sim.set_rule_trace_enabled(true);
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(ids[1]), Some((100, 100)));
    assert!(sim.rule_trace().iter().any(|record| {
        record.context.source == Some(ids[0])
            && record.context.target == Some(ids[1])
            && matches!(
                record.event,
                RuleTraceEvent::Weapon {
                    ability: Some(_),
                    outcome: TraceWeaponOutcome::SelectCondition(Condition::HasTag { .. }),
                }
            )
    }));
}

#[test]
fn traced_queued_shot_reports_target_destroyed_by_an_earlier_shooter() {
    let rules = RULES
        .replace("Eff_DealDamage(Target,20)", "Eff_DestroyEntity(Target)")
        .replace(
            "Vitality.MaxHP=100\n",
            "Vitality.MaxHP=100\nStatuses=Marked\n",
        )
        + "[Status:Marked]\nModifiers=DamageTaken(1)\n";
    let (mut sim, ids) = setup(&rules, true);
    sim.set_rule_trace_enabled(true);
    let tower = sim.template(ids[0]).unwrap();
    sim.step(&[
        Command::Spawn {
            template: tower,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits((6 << 32) + (1 << 31)),
                y: SimFixed::from_bits(1 << 31),
            },
        },
        Command::SetAlliance {
            house: HouseId(1),
            alliance: 1,
        },
    ])
    .unwrap();
    let second = sim.entities().last().unwrap();
    assert_ne!(second, ids[0]);
    assert!(!sim.is_alive(ids[1]));
    assert!(
        sim.rule_trace()
            .iter()
            .any(|record| record.context.source == Some(second)
                && matches!(
                    record.event,
                    RuleTraceEvent::Weapon {
                        outcome: TraceWeaponOutcome::TargetChanged,
                        ..
                    }
                ))
    );
    assert!(sim.rule_trace().iter().any(|record| record.context.subject
        == Some(ScopeTarget::Entity(ids[1]))
        && matches!(
            record.event,
            RuleTraceEvent::Status {
                change: TraceStatusChange::Removed,
                ..
            }
        )));
}

#[test]
fn automatic_area_relation_respects_status_and_explicit_filters() {
    for (policy, explicit, allied, hits) in [
        ("Ally", "", true, true),
        ("Ally", "", false, false),
        ("Any", "", true, true),
        ("Any", "", false, true),
        ("Ally", "AllowRelation=Enemy", false, true),
        ("Any", "AllowRelation=Enemy", true, false),
    ] {
        let rules = RULES
            .replace("Abilities=Fire", "Abilities=Fire\nStatuses=Override")
            .replace("Radius=8", "Radius=8\nTargetFilter=Area")
            .replace("Vitality.MaxHP=100", "Vitality.MaxHP=100\nTags=Candidate")
            + &format!(
                "[Tag:Candidate]\n[Filter:Area]\nRequireTags=Candidate\n{explicit}\n[Status:Override]\nAutoTargets={policy}\n"
            );
        let (mut sim, ids) = setup(&rules, allied);
        sim.step(&[]).unwrap();
        assert_eq!(
            sim.health(ids[1]),
            Some((if hits { 80 } else { 100 }, 100)),
            "{policy} {explicit} allied={allied}"
        );
    }
}

#[test]
fn ordered_attack_still_respects_explicit_weapon_filters() {
    let rules = RULES.replace(
        "SearchArea=Range\n",
        "SearchArea=Range\nTargetFilter=Friends\n",
    ) + "[Filter:Friends]\nAllowRelation=Ally\n";
    let (mut sim, ids) = setup(&rules, false);
    let tower = sim.registry.get(ids[0]).unwrap();
    sim.issue_attack_order(HouseId(0), &[tower], ids[1]);
    assert!(matches!(
        sim.force_attack_target(tower),
        Some(ForceTarget::HostileEntity(_))
    ));
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(ids[1]), Some((100, 100)));
}

#[test]
fn burst_bounds_match_ini_and_runtime_validation() {
    let ini = RULES.replace(
        "SearchArea=Range\nTriggerMode",
        "SearchArea=Range\nBurst=256\nBurstDelay=1\nTriggerMode",
    );
    let compiled = compile_ini("burst-limit.ini", &ini).unwrap();
    let entity = compiled.symbols.template("Tower").unwrap();
    assert!(supported(
        &compiled.rules,
        &compiled.rules.entities[entity.0 as usize],
        true
    ));
    assert!(compile_ini("burst-limit.ini", &ini.replace("Burst=256", "Burst=257")).is_err());
}

#[test]
fn many_zero_charge_bursts_fire_on_the_first_frame() {
    let ini = "\
[Entity:Shooter]\nOccupiesCell=no\nAbilities=Fire\n\
[Entity:Victim]\nOccupiesCell=no\nVitality.MaxHP=1000\n\
[SearchArea:Range]\nRadius=4\n\
[Ability:Fire]\nSearchArea=Range\nTriggerMode=Auto\nBurst=2\nBurstDelay=2\nEffects=Eff_DealDamage(Target,1)\n";
    let compiled = compile_ini("burst-scale.ini", ini).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..3)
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
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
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
        map,
    )
    .unwrap();
    let spawn = |name, house, x| Command::Spawn {
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position::at_cell_center(CellCoord { x, y: 0 }),
    };
    let mut commands = vec![spawn("Victim", 1, 2)];
    commands.extend((0..64).map(|_| spawn("Shooter", 0, 0)));
    sim.step(&commands).unwrap();
    let victim = sim.entities().next().unwrap();
    assert_eq!(sim.health(victim), Some((936, 1000)));
    assert!(sim.weapon_diagnostics().is_empty());
}

#[test]
fn guard_retaliation_does_not_replace_normal_weapon_acquisition() {
    let rules = format!(
        "{}\n[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=0.25\n",
        RULES.replace(
            "[Entity:Tower]",
            "[Entity:Tower]\nLocomotor=Walk\nVitality.MaxHP=100"
        )
    );
    let mut hashes = Vec::new();
    for retaliate in [true, false] {
        let (mut sim, ids) = setup_at(&rules, false, 1);
        let guard = sim.registry.get(ids[0]).unwrap();
        let source = sim.registry.get(ids[1]).unwrap();
        sim.issue_guard(HouseId(0), &[guard], None, retaliate);
        hashes.push(sim.state_hash());
        assert_eq!(sim.live_combat_target(guard), None);
        sim.retaliate_after_damage(guard, source);
        assert_eq!(sim.live_combat_target(guard), retaliate.then_some(source));
        let hp = sim.health(ids[1]).unwrap().0;
        for _ in 0..5 {
            sim.step(&[]).unwrap();
        }
        assert!(sim.health(ids[1]).unwrap().0 < hp);
    }
    assert_ne!(hashes[0], hashes[1]);
}

#[test]
fn impact_observation_is_frame_local_private_and_hash_neutral() {
    let rules = format!(
        "[FogOfWar]\nEnabled=yes\n{}",
        RULES.replace("[Entity:Tower]", "[Entity:Tower]\nVision.Radius=6")
    );
    let (mut sim, ids) = setup_at(&rules, false, 1);
    let (mut control, _) = setup_at(&rules, false, 1);
    sim.record_impacts(true);
    let mut reported = false;
    for _ in 0..7 {
        sim.step(&[]).unwrap();
        control.step(&[]).unwrap();
        assert_eq!(sim.state_hash(), control.state_hash());
        assert_eq!(sim.observed_impacts(HouseId(0)).count(), 0);
        assert_eq!(control.observed_impacts(HouseId(1)).count(), 0);
        let hits = sim.observed_impacts(HouseId(1)).collect::<Vec<_>>();
        if !hits.is_empty() {
            assert_eq!(hits, vec![(ids[1], None)]);
            reported = true;
        } else if reported {
            return;
        }
    }
    panic!("expected an anonymous hit followed by a quiet frame");
}
