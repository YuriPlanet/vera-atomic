// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::app::cncnet::{self, map};

fn stock(neutral: u32) -> Pack {
    layered(neutral, "")
}

fn layered(neutral: u32, ini: &str) -> Pack {
    Pack::read(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack"),
        ini,
        neutral,
    )
    .unwrap()
}

fn launch(pack: &Pack, settings: &str, starts: &str, size: i32) -> ScenarioSession {
    let config = cncnet::parse(&format!("[Settings]\nSeed=42\n{settings}"), "").unwrap();
    let mut imported = super::super::retail_scene::tests::fixture();
    imported.objects.overlays.clear();
    imported.objects.structures.clear();
    imported.objects.terrain.clear();
    let terrain = imported.map.cells().next().unwrap().1;
    imported.map = StaticMap::from_cells(
        (1..=size)
            .flat_map(|y| (1..=size).map(move |x| (CellCoord { x, y }, terrain)))
            .collect(),
    )
    .unwrap();
    let parts =
        map::extract(format!("[Basic]\nGameMode=standard\n[Waypoints]\n{starts}").as_bytes())
            .unwrap();
    ScenarioSession::from_spawn_pack(imported, &config, &parts, pack.clone()).unwrap()
}

fn number(s: &ScenarioSession, house: u32, name: &str) -> usize {
    let sim = s.host.sim();
    let template = s.host.symbols().template(name).unwrap();
    sim.entities()
        .filter(|&h| sim.owner(h) == Some(HouseId(house)) && sim.template(h) == Some(template))
        .count()
}

fn money(s: &ScenarioSession, house: u32) -> i64 {
    let counter = s.host.symbols().counter("Economy_Credits").unwrap();
    s.host
        .sim()
        .counter(ScopeTarget::House(HouseId(house)), counter)
        .unwrap()
}

#[test]
fn room_fog_is_authoritative_and_absent_means_classic_shroud() {
    use engine_schema::FogMode;
    let pack = stock(1);
    assert_eq!(pack.compiled.rules.fog_of_war().mode, FogMode::ShroudOnly);
    assert!(cncnet::parse("[Settings]\nFogOfWar=maybe", "").is_err());
    for game in ["Battle", "FreeForAll"] {
        let mut hashes = Vec::new();
        for (flag, expected) in [
            ("", FogMode::ShroudOnly),
            ("FogOfWar=no", FogMode::ShroudOnly),
            ("FogOfWar=yes", FogMode::ShroudAndFog),
        ] {
            let settings = format!("GameMode={game}\nUnitCount=0\nCrates=no\n{flag}");
            let mut session = launch(&pack, &settings, "0=5005", 25);
            assert_eq!(session.host.sim().fog_mode(), Some(expected));
            hashes.push(session.host.sim().state_hash());
            session.host.start_persistent_recording().unwrap();
            session.host.step(&[]).unwrap();
            let saved = session.host.snapshot_recording().unwrap();
            assert_eq!(
                session.host.verify(&saved).unwrap(),
                vec![session.host.sim().state_hash()]
            );
            session.host.step(&[]).unwrap();
            let replay = session.host.finish_recording().unwrap();
            assert_eq!(
                session.host.verify(&replay).unwrap().last().copied(),
                Some(session.host.sim().state_hash())
            );
        }
        assert_eq!(hashes[0], hashes[1]);
        assert_ne!(hashes[1], hashes[2]);
    }
}

#[test]
fn both_modes_grant_only_eligible_products_in_all_ten_countries() {
    let pack = stock(1);
    for mode in ["Battle", "FreeForAll"] {
        for side in 0..=9 {
            let (base, unit, foot, units, infantry) = match side {
                0..=4 => ("AMCV", "MTNK", "E1", 5, 5),
                5..=8 => ("SMCV", "HTNK", "E2", 4, 14),
                _ => ("PCV", "LTNK", "INIT", 5, 5),
            };
            let settings = format!("GameMode={mode}\nSide={side}\nCredits=1234");
            let mut s = launch(&pack, &settings, "0=5005", 12);
            assert_eq!(number(&s, 0, base), 1);
            assert_eq!(number(&s, 0, unit), units, "{side} {mode}");
            assert_eq!(number(&s, 0, foot), infantry);
            assert_eq!(money(&s, 0), 1234);
            let replay = s.record_empty(2).unwrap();
            assert_eq!(
                s.host.verify(&replay).unwrap().last().copied(),
                Some(s.host.sim().state_hash())
            );
            let low = launch(
                &pack,
                &format!("{settings}\nTechLevel=1\nBases=no\nUnitCount=3"),
                "0=5005",
                12,
            );
            assert_eq!(
                (
                    number(&low, 0, base),
                    number(&low, 0, unit),
                    number(&low, 0, foot)
                ),
                (0, 0, 3)
            );
        }
    }
}

#[test]
fn average_is_per_distinct_type_and_stalled_budget_is_refunded() {
    // Two countries sharing products have the same weight as a single one.
    // (200+700+900+100)/4 * 3 = 1425. Each spends two tanks, without a debit.
    let p = stock(3);
    let s = launch(
        &p,
        "Credits=71\nUnitCount=3\nAIPlayers=2\n[HouseHandicaps]\nMulti2=0\nMulti3=0\n[HouseCountries]\nMulti2=2\nMulti3=7",
        "0=4004\n1=4014\n2=14004",
        20,
    );
    assert_eq!(
        (
            number(&s, 0, "MTNK"),
            number(&s, 1, "MTNK"),
            number(&s, 2, "HTNK")
        ),
        (2, 2, 2)
    );
    for house in 0..3 {
        assert_eq!(money(&s, house), 71);
    }
    let p = stock(1);
    let s = launch(&p, "Credits=47\nUnitCount=2", "0=1001", 1);
    assert_eq!(number(&s, 0, "AMCV"), 1);
    assert_eq!(money(&s, 0), 47 + 900);
    let s = launch(&p, "Credits=47\nUnitCount=2\nBases=No", "0=1001", 1);
    assert_eq!(number(&s, 0, "MTNK"), 1);
    assert_eq!(money(&s, 0), 47 + 200);
}

fn setting(session: &ScenarioSession, name: &str) -> i64 {
    let counter = session.host.symbols().counter(name).unwrap();
    session
        .host
        .sim()
        .counter(ScopeTarget::Global, counter)
        .unwrap()
}

#[test]
fn opening_uses_counter_defaults_and_explicit_zero_values() {
    let mut pack = layered(
        1,
        "[Counter:Crate_WithBases]\nInitial=0\n[Counter:Technology_RoomTechLevel]\nInitial=1\n",
    );
    pack.forces.default_credits = Some(888);
    let low = launch(&pack, "UnitCount=2", "0=6006", 12);
    assert_eq!(
        (
            money(&low, 0),
            setting(&low, "Crate_WithBases"),
            setting(&low, "Technology_RoomTechLevel")
        ),
        (888, 0, 1)
    );
    assert_eq!(
        (
            number(&low, 0, "AMCV"),
            number(&low, 0, "E1"),
            number(&low, 0, "MTNK")
        ),
        (0, 2, 0)
    );
    let high = launch(
        &pack,
        "Credits=0\nTechLevel=2\nBases=Yes\nUnitCount=2",
        "0=6006",
        12,
    );
    assert_eq!(
        (
            money(&high, 0),
            setting(&high, "Crate_WithBases"),
            setting(&high, "Technology_RoomTechLevel")
        ),
        (0, 1, 2)
    );
    assert_eq!(
        (
            number(&high, 0, "AMCV"),
            number(&high, 0, "E1"),
            number(&high, 0, "MTNK")
        ),
        (1, 1, 1)
    );
    let none = launch(&pack, "Credits=0\nUnitCount=0", "0=6006", 12);
    assert_eq!((number(&none, 0, "E1"), money(&none, 0)), (0, 0));
}

#[test]
fn centered_starts_honor_shared_subcells_and_refund_only_the_excess() {
    let p = stock(1);
    let s = launch(
        &p,
        "Bases=no\nCredits=11\nTechLevel=1\nUnitCount=4\nCrates=no",
        "0=1001",
        1,
    );
    assert_eq!((number(&s, 0, "E1"), money(&s, 0)), (3, 211));
    let slots = s
        .host
        .sim()
        .entities()
        .filter_map(|id| s.host.sim().ground_subcell(id).map(|(_, slot, _)| slot))
        .collect::<BTreeSet<_>>();
    assert_eq!(slots.len(), 3);
    let mixed = launch(
        &p,
        "Bases=yes\nCredits=11\nTechLevel=1\nUnitCount=4\nCrates=no",
        "0=1001",
        1,
    );
    assert_eq!((number(&mixed, 0, "E1"), money(&mixed, 0)), (0, 811));
}

#[test]
fn independent_teams_block_alliance_changes_only_in_free_for_all_and_replay_the_result() {
    use engine_sim::FogCell;
    let pack = stock(3);
    let owner = HouseId(0);
    let other = HouseId(1);
    let remote = CellCoord { x: 21, y: 4 };
    for (mode, allies) in [("Battle", true), ("FreeForAll", false)] {
        let setup = format!(
            "GameMode={mode}\nAIPlayers=2\nUnitCount=0\nCrates=no\nShortGame=no\nBuildOffAlly=no\n[SpawnLocations]\nMulti1=0\nMulti2=1\nMulti3=2\n[HouseHandicaps]\nMulti2=1\nMulti3=1"
        );
        let mut s = launch(&pack, &setup, "0=4004\n1=4021\n2=21004", 25);
        assert_eq!(setting(&s, "Match_DiplomacyEnabled"), i64::from(allies));
        assert_eq!(
            (
                setting(&s, "Match_ShortGame"),
                setting(&s, "Match_AlliedPlacement")
            ),
            (0, 0)
        );
        let group = s.host.houses()[0].alliance;
        let origin = s.host.houses()[1].alliance;
        assert_eq!(
            s.host.sim().fog_at(owner, remote),
            Some(FogCell::Unexplored)
        );
        s.host.start_recording().unwrap();
        assert_eq!(s.host.sim().can_change_alliance(other, group), allies);
        s.host
            .step(&[Command::SetAlliance {
                house: other,
                alliance: group,
            }])
            .unwrap();
        assert_eq!(s.host.sim().houses_are_allied(owner, other), Some(allies));
        assert_eq!(
            s.host.sim().fog_at(owner, remote) == Some(FogCell::Visible),
            allies
        );
        assert!(!s.host.sim().can_change_alliance(HouseId(2), group));
        s.host
            .step(&[Command::SetAlliance {
                house: other,
                alliance: origin,
            }])
            .unwrap();
        assert_eq!(s.host.sim().houses_are_allied(owner, other), Some(false));
        assert_ne!(s.host.sim().fog_at(owner, remote), Some(FogCell::Visible));
        let replay = s.host.finish_recording().unwrap();
        assert_eq!(
            s.host.verify(&replay).unwrap().last(),
            Some(&s.host.sim().state_hash())
        );
    }
}

#[test]
fn main_products_search_from_authored_radius_and_expand_after_blocked_rings() {
    let p = stock(1);
    let center = CellCoord { x: 10, y: 10 };
    let distance = |c: CellCoord| c.x.abs_diff(center.x).max(c.y.abs_diff(center.y));
    for barrier in [0, 5] {
        let mut loaded = super::super::retail_scene::tests::fixture();
        loaded.objects.overlays.clear();
        loaded.objects.structures.clear();
        loaded.objects.terrain.clear();
        let terrain = loaded.map.cells().next().unwrap().1;
        loaded.map = StaticMap::from_cells(
            (1..20)
                .flat_map(|y| {
                    (1..20).map(move |x| {
                        let cell = CellCoord { x, y };
                        let blocked = cell != center && distance(cell) <= barrier;
                        (cell, engine_map::TerrainCell { blocked, ..terrain })
                    })
                })
                .collect(),
        )
        .unwrap();
        let parts = map::extract(b"[Waypoints]\n0=10010").unwrap();
        let config = cncnet::parse("[Settings]\nUnitCount=1\nCrates=no", "").unwrap();
        let session = ScenarioSession::from_spawn_pack(loaded, &config, &parts, p.clone()).unwrap();
        let sim = session.host.sim();
        let unit = sim
            .entities()
            .find(|&e| sim.template(e) == session.host.symbols().template("MTNK"))
            .unwrap();
        let radius = distance(sim.position(unit).unwrap().cell_floor());
        assert_eq!(radius, if barrier == 0 { 4 } else { 6 });
        assert_eq!(money(&session, 0), 10000);
    }
}

#[test]
fn free_for_all_refuses_unbound_or_misdirected_diplomacy_even_for_two_players() {
    let parts = map::extract(b"[Waypoints]\n0=1001\n1=2007").unwrap();
    let config = cncnet::parse(
        "[Settings]\nGameMode=2\nAIPlayers=1\nUnitCount=0\nCrates=no\n[HouseHandicaps]\nMulti2=1",
        "",
    )
    .unwrap();
    let imported = || super::super::retail_scene::tests::fixture();
    let mut pack = stock(2);
    let try_load = |p: Pack| ScenarioSession::from_spawn_pack(imported(), &config, &parts, p);
    try_load(pack.clone()).unwrap();
    pack.room_counters.remove("alliesallowed");
    let missing = try_load(pack.clone()).err().unwrap().to_string();
    assert!(
        missing.contains("[RoomSwitches] AlliesAllowed"),
        "{missing}"
    );
    pack.room_counters.remove("buildoffally");
    pack.room_counters.insert(
        "alliesallowed".to_owned(),
        "Match_AlliedPlacement".to_owned(),
    );
    let ineffective = try_load(pack).err().unwrap().to_string();
    assert!(ineffective.contains("disabled diplomacy"), "{ineffective}");
    let demo = ScenarioSession::from_match_parts(imported().map, &config, &parts)
        .err()
        .unwrap()
        .to_string();
    assert!(demo.contains("[RoomSwitches] AlliesAllowed"), "{demo}");
}

#[test]
fn sharing_a_starting_cell_requires_the_same_owner_and_capacity() {
    use engine_schema::SubCellSlots::{Five, One, Three};
    let mut cell = engine_sim::GroundReservation::default();
    let owner = HouseId(0);
    assert!(cell.reserve(owner, Three));
    assert!(!cell.reserve(owner, One));
    assert!(!cell.reserve(HouseId(1), Three));
    assert!(!cell.reserve(owner, Five));
    assert!(cell.reserve(owner, Three));
    assert!(cell.reserve(owner, Three));
    assert!(!cell.reserve(owner, Three));
}

#[test]
fn startup_manifest_rejects_invalid_offers_and_colliding_settings_before_launch() {
    use engine_schema::vrules::{StripMode, export_runtime_rules};
    let source = stock(1);
    let bytes = export_runtime_rules(&source.compiled, StripMode::Bindings).unwrap();
    let root = std::env::temp_dir().join(format!("vera-room-validation-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("runtime.vrules"), bytes).unwrap();
    let stock = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack/skirmish.ini"),
    )
    .unwrap();
    let profile = |text: &str| {
        std::fs::write(root.join("skirmish.ini"), text).unwrap();
        Pack::read(&root, "", 1)
    };
    let runtime = profile(&stock).unwrap();
    assert_eq!(runtime.forces.default_credits, Some(10_000));
    for (old, new, expected) in [
        ("Crates=yes", "Crates=maybe", "invalid boolean"),
        ("Crates=yes", "Crates=yes\nCrates=no", "duplicate field"),
        (
            "[RoomSwitches]",
            "[RoomSwitches]\nCrates=Other",
            "conflicts",
        ),
        (
            "CrateSeedTemplate=Crate_SupplySeed",
            "",
            "requires CrateSeedTemplate",
        ),
        ("StartRadius=4", "StartRadius=33", "StartRadius"),
        ("MaxRadius=9", "MaxRadius=3", "MaxRadius"),
        (
            "DefaultCredits=10000",
            "DefaultCredits=1000001",
            "DefaultCredits",
        ),
        ("DefaultCount=10", "DefaultCount=-1", "DefaultCount"),
        ("ReserveDivisor=3", "ReserveDivisor=0", "ReserveDivisor"),
        ("RetryLimit=20", "RetryLimit=257", "RetryLimit"),
        (
            "Forces=Forces_Allied",
            "Forces=Forces_Allied,Forces_Allied",
            "duplicate starting product",
        ),
        (
            "Forces=Forces_Allied",
            "Forces=Undeclared",
            "unknown StartGroup",
        ),
        ("Base=AMCV", "Base=AMCV,AMCV", "duplicate base"),
        ("Base=AMCV", "Base=MTNK", "base offered"),
        ("Base=AMCV", "Base=GAPOWR", "ground occupant"),
        (
            "Main=MTNK_Train:2",
            "Main=MTNK_Train:2,MTNK_Train:2",
            "duplicate starting product",
        ),
        (
            "Main=MTNK_Train:2",
            "Main=Unknown:3",
            "unknown starting ability",
        ),
        ("Main=MTNK_Train:2", "Main=MTNK_Train:0", "TechLevel"),
    ] {
        assert!(stock.contains(old), "{old}");
        let problem = profile(&stock.replacen(old, new, 1))
            .err()
            .unwrap()
            .to_string();
        assert!(problem.contains(expected), "{new}: {problem}");
    }
    let duplicate = format!("{stock}\n[StartGroup:Unused]\nMain=MTNK_Train:2,MTNK_Train:2");
    assert!(
        profile(&duplicate)
            .err()
            .unwrap()
            .to_string()
            .contains("duplicate starting product")
    );
    std::fs::remove_file(root.join("runtime.vrules")).unwrap();
    std::fs::remove_file(root.join("skirmish.ini")).unwrap();
    std::fs::remove_dir(root).unwrap();
}
