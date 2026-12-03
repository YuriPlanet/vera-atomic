// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_client::session::SessionHost;
use engine_map::CellCoord;
use engine_net::ReplayError;
use engine_schema::{EventKind, RuleKind, TagId, TileResourceId};
use engine_sim::{AbilityTarget, Command, ScopeTarget};

fn preset(file: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("scenarios/classic-ai")
        .join(file)
}

#[derive(Debug, Default)]
struct Milestones {
    deployment: Option<u64>,
    power: Option<u64>,
    refinery: Option<u64>,
    ore: Option<u64>,
    crystal: Option<u64>,
    barracks: Option<u64>,
    factory: Option<u64>,
    infantry: Option<u64>,
    tank: Option<u64>,
    tech: Option<u64>,
    strike: Option<u64>,
    wall: Option<u64>,
}

impl Milestones {
    fn observe(&mut self, host: &SessionHost, house: HouseId, previous_money: i64) {
        let sim = host.sim();
        let now = sim.frame();
        let symbols = host.symbols();
        let owned = |tag: TagId| {
            sim.entities().any(|entity| {
                sim.owner(entity) == Some(house)
                    && sim.is_blueprint_pending(entity) == Some(false)
                    && sim.has_tag(ScopeTarget::Entity(entity), tag)
            })
        };
        let supply = house_counter(host, house, "PowerSupply");
        let demand = house_counter(host, house, "PowerDemand");
        if supply > 0 && supply >= demand {
            self.power.get_or_insert(now);
        }
        if house_counter(host, house, "Money") > previous_money {
            self.ore.get_or_insert(now);
        }
        if house_counter(host, house, "Crystal") > 0 {
            self.crystal.get_or_insert(now);
        }
        for (tag, entry) in [
            ("Yard", &mut self.deployment),
            ("RefineryReady", &mut self.refinery),
            ("BarracksReady", &mut self.barracks),
            ("WarFactoryReady", &mut self.factory),
            ("Infantry", &mut self.infantry),
            ("Tank", &mut self.tank),
            ("TechReady", &mut self.tech),
            ("Wall", &mut self.wall),
        ] {
            if entry.is_none() && owned(symbols.tag(tag).unwrap()) {
                *entry = Some(now);
            }
        }
        let strike = symbols.ability("LaunchSuperweapon").unwrap();
        if self.strike.is_none()
            && sim.entities().any(|entity| {
                sim.owner(entity) == Some(house)
                    && sim.ability_cooldown_until(entity, strike).is_some()
            })
        {
            self.strike = Some(now);
        }
    }

    fn ordered(&self) -> bool {
        let Some(deployment) = self.deployment else {
            return false;
        };
        let Some(power) = self.power else {
            return false;
        };
        let Some(refinery) = self.refinery else {
            return false;
        };
        let Some(ore) = self.ore else { return false };
        let Some(crystal) = self.crystal else {
            return false;
        };
        let Some(barracks) = self.barracks else {
            return false;
        };
        let Some(factory) = self.factory else {
            return false;
        };
        let Some(infantry) = self.infantry else {
            return false;
        };
        let Some(tank) = self.tank else { return false };
        let Some(tech) = self.tech else { return false };
        let Some(strike) = self.strike else {
            return false;
        };
        deployment < power
            && power < refinery
            && refinery <= ore
            && refinery < crystal
            && refinery < barracks
            && barracks <= infantry
            && factory <= tank
            && tech < strike
            && crystal < strike
            && self.wall.is_some()
    }
}

fn house_counter(host: &SessionHost, house: HouseId, name: &str) -> i64 {
    let id = host.symbols().counter(name).unwrap();
    host.sim().counter(ScopeTarget::House(house), id).unwrap()
}

fn yard_health(host: &SessionHost, house: HouseId) -> Option<i64> {
    let yard = host.symbols().template("Yard").unwrap();
    let sim = host.sim();
    sim.entities()
        .find(|&id| sim.owner(id) == Some(house) && sim.template(id) == Some(yard))
        .and_then(|yard| sim.health(yard))
        .map(|(current, _)| current)
}

fn budget_clear(host: &SessionHost) -> bool {
    let sim = host.sim();
    host.ai_work().exhausted_commanders == 0
        && sim.diagnostics().is_empty()
        && !sim.ability_work().due_deferred
        && !sim.production_work().exit_budget_deferred
        && !sim.movement_work().yield_modifier_budget_exhausted
        && !sim.status_validation_diagnostic()
        && sim.tile_resource_diagnostic().is_none()
        && sim.gather_diagnostic().is_none()
}

#[test]
fn authored_ai_completes_economy_combat_and_victory_with_exact_replay() {
    let rules = preset("rules.ini");
    let ai = preset("ai.ini");
    let scene = preset("scene.ini");
    let mut first = open(&scene, &rules).unwrap();
    let mut second = open(&scene, &rules).unwrap();
    let sidebar = preset("sidebar.ini");
    let text = engine_client::ini::read(&sidebar, 256 * 1024).unwrap();
    engine_client::sidebar::SidebarConfig::compile(
        &sidebar.to_string_lossy(),
        &text,
        first.host.rules(),
        first.host.symbols(),
    )
    .unwrap();
    configure(&mut first, &ai).unwrap();
    configure(&mut second, &ai).unwrap();
    let houses = [HouseId(0), HouseId(1)];
    assert!(
        first
            .host
            .rules()
            .rules()
            .iter()
            .all(|rule| !matches!(rule.event, EventKind::PeriodicTick(1)))
    );
    let ore = first
        .host
        .symbols()
        .iter()
        .find(|symbol| symbol.kind == RuleKind::TileResource && symbol.name == "OreField")
        .map(|symbol| TileResourceId(symbol.id))
        .unwrap();
    let neighboring_resource = CellCoord { x: 7, y: 10 };
    assert_eq!(
        first.host.sim().tile_resource(neighboring_resource, ore),
        None
    );
    assert_eq!(
        first
            .host
            .map()
            .cell(CellCoord { x: 14, y: 8 })
            .unwrap()
            .height,
        1
    );

    first.host.start_recording().unwrap();
    let mut observed: [Milestones; 2] = Default::default();
    let mut expected = Vec::new();
    let mut strike_damage = None;
    let mut peak_work = 0;
    let mut defeats = [None; 2];
    for _ in 0..DEFAULT_FRAMES {
        let old_money = houses.map(|house| house_counter(&first.host, house, "Money"));
        let old_yard_health = yard_health(&first.host, HouseId(1));
        first.host.step(&[]).unwrap();
        second.host.step(&[]).unwrap();
        let sim = first.host.sim();
        peak_work = peak_work.max(first.host.ai_work().evaluated);
        assert_eq!(
            sim.state_hash(),
            second.host.sim().state_hash(),
            "frame {}",
            sim.frame()
        );
        assert!(
            budget_clear(&first.host),
            "budget at frame {}: AI {:?}, ability {:?}, production {:?}, movement {:?}, events {:?}",
            sim.frame(),
            first.host.ai_work(),
            sim.ability_work(),
            sim.production_work(),
            sim.movement_work(),
            sim.diagnostics(),
        );
        expected.push(sim.state_hash());
        let first_strike_before = observed[0].strike;
        for (index, &house) in houses.iter().enumerate() {
            observed[index].observe(&first.host, house, old_money[index]);
            if sim.house_outcome(house) == Some(HouseOutcome::Defeated) {
                defeats[index].get_or_insert(sim.frame());
            }
        }
        if first_strike_before.is_none() && observed[0].strike.is_some() {
            let remaining = yard_health(&first.host, HouseId(1)).unwrap_or(0);
            strike_damage = old_yard_health.map(|before| before - remaining);
        }
        if winner(&first).is_some() {
            break;
        }
    }
    let sim = first.host.sim();
    println!("milestones={observed:?} strike_damage={strike_damage:?}");
    let winning_house = winner(&first).expect("the match must reach victory");
    let losing_house = houses
        .into_iter()
        .find(|house| *house != winning_house)
        .unwrap();
    assert_eq!(
        sim.house_outcome(losing_house),
        Some(HouseOutcome::Defeated)
    );
    let base = first.host.symbols().tag("BaseCore").unwrap();
    assert!(sim.entities().all(|entity| {
        sim.owner(entity) != Some(losing_house) || !sim.has_tag(ScopeTarget::Entity(entity), base)
    }));
    assert!(observed.iter().all(Milestones::ordered), "{observed:?}");
    assert!(
        strike_damage.is_some_and(|amount| amount >= 150),
        "observed strike damage {strike_damage:?}"
    );
    assert!(
        sim.tile_resource(neighboring_resource, ore)
            .is_some_and(|amount| amount > 0)
    );
    let final_frame = sim.frame();
    let mut replay = first.host.finish_recording().unwrap();
    let mut mark = [[None; 5]; 2];
    let mut first_input = None;
    for index in 0..replay.frame_count() {
        let commands = replay.frame_commands_mut(index).unwrap();
        if !commands.is_empty() {
            first_input.get_or_insert(index);
        }
        for command in commands {
            let (house, kind) = match &*command {
                Command::RequestAbility { house, .. }
                | Command::Patrol { house, .. }
                | Command::Guard { house, .. }
                | Command::SetRallyPoint { house, .. } => (house, None),
                Command::Move { house, .. } => (house, Some(0)),
                Command::AttackMove { house, .. } => (house, Some(1)),
                Command::Attack { house, .. } => (house, Some(2)),
                Command::Gather { house, .. } => (house, Some(4)),
                Command::SelectAbilityTarget {
                    house,
                    target: AbilityTarget::Cell(_),
                    ..
                } => (house, Some(3)),
                Command::SelectAbilityTarget { house, .. } => (house, None),
                other => panic!("non-player command emitted by AI: {other:?}"),
            };
            assert!(houses.contains(house));
            if let Some(kind) = kind {
                mark[house.0 as usize][kind].get_or_insert(index + 2);
            }
        }
    }
    assert!(
        mark.iter()
            .all(|house| (0..2).all(|kind| house[kind].is_some())
                && house[3].is_some()
                && house[4].is_some())
            && mark.iter().any(|house| house[2].is_some()),
        "{mark:?}"
    );
    let replayed = first.host.verify(&replay).unwrap();
    assert_eq!(replayed, expected);
    assert_eq!(replayed.len() as u64 + 1, final_frame);
    let defeat = defeats[losing_house.0 as usize];
    assert_eq!(defeat, Some(final_frame - 1));
    let digest = replayed
        .iter()
        .fold(0x537d_a11c_85e9_0013_u64, |digest, hash| {
            engine_math::mix_u64(digest ^ hash)
        });
    println!(
        "winner={} defeat={} victory={final_frame} commands={mark:?} recorded={} final={:016x} digest={digest:016x} peak_ai_work={peak_work}",
        winning_house.0,
        defeat.unwrap(),
        replayed.len(),
        replayed.last().unwrap()
    );
    assert_eq!(digest, 0xc352_c123_da87_0cae);
    let first_input = first_input.unwrap();
    replay.frame_commands_mut(first_input).unwrap().clear();
    assert!(matches!(
        first.host.verify(&replay),
        Err(ReplayError::Diverged { frame, .. }) if frame == first_input + 1
    ));
}
