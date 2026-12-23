// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Asset-free object lifecycle and sparse resource scale scenario.
use super::{FRAMES, MAX_PLAYERS, center, write_hashes};
use crate::session::SessionHost;
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_net::Replay;
use engine_schema::{RuleKind, TemplateId, TileResourceId, compile_ini};
use engine_sim::{
    AbilityTarget, Command, DiagnosticKind, EntityId, HouseId, HouseSetup, InitialEntitySpawn,
    InitialScene, InitialTileResource, MAX_ACTIVE_TILE_RESOURCES, ScopeTarget,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    io,
    path::Path,
    time::Instant,
};

const RULES: &str = include_str!("scale_objects.ini");

#[derive(Clone, Copy)]
struct Layout {
    houses: usize,
    walls: usize,
    trees: usize,
    boxes: usize,
    plants: usize,
    oils: usize,
    units: usize,
    resources: usize,
    frames: usize,
}
impl Layout {
    fn full() -> Self {
        Self {
            houses: MAX_PLAYERS as usize,
            walls: 256,
            trees: 192,
            boxes: 64,
            plants: 32,
            oils: 16,
            units: 65,
            resources: MAX_ACTIVE_TILE_RESOURCES,
            frames: FRAMES,
        }
    }
    fn per_house(self) -> usize {
        self.walls + self.trees + self.boxes + self.plants + self.oils + self.units
    }
}

fn origin(house: usize) -> CellCoord {
    CellCoord {
        x: (house % 8) as i32 * 48,
        y: (house / 8) as i32 * 64,
    }
}
fn at(house: usize, x: i32, y: i32) -> CellCoord {
    let o = origin(house);
    CellCoord {
        x: o.x + x,
        y: o.y + y,
    }
}
fn spawn(scene: &mut InitialScene, template: TemplateId, house: usize, cell: CellCoord) {
    scene.spawns.push(InitialEntitySpawn {
        surface_id: 0,
        cell,
        template,
        house: HouseId(house as u32),
        facing: 0,
        health_override: None,
    });
}
fn failure(message: impl Into<String>) -> Box<dyn Error> {
    io::Error::other(message.into()).into()
}
fn index_entities(
    host: &SessionHost,
    wanted: &[(TemplateId, CellCoord)],
) -> BTreeMap<(TemplateId, CellCoord), EntityId> {
    let wanted: BTreeSet<_> = wanted.iter().copied().collect();
    host.sim()
        .entities()
        .filter_map(|id| {
            let key = (
                host.sim().template(id)?,
                host.sim().position(id)?.cell_floor(),
            );
            wanted.contains(&key).then_some((key, id))
        })
        .collect()
}
fn find(
    index: &BTreeMap<(TemplateId, CellCoord), EntityId>,
    template: TemplateId,
    cell: CellCoord,
) -> Result<EntityId, Box<dyn Error>> {
    index
        .get(&(template, cell))
        .copied()
        .ok_or_else(|| failure(format!("missing entity at {cell:?}")))
}
fn check(value: bool, message: impl Into<String>) -> Result<(), Box<dyn Error>> {
    if value { Ok(()) } else { Err(failure(message)) }
}

fn resource_count(host: &SessionHost) -> usize {
    let mut count = 0;
    host.sim().visit_tile_resources(|_| count += 1);
    count
}

fn run_scene(layout: Layout, output: &Path) -> Result<(), Box<dyn Error>> {
    let compiled = compile_ini("scale_objects.ini", RULES)
        .map_err(|e| failure(format!("object rules: {e:?}")))?;
    let names = ["Wall", "Tree", "Box", "Plant", "Oil", "Unit", "Worker"];
    let ids: Vec<_> = names
        .iter()
        .map(|name| {
            compiled
                .symbols
                .template(name)
                .ok_or_else(|| failure(format!("missing {name}")))
        })
        .collect::<Result<_, _>>()?;
    let [wall, tree, box_type, plant, oil, unit, worker] =
        <[TemplateId; 7]>::try_from(ids).unwrap();
    let control = compiled.symbols.counter("Control").unwrap();
    let cargo = compiled.symbols.counter("Cargo").unwrap();
    let prize = compiled.symbols.counter("Prize").unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    let wall_checks = compiled.symbols.counter("WallChecks").unwrap();
    let capture = compiled.symbols.ability("Capture").unwrap();
    let resource = |name: &str| {
        TileResourceId(
            compiled
                .symbols
                .iter()
                .find(|s| s.kind == RuleKind::TileResource && s.name == name)
                .unwrap()
                .id,
        )
    };
    let ore = resource("Ore");
    let seed_ore = resource("SeedOre");
    let width = if layout.houses <= 2 { 96 } else { 512 };
    let height = if layout.houses <= 2 { 64 } else { 512 };
    let map = StaticMap::from_cells(
        (0..height)
            .flat_map(|y| {
                (0..width).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )?;
    let mut scene = InitialScene::default();
    // Sixteen separated mineral patches share one simultaneous due batch.
    for n in 0..layout.resources {
        let (x, y) = if layout.resources == MAX_ACTIVE_TILE_RESOURCES {
            let patch = n / 4096;
            let within = n % 4096;
            (
                ((patch % 4) * 128 + within % 64) as i32,
                ((patch / 4) * 128 + within / 64) as i32,
            )
        } else if n == 0 {
            (0, 32)
        } else {
            (((n - 1) % 64) as i32, ((n - 1) / 64) as i32)
        };
        scene.resources.push(InitialTileResource {
            cell: CellCoord { x, y },
            resource: ore,
            amount: 1,
        });
    }
    for house in 0..layout.houses {
        for i in 0..layout.oils {
            spawn(&mut scene, oil, house, at(house, i as i32 * 2, 0));
        }
        let mut grid = 0usize;
        for (template, count) in [
            (wall, layout.walls),
            (tree, layout.trees),
            (box_type, layout.boxes - 4),
            (plant, layout.plants - 1),
            (unit, layout.units - 2),
        ] {
            for _ in 0..count {
                spawn(
                    &mut scene,
                    template,
                    house,
                    at(house, (grid % 25) as i32, 4 + (grid / 25) as i32),
                );
                grid += 1;
            }
        }
        for x in [32, 34, 36] {
            spawn(&mut scene, box_type, house, at(house, x, 40));
        }
        spawn(&mut scene, box_type, house, at(house, 0, 3));
        spawn(&mut scene, plant, house, at(house, 35, 50));
        spawn(&mut scene, unit, house, at(house, 30, 40));
        spawn(
            &mut scene,
            if house == 0 { worker } else { unit },
            house,
            if house == 0 {
                at(0, 0, 32)
            } else {
                at(house, 30, 42)
            },
        );
    }
    let houses = (0..layout.houses)
        .map(|h| HouseSetup {
            side: h as u32 % 2,
            alliance: h as u32,
        })
        .collect();
    let mut host = SessionHost::new_shared_with_scene(
        std::sync::Arc::new(map),
        compiled,
        houses,
        scene,
        vec![],
    )?;
    let mut wanted = vec![
        (worker, at(0, 0, 32)),
        (plant, at(layout.houses - 1, 35, 50)),
        (oil, at(0, 0, 0)),
        (unit, at(1, 30, 42)),
    ];
    for h in 0..layout.houses {
        wanted.extend([
            (unit, at(h, 30, 40)),
            (wall, at(h, 0, 4)),
            (box_type, at(h, 0, 3)),
        ]);
        wanted.extend([32, 34, 36].map(|x| (box_type, at(h, x, 40))));
    }
    let initial = index_entities(&host, &wanted);
    let movers: Vec<_> = (0..layout.houses)
        .map(|h| find(&initial, unit, at(h, 30, 40)))
        .collect::<Result<_, _>>()?;
    let mut boxes: Vec<_> = (0..layout.houses)
        .flat_map(|house| [32, 34, 36].map(move |x| (house, at(house, x, 40))))
        .map(|(house, cell)| Ok((house, cell, find(&initial, box_type, cell)?)))
        .collect::<Result<_, Box<dyn Error>>>()?;
    let worker_id = find(&initial, worker, at(0, 0, 32))?;
    let probe_plant = find(&initial, plant, at(layout.houses - 1, 35, 50))?;
    let destination = at(layout.houses - 1, 34, 49);
    let oil_id = find(&initial, oil, at(0, 0, 0))?;
    let captor = find(&initial, unit, at(1, 30, 42))?;
    let mut walls: Vec<_> = (0..layout.houses)
        .map(|h| find(&initial, wall, at(h, 0, 4)))
        .collect::<Result<_, _>>()?;
    let probes: Vec<_> = (0..layout.houses)
        .map(|h| find(&initial, box_type, at(h, 0, 3)))
        .collect::<Result<_, _>>()?;
    let house_counter = |h: usize| ScopeTarget::House(HouseId(h as u32));
    check(
        host.sim().entities().count() == layout.per_house() * layout.houses,
        "initial object count",
    )?;
    let mut observed = vec![[0usize; 6]; layout.houses];
    for id in host.sim().entities() {
        let owner = host
            .sim()
            .owner(id)
            .ok_or_else(|| failure("object has no owner"))?
            .0 as usize;
        let template = host
            .sim()
            .template(id)
            .ok_or_else(|| failure("object has no template"))?;
        let kind = if template == wall {
            0
        } else if template == tree {
            1
        } else if template == box_type {
            2
        } else if template == plant {
            3
        } else if template == oil {
            4
        } else if template == unit || template == worker {
            5
        } else {
            return Err(failure("unexpected object template"));
        };
        observed[owner][kind] += 1;
    }
    for counts in &observed {
        check(
            *counts
                == [
                    layout.walls,
                    layout.trees,
                    layout.boxes,
                    layout.plants,
                    layout.oils,
                    layout.units,
                ],
            format!("initial type counts: {counts:?}"),
        )?;
    }
    check(
        resource_count(&host) == layout.resources,
        "initial resource count",
    )?;
    check(
        host.sim().tile_resource(destination, seed_ore).is_none(),
        "seed cell not empty",
    )?;
    host.start_recording()?;
    let mut hashes = Vec::with_capacity(layout.frames);
    let mut times = Vec::with_capacity(layout.frames);
    let mut min_live = usize::MAX;
    let mut max_live = 0;
    let mut contacts = 0;
    let mut replacements = 0;
    let mut box_replacements = 0;
    let mut deferred = false;
    let mut recovered = false;
    let mut deferred_frames = 0;
    let mut oil_swapped = false;
    let source = CellCoord { x: 0, y: 32 };
    for tick in 1..=layout.frames {
        let mut commands = Vec::new();
        if tick == 3 || (tick == 1 && layout.resources == MAX_ACTIVE_TILE_RESOURCES) {
            commands.push(Command::AddCounter {
                target: ScopeTarget::Entity(probe_plant),
                counter: control,
                delta: 1,
            });
        }
        if tick == 2 {
            commands.push(Command::AddCounter {
                target: ScopeTarget::Entity(worker_id),
                counter: control,
                delta: 1,
            });
        }
        if tick % 25 == 1 {
            for (h, &id) in movers.iter().enumerate() {
                commands.push(Command::Move {
                    house: HouseId(h as u32),
                    entities: vec![id],
                    target: at(h, if (tick / 25) % 2 == 0 { 37 } else { 30 }, 40),
                    append: false,
                });
            }
        }
        if tick % 25 == 21 {
            for &(house, cell, old) in &boxes {
                commands.push(Command::Despawn { entity: old });
                commands.push(Command::Spawn {
                    template: box_type,
                    house: HouseId(house as u32),
                    position: center(cell.x, cell.y),
                });
            }
        }
        let mut retired = Vec::new();
        if tick % 50 == 0 {
            for (h, &id) in walls.iter().enumerate() {
                retired.push(id);
                commands.push(Command::Despawn { entity: id });
                let cell = at(h, 0, 4);
                commands.push(Command::Spawn {
                    template: wall,
                    house: HouseId(h as u32),
                    position: center(cell.x, cell.y),
                });
            }
            for &id in &probes {
                commands.push(Command::AddCounter {
                    target: ScopeTarget::Entity(id),
                    counter: control,
                    delta: 1,
                });
            }
        }
        if tick == 99 {
            commands.push(Command::RequestAbility {
                house: HouseId(1),
                caster: captor.into(),
                ability: capture,
            });
        }
        if tick == 100 {
            let cast = host
                .sim()
                .cast_sessions(captor)
                .into_iter()
                .next()
                .ok_or_else(|| failure("capture not admitted"))?;
            commands.push(Command::SelectAbilityTarget {
                stage: cast.stage,
                attempt: cast.attempt,
                house: HouseId(1),
                caster: captor.into(),
                cast: cast.id,
                target: AbilityTarget::Entity(oil_id),
            });
        }
        let before_money = (
            host.sim().counter(house_counter(0), money).unwrap(),
            host.sim().counter(house_counter(1), money).unwrap(),
        );
        let start = Instant::now();
        host.step(&commands)?;
        times.push(start.elapsed().as_nanos());
        let sim = host.sim();
        hashes.push(sim.state_hash());
        let live = sim.entities().count();
        min_live = min_live.min(live);
        max_live = max_live.max(live);
        check(
            live == layout.per_house() * layout.houses,
            format!("live count at {tick}: {live}"),
        )?;
        let replacement_index = if tick % 25 == 21 {
            let wanted: Vec<_> = boxes.iter().map(|(_, cell, _)| (box_type, *cell)).collect();
            index_entities(&host, &wanted)
        } else if !retired.is_empty() {
            let wanted: Vec<_> = (0..layout.houses).map(|h| (wall, at(h, 0, 4))).collect();
            index_entities(&host, &wanted)
        } else {
            BTreeMap::new()
        };
        if tick % 25 == 21 {
            for (_, cell, id) in &mut boxes {
                check(!sim.is_alive(*id), "old contact receiver still alive")?;
                let new = find(&replacement_index, box_type, *cell)?;
                check(new != *id, "stale contact receiver identity reused")?;
                *id = new;
                box_replacements += 1;
            }
        }
        if !retired.is_empty() {
            for (h, &old) in retired.iter().enumerate() {
                check(!sim.is_alive(old), "old wall still alive")?;
                let new = find(&replacement_index, wall, at(h, 0, 4))?;
                check(new != old, "stale entity identity reused")?;
                walls[h] = new;
                check(
                    sim.counter(house_counter(h), wall_checks) == Some((tick / 50) as i64),
                    "replacement wall did not retain occupancy",
                )?;
            }
            replacements += retired.len();
        }
        if tick % 25 == 20 {
            let expected = ((tick / 25) + 1) as i64 * 21;
            for h in 0..layout.houses {
                check(
                    sim.counter(house_counter(h), prize) == Some(expected),
                    format!("house {h} pickup count at {tick}"),
                )?;
            }
            contacts += 3 * layout.houses;
        }
        if tick == 1 && layout.resources == MAX_ACTIVE_TILE_RESOURCES {
            check(
                sim.tile_resource(destination, seed_ore).is_none(),
                "quota denial inserted resource",
            )?;
            check(
                sim.diagnostics()
                    .iter()
                    .any(|d| d.kind == DiagnosticKind::TileCapacityLimit),
                "quota denial not diagnosed",
            )?;
        }
        if tick == 2 {
            check(
                sim.tile_resource(source, ore).is_none(),
                "depleted ore remains",
            )?;
            check(
                sim.counter(ScopeTarget::Entity(worker_id), cargo) == Some(1),
                "ore not harvested",
            )?;
            check(
                resource_count(&host) == layout.resources - 1,
                "depleted resource quota not released",
            )?;
        }
        if tick == 3 {
            check(
                sim.tile_resource(destination, seed_ore) == Some(1),
                "plant did not seed freed quota",
            )?;
            check(
                resource_count(&host) == layout.resources,
                "seeded resource quota not restored",
            )?;
        }
        if tick == 66 {
            check(
                sim.tile_resource(destination, seed_ore) == Some(1),
                "dynamic ore grew early",
            )?;
        }
        if tick == 67 {
            check(
                sim.tile_resource(destination, seed_ore) == Some(2),
                "dynamic ore did not grow on absolute deadline",
            )?;
        }
        if layout.resources == MAX_ACTIVE_TILE_RESOURCES && (127..=150).contains(&tick) {
            if tick == 127 {
                check(
                    sim.tile_resource(CellCoord { x: 0, y: 0 }, ore) == Some(2),
                    "first due ore did not grow",
                )?;
                check(
                    sim.tile_resource(CellCoord { x: 447, y: 447 }, ore) == Some(1),
                    "last due ore was not deferred",
                )?;
            }
            if sim.tile_resource_diagnostic().is_some() {
                deferred_frames += 1;
            }
            deferred |= sim.tile_resource_diagnostic().is_some();
            if deferred && sim.tile_resource_diagnostic().is_none() {
                recovered = true;
                check(
                    sim.tile_resource(CellCoord { x: 447, y: 447 }, ore) == Some(2),
                    "deferred ore never grew",
                )?;
            }
        }
        if tick == 100 {
            check(
                sim.owner(oil_id) == Some(HouseId(1)),
                "oil owner did not change",
            )?;
            let after = (
                sim.counter(house_counter(0), money).unwrap(),
                sim.counter(house_counter(1), money).unwrap(),
            );
            check(
                after.0 - before_money.0 == (layout.oils as i64 - 1) * 20
                    && after.1 - before_money.1 == (layout.oils as i64 + 1) * 20,
                format!(
                    "oil due transfer paid wrong house: before={before_money:?} after={after:?}"
                ),
            )?;
            oil_swapped = true;
        }
    }
    if layout.frames >= 150 && layout.resources == MAX_ACTIVE_TILE_RESOURCES {
        check(
            deferred && recovered,
            "resource due queue did not defer and recover",
        )?;
    }
    check(layout.frames < 100 || oil_swapped, "oil swap not observed")?;
    let replay_path = output.with_extension("vareplay");
    let replay = host.finish_recording()?;
    replay.write_file(&replay_path)?;
    let loaded = Replay::read_file(&replay_path)?;
    let verify_start = Instant::now();
    let verified = host
        .verify(&loaded)
        .map_err(|e| failure(format!("object replay: {e:?}")))?;
    check(verified == hashes, "replay hashes mismatch")?;
    let verify_ns = verify_start.elapsed().as_nanos();
    write_hashes(output, &hashes)?;
    times.sort_unstable();
    println!(
        "profile=objects frames={} houses={} initial_live={} live_min={} live_max={} walls={} trees={} boxes={} plants={} oils={} units={} resources={}",
        layout.frames,
        layout.houses,
        layout.per_house() * layout.houses,
        min_live,
        max_live,
        layout.walls * layout.houses,
        layout.trees * layout.houses,
        layout.boxes * layout.houses,
        layout.plants * layout.houses,
        layout.oils * layout.houses,
        layout.units * layout.houses,
        layout.resources
    );
    println!(
        "contacts={contacts} box_replacements={box_replacements} wall_replacements={replacements} resource_deferred={deferred} resource_deferred_frames={deferred_frames} resource_recovered={recovered} oil_swapped={oil_swapped} record_step_p50_ns={} record_step_p95_ns={} verify_ns={verify_ns}",
        times[times.len() / 2],
        times[times.len() * 95 / 100]
    );
    Ok(())
}

pub fn run(output: &Path) -> Result<(), Box<dyn Error>> {
    if output
        .extension()
        .is_some_and(|ext| ext.to_string_lossy().eq_ignore_ascii_case("vareplay"))
    {
        return Err(failure(
            "hash output must differ from the .vareplay recording path",
        ));
    }
    if output.exists() || output.with_extension("vareplay").exists() {
        return Err(failure("object benchmark output already exists"));
    }
    let layout = Layout::full();
    check(
        layout.houses == MAX_PLAYERS as usize
            && layout.houses * layout.per_house() == engine_sim::MAX_ENTITIES,
        "object benchmark layout must fill all player and entity slots",
    )?;
    run_scene(layout, output)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn occupancy_probe_has_negative_control() {
        use engine_sim::{ScopeTarget, Sim};
        let compiled = compile_ini("scale_objects.ini", RULES).unwrap();
        let box_type = compiled.symbols.template("Box").unwrap();
        let wall = compiled.symbols.template("Wall").unwrap();
        let control = compiled.symbols.counter("Control").unwrap();
        let checks = compiled.symbols.counter("WallChecks").unwrap();
        let map = StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..8).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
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
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            std::sync::Arc::new(map),
        )
        .unwrap();
        sim.step(&[Command::Spawn {
            template: box_type,
            house: HouseId(0),
            position: center(0, 3),
        }])
        .unwrap();
        let probe = sim.entities().next().unwrap();
        let toggle = Command::AddCounter {
            target: ScopeTarget::Entity(probe),
            counter: control,
            delta: 1,
        };
        sim.step(std::slice::from_ref(&toggle)).unwrap();
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), checks), Some(0));
        sim.step(&[
            Command::Spawn {
                template: wall,
                house: HouseId(0),
                position: center(0, 4),
            },
            toggle,
        ])
        .unwrap();
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), checks), Some(1));
    }
    #[test]
    fn objects_smoke() {
        let dir = std::env::temp_dir().join(format!("vera-objects-smoke-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let output = dir.join("objects.hashes");
        let _ = std::fs::remove_file(&output);
        let _ = std::fs::remove_file(output.with_extension("vareplay"));
        let layout = Layout {
            houses: 2,
            walls: 4,
            trees: 4,
            boxes: 4,
            plants: 1,
            oils: 1,
            units: 2,
            resources: 256,
            frames: 110,
        };
        run_scene(layout, &output).unwrap();
        std::fs::remove_file(output.with_extension("vareplay")).unwrap();
        std::fs::remove_file(output).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
