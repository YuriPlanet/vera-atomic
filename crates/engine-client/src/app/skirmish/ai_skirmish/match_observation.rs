// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;

use crate::session::SessionHost;
use engine_map::CellCoord;
use engine_schema::{
    AbilityId, CounterId, EventKind, ModifierKind, RuleKind, StatusId, TagId, TemplateId,
};
use engine_sim::{
    EntityId, HouseId, PresentationEvent, RenderAimTarget, RuleTraceEvent, ScopeTarget,
    TraceStatusChange,
};

const BASE_RATE: i64 = 1 << 32;

fn named(host: &SessionHost, kind: RuleKind, name: &str) -> u32 {
    host.symbols()
        .iter()
        .find(|symbol| symbol.kind == kind && symbol.name == name)
        .unwrap_or_else(|| panic!("missing {kind:?} rule {name}"))
        .id
}

#[derive(Clone, Copy)]
struct Cargo {
    entity: EntityId,
    house: HouseId,
    before: [i64; 2],
}

#[derive(Debug, Default)]
pub(super) struct Evidence {
    pub(super) paid: [[Option<u64>; 2]; 2],
    pub(super) flight_and_impact: Option<u64>,
    pub(super) shell_burst: Option<u64>,
    pub(super) elevation_shot: Option<u64>,
    pub(super) veteran: Option<u64>,
    pub(super) elite: Option<u64>,
    pub(super) plant_power_loss: Option<u64>,
    pub(super) low_power: Option<u64>,
    pub(super) faster_factory: Option<u64>,
    pub(super) crate_pickup: Option<u64>,
    pub(super) burning_tree: Option<u64>,
    pub(super) radiation: Option<u64>,
    pub(super) retaliation: Option<u64>,
    pub(super) concealed: Option<u64>,
    pub(super) detected: Option<u64>,
    pub(super) revealed_by_fire: Option<u64>,
    pub(super) treated: Option<u64>,
    pub(super) cleansed: Option<u64>,
}

pub(super) struct MatchObservation {
    pub(super) evidence: Evidence,
    cargo: [CounterId; 2],
    money: CounterId,
    supply: CounterId,
    crates: [CounterId; 3],
    harvester: TemplateId,
    power_plant: TemplateId,
    shell: TemplateId,
    shell_weapon: AbilityId,
    refinery: TagId,
    burning: TagId,
    hidden: TagId,
    decloaking: TagId,
    treat: AbilityId,
    veteran: StatusId,
    elite: StatusId,
    low_power: StatusId,
    radiation: StatusId,
    before_money: [i64; 2],
    before_supply: [i64; 2],
    before_cargo: Vec<Cargo>,
    before_plants: Vec<(EntityId, HouseId, i64)>,
    idle_armed: Vec<EntityId>,
    before_health: BTreeMap<EntityId, i64>,
    launched: BTreeMap<EntityId, u64>,
    previous_shots: BTreeMap<(EntityId, AbilityId), u64>,
}

impl MatchObservation {
    pub(super) fn new(host: &SessionHost) -> Self {
        let counter = |name| host.symbols().counter(name).unwrap();
        let template = |name| host.symbols().template(name).unwrap();
        let tag = |name| host.symbols().tag(name).unwrap();
        let status = |name| StatusId(named(host, RuleKind::Status, name));
        Self {
            evidence: Evidence::default(),
            cargo: [counter("OreLoad"), counter("GemLoad")],
            money: counter("Money"),
            supply: counter("PowerSupply"),
            crates: [
                counter("CratesCollected"),
                counter("CrateSmallWins"),
                counter("CrateLargeWins"),
            ],
            harvester: template("Harvester"),
            power_plant: template("PowerPlant"),
            shell: template("TankShell"),
            shell_weapon: AbilityId(named(host, RuleKind::Ability, "TankFire")),
            refinery: tag("RefineryReady"),
            burning: tag("TreeBurning"),
            hidden: tag("Cloaked"),
            decloaking: tag("Decloaking"),
            treat: host.symbols().ability("Treat").unwrap(),
            veteran: status("VeteranRank"),
            elite: status("EliteRank"),
            low_power: status("LowPowerClock"),
            radiation: status("RadiationExposure"),
            before_money: [0; 2],
            before_supply: [0; 2],
            before_cargo: Vec::new(),
            before_plants: Vec::new(),
            idle_armed: Vec::new(),
            before_health: BTreeMap::new(),
            launched: BTreeMap::new(),
            previous_shots: BTreeMap::new(),
        }
    }

    pub(super) fn before_step(&mut self, host: &SessionHost) {
        let sim = host.sim();
        for i in 0..2 {
            let owner = ScopeTarget::House(HouseId(i as u32));
            self.before_money[i] = sim.counter(owner, self.money).unwrap();
            self.before_supply[i] = sim.counter(owner, self.supply).unwrap();
        }
        self.before_cargo.clear();
        self.before_plants.clear();
        self.idle_armed.clear();
        self.before_health.clear();
        for entity in sim.entities() {
            let house = sim.owner(entity).unwrap();
            if house.0 >= 2 {
                continue;
            }
            let template = sim.template(entity).unwrap();
            if let Some((hp, _)) = sim.health(entity) {
                self.before_health.insert(entity, hp);
            }
            if self.evidence.retaliation.is_none()
                && host.rules().templates()[template.0 as usize]
                    .abilities
                    .iter()
                    .any(|id| host.rules().abilities[id.0 as usize].search_area.is_some())
                && sim
                    .movement_status(entity)
                    .is_some_and(|movement| movement.ready)
            {
                self.idle_armed.push(entity);
            }
            if template == self.harvester {
                let before = self
                    .cargo
                    .map(|counter| sim.counter(ScopeTarget::Entity(entity), counter).unwrap());
                self.before_cargo.push(Cargo {
                    entity,
                    house,
                    before,
                });
            } else if template == self.power_plant
                && sim.is_blueprint_pending(entity) == Some(false)
            {
                self.before_plants
                    .push((entity, house, sim.health(entity).unwrap().0));
            }
        }
    }

    pub(super) fn after_step(&mut self, host: &SessionHost) {
        let sim = host.sim();
        let frame = sim.frame();
        self.observe_combat(host, frame);
        self.observe_income(host, frame);
        for &(entity, house, hp) in &self.before_plants {
            let damaged = sim.health(entity).is_some_and(|(now, _)| now < hp);
            let destroyed = sim.health(entity).is_none()
                && sim.rule_trace().iter().any(|record| {
                    record.context.subject == Some(ScopeTarget::Entity(entity))
                        && matches!(
                            record.event,
                            RuleTraceEvent::Bucket {
                                trigger: Some(EventKind::Death),
                                ..
                            }
                        )
                });
            if (damaged || destroyed)
                && sim.counter(ScopeTarget::House(house), self.supply).unwrap()
                    < self.before_supply[house.0 as usize]
            {
                self.evidence.plant_power_loss.get_or_insert(frame);
            }
        }
        for entity in sim.entities() {
            // This isolated rules fixture expresses ranks as validated statuses.
            for status in sim.active_statuses(entity) {
                if (status == self.veteran || status == self.elite)
                    && sim
                        .modifier_factor(entity, ModifierKind::WeaponDamage)
                        .is_some_and(|factor| factor > BASE_RATE)
                {
                    if status == self.veteran {
                        self.evidence.veteran.get_or_insert(frame);
                    } else {
                        self.evidence.elite.get_or_insert(frame);
                    }
                }
                if status == self.low_power
                    && sim.modifier_factor(entity, ModifierKind::BuildSpeed) == Some(BASE_RATE / 2)
                {
                    self.evidence.low_power.get_or_insert(frame);
                }
                if status == self.radiation && sim.active_tile_effects() > 0 {
                    self.evidence.radiation.get_or_insert(frame);
                }
            }
            if sim
                .modifier_factor(entity, ModifierKind::BuildSpeed)
                .is_some_and(|rate| rate > BASE_RATE)
            {
                self.evidence.faster_factory.get_or_insert(frame);
            }
            if sim.has_tag(ScopeTarget::Entity(entity), self.burning) {
                self.evidence.burning_tree.get_or_insert(frame);
            }
            if sim.has_tag(ScopeTarget::Entity(entity), self.hidden)
                && let Some(house) = sim.owner(entity).filter(|house| house.0 < 2)
            {
                let mut budget = 2_048;
                match sim
                    .visible_to(HouseId(1 - house.0), entity, &mut budget)
                    .unwrap()
                {
                    true => self.evidence.detected.get_or_insert(frame),
                    false => self.evidence.concealed.get_or_insert(frame),
                };
            }
        }
        if self.evidence.retaliation.is_none() {
            for record in sim.rule_trace() {
                if matches!(
                    record.event,
                    RuleTraceEvent::Bucket {
                        trigger: Some(EventKind::PostTakeDamage),
                        ..
                    }
                ) && let (Some(source), Some(ScopeTarget::Entity(target))) =
                    (record.context.source, record.context.subject)
                    && self.idle_armed.contains(&target)
                    && sim
                        .owner(source)
                        .zip(sim.owner(target))
                        .is_some_and(|(first, second)| {
                            sim.houses_are_allied(first, second) == Some(false)
                        })
                    && sim
                        .movement_status(target)
                        .is_some_and(|movement| !movement.ready)
                {
                    let mut follows_attacker = false;
                    sim.visit_render_entities(|view| {
                        if view.entity == target {
                            follows_attacker =
                                view.aim_target() == Some(RenderAimTarget::Entity(source));
                        }
                    });
                    if follows_attacker {
                        self.evidence.retaliation = Some(frame);
                        break;
                    }
                }
            }
        }
        for house in [HouseId(0), HouseId(1)] {
            let subject = ScopeTarget::House(house);
            let [collected, small, large] = self.crates.map(|id| sim.counter(subject, id).unwrap());
            assert_eq!(collected, small + large);
            if collected > 0 {
                self.evidence.crate_pickup.get_or_insert(frame);
            }
        }
    }

    fn observe_combat(&mut self, host: &SessionHost, frame: u64) {
        for event in host.sim().presentation_events() {
            match *event {
                PresentationEvent::ProjectileLaunched {
                    projectile,
                    template,
                    ..
                } if template == self.shell => {
                    self.launched.insert(projectile, frame);
                }
                PresentationEvent::ProjectileArrived {
                    projectile,
                    target: Some(_),
                    ..
                } => {
                    if self
                        .launched
                        .remove(&projectile)
                        .is_some_and(|start| start < frame)
                    {
                        self.evidence.flight_and_impact.get_or_insert(frame);
                    }
                }
                PresentationEvent::WeaponFired {
                    source,
                    ability,
                    target,
                    source_pose,
                    aim,
                    ..
                } => {
                    let weapon = &host.rules().abilities[ability.0 as usize];
                    let previous = self.previous_shots.insert((source, ability), frame);
                    if ability == self.shell_weapon
                        && weapon.burst > 1
                        && previous
                            .is_some_and(|prior| frame - prior == u64::from(weapon.burst_delay))
                    {
                        self.evidence.shell_burst.get_or_insert(frame);
                    }
                    if let Some(area) = weapon
                        .search_area
                        .and_then(|id| host.rules().search_areas.get(id.0 as usize))
                        && let Some(target) = target
                        && source_pose.z > aim.z
                        && host.sim().modifier_factor(source, ModifierKind::Range)
                            == Some(BASE_RATE)
                        && host.sim().template(target).is_some_and(|template| {
                            host.rules().templates()[template.0 as usize]
                                .footprint
                                .len()
                                <= 1
                        })
                    {
                        let dx = i128::from(source_pose.position.x.to_bits())
                            - i128::from(aim.position.x.to_bits());
                        let dy = i128::from(source_pose.position.y.to_bits())
                            - i128::from(aim.position.y.to_bits());
                        let squared = dx * dx + dy * dy;
                        let level = |z: engine_math::SimFixed| {
                            z.to_bits().div_euclid(engine_math::TERRAIN_LEVEL_Q32)
                        };
                        let level_delta = level(source_pose.z) - level(aim.z);
                        if let Some(&(_, factor)) = host
                            .rules()
                            .elevation_model
                            .range_by_delta
                            .iter()
                            .find(|&&(delta, _)| i64::from(delta) == level_delta)
                        {
                            let ordinary = i128::from(area.radius);
                            let elevated = (ordinary * i128::from(factor)) >> 32;
                            if squared > ordinary * ordinary && squared <= elevated * elevated {
                                self.evidence.elevation_shot.get_or_insert(frame);
                            }
                        }
                    }
                    if host
                        .sim()
                        .has_tag(ScopeTarget::Entity(source), self.decloaking)
                    {
                        self.evidence.revealed_by_fire.get_or_insert(frame);
                    }
                    if ability == self.treat
                        && let Some(entity) = target
                    {
                        if self
                            .before_health
                            .get(&entity)
                            .zip(host.sim().health(entity))
                            .is_some_and(|(&old, (hp, _))| hp > old)
                        {
                            self.evidence.treated.get_or_insert(frame);
                        }
                        if host.sim().rule_trace().iter().any(|record| {
                            record.context.subject == Some(ScopeTarget::Entity(entity))
                                && matches!(record.event, RuleTraceEvent::Status { status, change: TraceStatusChange::Removed, .. } if status == self.radiation)
                        }) {
                            self.evidence.cleansed.get_or_insert(frame);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn observe_income(&mut self, host: &SessionHost, frame: u64) {
        let sim = host.sim();
        for &Cargo {
            entity,
            house,
            before,
        } in &self.before_cargo
        {
            let house_index = house.0 as usize;
            let received = sim.counter(ScopeTarget::House(house), self.money).unwrap()
                - self.before_money[house_index];
            if received <= 0 {
                continue;
            }
            let Some(position) = sim.position(entity) else {
                continue;
            };
            let cell = position.cell_floor();
            for (index, (&old, exchange_rate)) in before.iter().zip([25, 50]).enumerate() {
                let left = sim
                    .counter(ScopeTarget::Entity(entity), self.cargo[index])
                    .unwrap();
                if left < old
                    && received >= (old - left) * exchange_rate
                    && self.next_to_refinery(host, house, cell)
                {
                    self.evidence.paid[house_index][index].get_or_insert(frame);
                }
            }
        }
    }

    fn next_to_refinery(&self, host: &SessionHost, house: HouseId, cell: CellCoord) -> bool {
        let sim = host.sim();
        sim.entities().any(|entity| {
            if sim.owner(entity) != Some(house)
                || !sim.has_tag(ScopeTarget::Entity(entity), self.refinery)
            {
                return false;
            }
            let Some(anchor) = sim.position(entity).map(|pose| pose.cell_floor()) else {
                return false;
            };
            let def = &host.rules().templates()[sim.template(entity).unwrap().0 as usize];
            def.footprint.iter().any(|&(dx, dy)| {
                (anchor.x + dx).abs_diff(cell.x) + (anchor.y + dy).abs_diff(cell.y) == 1
            })
        })
    }
}
