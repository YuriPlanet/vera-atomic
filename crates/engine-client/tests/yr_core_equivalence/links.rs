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
                        if dy == 0 {
                            "TileResource_GemField"
                        } else {
                            "TileResource_OreField"
                        },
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
    activate_all(&mut sim, &s, "SMIN", "Ability_UnpackHub");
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
    let ore = s.counter("Counter_HandOre").unwrap();
    let gems = s.counter("Counter_HandGem").unwrap();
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
    activate_all(&mut sim, &s, "SMCV", "SMCV_Deploy");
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

#[test]
fn field_crew_redeployment_keeps_one_veterancy_history() {
    let (mut sim, s) = economy(9, 0, &[(13, 11, "TileResource_OreField")]);
    sim.step(&[spawn(&s, PLAYER, "SMIN", 10, 10)]).unwrap();
    let xp = s.counter("Rank_Experience").unwrap();
    let veteran = s.tag("Rank_Veteran").unwrap();
    let elite = s.tag("Rank_Elite").unwrap();
    for (form, ability, change, expected) in [
        ("SMIN", "Ability_UnpackHub", 5251, 5251),
        ("YAREFN", "Ability_PackHub", 5250, 10501),
        ("SMIN", "Ability_UnpackHub", 0, 10501),
    ] {
        let caster = unit(&sim, &s, form);
        if change != 0 {
            sim.step(&[Command::AddCounter {
                target: ScopeTarget::Entity(caster),
                counter: xp,
                delta: change,
            }])
            .unwrap();
        }
        request(&mut sim, &s, caster, ability);
        let next = if form == "SMIN" { "YAREFN" } else { "SMIN" };
        let target = ScopeTarget::Entity(unit(&sim, &s, next));
        assert_eq!(sim.counter(target, xp), Some(expected));
        assert_eq!(sim.has_tag(target, veteran), expected < 10500, "{form}");
        assert_eq!(sim.has_tag(target, elite), expected >= 10500, "{form}");
        if next == "SMIN" {
            // Allow the original five members to vacate the 2x2 footprint.
            tick(&mut sim, 200);
            assert_eq!(sim.container_templates(unit(&sim, &s, next)).count(), 5);
        } else {
            tick(&mut sim, 30);
            assert_eq!(find(&sim, &s, "SLAV").len(), 5);
        }
    }
    tick(&mut sim, 30);
    assert_eq!(find(&sim, &s, "SLAV").len(), 5);
}

#[test]
fn guards_reopen_work_only_on_a_confirmed_empty_post_and_stop_stays_stopped() {
    let paths = inputs();
    let symbols = paths[0].symbols.clone();
    for input in paths {
        for (miner, cargo) in [("HARV", "Counter_WarOre"), ("CMIN", "Counter_ChronoOre")] {
            let (mut sim, s) =
                match_with(input.clone(), 5, 0, &[(10, 10, "TileResource_OreField")]);
            sim.step(&[spawn(&s, PLAYER, miner, 10, 10)]).unwrap();
            let truck = unit(&sim, &s, miner);
            let stop = Command::Stop {
                house: PLAYER,
                entities: vec![truck],
            };
            sim.step(&[stop.clone(), spawn(&s, HouseId(1), "AMCV", 13, 10)])
                .unwrap();
            let foe = sim
                .entities()
                .find(|&e| sim.owner(e) == Some(HouseId(1)))
                .unwrap();
            assert_eq!(sim.route_activity(truck), None);
            sim.step(&[Command::Guard {
                retaliate: true,
                house: PLAYER,
                entities: vec![truck],
                target: None,
            }])
            .unwrap();
            tick(&mut sim, 30);
            assert_eq!(
                sim.route_activity(truck).is_none(),
                miner == "HARV",
                "{miner}: {:?}",
                sim.movement_status(truck)
            );
            if miner == "HARV" {
                let (now, max) = sim.health(foe).unwrap();
                assert!(now < max, "armed guard must shoot a valid hostile");
            }
            sim.step(&[Command::Despawn { entity: foe }]).unwrap();
            tick(&mut sim, 100);
            let stock = symbols.counter(cargo).unwrap();
            let amount = sim.counter(ScopeTarget::Entity(truck), stock).unwrap();
            assert!(
                amount > 0,
                "{miner} {:?} {:?}",
                sim.route_activity(truck),
                sim.movement_status(truck)
            );
            sim.step(&[stop]).unwrap();
            tick(&mut sim, 80);
            assert!(sim.route_activity(truck).is_none());
            assert_eq!(sim.counter(ScopeTarget::Entity(truck), stock), Some(amount));
        }
    }
}

#[test]
fn mobile_grid_changes_follow_counts_not_spawn_or_death_assumptions() {
    let paths = overlays::compile_scenario(IniLayer {
        name: "testing/mobile-power.ini",
        text: include_str!("../../scenarios/skirmish-pack/testing/mobile-power.ini"),
    });
    let s = paths[0].symbols.clone();
    let mut m = Match {
        sims: paths.map(new_match),
        frame: 0,
    };
    let rival = HouseId(1);
    let check = |m: &Match, ours: i64, theirs: i64, supply: i64| {
        let read = |h, name: &str| {
            m.sims[0]
                .counter(ScopeTarget::House(h), s.counter(name).unwrap())
                .unwrap()
        };
        assert_eq!(
            (
                read(PLAYER, "Power_Demand"),
                read(rival, "Power_Demand"),
                read(PLAYER, "Power_Supply")
            ),
            (ours, theirs, supply),
            "frame {}",
            m.frame
        );
    };
    m.step(&[
        spawn(&s, PLAYER, "PCV", 4, 4),
        spawn(&s, PLAYER, "AMCV", 6, 8),
        spawn(&s, rival, "AMCV", 20, 16),
        spawn(&s, rival, "AMCV", 28, 27),
    ]);
    check(&m, 12, 24, 50);
    m.step(&[spawn(&s, PLAYER, "YURI", 18, 16)]);
    let controller = unit(&m.sims[0], &s, "YURI");
    m.until(14);
    check(&m, 24, 12, 50);
    let chassis = m.sims[0]
        .entities()
        .find(|&u| m.sims[0].owner_bound(u))
        .unwrap();
    m.step(&[Command::RequestAbility {
        caster: chassis.into(),
        house: PLAYER,
        ability: s.ability("AMCV_Deploy").unwrap(),
    }]);
    let yard = unit(&m.sims[0], &s, "GACNST");
    assert!(m.sims[0].owner_bound(yard));
    check(&m, 24, 12, 50);
    let supply = unit(&m.sims[0], &s, "PCV");
    m.step(&[
        Command::Despawn { entity: controller },
        Command::Despawn { entity: supply },
    ]);
    assert_eq!(m.sims[0].owner(yard), Some(rival));
    check(&m, 12, 24, 0);
    m.step(&[Command::Despawn { entity: yard }]);
    check(&m, 12, 12, 0);
}
