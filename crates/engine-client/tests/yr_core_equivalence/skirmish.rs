// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::sync::LazyLock;

#[path = "battle.rs"]
mod battle;
#[path = "disk.rs"]
mod disk;
#[path = "field.rs"]
mod field;
#[path = "launches.rs"]
mod launches;
#[path = "links.rs"]
mod links;
#[path = "naval.rs"]
mod naval;
#[path = "networks.rs"]
mod networks;
#[path = "pace.rs"]
mod pace;

#[path = "air_spread.rs"]
mod air_spread;
#[path = "armament.rs"]
mod armament;
#[path = "authority.rs"]
mod authority;
#[path = "contact_passage.rs"]
mod contact_passage;
#[path = "control.rs"]
mod control;
#[path = "handoff.rs"]
mod handoff;
#[path = "ordnance.rs"]
mod ordnance;
#[path = "ports.rs"]
mod ports;
#[path = "repairs.rs"]
mod repairs;
#[path = "room.rs"]
mod room;
#[path = "service_limits.rs"]
mod service_limits;
#[path = "standard.rs"]
mod standard;
#[path = "storage.rs"]
mod storage;
#[path = "strike.rs"]
mod strike;
#[path = "support.rs"]
mod support;
#[path = "weapon_terrain.rs"]
mod weapon_terrain;
const PLAYER: HouseId = HouseId(0);

// Single-input fixtures keep independent simulations without launching the
// three-path export checks when running one filtered scenario.
static PLAIN: LazyLock<Compilation> = LazyLock::new(|| compile_plain(None));

fn compile_plain(extra: Option<IniLayer<'_>>) -> Compilation {
    let source = RuleSources::read(&pack().join("rules.ini")).unwrap();
    compile_layers(&source.layers().chain(extra).collect::<Vec<_>>()).unwrap()
}

fn switchable_factories() -> Compilation {
    static INPUT: LazyLock<Compilation> = LazyLock::new(|| {
        compile_plain(Some(IniLayer {
            name: "switchable-factories.ini",
            text: include_str!("../../scenarios/skirmish-pack/testing/switchable-factories.ini"),
        }))
    });
    INPUT.clone()
}

fn economy(side: u32, cash: i64, ore: &[(i32, i32, &str)]) -> (Sim, Symbols) {
    match_with(PLAIN.clone(), side, cash, ore)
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
    match_roster(input, side, cash, ore, if neutral { 3 } else { 2 })
}

fn match_roster(
    input: Compilation,
    side: u32,
    cash: i64,
    ore: &[(i32, i32, &str)],
    houses: u32,
) -> (Sim, Symbols) {
    roster_with_fog(input, side, cash, ore, houses, None)
}

fn roster_with_fog(
    input: Compilation,
    side: u32,
    cash: i64,
    ore: &[(i32, i32, &str)],
    houses: u32,
    fog_mode: Option<engine_schema::FogMode>,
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
        fog_mode,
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
        (0..houses)
            .map(|alliance| HouseSetup {
                alliance,
                side: match alliance {
                    0 => side,
                    1 => 1,
                    _ => 0,
                },
            })
            .collect(),
        Arc::new(StaticMap::from_cells(cells).unwrap()),
        &scene,
        &[],
    )
    .unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(PLAYER),
        counter: input.symbols.counter("Economy_Credits").unwrap(),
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
        caster: caster.into(),
        ability: s.ability(name).unwrap(),
    }])
    .unwrap();
}
fn funds(sim: &Sim, s: &Symbols) -> i64 {
    sim.counter(
        ScopeTarget::House(PLAYER),
        s.counter("Economy_Credits").unwrap(),
    )
    .unwrap()
}
/// The command only starts travel. Even an adjacent visitor must spend a
/// movement leg entering the footprint before the effect can commit.
fn wait_for_entry(sim: &mut Sim, member: EntityId) {
    assert!(sim.is_alive(member));
    for _ in 0..64 {
        tick(sim, 1);
        if !sim.is_alive(member) {
            return;
        }
    }
    panic!(
        "entry stalled at {:?}: {:?}",
        sim.position(member),
        sim.ability_diagnostics()
    );
}
fn tick(sim: &mut Sim, n: u64) {
    for _ in 0..n {
        super::profile::step(sim, &[]);
    }
}
fn place(sim: &mut Sim, s: &Symbols, id: EntityId, x: i32, y: i32) {
    request(sim, s, id, "Ability_PlaceBuilding");
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: PLAYER,
        caster: engine_sim::AbilityCaster::Entity(id),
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
    let plan = order(sim, s, yard, &format!("{b}_Build"), b);
    assert_eq!(sim.is_blueprint_pending(plan), Some(true));
    place(sim, s, plan, x, y);
    plan
}

#[test]
fn third_house_grows_from_one_vehicle_without_grants() {
    let stock = (19..24)
        .flat_map(|x| {
            (9..14).map(move |y| {
                (
                    x,
                    y,
                    if y % 2 == 0 {
                        "TileResource_OreField"
                    } else {
                        "TileResource_GemField"
                    },
                )
            })
        })
        .collect::<Vec<_>>();
    let (mut sim, s) = economy(9, 5200, &stock);
    sim.step(&[spawn(&s, PLAYER, "PCV", 11, 11)]).unwrap();
    let pcv = unit(&sim, &s, "PCV");
    request(&mut sim, &s, pcv, "PCV_Deploy");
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
    request(&mut sim, &s, mine, "Ability_PackHub");
    let mobile = unit(&sim, &s, "SMIN");
    assert!(sim.has_tag(
        ScopeTarget::Entity(mobile),
        s.tag("Mining_ResourceHub").unwrap()
    ));
    tick(&mut sim, 200);
    assert_eq!(
        sim.container_templates(mobile).count(),
        4,
        "{:?}",
        sim.diagnostics()
    );
    request(&mut sim, &s, mobile, "Ability_UnpackHub");
    let replacement = unit(&sim, &s, "YAREFN");
    assert_eq!(sim.is_blueprint_pending(replacement), Some(false));
    assert!(sim.has_tag(
        ScopeTarget::Entity(replacement),
        s.tag("Mining_DispatchReady").unwrap()
    ));
    while sim.frame() < lost + 499 {
        sim.step(&[]).unwrap();
        assert_eq!(find(&sim, &s, "SLAV").len(), 4);
    }
    tick(&mut sim, 1);
    assert_eq!(find(&sim, &s, "SLAV").len(), 5);
    let barracks = build(&mut sim, &s, yard, "YABRCK", 10, 15);
    order(&mut sim, &s, barracks, "INIT_Train", "INIT");
    let factory = build(&mut sim, &s, yard, "YAWEAP", 14, 6);
    order(&mut sim, &s, factory, "LTNK_Train", "LTNK");
    build(&mut sim, &s, yard, "NAPSIS", 13, 15);
    assert_eq!(
        sim.counter(
            ScopeTarget::House(PLAYER),
            s.counter("Power_Demand").unwrap()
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
        request(&mut sim, &s, base, "AMCV_Deploy");
        let yard = unit(&sim, &s, "GACNST");
        request(&mut sim, &s, yard, "BEAG_Train");
        assert!(sim.production_queue(yard).is_empty());
        assert_eq!(funds(&sim, &s), 10000);
        if side != 10 {
            request(&mut sim, &s, yard, "GAAIRC_Build");
            assert!(sim.production_queue(yard).is_empty());
            assert_eq!(funds(&sim, &s), 10000);
            continue;
        }
        build(&mut sim, &s, yard, "GAPOWR", 15, 10);
        let deck = build(&mut sim, &s, yard, "GAAIRC", 10, 15);
        order(&mut sim, &s, deck, "BEAG_Train", "BEAG");
        order(&mut sim, &s, deck, "ORCA_Train", "ORCA");
        assert_eq!(funds(&sim, &s), 5800);
    }
}

#[test]
fn third_house_migrates_to_a_distant_patch_without_duplicating_members() {
    let (mut sim, s) = economy(
        9,
        5200,
        &[
            (38, 14, "TileResource_OreField"),
            (39, 14, "TileResource_GemField"),
        ],
    );
    sim.step(&[spawn(&s, PLAYER, "PCV", 11, 11)]).unwrap();
    let pcv = unit(&sim, &s, "PCV");
    request(&mut sim, &s, pcv, "PCV_Deploy");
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

#[test]
fn two_refineries_keep_members_and_remaining_waits_through_pack_unpack() {
    let stock = (19..26)
        .flat_map(|x| (9..14).map(move |y| (x, y, "TileResource_OreField")))
        .collect::<Vec<_>>();
    let (mut sim, s) = economy(9, 9000, &stock);
    sim.step(&[spawn(&s, PLAYER, "PCV", 11, 11)]).unwrap();
    let pcv = unit(&sim, &s, "PCV");
    request(&mut sim, &s, pcv, "PCV_Deploy");
    let yard = unit(&sim, &s, "YACNST");
    build(&mut sim, &s, yard, "YAPOWR", 15, 10);
    build(&mut sim, &s, yard, "YAREFN", 17, 13);
    build(&mut sim, &s, yard, "YAREFN", 14, 14);
    while find(&sim, &s, "SLAV").len() < 10 {
        tick(&mut sim, 1);
        assert!(sim.frame() < 3000, "{:?}", sim.diagnostics());
    }
    let crew = find(&sim, &s, "SLAV");
    assert_eq!(crew.len(), 10);
    let mines = find(&sim, &s, "YAREFN");
    assert_eq!(mines.len(), 2);
    // Each mine loses one member at a different frame before both pack on the
    // same frame, so their remaining replacement waits differ.
    sim.step(&[Command::Despawn { entity: crew[0] }]).unwrap();
    let first_loss = sim.frame();
    tick(&mut sim, 12);
    sim.step(&[Command::Despawn { entity: crew[5] }]).unwrap();
    let second_loss = sim.frame();
    assert_eq!(find(&sim, &s, "SLAV").len(), 8);
    let pack = s.ability("Ability_PackHub").unwrap();
    let unpack = s.ability("Ability_UnpackHub").unwrap();
    sim.step(&[
        Command::RequestAbility {
            house: PLAYER,
            caster: mines[0].into(),
            ability: pack,
        },
        Command::RequestAbility {
            house: PLAYER,
            caster: mines[1].into(),
            ability: pack,
        },
    ])
    .unwrap();
    let mobiles = find(&sim, &s, "SMIN");
    assert_eq!(mobiles.len(), 2, "{:?}", sim.diagnostics());
    for &mobile in &mobiles {
        assert!(sim.has_tag(
            ScopeTarget::Entity(mobile),
            s.tag("Mining_ResourceHub").unwrap()
        ));
    }
    tick(&mut sim, 150);
    assert_eq!(find(&sim, &s, "SLAV").len(), 8);
    let carried: usize = mobiles
        .iter()
        .map(|&mobile| sim.container_templates(mobile).count())
        .sum();
    assert_eq!(carried, 8, "{:?}", sim.diagnostics());
    sim.step(&[
        Command::RequestAbility {
            house: PLAYER,
            caster: mobiles[0].into(),
            ability: unpack,
        },
        Command::RequestAbility {
            house: PLAYER,
            caster: mobiles[1].into(),
            ability: unpack,
        },
    ])
    .unwrap();
    assert_eq!(find(&sim, &s, "YAREFN").len(), 2, "{:?}", sim.diagnostics());
    let mut refills = Vec::new();
    for _ in 0..700 {
        tick(&mut sim, 1);
        let alive = find(&sim, &s, "SLAV").len();
        assert!(alive <= 10);
        if alive > 8 + refills.len() {
            refills.push(sim.frame());
        }
        if refills.len() == 2 {
            break;
        }
    }
    assert_eq!(refills.len(), 2, "{:?}", sim.diagnostics());
    assert_eq!(find(&sim, &s, "SLAV").len(), 10);
    assert_eq!(refills[0] - first_loss, 500, "{refills:?} {first_loss}");
    assert_eq!(
        refills[1] - second_loss,
        refills[0] - first_loss,
        "{refills:?} {first_loss} {second_loss}"
    );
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

fn blocked_migration(manual: bool) -> (Sim, Symbols, EntityId, EntityId, CellCoord) {
    const CAPTURE: IniLayer<'static> = IniLayer {
        name: "capture.ini",
        text: "
[Entity:ProbeCaptor]
Events=TakeMobile
[Filter:OnlyMobile]
RequireTags=SMIN
[SearchArea:CloseMobile]
Radius=4
MaxTargets=1
IndexTag=SMIN
TargetFilter=OnlyMobile
[Event:TakeMobile]
Event=OnSpawn
Effect=Eff_SearchArea(Self,CloseMobile,TakeNow)
[Effect:TakeNow]
Op=Eff_TransferOwner(Target,OwnerHouse)
",
    };
    static INPUT: LazyLock<Compilation> = LazyLock::new(|| compile_plain(Some(CAPTURE)));
    let (mut sim, s) = match_with(INPUT.clone(), 9, 5200, &[(38, 14, "TileResource_GemField")]);
    sim.step(&[spawn(&s, PLAYER, "PCV", 11, 11)]).unwrap();
    let pcv = unit(&sim, &s, "PCV");
    request(&mut sim, &s, pcv, "PCV_Deploy");
    let yard = unit(&sim, &s, "YACNST");
    build(&mut sim, &s, yard, "YAPOWR", 15, 10);
    build(&mut sim, &s, yard, "YAREFN", 17, 13);
    for _ in 0..180 {
        sim.step(&[]).unwrap();
        if !find(&sim, &s, "SMIN").is_empty() {
            break;
        }
    }
    let mobile = unit(&sim, &s, "SMIN");
    // The nearest free 2x2 origin is (38,15). Block its far corner
    // after the choice, without occupying the destination of the move.
    let site = CellCoord { x: 38, y: 15 };
    sim.step(&[spawn(&s, PLAYER, "SMCV", 39, 16)]).unwrap();
    let blocker = unit(&sim, &s, "SMCV");
    if manual {
        sim.step(&[Command::Move {
            house: PLAYER,
            entities: vec![mobile],
            target: site,
            append: false,
        }])
        .unwrap();
    }
    for _ in 0..1400 {
        sim.step(&[]).unwrap();
        if sim.movement_status(mobile).is_some_and(|m| m.arrivals == 1) {
            assert_eq!(sim.position(mobile).unwrap().cell_floor(), site);
            assert!(sim.diagnostics().is_empty(), "{:?}", sim.diagnostics());
            return (sim, s, mobile, blocker, site);
        }
    }
    panic!(
        "no arrival {:?} {:?} {:?}",
        sim.position(mobile),
        sim.movement_status(mobile),
        sim.diagnostics()
    );
}

#[test]
fn survey_retries_once_at_thirty_then_reselects_only_if_still_blocked() {
    for free in [true, false] {
        let (mut sim, s, mobile, blocker, site) = blocked_migration(false);
        let arrived = sim.frame();
        if free {
            sim.step(&[Command::Despawn { entity: blocker }]).unwrap();
        }
        while sim.frame() < arrived + 29 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.position(mobile).unwrap().cell_floor(), site);
        assert!(find(&sim, &s, "YAREFN").is_empty());
        sim.step(&[]).unwrap();
        if !free {
            assert!(
                !sim.movement_status(mobile).unwrap().ready,
                "{:?}",
                sim.diagnostics()
            );
            tick(&mut sim, 155);
        }
        let mine = unit(&sim, &s, "YAREFN");
        assert_eq!(sim.position(mine).unwrap().cell_floor() == site, free);
        assert_eq!(find(&sim, &s, "SLAV").len(), 5);
    }
}

#[test]
fn survey_stop_at_deadline_revokes_retry_and_invalid_stop_does_not() {
    for house in [PLAYER, HouseId(1)] {
        let (mut sim, s, mobile, blocker, _) = blocked_migration(false);
        tick(&mut sim, 29);
        sim.step(&[
            Command::Despawn { entity: blocker },
            Command::Stop {
                house,
                entities: vec![mobile],
            },
        ])
        .unwrap();
        tick(&mut sim, 35);
        assert_eq!(find(&sim, &s, "YAREFN").len(), usize::from(house != PLAYER));
    }
}

#[test]
fn survey_manual_destination_and_owner_transfer_cannot_reuse_the_auto_retry() {
    for manual in [true, false] {
        let (mut sim, s, mobile, blocker, site) = blocked_migration(manual);
        if !manual {
            sim.step(&[spawn(&s, HouseId(1), "ProbeCaptor", 36, 15)])
                .unwrap();
            assert_eq!(sim.owner(mobile), Some(HouseId(1)));
        }
        sim.step(&[Command::Despawn { entity: blocker }]).unwrap();
        tick(&mut sim, 60);
        assert!(!sim.has_tag(
            ScopeTarget::Entity(mobile),
            s.tag("Mining_AutoSurvey").unwrap()
        ));
        assert_eq!(sim.position(mobile).unwrap().cell_floor(), site);
        assert_eq!(sim.template(mobile), s.template("SMIN"));
        assert!(sim.movement_status(mobile).unwrap().ready);
    }
}
