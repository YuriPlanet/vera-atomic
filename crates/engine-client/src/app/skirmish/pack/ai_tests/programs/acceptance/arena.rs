// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Small coastal battlefield shared by the matrix. Units and initial buildings
//! use the same placement transaction as a loaded map.
use super::*;
use engine_schema::{CounterId, TemplateId};

const ENEMY: HouseId = HouseId(1);
const NEUTRAL: HouseId = HouseId(2);
static RULES: LazyLock<engine_schema::Compilation> =
    LazyLock::new(|| compile_extra(&[("trial", &read("testing/ai-matrix.ini"))]));
static MAP: LazyLock<Arc<StaticMap>> = LazyLock::new(|| {
    Arc::new(
        StaticMap::from_cells(
            (0..48)
                .flat_map(|x| {
                    (0..40).map(move |y| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: if y >= 29 { 3 } else { 0 },
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    )
});

pub(super) struct Actors {
    pub team: Vec<(EntityId, CellCoord, TemplateId)>,
    pub targets: Vec<(EntityId, i64)>,
    pub hosts: Vec<EntityId>,
    pub stock: Vec<(EntityId, CounterId)>,
}

fn water(name: &str) -> bool {
    matches!(
        name,
        "SUB"
            | "DEST"
            | "BSUB"
            | "DRED"
            | "HYD"
            | "CARRIER"
            | "AEGIS"
            | "SQD"
            | "GAYARD"
            | "NAYARD"
    )
}

impl Case<'_> {
    pub(super) fn session(&self) -> SessionHost {
        let side = match field(self.tactic, "Faction") {
            "1" => 0,
            "2" => 5,
            "3" => 9,
            _ => unreachable!(),
        };
        let houses = vec![
            HouseSetup { side, alliance: 0 },
            HouseSetup {
                side: 5,
                alliance: 1,
            },
            HouseSetup {
                side: 9,
                alliance: 2,
            },
        ];
        let mut scene = InitialScene::default();
        if self.members.iter().any(|&t| matches!(t, "HARV" | "CMIN")) {
            let resource = engine_schema::TileResourceId(
                RULES
                    .symbols
                    .iter()
                    .find(|r| r.kind == RuleKind::TileResource && r.name == "TileResource_OreField")
                    .unwrap()
                    .id,
            );
            scene.replace_resource_cells.push(resource);
            scene.resources.push(engine_sim::InitialTileResource {
                cell: CellCoord { x: 20, y: 16 },
                resource,
                amount: 12,
            });
        }
        let mut add = |name: &str, house, x, y| {
            scene.spawns.push(InitialEntitySpawn {
                template: RULES
                    .symbols
                    .template(name)
                    .unwrap_or_else(|| panic!("missing {name}")),
                house,
                cell: CellCoord { x, y },
                surface_id: 0,
                facing: 0,
                health_override: None,
            });
        };
        add("TrialObserver", PLAYER, 24, 20);
        add("TrialNeutral", NEUTRAL, 2, 2);
        let mut own = BTreeMap::new();
        let mut hostile = BTreeMap::new();
        let mut neutral = None;
        let gate = field(self.tactic, "Require").split(',').collect::<Vec<_>>();
        if let [scope, name, op, count] = gate.as_slice() {
            let count = count.parse::<usize>().unwrap() + usize::from(*op == "GT");
            if matches!(*op, "EQ" | "GT" | "GE") && count > 0 {
                match *scope {
                    "Own" => {
                        // Force members count toward the trigger too. A second
                        // copy could be recruited in their place and invalidate
                        // physical observations attributed to the squad.
                        let supplied = self.members.iter().filter(|v| *v == name).count();
                        own.insert(*name, count.saturating_sub(supplied));
                    }
                    "Hostile" => {
                        hostile.insert(*name, count);
                    }
                    "Neutral" => neutral = Some(*name),
                    _ => unreachable!(),
                }
            }
        }
        for step in self.scripts.iter().flatten() {
            let parts = step.split(',').collect::<Vec<_>>();
            let name = match parts.as_slice() {
                ["Support", "IronCurtainSpecial", ..] => "NAIRON",
                ["Support", "ChronoSphereSpecial", ..] => "GACSPH",
                ["Enter", _, name] => name,
                ["Regroup", name, ..] if *name != "Match_BaseNormal" => name,
                ["Approach" | "Attack", name, ..] => {
                    let target = match *name {
                        "@Power" => "NAPOWR",
                        "@Infantry" => "E2",
                        "@Defense" => "NALASR",
                        "@Economy" => "NAREFN",
                        "@Vehicles" => "HTNK",
                        "@Factories" => "NAWEAP",
                        "Match_BaseNormal" | "Match_BaseAsset" | "Match_Asset" => continue,
                        other if Some(other) == neutral => continue,
                        other => other,
                    };
                    hostile.entry(target).or_insert(1);
                    continue;
                }
                _ => continue,
            };
            own.entry(name).or_insert(1);
        }
        if self.members.iter().any(|&v| matches!(v, "BEAG" | "ORCA")) {
            own.entry("GAAIRC").or_insert(1);
        }
        if self.members.contains(&"ROBO") {
            own.entry("GAROBO").or_insert(1);
        }
        own.entry("GAPOWR").or_insert(1);
        hostile.entry("NAPOWR").or_insert(1);
        if let Some(name) = neutral {
            add(name, NEUTRAL, 24, 9);
        }
        for (group, house) in [(own, PLAYER), (hostile, ENEMY)] {
            let mut index = 0;
            for (name, n) in group {
                for _ in 0..n {
                    let x = if house == PLAYER {
                        9 - 6 * (index / 4)
                    } else {
                        30 + 6 * (index / 4)
                    };
                    let y = if water(name) {
                        32
                    } else {
                        22 - 6 * (index % 4)
                    };
                    add(name, house, x, y);
                    if name == "SPY" && house == ENEMY {
                        add("NAPSIS", PLAYER, x - 6, y);
                    }
                    index += 1;
                }
            }
        }
        for (i, &name) in self.members.iter().enumerate() {
            let j = i as i32;
            add(
                name,
                PLAYER,
                15 + j % 5,
                if water(name) { 32 + j / 5 } else { 19 + j / 5 },
            );
        }
        let setup = [PLAYER, ENEMY]
            .into_iter()
            .flat_map(|house| {
                [("Power_Supply", 2000), ("Economy_Credits", 10000)].map(|(name, delta)| {
                    Command::AddCounter {
                        target: ScopeTarget::House(house),
                        counter: RULES.symbols.counter(name).unwrap(),
                        delta,
                    }
                })
            })
            .collect();
        SessionHost::new_shared_with_scene(MAP.clone(), RULES.clone(), houses, scene, setup)
            .unwrap()
    }
    pub(super) fn prepare(&self, h: &mut SessionHost) -> Actors {
        let mut a = Actors {
            team: vec![],
            targets: vec![],
            hosts: vec![],
            stock: vec![],
        };
        let mut placed_cmds = Vec::new();
        let mut charge = Vec::new();
        let sim = h.sim();
        for id in sim.entities() {
            let template = sim.template(id).unwrap();
            let placed = h.symbols().counter("Structure_Placed").unwrap();
            if h.rules().templates()[template.0 as usize].blueprint
                && sim.counter(ScopeTarget::Entity(id), placed) == Some(0)
            {
                placed_cmds.push(Command::AddCounter {
                    target: ScopeTarget::Entity(id),
                    counter: placed,
                    delta: 1,
                });
            }
            let Some(cell) = sim.position(id).map(|v| v.cell_floor()) else {
                continue;
            };
            if sim.owner(id) == Some(PLAYER) {
                if (15..20).contains(&cell.x) {
                    a.team.push((id, cell, template));
                }
                a.hosts.push(id);
                for dev in ["GACSPH", "NAIRON"] {
                    if h.symbols().template(dev) == Some(template) {
                        let counter = h.symbols().counter(&format!("{dev}_Charge")).unwrap();
                        a.stock.push((id, counter));
                        charge.push(Command::AddCounter {
                            target: ScopeTarget::Entity(id),
                            counter,
                            delta: 1,
                        });
                    }
                }
            } else if let Some((hp, _)) = sim.health(id) {
                a.targets.push((id, hp));
            }
        }
        assert_eq!(a.team.len(), self.members.len(), "{}", self.id);
        h.step(&placed_cmds).unwrap();
        if !field(self.tactic, "Require").starts_with("Charged,") {
            h.step(&charge).unwrap();
        }
        a
    }
}
