// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Mixed modifier cache states must not change budget or parallel outcomes.
use super::*;
use engine_map::TerrainCell;
use engine_schema::{DataLinkId, compile_ini};
use std::sync::Arc;

const SHOOTERS: usize = 80;
const TARGETS: usize = 300;
type Snapshot = (u64, Option<u32>, Vec<WeaponDiagnostic>, u64, u64);

#[derive(Default)]
struct Observer(crate::FrameStats);
impl crate::FrameObserver for Observer {
    fn transition(&mut self, phase: crate::FramePhase, stats: crate::FrameStats) {
        if phase == crate::FramePhase::End {
            self.0 = stats;
        }
    }
}

fn run(workers: usize, exhaust_shooter: bool) -> Vec<Snapshot> {
    let rules = "[Entity:Shooter]\nOccupiesCell=no\nAbilities=Fire\nStatuses=Buff\nEvents=Modifier\n\
[Entity:Victim]\nOccupiesCell=no\nVitality.MaxHP=1000000\n\
[Status:Buff]\nModifiers=AttackSpeed(1.25),Range(1.25),WeaponDamage(1.25)\n\
[Event:Modifier]\nEvent=OnSpawn\nEffect=Eff_SetModifier(Self,Self,AttackSpeed,1.25),Eff_SetModifier(Self,Self,Range,1.25),Eff_SetModifier(Self,Self,WeaponDamage,1.25)\n\
[DataLink:Boost]\nOnSourceLost=Keep\nApplyToChild=Eff_SetModifier(Child,Source,WeaponDamage,1.25)\n\
[SearchArea:Range]\nRadius=4\n[Ability:Fire]\nSearchArea=Range\n\
TriggerMode=Auto\nCooldown=1\nEffects=Eff_DealDamage(Target,1)\n";
    let rules = if exhaust_shooter {
        let conditions = format!(
            "{}Cond_HasTag(Self,Shooter)",
            "Cond_HasTag(Self,Shooter),".repeat(2_100)
        );
        rules.replace(
            "SearchArea=Range\nTriggerMode=Auto",
            &format!("SearchArea=Range\nSelectCondition={conditions}\nTriggerMode=Auto"),
        )
    } else {
        rules.to_owned()
    };
    let compiled = compile_ini("cache-parity.ini", &rules).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..4)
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
                side: 1,
                alliance: 1,
            },
        ],
        map,
    )
    .unwrap();
    assert!(sim.set_simulation_workers(workers));
    let shooter = compiled.symbols.template("Shooter").unwrap();
    let victim = compiled.symbols.template("Victim").unwrap();
    let mut commands = Vec::new();
    for (template, house, count, x) in [(shooter, 0, SHOOTERS, 0), (victim, 1, TARGETS, 2)] {
        commands.extend((0..count).map(|_| Command::Spawn {
            template,
            house: HouseId(house),
            position: Position::at_cell_center(CellCoord { x, y: 0 }),
        }));
    }
    sim.step(&commands).unwrap();
    let shooters: Vec<_> = sim
        .entities()
        .take(SHOOTERS)
        .map(|entity| sim.registry.get(entity).unwrap())
        .collect();
    for &shooter in &shooters {
        sim.materialize_data_link(shooter, shooter, DataLinkId(0));
    }
    let kinds = [
        ModifierKind::AttackSpeed,
        ModifierKind::Range,
        ModifierKind::WeaponDamage,
    ];
    for kind in kinds {
        for allowance in [0, 1, 2, 3, 4, 5, 6, 7, PER_SHOOTER] {
            sim.invalidate_effective_modifiers(shooters[0]);
            let mut cold = allowance;
            let cold_result = sim.combined_modifier_bounded(shooters[0], kind, &mut cold);
            sim.invalidate_effective_modifiers(shooters[0]);
            let mut unlimited = usize::MAX;
            sim.combined_modifier_bounded(shooters[0], kind, &mut unlimited)
                .unwrap();
            let mut warm = allowance;
            let warm_result = sim.combined_modifier_bounded(shooters[0], kind, &mut warm);
            assert_eq!(
                (cold_result, cold),
                (warm_result, warm),
                "{kind:?}, budget={allowance}"
            );
        }
    }
    let mut observer = Observer::default();
    let mut output = Vec::new();
    let mut parallel = 0;
    for tick in 0..4 {
        for (index, &shooter) in shooters.iter().enumerate() {
            sim.invalidate_effective_modifiers(shooter);
            if (index + tick) % 2 == 0 {
                for kind in kinds {
                    let mut unlimited = usize::MAX;
                    sim.combined_modifier_bounded(shooter, kind, &mut unlimited)
                        .unwrap();
                }
            }
        }
        sim.step_observed(&[], &mut observer).unwrap();
        parallel += observer.0.weapon_selection_parallel_shooters;
        output.push((
            sim.state_hash(),
            sim.weapons.cursor,
            sim.weapon_diagnostics().to_vec(),
            observer.0.weapon_candidates,
            observer.0.weapon_budget_units,
        ));
    }
    if workers > 1 {
        assert!(
            parallel > 0,
            "modified shooters must actually run in parallel"
        );
    }
    output
}

#[test]
fn mixed_status_datalink_and_modifier_caches_match_across_workers() {
    for exhaust in [false, true] {
        let expected = run(1, exhaust);
        if exhaust {
            assert!(expected.iter().any(|frame| {
                frame
                    .2
                    .iter()
                    .any(|d| d.kind == WeaponDiagnosticKind::ShooterBudget)
            }));
        }
        assert_eq!(run(4, exhaust), expected);
        assert_eq!(run(8, exhaust), expected);
    }
}

#[test]
fn deep_admission_near_frame_limit_matches_all_worker_counts() {
    let run_deep = |workers| {
        let conditions = ["Cond_HasTag(Self,Shooter)"; 800].join(",");
        let rules = format!(
            "\
[Entity:Shooter]\nOccupiesCell=no\nAbilities=Fire\n\
[Entity:Victim]\nOccupiesCell=no\nVitality.MaxHP=1000\n\
[SearchArea:Range]\nRadius=4\n\
[Ability:Fire]\nSearchArea=Range\nTriggerMode=Auto\nStartCondition={conditions}\nEffects=Eff_DealDamage(Target,1)\n"
        );
        let compiled = compile_ini("deep-budget.ini", &rules).unwrap();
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
        assert!(sim.set_simulation_workers(workers));
        let shooter = compiled.symbols.template("Shooter").unwrap();
        let victim = compiled.symbols.template("Victim").unwrap();
        let spawn = |template, house, x| Command::Spawn {
            template,
            house: HouseId(house),
            position: Position::at_cell_center(CellCoord { x, y: 0 }),
        };
        let mut commands = (0..128).map(|_| spawn(shooter, 0, 0)).collect::<Vec<_>>();
        commands.push(spawn(victim, 1, 2));
        let mut observer = Observer::default();
        sim.step_observed(&commands, &mut observer).unwrap();
        let target = sim.entities().last().unwrap();
        let remaining_health = sim.health(target).unwrap().0;
        let diagnostics = sim.weapon_diagnostics().to_vec();
        assert!(
            diagnostics
                .iter()
                .any(|d| d.kind == WeaponDiagnosticKind::FrameBudget)
        );
        assert!(
            observer.0.weapon_budget_units - observer.0.weapon_recheck_units <= PER_FRAME as u64
        );
        assert!(observer.0.weapon_recheck_units <= PER_FRAME as u64);
        assert!(remaining_health < 1000 && remaining_health > 872);
        if workers > 1 {
            assert!(observer.0.weapon_selection_parallel_shooters > 0);
        }
        (
            sim.state_hash(),
            sim.weapons.cursor,
            diagnostics,
            remaining_health,
            observer.0.weapon_budget_units,
            observer.0.weapon_recheck_units,
        )
    };
    let serial = run_deep(1);
    assert_eq!(run_deep(4), serial);
    assert_eq!(run_deep(8), serial);
}
