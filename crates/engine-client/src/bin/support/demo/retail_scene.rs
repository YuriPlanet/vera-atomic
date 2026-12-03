// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Assemble explicitly selected retail map records into the authored scenario.
use super::*;
use engine_map::retail::LoadedMap;
use engine_schema::Compilation;
use std::collections::BTreeSet;

pub(crate) struct RetailPlan {
    pub(crate) imported_rules: String,
    scenery: Vec<(CellCoord, String)>,
}

impl RetailPlan {
    pub(crate) fn new(
        imported: &LoadedMap,
        scene: &super::super::scene::SceneFile,
    ) -> Result<Self, Box<dyn Error>> {
        let config = scene
            .retail()
            .ok_or_else(|| io::Error::other("scene has no [Retail] mapping"))?;
        if config.ore_resource == config.gem_resource {
            return Err(io::Error::other("retail ore and gem resources must be distinct").into());
        }
        let mut ore = Vec::new();
        let mut gems = Vec::new();
        let mut scenery = Vec::new();
        let mut occupied = BTreeSet::new();
        for overlay in &imported.objects.overlays {
            let Some(name) = &overlay.name else { continue };
            if overlay.tiberium && config.ore_overlays.contains(name) {
                ore.push(overlay.cell);
            } else if overlay.tiberium && config.gem_overlays.contains(name) {
                gems.push(overlay.cell);
            }
            if overlay.wall
                && config.walls.contains(name)
                && imported
                    .map
                    .cell(overlay.cell)
                    .is_some_and(|cell| cell.allows_surface(1))
            {
                if !occupied.insert(overlay.cell) {
                    return Err(io::Error::other("overlapping retail objects").into());
                }
                scenery.push((overlay.cell, config.wall_template.clone()));
            }
        }
        for terrain in &imported.objects.terrain {
            if config
                .trees
                .iter()
                .any(|name| name.eq_ignore_ascii_case(&terrain.name))
                && imported
                    .map
                    .cell(terrain.cell)
                    .is_some_and(|cell| cell.allows_surface(1))
            {
                if !occupied.insert(terrain.cell) {
                    return Err(io::Error::other("overlapping retail objects").into());
                }
                scenery.push((terrain.cell, config.tree_template.clone()));
            }
        }
        ore.sort_unstable_by_key(|cell| (cell.y, cell.x));
        gems.sort_unstable_by_key(|cell| (cell.y, cell.x));
        scenery.sort_unstable_by_key(|(cell, _)| (cell.y, cell.x));
        let cells = |items: &[CellCoord], amount: i64| {
            items
                .iter()
                .map(|cell| format!("Cell({},{},{amount})", cell.x, cell.y))
                .collect::<Vec<_>>()
                .join(",")
        };
        let ore_spread = config
            .ore_spread
            .map_or_else(String::new, |spread| format!("Spread={spread}\n"));
        let ore_land_types = config
            .ore_land_types
            .as_ref()
            .map_or_else(String::new, |land_types| {
                format!("LandTypes={land_types}\n")
            });
        let imported_rules = format!(
            "[TileResource:{}]\nCells={}\n{ore_spread}{ore_land_types}[TileResource:{}]\nCells={}\n",
            config.ore_resource,
            cells(&ore, config.ore_amount),
            config.gem_resource,
            cells(&gems, config.gem_amount)
        );
        Ok(Self {
            imported_rules,
            scenery,
        })
    }
}

impl DemoSession {
    pub fn from_retail_scene(
        imported: LoadedMap,
        layer: Option<&RuleLayerFile>,
        scene: &super::super::scene::SceneFile,
    ) -> Result<Self, Box<dyn Error>> {
        let plan = Arc::new(RetailPlan::new(&imported, scene)?);
        let compiled = scenario::compile_retail_rules(layer, &plan.imported_rules)?;
        Self::from_retail_plan(Arc::new(imported.map), plan, compiled, scene)
    }

    pub(crate) fn from_retail_plan(
        map: Arc<StaticMap>,
        plan: Arc<RetailPlan>,
        compiled: Compilation,
        scene: &super::super::scene::SceneFile,
    ) -> Result<Self, Box<dyn Error>> {
        let config = scene
            .retail()
            .ok_or_else(|| io::Error::other("scene has no [Retail] mapping"))?;
        let (houses, mut setup) = scene.assemble(&map, &compiled.symbols)?;
        if setup.len() + plan.scenery.len() + 1 > MAX_ENTITIES {
            return Err(io::Error::other("retail scenery exceeds entity limit").into());
        }
        let position = setup
            .iter()
            .find_map(|command| match command {
                Command::Spawn { position, .. } => Some(*position),
                _ => None,
            })
            .ok_or_else(|| io::Error::other("retail scene requires a player spawn anchor"))?;
        if setup.iter().any(|command| matches!(command, Command::Spawn { house, .. } if house.0 == config.neutral_house)) {
            return Err(io::Error::other("retail neutral house must not own player spawns").into());
        }
        let neutral_marker = compiled
            .symbols
            .template(&config.neutral_template)
            .ok_or_else(|| io::Error::other("unknown retail neutral marker template"))?;
        let marker = &compiled.rules.templates()[neutral_marker.0 as usize];
        if marker.blueprint != Some(true) || marker.footprint.as_slice() != [(0, 0)] {
            return Err(
                io::Error::other("retail neutral marker must be a single-cell blueprint").into(),
            );
        }
        setup.push(Command::Spawn {
            template: neutral_marker,
            house: HouseId(config.neutral_house),
            position,
        });
        for (cell, name) in &plan.scenery {
            let template = compiled
                .symbols
                .template(name)
                .ok_or_else(|| io::Error::other(format!("unknown retail template {name}")))?;
            setup.push(Command::Spawn {
                template,
                house: HouseId(config.neutral_house),
                position: Position {
                    x: center_coordinate(cell.x),
                    y: center_coordinate(cell.y),
                },
            });
        }
        Ok(Self {
            host: SessionHost::new_shared(map, compiled, houses, setup)?,
            retail_plan: Some(plan),
            waypoints: [(0, 0); 3],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_map::{
        TerrainCell,
        native::MapHeader,
        retail::{OverlayRecord, RetailObjects, TerrainRecord, TerrainVisuals},
        theater::Theater,
    };

    #[test]
    #[ignore = "reads the installed retail archives from VERA_ASSET_ROOT"]
    fn actual_anytown_deposits_regrow_without_spreading() {
        let root =
            std::path::PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").expect("retail assets"));
        let scene = super::super::super::scene::SceneFile::parse(
            "retail-scene.ini",
            include_str!("../../../../scenarios/classic-ai/retail-scene.ini"),
        )
        .unwrap();
        let imported = crate::support::retail::load_retail_scene_map(
            &root,
            "multimd.mix",
            "XMP03T4.MAP",
            &scene.retail().unwrap().projection(),
        )
        .unwrap();
        let plan = RetailPlan::new(&imported, &scene).unwrap();
        let rules_path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/classic-ai/rules.ini");
        let layer = RuleLayerFile::read(&rules_path).unwrap();
        let compiled = compile_retail_rules(Some(&layer), &plan.imported_rules).unwrap();
        let ore = compiled
            .symbols
            .iter()
            .find(|symbol| {
                symbol.kind == engine_schema::RuleKind::TileResource && symbol.name == "OreField"
            })
            .unwrap()
            .id;
        let def = &compiled.rules.tile_resources[ore as usize];
        assert_eq!((def.growth, def.spread), (1, 0));
        assert!(!def.cells.is_empty());
        for &(x, y, _) in &def.cells {
            let cell = imported.map.cell(CellCoord { x, y }).unwrap();
            assert!(
                def.land_types.contains_code(cell.land_type),
                "mapped ore at ({x},{y}) has excluded land type {}",
                cell.land_type
            );
        }
        let expected = def.cells.len();
        let mut sim = engine_sim::Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            Arc::new(imported.map),
        )
        .unwrap();
        for _ in 0..4 {
            sim.step(&[]).unwrap();
        }
        let mut count = 0;
        sim.visit_tile_resources(|view| {
            if view.resource.0 == ore {
                count += 1;
                assert_eq!(view.amount, 101);
            }
        });
        assert_eq!(count, expected);
    }

    #[test]
    fn retail_anytown_ore_grows_on_original_cells_without_spreading() {
        use super::super::super::scene::SceneFile;

        let ore = CellCoord { x: 0, y: 0 };
        let neighbor = CellCoord { x: 1, y: 0 };
        let terrain = TerrainCell {
            land_type: 0,
            height: 0,
            blocked: false,
            edges: 15,
        };
        let imported = LoadedMap {
            map: StaticMap::from_cells(vec![
                (
                    ore,
                    TerrainCell {
                        land_type: 1,
                        ..terrain
                    },
                ),
                (neighbor, terrain),
            ])
            .unwrap(),
            header: MapHeader {
                theater: "TEMPERATE".into(),
                size: [0, 0, 2, 1],
                local_size: [0, 0, 2, 1],
            },
            visuals: TerrainVisuals {
                theater: Theater::from_ini("theater.ini", b"", "tem").unwrap(),
                cells: vec![],
            },
            objects: RetailObjects {
                overlays: vec![OverlayRecord {
                    cell: ore,
                    id: 0,
                    name: Some("tib01".into()),
                    data: Some(7),
                    wall: false,
                    tiberium: true,
                }],
                terrain: vec![],
            },
        };
        let scene = include_str!("../../../../scenarios/classic-ai/retail-scene.ini");
        let layer = RuleLayerFile::new(
            "rules.ini".into(),
            "[TileResource:OreField]\nCapacity=200\nInterval=1\nGrowth=1\nSpread=1\n\
             [TileResource:GemField]\nCapacity=100\nInterval=1000\n"
                .into(),
        );
        let map = Arc::new(imported.map.clone());
        let grow_ore = |text: &str| {
            let scene = SceneFile::parse("retail-scene.ini", text).unwrap();
            let plan = RetailPlan::new(&imported, &scene).unwrap();
            let rules = compile_retail_rules(Some(&layer), &plan.imported_rules)
                .unwrap()
                .rules;
            let mut sim = engine_sim::Sim::try_new_on_map(
                rules,
                vec![HouseSetup {
                    side: 0,
                    alliance: 0,
                }],
                Arc::clone(&map),
            )
            .unwrap();
            sim.step(&[]).unwrap();
            let mut resources = Vec::new();
            sim.visit_tile_resources(|cell| resources.push((cell.cell, cell.amount)));
            resources
        };
        assert_eq!(grow_ore(scene), [(ore, 101)]);
        assert_eq!(
            grow_ore(&scene.replace(
                "OreLandTypes=Clear,Road,Rough,Water,Beach,Rock,Cliff,Ice,Paving",
                "; inherit default LandTypes"
            )),
            [(ore, 100)]
        );
        assert_eq!(
            grow_ore(&scene.replace("OreSpread=0", "; Inherit Spread from rules")),
            [(ore, 100), (neighbor, 1)]
        );
        let invalid = SceneFile::parse(
            "retail-scene.ini",
            &scene.replace(
                "OreLandTypes=Clear,Road,Rough,Water,Beach,Rock,Cliff,Ice,Paving",
                "OreLandTypes=Unknown",
            ),
        )
        .unwrap();
        let invalid_plan = RetailPlan::new(&imported, &invalid).unwrap();
        assert!(compile_retail_rules(Some(&layer), &invalid_plan.imported_rules).is_err());
        assert!(
            SceneFile::parse(
                "retail-scene.ini",
                &scene.replace("OreSpread=0", "OreSpread=-1")
            )
            .unwrap_err()
            .to_string()
            .contains("OreSpread must be a nonnegative integer")
        );
    }

    #[test]
    fn mapped_resources_and_scenery_are_part_of_the_same_headless_world() {
        let scene = super::super::super::scene::SceneFile::parse("scene.ini", "[Retail]\nNeutralHouse=2\nNeutralTemplate=NeutralMarker\nOreResource=OreField\nGemResource=GemField\nWallTemplate=RetailWall\nTreeTemplate=Tree\nOreAmount=40\nGemAmount=20\nOreOverlays=TIB01\nGemOverlays=GEM01\nWallOverlays=WALL\nTreeTypes=TREE01\n[House:0]\nSide=0\nAlliance=0\n[House:1]\nSide=1\nAlliance=1\n[House:2]\nSide=2\nAlliance=2\n[Spawn:Worker]\nTemplate=Worker\nHouse=0\nCell=0,0\n[Spawn:Base0]\nTemplate=Base\nHouse=0\nCell=0,4\n[Spawn:Base1]\nTemplate=Base\nHouse=1\nCell=7,4\n").unwrap();
        let rules = RuleLayerFile::new("rules.ini".into(), "[Tag:Registered]\n[Tag:BaseCore]\n[Counter:LivingHouses]\nScope=Global\nMin=0\nMax=32\nInitial=0\n[Entity:Base]\nTags=BaseCore\nEvents=JoinMatch\n[Event:JoinMatch]\nEvent=OnSpawn\nCondition=Cond_HasTag(OwnerHouse,Registered,false)\nEffect=Eff_AddCounter(Global,LivingHouses,1),Eff_SetTag(OwnerHouse,Registered,true)\n[Event:BaseLost]\nGlobal=yes\nEvent=OnHouseTagLost(BaseCore)\nEffect=Eff_DefeatHouse(OwnerHouse)\n[Event:HouseDefeated]\nGlobal=yes\nEvent=OnHouseDefeated\nCondition=Cond_HasTag(OwnerHouse,Registered)\nEffect=Eff_AddCounter(Global,LivingHouses,-1),Eff_SignalAfter(Global,CheckVictory,1)\n[Event:CheckVictory]\nGlobal=yes\nEvent=OnCustomSignal(CheckVictory)\nCondition=Cond_CounterGT(Global,LivingHouses,0),Cond_CounterLT(Global,LivingHouses,2)\nEffect=Eff_VictoryHouse(Global)\n[Counter:Cargo]\nScope=Entity\nMin=0\nMax=100\nInitial=0\n[Entity:NeutralMarker]\nBlueprint=yes\nFootprint=Rect(1,1)\nEvents=Neutralize\n[Event:Neutralize]\nEvent=OnSpawn\nEffect=Eff_DefeatHouse(OwnerHouse),Eff_DestroyEntity(Self)\n[Entity:Worker]\nCounters=Cargo\nEvents=Harvest\n[Event:Harvest]\nEvent=OnCustomSignal(Harvest)\nEffect=Eff_TransferTileCounter(OreField,Self,Cargo,1,1)\n[Entity:RetailWall]\nVitality.MaxHP=10\n[Entity:Tree]\nVitality.MaxHP=10\n[Entity:Shooter]\nWeapons.Slots=Gun\n[SearchArea:Range]\nRadius=8\n[WeaponSlot:Gun]\nAbility=Fire\nSearchArea=Range\n[Ability:Fire]\nTriggerMode=Auto\nCooldown=1\nEffects=Eff_DealDamage(Target,10)\n[TileResource:OreField]\nCapacity=100\nInterval=1\nPulse=Harvest\n[TileResource:GemField]\nCapacity=100\nInterval=1000\n".into());
        let map = StaticMap::from_cells(
            (0..5)
                .flat_map(|y| {
                    (0..8).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                land_type: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap();
        let overlay = |x, name: &str, wall, tiberium| OverlayRecord {
            cell: CellCoord { x, y: 2 },
            id: 0,
            name: Some(name.into()),
            data: Some(7),
            wall,
            tiberium,
        };
        let imported = LoadedMap {
            map,
            header: MapHeader {
                theater: "TEMPERATE".into(),
                size: [0, 0, 8, 5],
                local_size: [0, 0, 8, 5],
            },
            visuals: TerrainVisuals {
                theater: Theater::from_ini("theater.ini", b"", "tem").unwrap(),
                cells: vec![],
            },
            objects: RetailObjects {
                overlays: vec![
                    overlay(2, "tib01", false, true),
                    overlay(3, "gem01", false, true),
                    overlay(4, "wall", true, false),
                ],
                terrain: vec![TerrainRecord {
                    cell: CellCoord { x: 5, y: 2 },
                    name: "TREE01".into(),
                }],
            },
        };
        let mut session = DemoSession::from_retail_scene(imported, Some(&rules), &scene).unwrap();
        assert_eq!(
            session.host.sim().house_outcome(HouseId(2)),
            Some(engine_sim::HouseOutcome::Defeated)
        );
        let mut resources = Vec::new();
        session
            .host
            .sim()
            .visit_tile_resources(|cell| resources.push((cell.cell, cell.amount)));
        assert!(resources.contains(&(CellCoord { x: 2, y: 2 }, 40)));
        assert!(resources.contains(&(CellCoord { x: 3, y: 2 }, 20)));
        let worker = session.host.symbols().template("Worker").unwrap();
        session
            .host
            .step(&[Command::Spawn {
                template: worker,
                house: HouseId(0),
                position: Position {
                    x: center_coordinate(2),
                    y: center_coordinate(2),
                },
            }])
            .unwrap();
        let miner = session
            .host
            .sim()
            .entities()
            .find(|&id| {
                session
                    .host
                    .sim()
                    .position(id)
                    .is_some_and(|pos| pos.cell_floor() == CellCoord { x: 2, y: 2 })
            })
            .unwrap();
        let cargo = session.host.symbols().counter("Cargo").unwrap();
        assert_eq!(
            session
                .host
                .sim()
                .counter(engine_sim::ScopeTarget::Entity(miner), cargo),
            Some(1)
        );
        let wall = session
            .host
            .sim()
            .entities()
            .find(|&id| {
                session.host.sim().template(id) == session.host.symbols().template("RetailWall")
            })
            .unwrap();
        let shooter = session.host.symbols().template("Shooter").unwrap();
        session
            .host
            .step(&[Command::Spawn {
                template: shooter,
                house: HouseId(0),
                position: Position {
                    x: center_coordinate(0),
                    y: center_coordinate(2),
                },
            }])
            .unwrap();
        assert!(!session.host.sim().is_alive(wall));
        let worker = session.host.symbols().template("Worker").unwrap();
        session
            .host
            .step(&[Command::Spawn {
                template: worker,
                house: HouseId(0),
                position: Position {
                    x: center_coordinate(4),
                    y: center_coordinate(2),
                },
            }])
            .unwrap();
        let base = session.host.symbols().template("Base").unwrap();
        let enemy_base = session
            .host
            .sim()
            .entities()
            .find(|&id| {
                session.host.sim().template(id) == Some(base)
                    && session.host.sim().owner(id) == Some(HouseId(1))
            })
            .unwrap();
        session
            .host
            .step(&[Command::Despawn { entity: enemy_base }])
            .unwrap();
        for _ in 0..3 {
            session.host.step(&[]).unwrap();
        }
        assert_eq!(
            session.host.sim().house_outcome(HouseId(0)),
            Some(engine_sim::HouseOutcome::Victorious)
        );
        assert_eq!(
            session.host.sim().house_outcome(HouseId(1)),
            Some(engine_sim::HouseOutcome::Defeated)
        );
        assert_eq!(
            session.host.sim().house_outcome(HouseId(2)),
            Some(engine_sim::HouseOutcome::Defeated)
        );
        assert!(session.host.sim().entities().any(|id| {
            session.host.sim().template(id) == Some(worker)
                && session
                    .host
                    .sim()
                    .position(id)
                    .is_some_and(|pos| pos.cell_floor() == CellCoord { x: 4, y: 2 })
        }));
    }
}
