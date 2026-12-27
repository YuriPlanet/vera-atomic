// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_sim::PresentationEvent;

#[test]
fn distribution_ground_and_structure_hits_have_no_successor() {
    for building in [false, true] {
        let (mut m, shooter) = engagement("SREF", true, 0);
        let cell = CellCoord { x: 12, y: 8 };
        let aim = if building {
            let s = inputs()[0].symbols.clone();
            m.step(&[spawn(&s, HouseId(0), "GACNST", cell.x, cell.y)]);
            AbilityTarget::Entity(m.sims[0].entities().find(|&id| id != shooter).unwrap())
        } else {
            AbilityTarget::Cell(cell)
        };
        m.step(&[Command::ForceAttack {
            house: HouseId(0),
            entities: vec![shooter],
            target: aim,
        }]);
        let mut fired = 0;
        for _ in 0..60 {
            for event in m.sims[1].presentation_events() {
                match event {
                    PresentationEvent::Distributed { .. } => panic!("unexpected branch: {event:?}"),
                    PresentationEvent::WeaponFired { source, .. } if *source == shooter => {
                        fired += 1
                    }
                    _ => {}
                }
            }
            m.step(&[]);
        }
        assert_eq!(
            fired,
            1,
            "no primary on {aim:?}: {:?}",
            m.sims[0].diagnostics()
        );
        if let AbilityTarget::Entity(id) = aim {
            let (hp, cap) = m.sims[0].health(id).unwrap();
            assert!(hp < cap);
        }
    }
}

#[test]
fn distribution_opt_in_empty_cell_and_building_are_independent() {
    let src = RuleSources::read(&pack().join("rules.ini")).unwrap();
    for (building, trigger, expected) in [
        (false, "TargetCell", 6),
        (true, "TargetCell", 0),
        (true, "Target", 2),
        (false, "Target", 0),
    ] {
        let layer = format!(
            r#"
[Entity:Emitter]
Vitality.MaxHP=100
Abilities=Branch
[Ability:Branch]
TriggerMode=Auto
SearchArea=Area_Field10GroundCombatants
Cooldown=100
Effects=Eff_Distribute({trigger},Pair,Area_DirectImpact,0,Optional),Eff_SearchArea(TargetCell,Area_DirectImpact,Single),Single
[Effect:Single]
Op=Eff_DealDamage(Target,1,Warhead=CometWH)
[SearchArea:Pair]
SurfaceSource=Contact
Layer=Ground
TargetFilter=Filter_GroundCombatants
Radius=1
MaxTargets=2
[Effect:Optional]
Op=Eff_Distribute(TargetCell,Pair,Area_DirectImpact,0,Single)
"#
        );
        let mut layers = src.layers().collect::<Vec<_>>();
        layers.push(IniLayer {
            name: "optional.ini",
            text: &layer,
        });
        let input = compile_layers(&layers).unwrap();
        let s = input.symbols.clone();
        let mut sim = new_match(input);
        sim.set_presentation_enabled(true);
        sim.step(&[spawn(&s, HouseId(0), "Emitter", 8, 8)]).unwrap();
        let shooter = sim.entities().next().unwrap();
        let cell = CellCoord { x: 12, y: 8 };
        let target = if building {
            sim.step(&[spawn(&s, HouseId(0), "GACNST", cell.x, cell.y)])
                .unwrap();
            AbilityTarget::Entity(sim.entities().find(|&id| id != shooter).unwrap())
        } else {
            AbilityTarget::Cell(cell)
        };
        sim.step(&[Command::ForceAttack {
            house: HouseId(0),
            entities: vec![shooter],
            target,
        }])
        .unwrap();
        let mut fired = 0;
        let mut rays = 0;
        for _ in 0..24 {
            for event in sim.presentation_events() {
                match event {
                    PresentationEvent::Distributed { source, .. } if *source == shooter => {
                        rays += 1
                    }
                    PresentationEvent::WeaponFired { source, .. } if *source == shooter => {
                        fired += 1
                    }
                    _ => {}
                }
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            (fired, rays),
            (1, expected),
            "{building} {trigger} {:?}",
            sim.diagnostics()
        );
    }
}

fn engagement(unit: &str, elite: bool, count: usize) -> (Match, EntityId) {
    let inputs = inputs();
    let s = inputs[0].symbols.clone();
    let mut m = Match {
        sims: inputs.map(new_match),
        frame: 0,
    };
    for (i, workers) in [1, 4, 8].into_iter().enumerate() {
        assert!(m.sims[i].set_simulation_workers(workers));
        m.sims[i].set_presentation_enabled(i == 1);
    }
    m.step(&[spawn(&s, HouseId(0), unit, 8, 8)]);
    let shooter = m.sims[0].entities().next().unwrap();
    if elite {
        m.step(&[Command::AddCounter {
            target: ScopeTarget::Entity(shooter),
            counter: s.counter("Rank_Experience").unwrap(),
            delta: 20_000,
        }]);
        assert!(m.sims[0].has_tag(ScopeTarget::Entity(shooter), s.tag("Rank_Elite").unwrap()));
    }
    let formation = [(10, 8), (11, 8), (11, 9), (12, 8), (12, 9), (12, 7)];
    m.step(
        &formation[..count]
            .iter()
            .map(|&(x, y)| spawn(&s, HouseId(1), "CMIN", x, y))
            .collect::<Vec<_>>(),
    );
    (m, shooter)
}

#[test]
fn distribution_matches_rank_and_reuses_one_weapon_commit() {
    for (unit, elite, expected) in [
        ("SREF", false, 5),
        ("SREF", true, 20),
        ("SHK", false, 0),
        ("SHK", true, 2),
        ("TTNK", false, 0),
        ("TTNK", true, 2),
    ] {
        let (mut m, shooter) = engagement(unit, elite, 6);
        for tick in 0..=80 {
            let sim = &m.sims[1];
            let events = sim.presentation_events();
            let fired = events
                .iter()
                .filter(
                    |e| matches!(e,PresentationEvent::WeaponFired{source,..} if *source==shooter),
                )
                .count();
            let branches = events
                .iter()
                .filter(
                    |e| matches!(e,PresentationEvent::Distributed{source,..} if *source==shooter),
                )
                .count();
            if fired > 0 {
                assert_eq!(fired, 1);
                assert_eq!(branches, expected, "{unit} elite={elite}: {events:?}");
                assert!(sim.diagnostics().is_empty());
                break;
            }
            assert_eq!(branches, 0);
            assert!(
                tick < 80,
                "no shot {unit} elite={elite}: {:?}",
                sim.diagnostics()
            );
            m.step(&[]);
        }
    }
}

#[test]
fn distribution_completes_sparse_ring_without_retargeting_shooter() {
    let (mut m, shooter) = engagement("SREF", false, 3);
    for tick in 0..=80 {
        let mut rays = Vec::new();
        for e in m.sims[1].presentation_events() {
            if let PresentationEvent::Distributed {
                source,
                origin,
                source_pose,
                target,
                aim,
                ..
            } = e
            {
                assert_eq!(*source, shooter);
                assert_ne!(*origin, Some(shooter));
                rays.push((*origin, *source_pose, *target, *aim));
            }
        }
        if !rays.is_empty() {
            assert_eq!(rays.len(), 5);
            assert!(rays.iter().all(|r| r.0 == rays[0].0 && r.1 == rays[0].1));
            assert!(
                rays[..2]
                    .iter()
                    .all(|r| r.2.is_some() && r.2 != r.0 && r.2 != Some(shooter))
            );
            assert_ne!(rays[0].2, rays[1].2);
            for (_, _, target, _) in &rays[..2] {
                let (hp, cap) = m.sims[0].health(target.unwrap()).unwrap();
                assert!(hp < cap);
            }
            return;
        }
        assert!(tick < 80, "missing distribution");
        m.step(&[]);
    }
}
