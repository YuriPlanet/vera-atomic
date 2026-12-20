// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[path = "battle.rs"]
mod battle;
#[path = "field.rs"]
mod field;
#[path = "links.rs"]
mod links;
#[path = "naval.rs"]
mod naval;
#[path = "networks.rs"]
mod networks;

#[path = "ports.rs"]
mod ports;
#[path = "storage.rs"]
mod storage;
const PLAYER: HouseId = HouseId(0);
fn economy(side: u32, cash: i64, ore: &[(i32, i32, &str)]) -> (Sim, Symbols) {
    let source = RuleSources::read(&pack().join("rules.ini")).unwrap();
    let input = compile_layers(&source.layers().collect::<Vec<_>>()).unwrap();
    match_with(input, side, cash, ore)
}
fn match_with(
    input: Compilation,
    side: u32,
    cash: i64,
    ore: &[(i32, i32, &str)],
) -> (Sim, Symbols) {
    match_with_houses(input, side, cash, ore, false)
}
fn match_with_houses(
    input: Compilation,
    side: u32,
    cash: i64,
    ore: &[(i32, i32, &str)],
    neutral: bool,
) -> (Sim, Symbols) {
    let ground = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let cells = (0..48)
        .flat_map(|y| (0..64).map(move |x| (CellCoord { x, y }, ground)))
        .collect();
    let scene = InitialScene {
        resources: ore
            .iter()
            .map(|&(x, y, name)| InitialTileResource {
                cell: CellCoord { x, y },
                resource: resource(&input.symbols, name),
                amount: 12,
            })
            .collect(),
        ..InitialScene::default()
    };
    let mut sim = Sim::try_start_on_map(
        input.rules,
        [
            HouseSetup { side, alliance: 0 },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
            HouseSetup {
                side: 0,
                alliance: 2,
            },
        ]
        .into_iter()
        .take(if neutral { 3 } else { 2 })
        .collect(),
        Arc::new(StaticMap::from_cells(cells).unwrap()),
        &scene,
        &[],
    )
    .unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(PLAYER),
        counter: input.symbols.counter("Money").unwrap(),
        delta: cash,
    }])
    .unwrap();
    (sim, input.symbols)
}

fn find(sim: &Sim, s: &Symbols, name: &str) -> Vec<EntityId> {
    let t = s.template(name).unwrap();
    sim.entities()
        .filter(|&e| sim.template(e) == Some(t) && sim.owner(e) == Some(PLAYER))
        .collect()
}
fn unit(sim: &Sim, s: &Symbols, name: &str) -> EntityId {
    find(sim, s, name)
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("missing {name} at {} {:?}", sim.frame(), sim.diagnostics()))
}
fn request(sim: &mut Sim, s: &Symbols, caster: EntityId, name: &str) {
    sim.step(&[Command::RequestAbility {
        house: PLAYER,
        caster,
        ability: s.ability(name).unwrap(),
    }])
    .unwrap();
}
fn funds(sim: &Sim, s: &Symbols) -> i64 {
    sim.counter(ScopeTarget::House(PLAYER), s.counter("Money").unwrap())
        .unwrap()
}
fn tick(sim: &mut Sim, n: u64) {
    for _ in 0..n {
        sim.step(&[]).unwrap();
    }
}
fn place(sim: &mut Sim, s: &Symbols, id: EntityId, x: i32, y: i32) {
    request(sim, s, id, "PlaceBuilding");
    sim.step(&[Command::SelectAbilityTarget {
        house: PLAYER,
        caster: id,
        cast: sim.cast_sessions(id)[0].id,
        target: AbilityTarget::Cell(CellCoord { x, y }),
    }])
    .unwrap();
    assert_eq!(
        sim.is_blueprint_pending(id),
        Some(false),
        "{x} {y} {:?}",
        sim.diagnostics()
    );
}
fn order(sim: &mut Sim, s: &Symbols, factory: EntityId, name: &str, product: &str) -> EntityId {
    let prev = find(sim, s, product);
    request(sim, s, factory, name);
    assert!(
        !sim.production_queue(factory).is_empty(),
        "refused {name} ({}) {:?}",
        funds(sim, s),
        sim.diagnostics()
    );
    for _ in 0..5000 {
        sim.step(&[]).unwrap();
        if let Some(new) = find(sim, s, product)
            .into_iter()
            .find(|id| !prev.contains(id))
        {
            return new;
        }
    }
    panic!("timeout {name} ({}) {:?}", funds(sim, s), sim.diagnostics())
}
fn build(sim: &mut Sim, s: &Symbols, yard: EntityId, b: &str, x: i32, y: i32) -> EntityId {
    let plan = order(sim, s, yard, &format!("Build{b}"), b);
    assert_eq!(sim.is_blueprint_pending(plan), Some(true));
    place(sim, s, plan, x, y);
    plan
}

#[test]
fn third_house_grows_from_one_vehicle_without_grants() {
    let stock = (19..24)
        .flat_map(|x| {
            (9..14).map(move |y| (x, y, if y % 2 == 0 { "OreField" } else { "GemField" }))
        })
        .collect::<Vec<_>>();
    let (mut sim, s) = economy(9, 5200, &stock);
    sim.step(&[spawn(&s, PLAYER, "PCV", 11, 11)]).unwrap();
    let pcv = unit(&sim, &s, "PCV");
    request(&mut sim, &s, pcv, "DeployYard");
    let yard = unit(&sim, &s, "YACNST");
    build(&mut sim, &s, yard, "YAPOWR", 15, 10);
    let mine = build(&mut sim, &s, yard, "YAREFN", 17, 13);
    assert_eq!(funds(&sim, &s), 2850);
    tick(&mut sim, 30);
    let crew = find(&sim, &s, "SLAV");
    assert_eq!(crew.len(), 5, "{:?}", sim.diagnostics());
    assert_eq!(
        crew.iter()
            .filter(|&&e| sim.spatial_pose(e).is_some())
            .count(),
        5
    );
    let mut digging = false;
    let mut carrying = false;
    for _ in 0..825 {
        tick(&mut sim, 1);
        for &worker in &crew {
            if let Some((work, load)) = sim.route_activity(worker) {
                digging |= work.is_some();
                carrying |= load && work.is_none() && sim.route_delivery(worker).is_some();
            }
        }
    }
    assert!(digging && carrying);
    assert!(
        funds(&sim, &s) > 2850,
        "no delivery {:?}",
        sim.diagnostics()
    );
    let casualty = crew[0];
    sim.step(&[Command::Despawn { entity: casualty }]).unwrap();
    let lost = sim.frame();
    request(&mut sim, &s, mine, "PackHub");
    let mobile = unit(&sim, &s, "SMIN");
    assert!(sim.has_tag(ScopeTarget::Entity(mobile), s.tag("ResourceHub").unwrap()));
    tick(&mut sim, 200);
    assert_eq!(
        sim.container_templates(mobile).count(),
        4,
        "{:?}",
        sim.diagnostics()
    );
    request(&mut sim, &s, mobile, "UnpackHub");
    let replacement = unit(&sim, &s, "YAREFN");
    assert_eq!(sim.is_blueprint_pending(replacement), Some(false));
    assert!(sim.has_tag(
        ScopeTarget::Entity(replacement),
        s.tag("DispatchReady").unwrap()
    ));
    while sim.frame() < lost + 499 {
        sim.step(&[]).unwrap();
        assert_eq!(find(&sim, &s, "SLAV").len(), 4);
    }
    tick(&mut sim, 1);
    assert_eq!(find(&sim, &s, "SLAV").len(), 5);
    let barracks = build(&mut sim, &s, yard, "YABRCK", 10, 15);
    order(&mut sim, &s, barracks, "TrainINIT", "INIT");
    let factory = build(&mut sim, &s, yard, "YAWEAP", 14, 6);
    order(&mut sim, &s, factory, "TrainLTNK", "LTNK");
    build(&mut sim, &s, yard, "NAPSIS", 13, 15);
    assert_eq!(
        sim.counter(
            ScopeTarget::House(PLAYER),
            s.counter("PowerDemand").unwrap()
        ),
        Some(85)
    );
    assert!(sim.diagnostics().is_empty(), "{:?}", sim.diagnostics());
}

#[test]
fn all_tech_releases_designs_but_requires_the_actual_factory() {
    for side in [0, 9, 10, 11] {
        let (mut sim, s) = economy(side, 10000, &[]);
        sim.step(&[spawn(&s, PLAYER, "AMCV", 11, 11)]).unwrap();
        let base = unit(&sim, &s, "AMCV");
        request(&mut sim, &s, base, "Deploy");
        let yard = unit(&sim, &s, "GACNST");
        request(&mut sim, &s, yard, "TrainBEAG");
        assert!(sim.production_queue(yard).is_empty());
        assert_eq!(funds(&sim, &s), 10000);
        if side != 10 {
            request(&mut sim, &s, yard, "BuildGAAIRC");
            assert!(sim.production_queue(yard).is_empty());
            assert_eq!(funds(&sim, &s), 10000);
            continue;
        }
        build(&mut sim, &s, yard, "GAPOWR", 15, 10);
        let deck = build(&mut sim, &s, yard, "GAAIRC", 10, 15);
        order(&mut sim, &s, deck, "TrainBEAG", "BEAG");
        order(&mut sim, &s, deck, "TrainORCA", "ORCA");
        assert_eq!(funds(&sim, &s), 5800);
    }
}

#[test]
fn third_house_migrates_to_a_distant_patch_without_duplicating_members() {
    let (mut sim, s) = economy(9, 5200, &[(38, 14, "OreField"), (39, 14, "GemField")]);
    sim.step(&[spawn(&s, PLAYER, "PCV", 11, 11)]).unwrap();
    let pcv = unit(&sim, &s, "PCV");
    request(&mut sim, &s, pcv, "DeployYard");
    let yard = unit(&sim, &s, "YACNST");
    build(&mut sim, &s, yard, "YAPOWR", 15, 10);
    let first = build(&mut sim, &s, yard, "YAREFN", 17, 13);
    let cash = funds(&sim, &s);
    let mut departed = false;
    let mut moving = false;
    let mut worker_ids = Vec::new();
    for _ in 0..1800 {
        sim.step(&[]).unwrap();
        let crew = find(&sim, &s, "SLAV");
        if worker_ids.is_empty() && crew.len() == 5 {
            worker_ids = crew.clone();
        }
        if !worker_ids.is_empty() {
            assert_eq!(worker_ids, crew);
        }
        if let Some(&mobile) = find(&sim, &s, "SMIN").first() {
            departed = true;
            moving |= sim.position(mobile).unwrap().cell_floor().x > 25;
        }
        if funds(&sim, &s) > cash {
            break;
        }
    }
    assert!(departed && moving, "{:?}", sim.diagnostics());
    let mine = unit(&sim, &s, "YAREFN");
    assert_ne!(mine, first);
    assert!(sim.position(mine).unwrap().cell_floor().x >= 34);
    assert_eq!(worker_ids.len(), 5);
    assert!(funds(&sim, &s) > cash, "{:?}", sim.diagnostics());
}

#[path = "nations.rs"]
mod nations;

mod extensions;
fn profile_inputs(names: &[&str]) -> [Compilation; 3] {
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
    fs::write(
        manifest,
        names.iter().fold(text, |manifest, name| {
            format!("{manifest}\nprofile_{name}=profiles/{name}.ini\n")
        }),
    )
    .unwrap();
    compile_directory(&temp.0)
}

#[path = "supply.rs"]
mod supply;
