// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Repeat the production pack's real link and delivery policies in a field
//! of neighboring sites. No changes to the global simulation work budgets.
use super::*;

fn sites() -> impl Iterator<Item = (i32, i32)> {
    (0..3).flat_map(|row| (0..4).map(move |col| (5 + 16 * col, 7 + 16 * row)))
}

fn activate_all(sim: &mut Sim, s: &Symbols, name: &str, ability: &str) {
    let orders = find(sim, s, name)
        .into_iter()
        .map(|caster| Command::RequestAbility {
            house: PLAYER,
            caster: caster.into(),
            ability: s.ability(ability).unwrap(),
        })
        .collect::<Vec<_>>();
    assert_eq!(orders.len(), sites().count());
    sim.step(&orders).unwrap();
}

#[test]
fn neighboring_work_crews_deliver_to_their_own_site_and_recover_together() {
    // Search areas overlap even though each site has a nearby deposit.
    let stock = sites()
        .flat_map(|(x, y)| {
            (3..8).flat_map(move |dx| {
                (-2..=2).map(move |dy| {
                    (
                        x + dx,
                        y + dy,
                        if dy == 0 { "GemField" } else { "OreField" },
                    )
                })
            })
        })
        .collect::<Vec<_>>();
    let (mut sim, s) = economy(9, 0, &stock);
    sim.step(
        &sites()
            .map(|(x, y)| spawn(&s, PLAYER, "SMIN", x, y))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    activate_all(&mut sim, &s, "SMIN", "UnpackHub");
    tick(&mut sim, 30);
    let depots = find(&sim, &s, "YAREFN");
    let crew = find(&sim, &s, "SLAV");
    assert_eq!(depots.len(), sites().count());
    assert_eq!(crew.len(), depots.len() * 5, "{:?}", sim.diagnostics());
    let mut teams = vec![Vec::new(); depots.len()];
    for &worker in &crew {
        let home = sim.position(worker).unwrap().cell_floor();
        let i = depots
            .iter()
            .position(|&id| {
                let p = sim.position(id).unwrap().cell_floor();
                p.x.abs_diff(home.x) <= 6 && p.y.abs_diff(home.y) <= 6
            })
            .unwrap();
        teams[i].push(worker);
    }
    assert!(teams.iter().all(|group| group.len() == 5));
    let mut income = vec![0; depots.len()];
    let ore = s.counter("HandOre").unwrap();
    let gems = s.counter("HandGem").unwrap();
    let value = |sim: &Sim, worker| {
        let account = ScopeTarget::Entity(worker);
        25 * sim.counter(account, ore).unwrap() + 50 * sim.counter(account, gems).unwrap()
    };
    let mut previous = vec![[0; 5]; depots.len()];
    let mut cash = funds(&sim, &s);
    for _ in 0..825 {
        tick(&mut sim, 1);
        assert!(sim.gather_diagnostic().is_none());
        assert!(!sim.data_link_transfer_work_exhausted());
        // Same-frame credits can be merged. Reconcile actual cargo and
        // money for the whole frame, independently of optional HUD receipts.
        let mut credited = 0;
        for (i, group) in teams.iter().enumerate() {
            for (j, &worker) in group.iter().enumerate() {
                let held = value(&sim, worker);
                let last = std::mem::replace(&mut previous[i][j], held);
                if held < last {
                    assert_eq!(held, 0);
                    income[i] += last;
                    credited += last;
                }
                if let Some((id, _)) = sim.route_delivery(worker) {
                    assert_eq!(id, depots[i]);
                }
            }
        }
        let balance = funds(&sim, &s);
        assert_eq!(balance - cash, credited, "frame {}", sim.frame());
        cash = balance;
    }
    assert!(income.iter().all(|v| *v > 0), "{income:?}");

    let losses = teams
        .iter()
        .map(|group| Command::Despawn { entity: group[0] })
        .collect::<Vec<_>>();
    sim.step(&losses).unwrap();
    tick(&mut sim, 499);
    assert_eq!(find(&sim, &s, "SLAV").len(), depots.len() * 4);
    tick(&mut sim, 1);
    assert_eq!(find(&sim, &s, "SLAV").len(), depots.len() * 5);

    assert!(sim.diagnostics().is_empty(), "{:?}", sim.diagnostics());
}

#[test]
fn contested_power_links_never_double_count_sources_and_reassign_on_loss() {
    let (mut sim, s) = economy(10, 0, &[]);
    sim.step(
        &sites()
            .map(|(x, y)| spawn(&s, PLAYER, "SMCV", x, y - 4))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    activate_all(&mut sim, &s, "SMCV", "DeploySoviet");
    let mut pairs = Vec::new();
    let mut soldiers = Vec::new();
    for (x, y) in sites() {
        let towers = [x - 1, x + 1].map(|tx| {
            sim.step(&[spawn(&s, PLAYER, "TESLA", tx, y)]).unwrap();
            let id = find(&sim, &s, "TESLA")
                .into_iter()
                .find(|&id| sim.is_blueprint_pending(id) == Some(true))
                .unwrap();
            place(&mut sim, &s, id, tx, y);
            id
        });
        pairs.push(towers);
        // Both receivers can reach all three occupants of the central cell.
        soldiers.extend([(); 3].map(|_| spawn(&s, PLAYER, "SHK", x, y)));
    }
    sim.step(&soldiers).unwrap();
    let mut retire = Vec::new();
    let mut keep = Vec::new();
    for [a, b] in pairs {
        let mut ids = [a, b];
        ids.sort_by_key(|&id| sim.contributors(id));
        assert_eq!(ids.map(|id| sim.contributors(id)), [Some(0), Some(3)]);
        retire.push(Command::Despawn { entity: ids[1] });
        keep.push(ids[0]);
    }
    assert!(sim.weapon_diagnostics().is_empty());
    sim.step(&retire).unwrap();
    tick(&mut sim, 1);
    for id in keep {
        assert_eq!(sim.contributors(id), Some(3));
    }
    assert!(sim.weapon_diagnostics().is_empty());
    assert!(sim.diagnostics().is_empty(), "{:?}", sim.diagnostics());
}
