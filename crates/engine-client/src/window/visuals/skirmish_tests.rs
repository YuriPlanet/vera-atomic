// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::{collections::BTreeSet, path::PathBuf};

use crate::{
    session::SessionHost,
    sidebar::{SidebarDraw, TacticalAbility, TacticalTab},
    sidebar_render::PreviewCell,
    terrain::TerrainIndex,
};
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_net::Replay;
use engine_render_proto::{Handle, RenderFramePacket, fx::CueKind};
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseOutcome, ProductionDiagnosticKind, ScopeTarget,
};

use crate::{
    app::{
        scenario::SceneFile,
        session::{RuleLayerFile, ScenarioSession},
    },
    window::{canvas_cast::CanvasCast, sidebar::WindowSidebar},
};

mod render;

const PLAYER: HouseId = HouseId(0);
const OPPONENT: HouseId = HouseId(1);
const YARD: CellCoord = cell(111, 100);
const OPPONENT_YARD: CellCoord = cell(120, 91);
const PARTIAL_OVERLAP: CellCoord = cell(110, 99);
const SCREEN: [u32; 2] = [1160, 620];

const fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

fn fixture(file: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/skirmish-regression")
        .join(file)
}

fn flat_map() -> StaticMap {
    StaticMap::from_cells(
        (83..109)
            .flat_map(|y| {
                (103..128).map(move |x| {
                    (
                        cell(x, y),
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 4,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap()
}

fn collect(host: &SessionHost, house: HouseId, name: &str) -> Vec<EntityId> {
    let template = host.symbols().template(name).unwrap();
    host.sim()
        .entities()
        .filter(|&id| {
            host.sim().owner(id) == Some(house) && host.sim().template(id) == Some(template)
        })
        .collect()
}

fn one(host: &SessionHost, house: HouseId, name: &str) -> EntityId {
    match collect(host, house, name).as_slice() {
        [id] => *id,
        found => panic!("expected one {name} in House {}, found {found:?}", house.0),
    }
}

fn counter(host: &SessionHost, subject: ScopeTarget, name: &str) -> i64 {
    host.sim()
        .counter(subject, host.symbols().counter(name).unwrap())
        .unwrap()
}

fn money(host: &SessionHost) -> i64 {
    counter(host, ScopeTarget::House(PLAYER), "Money")
}

fn assert_cell_center(host: &SessionHost, id: EntityId, anchor: CellCoord) {
    let position = host.sim().position(id).unwrap();
    let center = |cell| (i64::from(cell) << 32) + (1 << 31);
    assert_eq!(position.x.to_bits(), center(anchor.x));
    assert_eq!(position.y.to_bits(), center(anchor.y));
}

fn foundation(anchor: CellCoord, [width, height]: [i32; 2]) -> BTreeSet<CellCoord> {
    (0..height)
        .flat_map(|y| (0..width).map(move |x| cell(anchor.x + x, anchor.y + y)))
        .collect()
}

fn until(host: &mut SessionHost, max: u32, stage: &str, ready: impl Fn(&SessionHost) -> bool) {
    for _ in 0..max {
        if ready(host) {
            return;
        }
        host.step(&[]).unwrap();
    }
    assert!(ready(host), "{stage} at frame {}", host.sim().frame());
}

fn selection(ids: &[EntityId]) -> BTreeSet<Handle> {
    ids.iter().map(|id| Handle(id.to_wire())).collect()
}

fn refresh(sidebar: &mut WindowSidebar, host: &SessionHost, selected: &[EntityId]) {
    sidebar
        .refresh(host, &host.snapshot(), &selection(selected), SCREEN)
        .unwrap();
}

fn label(sidebar: &WindowSidebar, name: &str) -> [f32; 2] {
    sidebar
        .layout
        .as_ref()
        .unwrap()
        .draws
        .iter()
        .find_map(|draw| match draw {
            SidebarDraw::Text { origin, text, .. } if text == name => {
                Some([origin[0] + 1.0, origin[1] + 1.0])
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing sidebar label {name}"))
}

fn step_button(host: &mut SessionHost, sidebar: &mut WindowSidebar, name: &str) {
    let point = label(sidebar, name);
    let command = sidebar
        .click(point, host)
        .unwrap_or_else(|| panic!("{name} is not actionable at frame {}", host.sim().frame()));
    host.step(std::slice::from_ref(&command)).unwrap();
    assert!(!sidebar.command_submitted(&command, host, false));
}

fn assert_disabled(sidebar: &WindowSidebar, name: &str) {
    assert_eq!(
        sidebar
            .layout
            .as_ref()
            .unwrap()
            .identity_at(label(sidebar, name)),
        None,
        "{name} should be visible but unavailable",
    );
}

struct Checkpoint {
    frame: RenderFramePacket,
    sidebar: Vec<SidebarDraw>,
    tactical: [f32; 4],
    selection: BTreeSet<Handle>,
    preview: Vec<PreviewCell>,
    outcome: Option<HouseOutcome>,
}

fn checkpoint(
    sidebar: &WindowSidebar,
    host: &SessionHost,
    selected: &[EntityId],
    preview: Vec<PreviewCell>,
) -> Checkpoint {
    Checkpoint {
        frame: host.snapshot(),
        sidebar: sidebar.layout.as_ref().unwrap().draws.clone(),
        tactical: sidebar.hud_layout(SCREEN).tactical,
        selection: selection(selected),
        preview,
        outcome: host.sim().house_outcome(PLAYER),
    }
}

struct Match {
    host: SessionHost,
    replay: Replay,
    initial: RenderFramePacket,
    placement: Checkpoint,
    battle: Checkpoint,
    victory: Checkpoint,
}

struct Building {
    template: &'static str,
    build: &'static str,
    place: &'static str,
    cost: i64,
    site: CellCoord,
    size: [i32; 2],
}

const BUILDINGS: [Building; 4] = [
    Building {
        template: "PowerPlant",
        build: "Power 75",
        place: "Place Power",
        cost: 75,
        site: cell(108, 98),
        size: [2, 2],
    },
    Building {
        template: "Refinery",
        build: "Refinery 125",
        place: "Place Refinery",
        cost: 125,
        site: cell(112, 96),
        size: [4, 3],
    },
    Building {
        template: "Barracks",
        build: "Barracks 100",
        place: "Place Barracks",
        cost: 100,
        site: cell(108, 103),
        size: [3, 2],
    },
    Building {
        template: "WarFactory",
        build: "Factory 150",
        place: "Place Factory",
        cost: 150,
        site: cell(115, 101),
        size: [5, 3],
    },
];

fn build_all(host: &mut SessionHost, sidebar: &mut WindowSidebar, yard: EntityId) -> Checkpoint {
    let terrain = TerrainIndex::new(host.terrain());
    let mut occupied = foundation(YARD, [4, 4]);
    occupied.extend(foundation(OPPONENT_YARD, [4, 4]));
    let mut placement = None;
    for (index, building) in BUILDINGS.iter().enumerate() {
        assert!(sidebar.select_tactical_tab(TacticalTab::Structure));
        refresh(sidebar, host, &[yard]);
        let before = money(host);
        step_button(host, sidebar, building.build);
        assert_eq!(money(host), before - building.cost);
        refresh(sidebar, host, &[yard]);
        assert!(sidebar.layout.as_ref().unwrap().draws.iter().any(|draw| {
            matches!(draw, SidebarDraw::Text { text, .. } if text.contains("BUILDING"))
        }));
        until(host, 80, building.template, |host| {
            !collect(host, PLAYER, building.template).is_empty()
        });
        let blueprint = one(host, PLAYER, building.template);
        assert_eq!(host.sim().is_blueprint_pending(blueprint), Some(true));
        refresh(sidebar, host, &[yard]);
        if let Some(next) = BUILDINGS.get(index + 1) {
            assert_disabled(sidebar, next.build);
        }
        let tab = label(sidebar, "Place");
        assert_eq!(sidebar.click(tab, host), None);
        refresh(sidebar, host, &[yard]);
        let mut cast = CanvasCast::default();
        let command = sidebar.click(label(sidebar, building.place), host).unwrap();
        let Command::RequestAbility {
            caster: engine_sim::AbilityCaster::Entity(caster),
            ability,
            ..
        } = command
        else {
            panic!("placement ability")
        };
        let request = cast.request(host, caster, ability).unwrap();
        let receipt = host
            .step_with_ability_receipts(std::slice::from_ref(&request))
            .unwrap()
            .single(0);
        cast.after_step(host, Some(&request), receipt);
        assert!(!sidebar.command_submitted(&request, host, receipt.is_none()));
        refresh(sidebar, host, &[yard]);
        let target = cast.current(host).expect("blueprint waits for a cell");
        let overlap =
            sidebar.footprint(host, &terrain, Some((PARTIAL_OVERLAP.x, PARTIAL_OVERLAP.y)));
        assert!(overlap.iter().any(|cell| {
            (cell.x, cell.y) == (PARTIAL_OVERLAP.x, PARTIAL_OVERLAP.y) && cell.valid
        }));
        assert!(
            overlap
                .iter()
                .any(|tile| { !tile.valid && occupied.contains(&cell(tile.x, tile.y)) })
        );
        let goal = building.site;
        let valid = sidebar.footprint(host, &terrain, Some((goal.x, goal.y)));
        let expected = foundation(goal, building.size);
        assert!(valid.iter().all(|cell| cell.valid), "{goal:?}: {valid:?}");
        let previewed: BTreeSet<_> = valid.iter().map(|tile| cell(tile.x, tile.y)).collect();
        assert_eq!(previewed, expected, "{} footprint", building.template);
        assert!(occupied.is_disjoint(&expected), "{goal:?}");
        if index == 0 {
            placement = Some(checkpoint(
                sidebar,
                host,
                &[yard],
                [valid, overlap].concat(),
            ));
        }
        let held = host.sim().position(blueprint).unwrap();
        let rejected = AbilityTarget::Cell(PARTIAL_OVERLAP);
        let command = target.choose(rejected);
        host.step(std::slice::from_ref(&command)).unwrap();
        cast.after_step(host, Some(&command), None);
        cast.target_submitted(target, rejected);
        if let Some(feedback) = cast.observe_target_submission(host) {
            sidebar.set_feedback(feedback, host.sim().frame());
        }
        assert!(!target.is_current(host));
        let target = cast
            .current(host)
            .expect("new prompt after blocked placement");
        assert!(target.is_current(host));
        assert_eq!(target.attempt, 1);
        assert_eq!(host.sim().is_blueprint_pending(blueprint), Some(true));
        assert_eq!(host.sim().position(blueprint), Some(held));
        let selected = AbilityTarget::Cell(goal);
        let command = target.choose(selected);
        host.step(std::slice::from_ref(&command)).unwrap();
        cast.after_step(host, Some(&command), None);
        cast.target_submitted(target, selected);
        if let Some(feedback) = cast.observe_target_submission(host) {
            sidebar.set_feedback(feedback, host.sim().frame());
        }
        assert_eq!(host.sim().is_blueprint_pending(blueprint), Some(false));
        assert_cell_center(host, blueprint, goal);
        occupied.extend(expected);
        assert!(sidebar.select_tactical_tab(TacticalTab::Structure));
        refresh(sidebar, host, &[yard]);
    }
    placement.unwrap()
}

fn army(host: &mut SessionHost, sidebar: &mut WindowSidebar) -> Vec<EntityId> {
    let harvester = one(host, PLAYER, "Harvester");
    let barracks = one(host, PLAYER, "Barracks");
    let factory = one(host, PLAYER, "WarFactory");
    assert_eq!(
        money(host),
        0,
        "four purchases consume all starting credits"
    );
    assert_eq!(counter(host, ScopeTarget::Entity(harvester), "OreLoad"), 4);
    assert_eq!(
        host.sim()
            .tile_resource(cell(106, 104), engine_schema::TileResourceId(0)),
        Some(196)
    );
    assert!(host.snapshot().resources.iter().any(|resource| {
        (resource.x, resource.y, resource.amount, resource.capacity) == (106, 104, 196, 200)
    }));
    assert!(sidebar.select_tactical_tab(TacticalTab::Unit));
    refresh(sidebar, host, &[factory]);
    let point = label(sidebar, "Tank 75");
    assert!(sidebar.click(point, host).is_none());
    // The interface suppresses the request. Direct input must still be rejected by the simulation.
    let ability = host.symbols().ability("TrainTank").unwrap();
    host.step(&[Command::RequestAbility {
        house: PLAYER,
        caster: factory.into(),
        ability,
    }])
    .unwrap();
    assert_eq!(money(host), 0);
    assert!(
        host.sim()
            .production_diagnostics()
            .iter()
            .any(|diagnostic| { diagnostic.kind == ProductionDiagnosticKind::InsufficientFunds })
    );

    host.step(&[Command::Gather {
        house: PLAYER,
        entities: vec![harvester],
        resource: engine_schema::TileResourceId(0),
        target: Some(cell(106, 104)),
    }])
    .unwrap();
    until(
        host,
        400,
        "mine and unload enough to train both units",
        |host| money(host) >= 250,
    );
    let income = money(host);
    assert!(
        host.sim()
            .tile_resource(cell(106, 104), engine_schema::TileResourceId(0))
            .unwrap()
            < 190
    );
    assert_eq!(counter(host, ScopeTarget::House(OPPONENT), "Money"), 450);
    host.step(&[Command::Stop {
        house: PLAYER,
        entities: vec![harvester],
    }])
    .unwrap();

    let rally = cell(119, 104);
    host.step(&[Command::SetRallyPoint {
        house: PLAYER,
        factories: vec![factory],
        target: rally,
    }])
    .unwrap();
    assert_eq!(host.sim().factory_rally_point(factory), Some(rally));
    assert!(sidebar.select_tactical_tab(TacticalTab::Infantry));
    refresh(sidebar, host, &[barracks]);
    step_button(host, sidebar, "GI 25");
    assert!(sidebar.select_tactical_tab(TacticalTab::Unit));
    for _ in 0..3 {
        refresh(sidebar, host, &[factory]);
        step_button(host, sidebar, "Tank 75");
    }
    assert!(money(host) < income);
    until(host, 150, "infantry and three tanks are produced", |host| {
        collect(host, PLAYER, "Tank").len() == 3 && collect(host, PLAYER, "Infantry").len() == 1
    });
    let mut trained = collect(host, PLAYER, "Tank");
    trained.extend(collect(host, PLAYER, "Infantry"));
    println!(
        "training frame={} mined={income} funds={} army={}",
        host.sim().frame(),
        money(host),
        trained.len()
    );
    trained
}

fn play(map: StaticMap) -> Match {
    let data = SceneFile::read(&fixture("scene.ini")).unwrap();
    let rules = RuleLayerFile::read(&fixture("rules.ini")).unwrap();
    let mut host = ScenarioSession::from_map_with_scene(map, Some(&rules), &data)
        .unwrap()
        .host;
    let mut sidebar = WindowSidebar::load(&fixture("sidebar.ini"), &host).unwrap();
    let mcv = one(&host, PLAYER, "MCV");
    let harvester = one(&host, PLAYER, "Harvester");
    let enemy_yard = one(&host, OPPONENT, "Yard");
    let enemy_tank = one(&host, OPPONENT, "Tank");
    assert_eq!(host.sim().entities().count(), 5);
    assert_eq!(counter(&host, ScopeTarget::Global, "LivingHouses"), 2);
    assert_eq!(host.sim().house_outcome(PLAYER), Some(HouseOutcome::Active));
    assert_eq!(
        host.sim().house_outcome(OPPONENT),
        Some(HouseOutcome::Active)
    );
    host.enable_presentation();
    let initial = host.snapshot();
    host.start_recording().unwrap();

    refresh(&mut sidebar, &host, &[mcv]);
    let deploy = sidebar
        .tactical_ability(&host, mcv, TacticalAbility::Deploy)
        .unwrap();
    host.step(&[
        deploy,
        Command::Stop {
            house: PLAYER,
            entities: vec![harvester],
        },
    ])
    .unwrap();
    let yard = one(&host, PLAYER, "Yard");
    assert_cell_center(&host, yard, YARD);
    assert_cell_center(&host, enemy_yard, OPPONENT_YARD);
    assert_eq!(host.sim().owner(mcv), None);
    assert_eq!(counter(&host, ScopeTarget::Global, "LivingHouses"), 2);
    let placement = build_all(&mut host, &mut sidebar, yard);
    let army = army(&mut host, &mut sidebar);

    host.step(&[Command::AttackMove {
        house: PLAYER,
        entities: army.clone(),
        target: cell(118, 92),
        append: false,
    }])
    .unwrap();
    until(
        &mut host,
        160,
        "attack move produces a firing cue",
        |host| {
            host.snapshot()
                .transient_fx
                .cues
                .iter()
                .any(|cue| matches!(cue.kind, CueKind::WeaponFired { .. }))
        },
    );
    if host.sim().owner(enemy_tank).is_some() {
        host.step(&[Command::Attack {
            house: PLAYER,
            entities: army.clone(),
            target: enemy_tank,
        }])
        .unwrap();
        until(
            &mut host,
            150,
            "enemy tank destroyed by ordinary attack",
            |host| host.sim().owner(enemy_tank).is_none(),
        );
    }
    let survivors: Vec<_> = army
        .into_iter()
        .filter(|&entity| host.sim().owner(entity) == Some(PLAYER))
        .collect();
    assert!(!survivors.is_empty());
    host.step(&[Command::Attack {
        house: PLAYER,
        entities: survivors.clone(),
        target: enemy_yard,
    }])
    .unwrap();
    until(&mut host, 160, "base takes damage", |host| {
        host.sim()
            .health(enemy_yard)
            .is_some_and(|(hp, max)| hp < max)
    });
    assert_eq!(
        host.sim().house_outcome(OPPONENT),
        Some(HouseOutcome::Active)
    );
    assert!(sidebar.select_tactical_tab(TacticalTab::Structure));
    refresh(&mut sidebar, &host, &[yard]);
    let battle = checkpoint(&sidebar, &host, &survivors, Vec::new());
    until(
        &mut host,
        200,
        "opponent base destroyed and victory dispatched",
        |host| host.sim().house_outcome(PLAYER) == Some(HouseOutcome::Victorious),
    );
    assert_eq!(host.sim().owner(enemy_yard), None);
    assert_eq!(
        host.sim().house_outcome(OPPONENT),
        Some(HouseOutcome::Defeated)
    );
    assert_eq!(counter(&host, ScopeTarget::Global, "LivingHouses"), 1);
    refresh(&mut sidebar, &host, &[yard]);
    let victory = checkpoint(&sidebar, &host, &[yard], Vec::new());
    let replay = host.finish_recording().unwrap();
    let hashes = host.verify(&replay).unwrap();
    let hash = host.sim().state_hash();
    assert_eq!(hashes.last(), Some(&hash));
    println!(
        "victory frame={} map={:016x} rules={:016x} recorded={} final={hash:016x}",
        host.sim().frame(),
        host.map().fingerprint(),
        host.rules().fingerprint(),
        hashes.len()
    );
    Match {
        host,
        replay,
        initial,
        placement,
        battle,
        victory,
    }
}

#[test]
fn anytown_ini_completes_a_match_with_the_declared_sidebar() {
    play(flat_map());
}

#[test]
fn anytown_victory_waits_for_all_losses_from_the_defeat_frame() {
    let scene = SceneFile::read(&fixture("scene.ini")).unwrap();
    let rules = RuleLayerFile::read(&fixture("rules.ini")).unwrap();
    for simultaneous in [false, true] {
        let mut host = ScenarioSession::from_map_with_scene(flat_map(), Some(&rules), &scene)
            .unwrap()
            .host;
        host.step(&[]).unwrap();
        assert_eq!(counter(&host, ScopeTarget::Global, "LivingHouses"), 2);
        let mut losses = vec![Command::Despawn {
            entity: one(&host, OPPONENT, "Yard"),
        }];
        if simultaneous {
            losses.push(Command::Despawn {
                entity: one(&host, PLAYER, "MCV"),
            });
        }
        host.step(&losses).unwrap();
        assert_ne!(
            host.sim().house_outcome(PLAYER),
            Some(HouseOutcome::Victorious)
        );
        host.step(&[]).unwrap();
        let expected = if simultaneous {
            HouseOutcome::Defeated
        } else {
            HouseOutcome::Victorious
        };
        assert_eq!(host.sim().house_outcome(PLAYER), Some(expected));
        assert_eq!(
            host.sim().house_outcome(OPPONENT),
            Some(HouseOutcome::Defeated)
        );
    }
}
