// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Per-frame trajectory recorder for A1.

use crate::motion::vector_body::VectorGuidance;
use crate::*;
use engine_map::SurfaceNode;
use engine_schema::{AbilityId, Compilation, RuleKind, Symbols, TemplateId};
use std::collections::BTreeMap;
use std::fmt::Write as _;

// ---------------------------------------------------------------------------
// Formatting helpers
// ---------------------------------------------------------------------------

pub(super) fn isqrt(n: u128) -> u128 {
    if n < 2 {
        return n;
    }
    let mut x = n;
    let mut y = x.div_ceil(2);
    while y < x {
        x = y;
        y = (x + n / x) / 2;
    }
    x
}

pub(super) fn vector_speed_q32(v: [i64; 3]) -> u128 {
    let sum = v
        .iter()
        .map(|value| (*value as i128).unsigned_abs().pow(2))
        .sum();
    isqrt(sum)
}

pub(super) fn wire(id: EntityId) -> (u32, u32) {
    let bits = id.to_wire();
    (bits as u32, (bits >> 32) as u32)
}

pub(super) fn id_text(sim: &Sim, id: EntityId) -> String {
    match sim.registry.get(id) {
        Some(handle) => format!("{}:{}", handle.slot, handle.generation),
        None => {
            let (index, generation) = wire(id);
            format!("w{index}:{generation}")
        }
    }
}

pub(super) fn cell_text(cell: CellCoord) -> String {
    format!("{},{}", cell.x, cell.y)
}

pub(super) fn lease_text(lease: Option<DebugLease>) -> String {
    match lease {
        None => "-".to_string(),
        Some(l) => match l.subcell {
            None => format!("{}@{}/w", cell_text(l.cell), l.surface),
            Some(sub) => format!("{}@{}/s{sub}", cell_text(l.cell), l.surface),
        },
    }
}

pub(super) fn goal_text(goal: Option<SurfaceNode>) -> String {
    match goal {
        None => "-".to_string(),
        Some(g) => format!("{}@{}", cell_text(g.cell), g.surface.0),
    }
}

pub(super) struct Names {
    templates: Vec<String>,
    abilities: Vec<String>,
}

impl Names {
    pub(super) fn new(s: &Symbols) -> Self {
        let max_t = s
            .iter()
            .filter(|i| i.kind == RuleKind::Entity)
            .map(|i| i.id)
            .max();
        let max_a = s
            .iter()
            .filter(|i| i.kind == RuleKind::Ability)
            .map(|i| i.id)
            .max();
        let mut templates = vec![String::new(); max_t.map_or(0, |v| v as usize + 1)];
        let mut abilities = vec![String::new(); max_a.map_or(0, |v| v as usize + 1)];
        for symbol in s.iter() {
            match symbol.kind {
                RuleKind::Entity if !symbol.name.is_empty() => {
                    templates[symbol.id as usize] = symbol.name.clone();
                }
                RuleKind::Ability if !symbol.name.is_empty() => {
                    abilities[symbol.id as usize] = symbol.name.clone();
                }
                _ => {}
            }
        }
        Self {
            templates,
            abilities,
        }
    }

    pub(super) fn template(&self, id: TemplateId) -> String {
        self.templates
            .get(id.0 as usize)
            .filter(|name| !name.is_empty())
            .cloned()
            .unwrap_or_else(|| format!("template#{}", id.0))
    }

    pub(super) fn ability(&self, id: AbilityId) -> String {
        self.abilities
            .get(id.0 as usize)
            .filter(|name| !name.is_empty())
            .cloned()
            .unwrap_or_else(|| format!("ability#{}", id.0))
    }
}

// ---------------------------------------------------------------------------
// Harness
// ---------------------------------------------------------------------------

pub(super) struct Harness {
    pub(super) sim: Sim,
    pub(super) symbols: Symbols,
    names: Names,
    frame: u64,
    pub(super) rows: Vec<String>,
    teleports: BTreeMap<u32, u64>,
    last_positions: BTreeMap<u32, (i64, i64, i64)>,
}

impl Harness {
    pub(super) fn new(compiled: &Compilation, map: Arc<StaticMap>, scene: &InitialScene) -> Self {
        let houses = vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ];
        let mut sim =
            Sim::try_start_on_map(compiled.rules.clone(), houses, map, scene, &[]).unwrap();
        sim.set_presentation_enabled(true);
        Self {
            sim,
            symbols: compiled.symbols.clone(),
            names: Names::new(&compiled.symbols),
            frame: 0,
            rows: Vec::new(),
            teleports: BTreeMap::new(),
            last_positions: BTreeMap::new(),
        }
    }

    pub(super) fn ids(&self, name: &str) -> Vec<EntityId> {
        let template = self
            .symbols
            .template(name)
            .unwrap_or_else(|| panic!("{name}"));
        self.sim
            .entities()
            .filter(|&id| self.sim.template(id) == Some(template))
            .collect()
    }

    pub(super) fn only(&self, name: &str) -> EntityId {
        let ids = self.ids(name);
        assert_eq!(ids.len(), 1, "expected one {name}, found {}", ids.len());
        ids[0]
    }

    pub(super) fn step(&mut self, commands: &[Command]) {
        self.sim.step(commands).unwrap();
        self.frame += 1;
        self.record(commands);
    }

    pub(super) fn idle(&mut self, frames: u64) {
        for _ in 0..frames {
            self.step(&[]);
        }
    }

    pub(super) fn record(&mut self, commands: &[Command]) {
        let mut header = format!(
            "seq=hdr f={} hash={:016x} cmds={} live={}",
            self.frame,
            self.sim.state_hash(),
            commands.len(),
            self.sim.entities.live.iter().filter(|&&live| live).count()
        );
        for (i, command) in commands.iter().enumerate() {
            let _ = write!(header, " cmd{i}={}", command_text(command, &self.names));
        }
        self.rows.push(header);

        let slot_count = self.sim.entities.live.len();
        for slot in 0..slot_count {
            if !self.sim.entities.live[slot] {
                continue;
            }
            let handle = SlotHandle {
                slot: slot as u32,
                generation: self.sim.entities.generations[slot],
            };
            let row = self.entity_row(handle);
            self.rows.push(row);
        }
        let events = self.sim.presentation_events().to_vec();
        for event in &events {
            self.rows.push(event_text(&self.sim, &self.names, event));
        }
    }

    pub(super) fn entity_row(&mut self, handle: SlotHandle) -> String {
        let sim = &self.sim;
        let id = sim.registry.id(handle);
        let template = sim.template_slot(handle).expect("live template");
        let owner = sim
            .owner_slot(handle)
            .map_or("-".to_string(), |h| h.0.to_string());
        let wire_text = id.map_or("-".to_string(), |id| {
            let (index, generation) = wire(id);
            format!("{index}:{generation}")
        });
        let mut line = format!(
            "seq=ent f={} e={}:{} wire={} tpl={} owner={}",
            self.frame,
            handle.slot,
            handle.generation,
            wire_text,
            self.names.template(template),
            owner
        );
        let body = sim.entities.vector_bodies.get(handle.slot);
        let mut moved = "-".to_string();
        match sim.spatial_pose_slot(handle) {
            Some(pose) => {
                let cell = pose.position.cell_floor();
                let now = (
                    pose.position.x.to_bits(),
                    pose.position.y.to_bits(),
                    pose.z.to_bits(),
                );
                if let Some(old) = self.last_positions.insert(handle.slot, now) {
                    let d = [
                        (now.0 - old.0) as i128,
                        (now.1 - old.1) as i128,
                        (now.2 - old.2) as i128,
                    ];
                    let sum: u128 = d.iter().map(|v| v.unsigned_abs().pow(2)).sum();
                    moved = format!("{}", isqrt(sum));
                }
                let _ = write!(
                    line,
                    " pos={},{},{} cell={} layer={:?} surf={} face={}",
                    now.0,
                    now.1,
                    now.2,
                    cell_text(cell),
                    pose.layer,
                    pose.surface_id,
                    sim.facing_slot(handle).unwrap_or(0)
                );
            }
            None => {
                let _ = write!(line, " pos=none");
            }
        }
        let (velocity, speed, guidance_phase) = match body {
            Some(body) => {
                let v = body.motion.velocity;
                let speed = vector_speed_q32([v.x, v.y, v.z]);
                (
                    format!("{},{},{}", v.x, v.y, v.z),
                    format!("{speed}"),
                    Some(format!(
                        "{:?}/{}",
                        body.phase,
                        match body.guidance {
                            VectorGuidance::Inertial => "inertial".to_string(),
                            VectorGuidance::Point(_) => "point".to_string(),
                            VectorGuidance::TrackEntity(_) => "track_entity".to_string(),
                            VectorGuidance::Waypoints(w) => {
                                format!("waypoints({}/{})", w.head, w.len)
                            }
                        }
                    )),
                )
            }
            None => ("-".to_string(), "-".to_string(), None),
        };
        let debug = id.and_then(|id| sim.debug_movement(id));
        let (ground_speed, occupied, reserved, order, path, goal, arc) = match &debug {
            Some(d) => (
                d.ground_speed_fraction
                    .map_or("-".to_string(), |v| v.to_string()),
                lease_text(d.occupied),
                lease_text(d.reserved),
                d.order.unwrap_or("none").to_string(),
                d.path.len().to_string(),
                goal_text(d.goal),
                d.arc.map_or("-".to_string(), |a| format!("{}", a.progress)),
            ),
            None => (
                "-".to_string(),
                "-".to_string(),
                "-".to_string(),
                "none".to_string(),
                "0".to_string(),
                "-".to_string(),
                "-".to_string(),
            ),
        };
        let _ = write!(
            line,
            " vel={} spd={} dspd={} gspd={} occ={} res={} path={} goal={} arc={} order={}",
            velocity, speed, moved, ground_speed, occupied, reserved, path, goal, arc, order
        );

        // Control source: vector guidance, teleport, or route-cycle state.
        let mut control = match (&body, body.map(|b| b.phase), guidance_phase) {
            (Some(body), _, Some(vp)) => {
                let service = if body.service.is_some() {
                    ",service"
                } else {
                    ""
                };
                let homing = if body.motion.homing_active {
                    ",homing"
                } else {
                    ""
                };
                let explicit = if body.explicit { ",explicit" } else { "" };
                let halt = if body.halted { ",halted" } else { "" };
                format!(
                    "vector:{vp},age={}{}{}{}{}",
                    body.age, homing, service, explicit, halt
                )
            }
            _ => format!("ground:{order}"),
        };
        if let Some(id) = id {
            let teleport = sim.teleport_seq(id);
            let previous = self.teleports.get(&handle.slot).copied().unwrap_or(0);
            if let Some(now) = teleport
                && now > previous
            {
                let _ = write!(control, ",teleport#{now}");
                self.teleports.insert(handle.slot, now);
            }
            if let Some((depot, in_range)) = sim.route_delivery(id) {
                let _ = write!(
                    control,
                    ",route_return(depot={},in_range={})",
                    id_text(sim, depot),
                    in_range
                );
            }
            if let Some(ticks) = sim.route_service_ticks(id) {
                let _ = write!(control, ",route_service={ticks}");
            }
        }
        let _ = write!(line, " ctrl={control}");

        if let (Some(id), Some(owner)) = (id, sim.owner_slot(handle)) {
            let mut remaining = usize::MAX;
            if let Ok(operations) = sim.observe_entity_operations(owner, id, &mut remaining) {
                let mut abilities = String::new();
                for ability in &operations.abilities {
                    if !abilities.is_empty() {
                        abilities.push(';');
                    }
                    let progress = ability.progress.map_or("-".to_string(), |p| {
                        format!("{}+{:08x}/{}", p.whole, p.fraction_q32, p.total)
                    });
                    let cooldown = ability
                        .cooldown_until
                        .map_or("-".to_string(), |v| v.to_string());
                    let _ = write!(
                        abilities,
                        "{}:{:?}:{}:cd={}",
                        self.names.ability(ability.ability),
                        ability.phase,
                        progress,
                        cooldown
                    );
                }
                let mut queues = String::new();
                for queue in &operations.queues {
                    for order in &queue.orders {
                        if !queues.is_empty() {
                            queues.push(';');
                        }
                        let progress = order.progress.map_or("-".to_string(), |p| {
                            format!("{}+{:08x}/{}", p.whole, p.fraction_q32, p.total)
                        });
                        let _ = write!(
                            queues,
                            "{}:{:?}:{}:held={}:wait={}",
                            self.names.ability(order.ability),
                            order.phase,
                            progress,
                            order.held,
                            order.waiting_for_funds
                        );
                    }
                }
                let _ = write!(line, " abi=[{abilities}] prod=[{queues}]");
            }
            let mut casts = String::new();
            for cast in sim.cast_sessions(id) {
                if !casts.is_empty() {
                    casts.push(';');
                }
                let _ = write!(
                    casts,
                    "{}:{:?}:{}/{}:stage={}",
                    self.names.ability(cast.ability),
                    cast.phase,
                    cast.charged_frames,
                    cast.charge_frames,
                    cast.stage
                );
            }
            let _ = write!(line, " casts=[{casts}]");
        }
        if let Some(body) = body
            && let Some(launcher) = body.launcher
        {
            let source = launcher.source.map_or_else(
                || format!("house:{}", launcher.caster_house.0),
                |source| {
                    sim.registry.id(source).map_or_else(
                        || format!("{}:{}", source.slot, source.generation),
                        |id| id_text(sim, id),
                    )
                },
            );
            let _ = write!(line, " lsrc={source}");
        }
        line
    }
}

pub(super) fn command_text(command: &Command, names: &Names) -> String {
    match command {
        Command::Spawn {
            template,
            house,
            position,
        } => format!(
            "Spawn({},h{},cell={})",
            names.template(*template),
            house.0,
            cell_text(position.cell_floor())
        ),
        Command::Move {
            house,
            entities,
            target,
            append,
        } => format!(
            "Move(h{},n={},to={},append={append})",
            house.0,
            entities.len(),
            cell_text(*target)
        ),
        Command::ForceAttack {
            house,
            entities,
            target,
        } => format!(
            "ForceAttack(h{},n={},target={:?})",
            house.0,
            entities.len(),
            target
        ),
        Command::AddCounter {
            target,
            counter,
            delta,
        } => format!("AddCounter({target:?},{},{delta})", counter.0),
        Command::RequestAbility {
            house,
            caster,
            ability,
        } => format!(
            "RequestAbility(h{},caster={caster:?},{})",
            house.0,
            names.ability(*ability)
        ),
        Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house,
            caster,
            cast,
            target,
        } => format!(
            "SelectAbilityTarget(h{},caster={caster:?},cast={},target={target:?})",
            house.0, cast.0
        ),
        other => format!("{other:?}"),
    }
}

pub(super) fn event_text(sim: &Sim, names: &Names, event: &PresentationEvent) -> String {
    let frame = sim.frame;
    match event {
        PresentationEvent::Charge {
            source,
            ability,
            phase,
            ..
        } => format!(
            "seq=ev f={frame} ev=Charge src={} ability={} phase={phase:?}",
            id_text(sim, *source),
            names.ability(*ability)
        ),
        PresentationEvent::Distributed {
            source,
            ability,
            origin,
            target,
            aim,
            ..
        } => format!(
            "seq=ev f={frame} ev=Distributed src={} ability={} origin={} target={} at={:?}",
            id_text(sim, *source),
            names.ability(*ability),
            origin.map_or("-".into(), |id| id_text(sim, id)),
            target.map_or("-".into(), |id| id_text(sim, id)),
            aim.position.cell_floor()
        ),
        PresentationEvent::Assisted {
            source,
            ability,
            receiver,
            ..
        } => format!(
            "seq=ev f={frame} ev=Assisted src={} ability={} receiver={}",
            id_text(sim, *source),
            names.ability(*ability),
            id_text(sim, *receiver)
        ),
        PresentationEvent::WeaponFired {
            source,
            ability,
            target,
            facing,
            ..
        } => format!(
            "seq=ev f={frame} ev=WeaponFired src={} ability={} target={} facing={facing}",
            id_text(sim, *source),
            names.ability(*ability),
            target.map_or("-".to_string(), |id| id_text(sim, id))
        ),
        PresentationEvent::ProjectileLaunched {
            projectile,
            template,
            source,
            target,
            pose,
            aim,
            aim_z,
            ..
        } => format!(
            "seq=ev f={frame} ev=ProjectileLaunched proj={} tpl={} src={} target={} cell={} aim={},{} z={}",
            id_text(sim, *projectile),
            names.template(*template),
            id_text(sim, *source),
            target.map_or("-".to_string(), |id| id_text(sim, id)),
            cell_text(pose.position.cell_floor()),
            aim.x.to_bits(),
            aim.y.to_bits(),
            aim_z.to_bits()
        ),
        PresentationEvent::ProjectileArrived {
            projectile,
            template,
            pose,
            target,
            ..
        } => format!(
            "seq=ev f={frame} ev=ProjectileArrived proj={} tpl={} target={} cell={} z={}",
            id_text(sim, *projectile),
            names.template(*template),
            target.map_or("-".to_string(), |id| id_text(sim, id)),
            cell_text(pose.position.cell_floor()),
            pose.z.to_bits()
        ),
        PresentationEvent::EntityDestroyed {
            entity,
            template,
            ability,
            ..
        } => format!(
            "seq=ev f={frame} ev=EntityDestroyed entity={} tpl={} ability={}",
            id_text(sim, *entity),
            names.template(*template),
            ability.map_or("-".to_string(), |a| names.ability(a))
        ),
        PresentationEvent::DamageApplied {
            entity,
            template,
            previous,
            current,
            maximum,
            environmental,
            ..
        } => format!(
            "seq=ev f={frame} ev=DamageApplied entity={} tpl={} prev={previous} cur={current} max={maximum} env={environmental}",
            id_text(sim, *entity),
            names.template(*template)
        ),
        PresentationEvent::Emitted {
            entity, template, ..
        } => format!(
            "seq=ev f={frame} ev=Emitted entity={} tpl={}",
            id_text(sim, *entity),
            names.template(*template)
        ),
        PresentationEvent::UnitProduced {
            entity,
            template,
            factory,
            ..
        } => format!(
            "seq=ev f={frame} ev=UnitProduced entity={} tpl={} factory={}",
            id_text(sim, *entity),
            names.template(*template),
            id_text(sim, *factory)
        ),
        PresentationEvent::BlueprintPlaced {
            entity,
            template,
            factory,
            ..
        } => format!(
            "seq=ev f={frame} ev=BlueprintPlaced entity={} tpl={} factory={}",
            id_text(sim, *entity),
            names.template(*template),
            factory.map_or("-".to_string(), |id| id_text(sim, id))
        ),
        PresentationEvent::EntityTransformed {
            old_entity,
            old_template,
            new_entity,
            new_template,
            ..
        } => format!(
            "seq=ev f={frame} ev=EntityTransformed old={} old_tpl={} new={} new_tpl={}",
            id_text(sim, *old_entity),
            names.template(*old_template),
            id_text(sim, *new_entity),
            names.template(*new_template)
        ),
    }
}
