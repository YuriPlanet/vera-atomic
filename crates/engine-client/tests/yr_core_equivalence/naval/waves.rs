// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn ids(sim: &Sim, s: &Symbols, name: &str) -> Vec<EntityId> {
    let kind = s.template(name).unwrap();
    sim.entities()
        .filter(|&e| sim.template(e) == Some(kind))
        .collect()
}

#[test]
fn concurrent_holds_cross_the_shore_with_their_own_crew() {
    let inputs = inputs();
    let s = inputs[0].symbols.clone();
    let mut m = Match {
        sims: inputs.map(|input| coast_input(10, input).0),
        frame: 0,
    };
    let issue = |caster: engine_sim::EntityId, name| Command::RequestAbility {
        house: PLAYER,
        caster: caster.into(),
        ability: s.ability(name).unwrap(),
    };
    let rows = || (0..12).map(|n| 3 + n * 4);
    m.step(
        &rows()
            .flat_map(|y| {
                [
                    spawn(&s, PLAYER, "E1", 16, y),
                    spawn(&s, PLAYER, "YHVR", 17, y),
                ]
            })
            .collect::<Vec<_>>(),
    );
    let riders = ids(&m.sims[0], &s, "E1");
    let ships = ids(&m.sims[0], &s, "YHVR");
    assert_eq!((riders.len(), ships.len()), (12, 12));
    m.step(
        &riders
            .iter()
            .map(|&id| issue(id, "Ability_EmbarkCarrier"))
            .collect::<Vec<_>>(),
    );
    let board = riders
        .iter()
        .zip(&ships)
        .map(|(&caster, &ship)| Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            caster: caster.into(),
            house: PLAYER,
            cast: m.sims[0].cast_sessions(caster)[0].id,
            target: AbilityTarget::Entity(ship),
        })
        .collect::<Vec<_>>();
    m.step(&board);
    m.until(10);
    for x in [25, 16] {
        m.step(
            &ships
                .iter()
                .zip(rows())
                .map(|(&id, y)| Command::Move {
                    house: PLAYER,
                    entities: vec![id],
                    target: CellCoord { x, y },
                    append: false,
                })
                .collect::<Vec<_>>(),
        );
        m.until(m.frame + 170);
        for &id in &ships {
            assert_eq!(m.sims[0].container_templates(id).count(), 1);
            assert_eq!(
                m.sims[0].position(id).unwrap().cell_floor().x >= 20,
                x >= 20
            );
        }
    }
    m.step(
        &ships
            .iter()
            .map(|&id| issue(id, "Ability_ExitCarrier"))
            .collect::<Vec<_>>(),
    );
    m.until(m.frame + 5);
    assert!(riders.iter().all(|&id| m.sims[0].position(id).is_some()));
    assert!(
        ships
            .iter()
            .all(|&id| m.sims[0].container_templates(id).count() == 0)
    );
}

#[test]
fn concurrent_pairs_release_and_rearm_without_budget_loss() {
    let (mut sim, s) = coast(5);
    let rows = || (0..12).map(|n| 3 + n * 4);
    sim.step(
        &rows()
            .map(|y| spawn(&s, PLAYER, "DRED", 22, y))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let platforms = ids(&sim, &s, "DRED");
    assert_eq!(platforms.len(), 12);
    let fire = platforms
        .iter()
        .zip(rows())
        .map(|(&id, y)| Command::ForceAttack {
            house: PLAYER,
            entities: vec![id],
            target: AbilityTarget::Cell(CellCoord { x: 35, y }),
        })
        .collect::<Vec<_>>();
    sim.set_presentation_enabled(true);
    let mut releases = vec![0; platforms.len()];
    let mut peak = 0;
    let mut kills = 0;
    let defenders = rows()
        .map(|y| spawn(&s, HouseId(1), "AEGIS", 29, y))
        .collect::<Vec<_>>();
    for i in 0..290 {
        let orders: &[Command] = match i {
            0 => &fire,
            1 => &defenders,
            _ => &[],
        };
        sim.step(orders).unwrap();
        assert!(
            sim.weapon_diagnostics().is_empty(),
            "{i} {:?}",
            sim.weapon_diagnostics()
        );
        peak = peak.max(ids(&sim, &s, "DredLauncher_Projectile").len());
        for event in sim.presentation_events() {
            match event {
                engine_sim::PresentationEvent::ProjectileLaunched { source, .. } => {
                    if let Some(j) = platforms.iter().position(|id| id == source) {
                        releases[j] += 1;
                    }
                }
                engine_sim::PresentationEvent::EntityDestroyed {
                    template,
                    warhead: Some(_),
                    ..
                } if Some(*template) == s.template("DredLauncher_Projectile") => kills += 1,
                _ => {}
            }
        }
    }
    eprintln!("peak={peak} releases={releases:?} kills={kills}");
    assert!(peak >= 24 && kills > 0);
    assert_eq!(releases, [4; 12]);
}

#[test]
fn mounted_pairs_keep_the_deck_axis_even_when_target_is_abeam() {
    let packs = inputs();
    let s = packs[0].symbols.clone();
    let mut m = Match {
        sims: packs.map(|pack| coast_input(5, pack).0),
        frame: 0,
    };
    m.step(&[spawn(&s, PLAYER, "DRED", 25, 16)]);
    let ship = unit(&m.sims[0], &s, "DRED");
    assert_eq!(m.sims[0].facing(ship), Some(0));
    m.step(&[Command::ForceAttack {
        house: PLAYER,
        entities: vec![ship],
        target: AbilityTarget::Cell(CellCoord { x: 25, y: 30 }),
    }]);
    let sim = &m.sims[0];
    let base = sim.position(ship).unwrap();
    let first = unit(sim, &s, "DredLauncher_Projectile");
    let center = sim.position(first).unwrap();
    assert_eq!(center.x.to_bits() - base.x.to_bits(), 30 << 24);
    assert_eq!(center.y.to_bits() - base.y.to_bits(), -43 << 24);
    for age in 0..=80 {
        let sim = &m.sims[0];
        assert_eq!(sim.position(first), Some(center));
        let rounds = ids(sim, &s, "DredLauncher_Projectile");
        assert_eq!(rounds.len(), if age < 9 { 1 } else { 2 });
        for id in rounds {
            let [x, y, z] = sim.held_direction(id).unwrap();
            assert!(x > 0 && z >= 0);
            assert_eq!(y, 0);
        }
        m.step(&[]);
    }
    let mut turned = false;
    for i in 1..=250 {
        let sim = &m.sims[0];
        let Some(pose) = sim.spatial_pose(first) else {
            break;
        };
        if i <= 10 {
            assert_eq!(pose.position.y, center.y);
            assert!(pose.position.x > center.x);
        }
        turned |= pose.position.y > center.y;
        m.step(&[]);
    }
    assert!(turned && m.sims[0].position(first).is_none());
}
