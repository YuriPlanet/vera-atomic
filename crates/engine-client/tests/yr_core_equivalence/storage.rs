// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn profile() -> [Compilation; 3] {
    static INPUTS: OnceLock<[Compilation; 3]> = OnceLock::new();
    INPUTS
        .get_or_init(|| {
            fn copy_rules(from: &Path, to: &Path) {
                fs::create_dir_all(to).unwrap();
                for entry in fs::read_dir(from).unwrap() {
                    let path = entry.unwrap().path();
                    let dest = to.join(path.file_name().unwrap());
                    if path.is_dir() {
                        copy_rules(&path, &dest);
                    } else if path.extension().is_some_and(|x| x == "ini") {
                        fs::copy(path, dest).unwrap();
                    }
                }
            }
            let temp = Exports::new();
            for name in ["rules", "yr-core"] {
                copy_rules(&pack().join(name), &temp.0.join(name));
            }
            fs::copy(pack().join("rules.ini"), temp.0.join("rules.ini")).unwrap();
            let manifest = temp.0.join("rules/rules.ini");
            let text = fs::read_to_string(&manifest).unwrap();
            fs::write(manifest, text + "\nprofile_storage=profiles/storage.ini\n").unwrap();
            compile_directory(&temp.0)
        })
        .clone()
}

#[test]
fn storage_profile_three_paths_real_deliveries() {
    exercise(profile());
}

#[test]
fn storage_profile_workers_keep_mixed_stock_across_pack_and_unpack() {
    let map: Vec<_> = (19..24)
        .flat_map(|x| {
            (9..14).map(move |y| (x, y, if y % 2 == 0 { "OreField" } else { "GemField" }))
        })
        .collect();
    let (mut sim, s) = match_with(profile()[0].clone(), 9, 5200, &map);
    sim.step(&[spawn(&s, PLAYER, "PCV", 11, 11)]).unwrap();
    let pcv = unit(&sim, &s, "PCV");
    request(&mut sim, &s, pcv, "DeployYard");
    let yard = unit(&sim, &s, "YACNST");
    build(&mut sim, &s, yard, "YAPOWR", 15, 10);
    let mine = build(&mut sim, &s, yard, "YAREFN", 17, 13);
    tick(&mut sim, 855);
    assert_eq!(find(&sim, &s, "SLAV").len(), 5);
    let value = |sim: &Sim, id| {
        let count = |name| {
            sim.counter(ScopeTarget::Entity(id), s.counter(name).unwrap())
                .unwrap()
        };
        25 * count("StoredOre") + 50 * count("StoredGems")
    };
    let earned = value(&sim, mine);
    assert!(earned > 0);
    assert_eq!(funds(&sim, &s), 2850 + earned);
    request(&mut sim, &s, mine, "PackHub");
    let mobile = unit(&sim, &s, "SMIN");
    assert_eq!(value(&sim, mobile), earned);
    assert_eq!(funds(&sim, &s), 2850);
    tick(&mut sim, 160);
    request(&mut sim, &s, mobile, "UnpackHub");
    let restored = unit(&sim, &s, "YAREFN");
    assert_eq!(value(&sim, restored), earned);
    assert_eq!(funds(&sim, &s), 2850 + earned);
    sim.step(&[Command::Despawn { entity: restored }]).unwrap();
    assert_eq!(funds(&sim, &s), 2850);
}

#[test]
fn storage_profile_distributes_on_sale_and_lights_only_follow_owned_stock() {
    let (mut sim, s) = match_with(profile()[0].clone(), 0, 0, &[]);
    sim.step(&[spawn(&s, PLAYER, "AMCV", 11, 11)]).unwrap();
    let mcv = unit(&sim, &s, "AMCV");
    request(&mut sim, &s, mcv, "Deploy");
    let mut stores = Vec::new();
    for x in [15, 20] {
        sim.step(&[spawn(&s, PLAYER, "GAREFN", x, 10)]).unwrap();
        let store = find(&sim, &s, "GAREFN")
            .into_iter()
            .find(|&e| sim.is_blueprint_pending(e) == Some(true))
            .unwrap();
        place(&mut sim, &s, store, x, 10);
        stores.push(store);
    }
    let id = stores[0];
    let mut last = 0;
    for level in [0, 49, 50, 99, 100, 149, 150, 200] {
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::Entity(id),
            counter: s.counter("StoredOre").unwrap(),
            delta: level - last,
        }])
        .unwrap();
        last = level;
        for tier in [2, 3, 4] {
            let name = format!("FillTier{tier}");
            let cond =
                engine_schema::ConditionId(s.iter().find(|sym| sym.name == name).unwrap().id);
            assert_eq!(
                sim.observe_entity_condition(PLAYER, id, cond, &mut 256)
                    .unwrap(),
                level >= 50 * (tier - 1)
            );
        }
    }
    assert_eq!(funds(&sim, &s), 5000);
    request(&mut sim, &s, id, "SellBuilding");
    assert_eq!(sim.owner(id), None);
    assert_eq!(funds(&sim, &s), 6000);
    assert_eq!(
        sim.counter(
            ScopeTarget::Entity(stores[1]),
            s.counter("StoredOre").unwrap()
        ),
        Some(200)
    );
}

#[test]
fn storage_profile_full_depot_releases_and_resumes_both_routes() {
    for (side, mcv, deploy, plant, worker, load, capacity) in [
        (0, "AMCV", "Deploy", "GAREFN", "CMIN", "ChronoOre", 20),
        (5, "SMCV", "DeploySoviet", "NAREFN", "HARV", "WarOre", 40),
    ] {
        let ore: Vec<_> = (13..24).map(|x| (x, 17, "OreField")).collect();
        let (mut sim, s) = match_with(profile()[0].clone(), side, 0, &ore);
        sim.step(&[spawn(&s, PLAYER, mcv, 11, 11)]).unwrap();
        let id = unit(&sim, &s, mcv);
        request(&mut sim, &s, id, deploy);
        sim.step(&[spawn(&s, PLAYER, plant, 15, 10)]).unwrap();
        let depot = unit(&sim, &s, plant);
        place(&mut sim, &s, depot, 15, 10);
        let stock = s.counter("StoredOre").unwrap();
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::Entity(depot),
            counter: stock,
            delta: 195,
        }])
        .unwrap();
        tick(&mut sim, 1800);
        let miner = unit(&sim, &s, worker);
        let cargo = s.counter(load).unwrap();
        assert_eq!(funds(&sim, &s), 5000, "{plant}");
        assert_eq!(
            sim.counter(ScopeTarget::Entity(miner), cargo),
            Some(capacity - 5)
        );
        assert!(sim.route_delivery(miner).is_none());
        assert_ne!(
            sim.position(miner).unwrap().cell_floor(),
            CellCoord { x: 19, y: 11 }
        );
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Money").unwrap(),
            delta: -1000,
        }])
        .unwrap();
        tick(&mut sim, 360);
        assert_eq!(funds(&sim, &s), 4000 + 25 * (capacity - 5), "{plant}");
    }
}
