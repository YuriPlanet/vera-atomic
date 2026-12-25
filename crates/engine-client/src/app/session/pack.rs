// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
//! Assemble a pack match from one captured map and deterministic starting cells.
use super::*;
use crate::app::cncnet::{MatchConfig, map::MapParts, pack::Pack};
use engine_map::retail::LoadedMap;
use engine_sim::{InitialScene, ScopeTarget};

fn checked_spawn_count(current: usize, additional: usize) -> io::Result<usize> {
    current
        .checked_add(additional)
        .filter(|&count| count <= MAX_ENTITIES)
        .ok_or_else(|| io::Error::other("spawn entity limit exceeded"))
}

impl ScenarioSession {
    pub(crate) fn from_spawn_pack(
        imported: LoadedMap,
        config: &MatchConfig,
        parts: &MapParts,
        pack: Pack,
    ) -> Result<Self, Box<dyn Error>> {
        if config.players.is_empty() {
            return Err(io::Error::other("match has no local player").into());
        }
        if config.players.len() > parts.player_limit {
            return Err(io::Error::other("map player limit exceeded").into());
        }
        let mut houses: Vec<_> = config
            .players
            .iter()
            .map(|p| HouseSetup {
                side: p.side,
                alliance: p.team.map_or(32 + p.slot as u32, |v| v as u32),
            })
            .collect();
        let retail = pack.retail.as_ref();
        let plan = if let Some(retail) = retail {
            if houses.len() >= engine_sim::MAX_PLAYERS as usize {
                return Err(io::Error::other("retail map needs a neutral house slot").into());
            }
            houses.push(HouseSetup {
                side: 0,
                alliance: 64,
            });
            Some(Arc::new(RetailPlan::from_config(&imported, retail, true)?))
        } else {
            None
        };
        let mut initial = match (&plan, retail) {
            (Some(plan), Some(retail)) => {
                plan.damage_stages(&pack.compiled.symbols)?;
                plan.resolve(retail, &pack.compiled)?
            }
            _ => InitialScene {
                replace_resource_cells: Vec::new(),
                resources: Vec::new(),
                spawns: Vec::new(),
            },
        };
        if let Some(r) = retail
            && let Some(name) = &r.section_template
            && !config
                .switches
                .iter()
                .any(|(key, on)| key == "bridgedestroy" && !on)
        {
            let template = pack
                .compiled
                .symbols
                .template(name)
                .ok_or_else(|| io::Error::other("unknown SectionTemplate"))?;
            for section in imported.map.sections() {
                checked_spawn_count(initial.spawns.len(), 1)?;
                initial.spawns.push(engine_sim::InitialEntitySpawn {
                    cell: section.center(),
                    template,
                    house: HouseId(r.neutral_house),
                    surface_id: 0,
                    facing: 0,
                    health_override: None,
                });
            }
        }
        let map = Arc::new(imported.map);
        let mut occupied = BTreeSet::new();
        for spawn in &initial.spawns {
            let def = &pack.compiled.rules.templates()[spawn.template.0 as usize];
            for &(dx, dy) in if def.footprint.is_empty() {
                &[(0, 0)][..]
            } else {
                &def.footprint
            } {
                if let (Some(x), Some(y)) =
                    (spawn.cell.x.checked_add(dx), spawn.cell.y.checked_add(dy))
                {
                    occupied.insert(CellCoord { x, y });
                }
            }
        }
        let mut used = BTreeSet::new();
        let mut starts = Vec::new();
        // Reserve explicit starts before selecting automatic ones.
        for p in &config.players {
            if let Some(start) = p.start
                && (start >= parts.player_limit
                    || !parts.starts.contains_key(&start)
                    || !used.insert(start))
            {
                return Err(io::Error::other("invalid or duplicate starting waypoint").into());
            }
        }
        for p in &config.players {
            let index = if let Some(start) = p.start {
                start
            } else {
                let index = *parts
                    .starts
                    .keys()
                    .find(|i| !used.contains(i))
                    .ok_or_else(|| io::Error::other("not enough starting waypoints"))?;
                used.insert(index);
                index
            };
            let cell = parts.starts[&index];
            if map.is_playable(cell) != Some(true) {
                return Err(io::Error::other("starting waypoint outside playable map").into());
            }
            if starts.contains(&cell) {
                return Err(io::Error::other("starting waypoint cells overlap").into());
            }
            starts.push(cell);
        }
        let money = pack.money_counter()?;
        let def = &pack.compiled.rules.counters()[money.0 as usize];
        if !(def.min..=def.max).contains(&i64::from(config.credits)) {
            return Err(
                io::Error::other("MoneyCounter must be House scoped and accept Credits").into(),
            );
        }
        let delta = i64::from(config.credits)
            .checked_sub(def.initial)
            .ok_or_else(|| io::Error::other("MoneyCounter delta overflow"))?;
        let mut setup = Vec::new();
        let drops = config
            .switches
            .iter()
            .any(|(key, on)| key == "crates" && *on);
        // Serialize room choices as ordinary initial commands, before any grants.
        // An absent switch inherits the authored default, including in headless runs.
        for (key, name) in &pack.room_counters {
            let counter =
                pack.compiled.symbols.counter(name).ok_or_else(|| {
                    io::Error::other(format!("unknown room switch counter {name}"))
                })?;
            let def = &pack.compiled.rules.counters()[counter.0 as usize];
            let (min, max, choice) = if key == "techlevel" {
                (1, 10, config.tech_level.map(i64::from))
            } else {
                (
                    0,
                    1,
                    config
                        .switches
                        .iter()
                        .find(|(k, _)| k == key)
                        .map(|(_, on)| i64::from(*on)),
                )
            };
            if def.scope != engine_schema::Scope::Global || (def.min, def.max) != (min, max) {
                return Err(io::Error::other(format!(
                    "room setting {name} must be a Global {min}..{max} counter"
                ))
                .into());
            }
            if let Some(value) = choice {
                let delta = value - def.initial;
                if delta != 0 {
                    setup.push(Command::AddCounter {
                        target: ScopeTarget::Global,
                        counter,
                        delta,
                    });
                }
            }
        }
        if drops && let Some(name) = &pack.seed_counter {
            let counter = pack
                .compiled
                .symbols
                .counter(name)
                .ok_or_else(|| io::Error::other("unknown SeedCounter"))?;
            let def = &pack.compiled.rules.counters()[counter.0 as usize];
            if def.scope != engine_schema::Scope::Global
                || def.initial != 0
                || def.max < i64::from(config.seed)
            {
                return Err(io::Error::other(
                    "SeedCounter must be Global with initial zero and accept Seed",
                )
                .into());
            }
            setup.push(Command::AddCounter {
                target: ScopeTarget::Global,
                counter,
                delta: i64::from(config.seed),
            });
        }
        let mut spawn_count =
            checked_spawn_count(initial.spawns.len(), usize::from(retail.is_some()))?;
        for (house, player) in config.players.iter().enumerate() {
            setup.push(Command::AddCounter {
                target: ScopeTarget::House(HouseId(house as u32)),
                counter: money,
                delta,
            });
            let side = pack.side(player.side)?;
            let bases = config
                .switches
                .iter()
                .find(|(name, _)| name == "bases")
                .is_none_or(|(_, v)| *v);
            let mut names = Vec::new();
            if bases {
                names.extend(side.base.iter().map(String::as_str));
            }
            let base_count = names.len();
            if config.unit_count > 0
                && (side.units.is_empty() || side.units.iter().any(String::is_empty))
            {
                return Err(io::Error::other("UnitCount requires a nonempty Units list").into());
            }
            for i in 0..config.unit_count as usize {
                names.push(&side.units[i % side.units.len()]);
            }
            spawn_count = checked_spawn_count(spawn_count, names.len())?;
            let origin = starts[house];
            let mut candidates: Vec<CellCoord> = Vec::new();
            let bounds = map
                .bounds()
                .ok_or_else(|| io::Error::other("map has no bounds"))?;
            let min = bounds.min();
            let max_x = i64::from(min.x) + bounds.width() as i64 - 1;
            let max_y = i64::from(min.y) + bounds.height() as i64 - 1;
            let radius_limit = (i64::from(origin.x) - i64::from(min.x))
                .max(max_x - i64::from(origin.x))
                .max(i64::from(origin.y) - i64::from(min.y))
                .max(max_y - i64::from(origin.y)) as i32;
            // Visit each perimeter once, in a stable square spiral.
            'rings: for radius in 0i32..=radius_limit {
                if names.is_empty() {
                    break;
                }
                let offsets = (-radius..=radius)
                    .map(|dx| (dx, -radius))
                    .chain((-radius + 1..=radius).map(|dy| (radius, dy)))
                    .chain((-radius..radius).rev().map(|dx| (dx, radius)))
                    .chain((-radius + 1..radius).rev().map(|dy| (-radius, dy)));
                for (dx, dy) in offsets {
                    let Some(x) = origin.x.checked_add(dx) else {
                        continue;
                    };
                    let Some(y) = origin.y.checked_add(dy) else {
                        continue;
                    };
                    let cell = CellCoord { x, y };
                    if starts
                        .iter()
                        .enumerate()
                        .any(|(i, start)| i != house && *start == cell)
                    {
                        continue;
                    }
                    if map.is_playable(cell) == Some(true)
                        && map.cell(cell).is_some_and(|t| t.allows_surface(1))
                        && !occupied.contains(&cell)
                        && (side.base_spacing == 1
                            || candidates.iter().take(base_count).all(|other| {
                                other.x.abs_diff(cell.x).max(other.y.abs_diff(cell.y))
                                    >= side.base_spacing
                            }))
                    {
                        candidates.push(cell);
                    }
                    if candidates.len() >= names.len() {
                        break 'rings;
                    }
                }
            }
            if candidates.len() < names.len() {
                return Err(io::Error::other("not enough free starting cells").into());
            }
            for (name, cell) in names.into_iter().zip(candidates) {
                let template = pack.starting_template(name)?;
                occupied.insert(cell);
                setup.push(Command::Spawn {
                    template,
                    house: HouseId(house as u32),
                    position: Position {
                        x: center_coordinate(cell.x),
                        y: center_coordinate(cell.y),
                    },
                });
            }
        }
        if let Some(retail) = retail {
            let position = setup
                .iter()
                .find_map(|command| match command {
                    Command::Spawn { position, .. } => Some(*position),
                    _ => None,
                })
                .or_else(|| {
                    map.cells().find_map(|(cell, terrain)| {
                        (map.is_playable(cell) == Some(true) && terrain.allows_surface(1)).then(
                            || Position {
                                x: center_coordinate(cell.x),
                                y: center_coordinate(cell.y),
                            },
                        )
                    })
                })
                .ok_or_else(|| io::Error::other("no playable cell for retail neutral marker"))?;
            setup.push(super::retail_scene::neutral_marker(
                retail,
                &pack.compiled,
                position,
            )?);
            if drops && let Some(name) = &pack.crate_seed {
                let template = pack
                    .compiled
                    .symbols
                    .template(name)
                    .ok_or_else(|| io::Error::other("unknown CrateSeedTemplate"))?;
                if !pack.compiled.rules.templates()[template.0 as usize].blueprint {
                    return Err(io::Error::other("CrateSeedTemplate must be a blueprint").into());
                }
                let count = config
                    .players
                    .iter()
                    .filter(|p| p.ai.is_none())
                    .count()
                    .max(1);
                checked_spawn_count(spawn_count, count)?;
                setup.extend((0..count).map(|_| Command::Spawn {
                    template,
                    house: HouseId(retail.neutral_house),
                    position,
                }));
            }
        }
        let anchor = (starts[0].x, starts[0].y);
        Ok(Self {
            host: SessionHost::new_shared_with_scene(map, pack.compiled, houses, initial, setup)?,
            waypoints: [anchor; 3],
            #[cfg(feature = "window")]
            retail_plan: plan,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::cncnet::{self, map};
    use engine_schema::vrules::{StripMode, export_runtime_rules};

    fn sample() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack")
    }

    #[test]
    fn spawn_limit_counts_entities_and_checks_overflow() {
        assert_eq!(
            checked_spawn_count(MAX_ENTITIES - 1, 1).unwrap(),
            MAX_ENTITIES
        );
        assert!(checked_spawn_count(MAX_ENTITIES, 1).is_err());
        assert!(checked_spawn_count(usize::MAX, 1).is_err());
    }

    #[test]
    fn pack_assembles_money_starts_and_retail_objects() {
        let mut imported = super::super::retail_scene::tests::fixture();
        imported.objects.structures[0].owner = "Special".into();
        let parts = map::extract(b"[Basic]\nMaxPlayer=2\n[Waypoints]\n0=1001\n1=2007\n").unwrap();
        let config = cncnet::parse(
            "[Settings]\nAIPlayers=1\nUnitCount=2\nCredits=3456\n[HouseHandicaps]\nMulti2=1\n",
            "",
        )
        .unwrap();
        let pack = Pack::read(&sample(), &parts.typed_layer, 2).unwrap();
        let session = ScenarioSession::from_spawn_pack(imported, &config, &parts, pack).unwrap();
        assert_eq!(session.waypoints()[0], (1, 1));
        let sim = session.host.sim();
        let money = session.host.symbols().counter("Money").unwrap();
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), money),
            Some(3456)
        );
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(1)), money),
            Some(3456)
        );
        let oil = session.host.symbols().template("CAOILD").unwrap();
        let oil = sim
            .entities()
            .find(|&e| sim.template(e) == Some(oil))
            .unwrap();
        assert_eq!(sim.owner(oil), Some(HouseId(2)));
        let mut resources = Vec::new();
        sim.visit_tile_resources(|r| resources.push(r.amount));
        assert_eq!(resources.len(), 2);
        for name in ["AMCV", "GTNK", "GI"] {
            let template = session.host.symbols().template(name).unwrap();
            for house in [HouseId(0), HouseId(1)] {
                assert!(
                    sim.entities()
                        .any(|entity| sim.template(entity) == Some(template)
                            && sim.owner(entity) == Some(house)),
                    "{name} for {house:?}"
                );
            }
        }
        for name in ["MapGAWALL", "TREE01"] {
            let template = session.host.symbols().template(name).unwrap();
            assert!(
                sim.entities()
                    .any(|entity| sim.template(entity) == Some(template)),
                "{name}"
            );
        }
    }

    #[test]
    fn no_units_still_remembers_local_start() {
        let parts = map::extract(b"[Waypoints]\n0=1001\n").unwrap();
        let config = cncnet::parse("[Settings]\nBases=No\nUnitCount=0\n", "").unwrap();
        let pack = Pack::read(&sample(), &parts.typed_layer, 1).unwrap();
        let session = ScenarioSession::from_spawn_pack(
            super::super::retail_scene::tests::fixture(),
            &config,
            &parts,
            pack,
        )
        .unwrap();
        assert_eq!(session.waypoints()[0], (1, 1));
    }

    #[test]
    fn blocked_start_keeps_camera_anchor_and_places_unit_nearby() {
        let mut imported = super::super::retail_scene::tests::fixture();
        let anchor = CellCoord { x: 1, y: 1 };
        imported.map = StaticMap::from_cells(
            imported
                .map
                .cells()
                .map(|(cell, mut terrain)| {
                    if cell == anchor {
                        terrain.blocked = true;
                    }
                    (cell, terrain)
                })
                .collect(),
        )
        .unwrap();
        let parts = map::extract(b"[Waypoints]\n0=1001\n").unwrap();
        let config = cncnet::parse("[Settings]\nBases=No\nUnitCount=1\n", "").unwrap();
        let pack = Pack::read(&sample(), &parts.typed_layer, 1).unwrap();
        let session = ScenarioSession::from_spawn_pack(imported, &config, &parts, pack).unwrap();
        assert_eq!(session.waypoints()[0], (1, 1));
        let sim = session.host.sim();
        let template = session.host.symbols().template("GTNK").unwrap();
        let unit = sim
            .entities()
            .find(|&entity| sim.template(entity) == Some(template))
            .unwrap();
        let cell = sim.position(unit).unwrap().cell_floor();
        assert_ne!(cell, anchor);
        assert!((cell.x - anchor.x).abs() <= 1 && (cell.y - anchor.y).abs() <= 1);
    }

    #[test]
    fn standard_match_skips_authored_crates_before_starting_cell_selection() {
        use crate::app::scenario::scene::retail::{CrateMapping, CrateSurface};
        use engine_map::retail::OverlayEntityKind;
        let mut imported = super::super::retail_scene::tests::fixture();
        let mut crate_overlay = imported.objects.overlays[0].clone();
        crate_overlay.name = Some("TESTCRATE".into());
        crate_overlay.tiberium = false;
        crate_overlay.crate_type = true;
        crate_overlay.entity_selected = Some(OverlayEntityKind::Crate);
        imported.objects.overlays.push(crate_overlay);
        let parts = map::extract(b"[Waypoints]\n0=1001\n").unwrap();
        let config = cncnet::parse("[Settings]\nBases=No\nUnitCount=1\n", "").unwrap();
        let mut pack = Pack::read(&sample(), "[Entity:TestCrate]\nOccupiesCell=no\n", 1).unwrap();
        pack.retail.as_mut().unwrap().crates.insert(
            "testcrate".into(),
            CrateMapping {
                template: "TestCrate".into(),
                surface: CrateSurface::Land,
            },
        );
        let session = ScenarioSession::from_spawn_pack(imported, &config, &parts, pack).unwrap();
        let sim = session.host.sim();
        let template = session.host.symbols().template("GTNK").unwrap();
        let unit = sim
            .entities()
            .find(|&entity| sim.template(entity) == Some(template))
            .unwrap();
        assert_eq!(
            sim.position(unit).unwrap().cell_floor(),
            CellCoord { x: 1, y: 1 }
        );
        assert!(
            !sim.entities()
                .any(|id| sim.template(id) == session.host.symbols().template("TestCrate"))
        );
    }

    #[test]
    fn room_switches_apply_without_requiring_crates() {
        for level in ["0", "11", "-1", "NaN"] {
            let settings = format!(
                "[Settings]\nSide=0\nAIPlayers=1\nTechLevel={level}\n[HouseHandicaps]\nMulti2=1\n"
            );
            assert!(cncnet::parse(&settings, "").is_err(), "{settings}");
        }
        for (setting, expected, level, repack, engineers) in [
            ("", 1, 10, 1, 0),
            (
                "SuperWeapons=Yes\nTechLevel=1\nMCVRedeploy=No\nMultiEngineer=Yes",
                1,
                1,
                0,
                1,
            ),
            (
                "SuperWeapons=No\nTechLevel=7\nMCVRedeploy=Yes\nMultiEngineer=No",
                0,
                7,
                1,
                0,
            ),
        ] {
            let mut imported = super::super::retail_scene::tests::fixture();
            imported.objects.structures[0].owner = "Special".into();
            let parts =
                map::extract(b"[Basic]\nMaxPlayer=2\n[Waypoints]\n0=1001\n1=2007\n").unwrap();
            let config=cncnet::parse(&format!("[Settings]\n{setting}\nBases=No\nCrates=No\nSide=0\nAIPlayers=1\nUnitCount=1\n[HouseHandicaps]\nMulti2=1\n"),"").unwrap();
            let pack = Pack::read(&sample(), &parts.typed_layer, 2).unwrap();
            let mut session =
                ScenarioSession::from_spawn_pack(imported, &config, &parts, pack).unwrap();
            for (name, value) in [
                ("WithBases", 0),
                ("StrategicEnabled", expected),
                ("RoomTechLevel", level),
                ("RepackEnabled", repack),
                ("RequireBreach", engineers),
            ] {
                let id = session.host.symbols().counter(name).unwrap();
                assert_eq!(
                    session.host.sim().counter(ScopeTarget::Global, id),
                    Some(value),
                    "{setting}"
                );
            }
            let id = engine_schema::ConditionId(
                session
                    .host
                    .symbols()
                    .iter()
                    .find(|s| {
                        s.kind == engine_schema::RuleKind::Condition && s.name == "StrategicAllowed"
                    })
                    .unwrap()
                    .id,
            );
            assert_eq!(
                session
                    .host
                    .sim()
                    .observe_house_condition(HouseId(0), id, &mut 100)
                    .unwrap(),
                expected == 1
            );
            let replay = session.record_empty(8).unwrap();
            assert_eq!(
                session.host.verify(&replay).unwrap().last().copied(),
                Some(session.host.sim().state_hash())
            );
        }
    }

    #[test]
    fn room_supply_uses_human_count_and_replayable_seed() {
        for (setting, count) in [("", 0), ("Crates=No", 0), ("Crates=Yes", 1)] {
            let mut imported = super::super::retail_scene::tests::fixture();
            imported.objects.structures[0].owner = "Special".into();
            let parts =
                map::extract(b"[Basic]\nMaxPlayer=2\n[Waypoints]\n0=1001\n1=2007\n").unwrap();
            let config=cncnet::parse(&format!("[Settings]\n{setting}\nAIPlayers=1\nSeed=77\nUnitCount=1\n[HouseHandicaps]\nMulti2=1\n"),"").unwrap();
            let pack = Pack::read(&sample(), &parts.typed_layer, 2).unwrap();
            let session =
                ScenarioSession::from_spawn_pack(imported, &config, &parts, pack).unwrap();
            let sim = session.host.sim();
            let symbols = session.host.symbols();
            let supply = symbols.tag("RandomSupply").unwrap();
            let entities = sim
                .entities()
                .filter(|&e| sim.has_tag(ScopeTarget::Entity(e), supply))
                .collect::<Vec<_>>();
            assert_eq!(entities.len(), count, "{setting}");
            assert!(entities.iter().all(|&e| sim.owner(e) == Some(HouseId(2))));
            assert_eq!(
                sim.counter(ScopeTarget::Global, symbols.counter("MatchSeed").unwrap()),
                Some(if count > 0 { 77 } else { 0 })
            );
        }
    }

    #[test]
    fn all_tech_profile_rebinds_only_the_selected_country_and_spaces_starts() {
        let source = Pack::read(&sample(), "", 1).unwrap();
        let mut config = cncnet::parse("[Settings]\nSide=0\nBases=Yes\nUnitCount=1\n", "").unwrap();
        source.assign_sides(&mut config);
        assert_eq!(config.players[0].side, 0);
        let mut guest = config.players[0].clone();
        guest.side = 9;
        config.players.push(guest);
        let bytes = export_runtime_rules(&source.compiled, StripMode::Bindings).unwrap();
        let dir = std::env::temp_dir().join(format!("vera-profile-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("runtime.vrules"), bytes).unwrap();
        let stock = std::fs::read_to_string(sample().join("skirmish.ini")).unwrap();
        let overlay = std::fs::read_to_string(sample().join("testing/all-tech.ini")).unwrap();
        let profile = |s: &str| {
            std::fs::write(dir.join("skirmish.ini"), format!("{stock}\n{s}")).unwrap();
            Pack::read(&dir, "", 1)
        };
        for invalid in ["0=99", "1=0\n0=10", "0=0", "x=10", "01=10"] {
            assert!(profile(&format!("[SideAliases]\n{invalid}")).is_err());
        }
        let pack = profile(&overlay).unwrap();
        pack.assign_sides(&mut config);
        assert_eq!(config.players[0].side, 10);
        assert_eq!(config.players.pop().unwrap().side, 9);
        let mut imported = super::super::retail_scene::tests::fixture();
        let terrain = imported.map.cells().next().unwrap().1;
        let cells = (0..40)
            .flat_map(|y| (0..40).map(move |x| (CellCoord { x, y }, terrain)))
            .collect();
        imported.map = StaticMap::from_cells(cells).unwrap();
        let parts = map::extract(b"[Waypoints]\n0=20020\n").unwrap();
        let session = ScenarioSession::from_spawn_pack(imported, &config, &parts, pack).unwrap();
        let sim = session.host.sim();
        let mut seen = Vec::<CellCoord>::new();
        for name in ["AMCV", "SMCV", "PCV", "GTNK"] {
            let template = session.host.symbols().template(name).unwrap();
            let unit = sim
                .entities()
                .find(|&e| sim.owner(e) == Some(HouseId(0)) && sim.template(e) == Some(template))
                .unwrap();
            let pos = sim.position(unit).unwrap().cell_floor();
            for p in &seen {
                assert!(p.x.abs_diff(pos.x).max(p.y.abs_diff(pos.y)) >= 5);
            }
            seen.push(pos);
        }
        for file in ["runtime.vrules", "skirmish.ini"] {
            std::fs::remove_file(dir.join(file)).unwrap();
        }
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn compiled_runtime_pack_loads_same_rules_as_ini() {
        let pack = Pack::read(&sample(), "", 1).unwrap();
        let bytes = export_runtime_rules(&pack.compiled, StripMode::Bindings).unwrap();
        let dir = std::env::temp_dir().join(format!("vera-s3t-pack-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("runtime.vrules"), bytes).unwrap();
        std::fs::copy(sample().join("skirmish.ini"), dir.join("skirmish.ini")).unwrap();
        let runtime = Pack::read(&dir, "", 1).unwrap();
        assert_eq!(
            runtime.compiled.rules.to_bytes(),
            pack.compiled.rules.to_bytes()
        );
        assert!(runtime.compiled.symbols.template("AMCV").is_some());
        let parts = map::extract(b"[Waypoints]\n0=1001\n").unwrap();
        let config = cncnet::parse("[Settings]\nUnitCount=2\n", "").unwrap();
        let session = ScenarioSession::from_spawn_pack(
            super::super::retail_scene::tests::fixture(),
            &config,
            &parts,
            runtime,
        )
        .unwrap();
        assert_eq!(session.waypoints()[0], (1, 1));
        assert_eq!(
            session.host.sim().counter(
                ScopeTarget::House(HouseId(0)),
                session.host.symbols().counter("Money").unwrap()
            ),
            Some(10000)
        );
        std::fs::remove_file(dir.join("runtime.vrules")).unwrap();
        std::fs::remove_file(dir.join("skirmish.ini")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}

#[cfg(test)]
mod map_tests;
