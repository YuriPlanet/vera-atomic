// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Slot-owned projectile flight in Q32.32 cells.
use super::events::{Bucket, Event};
use super::hash::Fnv;
use super::projectile_math as math;
use super::*;
use engine_schema::{LocomotorDef, LocomotorMode, Trajectory};

pub(super) fn valid_locomotor(locomotor: &LocomotorDef) -> bool {
    let Some(profile) = &locomotor.projectile else {
        return false;
    };
    let one = 1_i64 << 32;
    let common = locomotor.mode == Some(LocomotorMode::Ballistic)
        && locomotor
            .speed
            .is_none_or(|speed| (1..=one).contains(&speed))
        && (0..=(64_i64 << 32)).contains(&profile.scatter)
        && (1..=65535).contains(&profile.lifetime);
    common
        && match profile.trajectory {
            Trajectory::Linear => {
                profile.height == 0 && profile.flight_time == 0 && profile.turn_rate == 0
            }
            Trajectory::Arc => {
                (1..=(1024_i64 << 32)).contains(&profile.height)
                    && (1..=profile.lifetime).contains(&profile.flight_time)
                    && profile.turn_rate == 0
                    && locomotor.speed.is_none()
            }
            Trajectory::Guided => {
                profile.height == 0
                    && profile.flight_time == 0
                    && (1..=one).contains(&profile.turn_rate)
            }
            Trajectory::Vertical | Trajectory::Raise => {
                (1..=(1024_i64 << 32)).contains(&profile.height)
                    && profile.flight_time == 0
                    && profile.turn_rate == 0
            }
        }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Flight {
    source: SlotHandle,
    target: SlotHandle,
    origin: Position,
    aim: Position,
    scatter_x: i64,
    scatter_y: i64,
    origin_z: SimFixed,
    aim_z: SimFixed,
    heading: (i64, i64),
    age: u32,
    phase: u8,
    speed: i64,
    firepower: i64,
    spawned: bool,
}

pub(super) struct FlightUpdate {
    entity: SlotHandle,
    flight: Flight,
    next: SpatialPose,
    spawn: bool,
    arrived: bool,
    expired: bool,
}

impl Flight {
    pub(super) fn hash(&self, hash: &mut Fnv) {
        for handle in [self.source, self.target] {
            hash.u32(handle.slot);
            hash.u32(handle.generation);
        }
        hash.i64(self.aim.x.to_bits());
        hash.i64(self.aim.y.to_bits());
        hash.i64(self.origin.x.to_bits());
        hash.i64(self.origin.y.to_bits());
        hash.i64(self.scatter_x);
        hash.i64(self.scatter_y);
        hash.i64(self.origin_z.to_bits());
        hash.i64(self.aim_z.to_bits());
        hash.i64(self.heading.0);
        hash.i64(self.heading.1);
        hash.u32(self.age);
        hash.u8(self.phase);
        hash.i64(self.speed);
        hash.i64(self.firepower);
        hash.u8(u8::from(self.spawned));
    }
}

impl Sim {
    /// Launch from two live handles. The projectile does not occupy a ground cell.
    /// Non-guided projectiles aim at the target's launch position. Impact binds
    /// Target only if the same generation is still in the destination cell.
    pub(super) fn launch_projectile(
        &mut self,
        source: SlotHandle,
        target: SlotHandle,
        template: TemplateId,
        firepower: i64,
    ) -> Result<SlotHandle, StepError> {
        let source_pose = self
            .spatial_pose_slot(source)
            .ok_or(StepError::InvalidProjectileSource)?;
        let target_pose = self
            .spatial_pose_slot(target)
            .ok_or(StepError::InvalidProjectileTarget)?;
        let position = source_pose.position;
        let target_position = target_pose.position;
        let def = self
            .rules
            .templates()
            .get(template.0 as usize)
            .ok_or(StepError::InvalidProjectileTemplate(template))?;
        let locomotor = def
            .locomotor
            .and_then(|id| self.rules.locomotors.get(id.0 as usize))
            .filter(|l| valid_locomotor(l))
            .ok_or(StepError::InvalidProjectileTemplate(template))?;
        let speed = locomotor.speed.unwrap_or(1_i64 << 32);
        let profile = locomotor
            .projectile
            .as_ref()
            .ok_or(StepError::InvalidProjectileTemplate(template))?
            .clone();
        if !(1..=(1_i64 << 32)).contains(&speed) || !self.registry.can_allocate() {
            return Err(if speed <= 0 || speed > (1_i64 << 32) {
                StepError::InvalidProjectileTemplate(template)
            } else {
                StepError::EntityCapacity
            });
        }
        let owner = self.owner_slot(source).expect("live source");
        let entity = self.entities.allocate(
            template,
            owner,
            SpatialPose {
                position,
                z: source_pose.z,
                layer: Layer::Air,
                surface_id: 0,
            },
        )?;
        self.registry.insert(entity).expect("capacity checked");
        self.weapons.spawn(
            entity,
            self.rules.templates()[template.0 as usize]
                .weapon_slots
                .len(),
        );
        let seed =
            math::mix(self.frame ^ (u64::from(source.slot) << 32) ^ u64::from(source.generation))
                ^ math::mix((u64::from(entity.slot) << 32) ^ u64::from(entity.generation));
        let scatter_x = math::scatter(seed, profile.scatter);
        let scatter_y = math::scatter(seed ^ 0xd1b54a32d192ed03, profile.scatter);
        let aim = Position {
            x: SimFixed::from_bits(math::offset(target_position.x.to_bits(), scatter_x)),
            y: SimFixed::from_bits(math::offset(target_position.y.to_bits(), scatter_y)),
        };
        if let Some(max_hp) = self.rules.templates()[template.0 as usize].max_hp {
            self.entities.health.insert(entity.slot, max_hp);
        }
        self.register_spatial_pose(entity);
        let aim_z = self.projectile_aim_z(target_pose, aim);
        let tags = self.rules.templates()[template.0 as usize].tags.clone();
        for tag in tags {
            self.set_entity_tag(entity.slot, tag, true);
        }
        self.event_rules
            .arm_entity(&mut self.timers, entity, template, self.frame);
        self.entities.projectiles.insert(
            entity.slot,
            Flight {
                source,
                target,
                origin: position,
                aim,
                scatter_x,
                scatter_y,
                origin_z: source_pose.z,
                aim_z,
                heading: math::direction(position, aim),
                age: 0,
                phase: 0,
                speed,
                firepower,
                spawned: false,
            },
        );
        Ok(entity)
    }

    pub(super) fn impact_firepower(&self, entity: SlotHandle) -> Option<i64> {
        self.is_alive_slot(entity)
            .then(|| self.entities.projectiles.get(entity.slot))
            .flatten()
            .map(|flight| flight.firepower)
    }

    /// Altitude above the ground plane for a projectile in flight, in Q32.32 cells.
    pub fn projectile_altitude(&self, id: EntityId) -> Option<SimFixed> {
        let entity = self.registry.get(id)?;
        self.entities.projectiles.get(entity.slot)?;
        let pose = self.spatial_pose_slot(entity)?;
        let ground = self
            .terrain_z(pose.position)
            .unwrap_or(SimFixed::from_bits(0));
        Some(SimFixed::from_bits(
            pose.z.to_bits().saturating_sub(ground.to_bits()),
        ))
    }

    fn projectile_aim_z(&self, target: SpatialPose, aim: Position) -> SimFixed {
        if target.position.cell_floor() == aim.cell_floor() {
            target.z
        } else {
            self.terrain_z(aim).unwrap_or(target.z)
        }
    }

    /// Advances flights present before auto weapons run. New shots start next frame.
    pub(super) fn advance_projectiles(&mut self, frame_derived: &mut usize, fused: &mut bool) {
        let mut updates = std::mem::take(&mut self.projectile_updates);
        updates.clear();
        for &slot in &self.entities.projectiles.slots {
            let Some(mut flight) = self.entities.projectiles.get(slot).copied() else {
                continue;
            };
            let entity = SlotHandle {
                slot,
                generation: self.entities.generations[slot as usize],
            };
            let spawn = !flight.spawned;
            flight.spawned = true;
            let current = self
                .spatial_pose_slot(entity)
                .expect("live projectile pose");
            let template = self.entities.templates[slot as usize];
            let def = &self.rules.templates()[template.0 as usize];
            let profile = self.rules.locomotors
                [def.locomotor.expect("projectile locomotor").0 as usize]
                .projectile
                .as_ref()
                .expect("projectile profile");
            flight.age += 1;
            if profile.trajectory == Trajectory::Guided
                && let Some(target) = self.spatial_pose_slot(flight.target)
            {
                flight.aim = Position {
                    x: SimFixed::from_bits(math::offset(
                        target.position.x.to_bits(),
                        flight.scatter_x,
                    )),
                    y: SimFixed::from_bits(math::offset(
                        target.position.y.to_bits(),
                        flight.scatter_y,
                    )),
                };
                flight.aim_z = self.projectile_aim_z(target, flight.aim);
            }
            let (position, z, arrived) = match profile.trajectory {
                Trajectory::Linear | Trajectory::Guided => {
                    let (position, arrived) = if profile.trajectory == Trajectory::Linear {
                        math::linear(current.position, flight.aim, flight.speed)
                    } else {
                        let (position, heading, arrived) = math::guided(
                            current.position,
                            flight.aim,
                            flight.speed,
                            profile.turn_rate,
                            flight.heading,
                        );
                        flight.heading = heading;
                        (position, arrived)
                    };
                    let z = math::advance_z(
                        current.position,
                        position,
                        flight.aim,
                        current.z,
                        flight.aim_z,
                        arrived,
                    );
                    (position, z, arrived)
                }
                Trajectory::Arc => {
                    let (position, z) = math::arc(
                        flight.origin,
                        flight.aim,
                        flight.origin_z,
                        flight.aim_z,
                        profile.height,
                        flight.age,
                        profile.flight_time,
                    );
                    (position, z, flight.age >= profile.flight_time)
                }
                Trajectory::Vertical | Trajectory::Raise => {
                    let cruise = flight
                        .origin_z
                        .to_bits()
                        .max(flight.aim_z.to_bits())
                        .saturating_add(profile.height);
                    let current_z = current.z.to_bits();
                    if profile.trajectory == Trajectory::Raise && flight.phase == 0 {
                        let z = current_z.saturating_add(flight.speed).min(cruise);
                        if z == cruise {
                            flight.phase = 1;
                        }
                        (current.position, SimFixed::from_bits(z), false)
                    } else if flight.phase < 2 {
                        let z = current_z.saturating_add(flight.speed).min(cruise);
                        let (position, horizontal_arrived) =
                            math::linear(current.position, flight.aim, flight.speed);
                        if horizontal_arrived && z == cruise {
                            flight.phase = 2;
                        }
                        (position, SimFixed::from_bits(z), false)
                    } else {
                        let z = current_z
                            .saturating_sub(flight.speed)
                            .max(flight.aim_z.to_bits());
                        (
                            current.position,
                            SimFixed::from_bits(z),
                            z == flight.aim_z.to_bits(),
                        )
                    }
                }
            };
            let next = SpatialPose {
                position,
                z,
                ..current
            };
            updates.push(FlightUpdate {
                entity,
                flight,
                next,
                spawn,
                arrived,
                expired: !arrived && flight.age >= profile.lifetime,
            });
        }
        // Every trajectory above reads one world snapshot. Publish all movement
        // before any spawn or arrival event can change another projectile.
        for update in &updates {
            self.commit_spatial_pose(update.entity, update.next);
            self.entities
                .projectiles
                .insert(update.entity.slot, update.flight);
        }
        // Only roots and terminal flights need canonical ordering; ordinary
        // motion is independent and already committed from the snapshot.
        updates.retain(|update| update.spawn || update.arrived || update.expired);
        updates.sort_unstable_by_key(|update| update.entity.slot);
        for update in updates.drain(..) {
            let FlightUpdate {
                entity,
                flight,
                spawn,
                arrived,
                expired,
                ..
            } = update;
            if !self.is_alive_slot(entity) {
                continue;
            }
            if spawn && !*fused {
                self.drain(
                    Event {
                        bucket: Some(Bucket::Spawn),
                        subject: SlotTarget::Entity(entity),
                        source: Some(flight.source),
                        target: Some(flight.target),
                        depth: 0,
                        sequence_parent: None,
                    },
                    &[],
                    frame_derived,
                    fused,
                );
            }
            if !self.is_alive_slot(entity) {
                continue;
            }
            if arrived && !*fused {
                let target = self
                    .position_slot(flight.target)
                    .is_some_and(|position| position.cell_floor() == flight.aim.cell_floor())
                    .then_some(flight.target);
                self.drain(
                    Event {
                        bucket: Some(Bucket::ReachTarget),
                        subject: SlotTarget::Entity(entity),
                        source: Some(flight.source),
                        target,
                        depth: 0,
                        sequence_parent: None,
                    },
                    &[],
                    frame_derived,
                    fused,
                );
            }
            if (arrived || expired) && self.is_alive_slot(entity) {
                self.despawn_entity(entity);
            }
        }
        self.projectile_updates = updates;
    }
}

#[cfg(test)]
mod pose_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use engine_schema::compile_ini;

    const INI: &str = "[Locomotor:Shell]\nMode=Ballistic\nSpeed=0.5\n\
[Entity:Attacker]\nComponents=Transform\n\
[Entity:Target]\nComponents=Transform,Vitality\nVitality.MaxHP=100\n\
[Entity:Shot]\nComponents=Transform,Locomotor_Ballistic,Collider,EcaHost\nLocomotor=Shell\nEvents=Impact\n\
[Event:Impact]\nEvent=OnReachTarget\nCondition=Cond_Always\nEffect=Eff_DealDamage(Target,40),Eff_DestroySelf\n";

    fn setup() -> (Sim, SlotHandle, SlotHandle, TemplateId) {
        setup_with("Speed=0.5")
    }

    fn setup_with(profile: &str) -> (Sim, SlotHandle, SlotHandle, TemplateId) {
        let ini = INI.replace("Speed=0.5", profile);
        setup_ini(&ini)
    }

    fn setup_ini(ini: &str) -> (Sim, SlotHandle, SlotHandle, TemplateId) {
        let compiled = compile_ini("projectile.ini", ini).unwrap();
        let attacker = compiled.symbols.template("Attacker").unwrap();
        let target = compiled.symbols.template("Target").unwrap();
        let shot = compiled.symbols.template("Shot").unwrap();
        let mut sim = Sim::new(compiled.rules, 2);
        sim.step(&[
            Command::Spawn {
                template: attacker,
                house: HouseId(0),
                position: pos(0),
            },
            Command::Spawn {
                template: target,
                house: HouseId(1),
                position: pos(2),
            },
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let source = sim.registry.get(ids[0]).unwrap();
        let target = sim.registry.get(ids[1]).unwrap();
        (sim, source, target, shot)
    }

    fn pos(x: i32) -> Position {
        Position {
            x: SimFixed::from_int(x),
            y: SimFixed::from_int(0),
        }
    }

    fn set_position(sim: &mut Sim, entity: SlotHandle, position: Position) {
        let pose = sim.spatial_pose_slot(entity).unwrap();
        sim.commit_spatial_pose(entity, SpatialPose { position, ..pose });
    }

    #[test]
    fn flight_reaches_fixed_aim_and_commits_damage_and_destruction() {
        let (mut sim, source, target, shot) = setup();
        let projectile = sim
            .launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        let target_id = sim.registry.id(target).unwrap();
        let first_hash = sim.state_hash();
        sim.step(&[]).unwrap();
        assert_eq!(
            sim.position_slot(projectile).unwrap().x.to_bits(),
            1_i64 << 31
        );
        assert_ne!(sim.state_hash(), first_hash);
        for _ in 0..2 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.health(target_id), Some((100, 100)));
        sim.step(&[]).unwrap();
        assert_eq!(sim.health(target_id), Some((60, 100)));
        assert!(!sim.is_alive_slot(projectile));
        assert!(sim.entities.projectiles.get(projectile.slot).is_none());
    }

    #[test]
    fn arrival_always_retires_even_without_destroy_or_when_condition_fails() {
        let no_destroy = INI.replace(",Eff_DestroySelf", "");
        let failed = format!(
            "[Tag:Never]\n{}",
            INI.replace("Cond_Always", "Cond_HasTag(Self,Never,true)")
        );
        for (ini, hp) in [(no_destroy, 60), (failed, 100)] {
            let (mut sim, source, target, shot) = setup_ini(&ini);
            let projectile = sim
                .launch_projectile(source, target, shot, 1_i64 << 32)
                .unwrap();
            for _ in 0..4 {
                sim.step(&[]).unwrap();
            }
            assert!(!sim.is_alive_slot(projectile));
            assert_eq!(sim.entities.health.get(target.slot), Some(&hp));
            let reused = sim
                .launch_projectile(source, target, shot, 1_i64 << 32)
                .unwrap();
            assert_eq!(reused.slot, projectile.slot);
            assert_ne!(reused.generation, projectile.generation);
        }
    }

    #[test]
    fn physical_flight_advances_and_retires_even_after_event_fuse() {
        let (mut sim, source, target, shot) = setup_with("Speed=1");
        let projectile = sim
            .launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        let mut derived = 0;
        let mut fused = true;
        sim.advance_projectiles(&mut derived, &mut fused);
        assert_eq!(sim.position_slot(projectile), Some(pos(1)));
        sim.advance_projectiles(&mut derived, &mut fused);
        assert!(!sim.is_alive_slot(projectile));
        assert_eq!(sim.entities.health.get(target.slot), Some(&100));
    }

    #[test]
    fn real_frame_fuse_still_retires_arriving_projectile() {
        let ini = format!(
            "{INI}[Counter:C]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n[Entity:Overflow]\nEvents=Increment\n[Event:Increment]\nEvent=OnSpawn\nEffect=Eff_AddCounter(Self,C,1)\n"
        );
        let (mut sim, source, target, shot) = setup_ini(&ini.replace("Speed=0.5", "Speed=1"));
        set_position(&mut sim, target, pos(1));
        let projectile = sim
            .launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        let compiled = compile_ini("overflow.ini", &ini).unwrap();
        let overflow = compiled.symbols.template("Overflow").unwrap();
        let command = Command::Spawn {
            template: overflow,
            house: HouseId(0),
            position: pos(0),
        };
        sim.step(&vec![command; MAX_FRAME_DERIVED_EVENTS + 1])
            .unwrap();
        assert!(
            sim.diagnostics()
                .iter()
                .any(|d| d.kind == DiagnosticKind::FrameEventLimit)
        );
        assert!(!sim.is_alive_slot(projectile));
        assert_eq!(sim.entities.health.get(target.slot), Some(&100));
    }

    #[test]
    fn guided_projectiles_read_the_same_pre_movement_positions() {
        let (mut sim, left, right, shot) = setup_with("Trajectory=Guided\nSpeed=0.5\nTurnRate=1");
        let a = sim
            .launch_projectile(left, right, shot, 1_i64 << 32)
            .unwrap();
        let b = sim
            .launch_projectile(right, left, shot, 1_i64 << 32)
            .unwrap();
        sim.entities.projectiles.get_mut(a.slot).unwrap().target = b;
        sim.entities.projectiles.get_mut(b.slot).unwrap().target = a;
        sim.step(&[]).unwrap();
        assert_eq!(sim.entities.projectiles.get(a.slot).unwrap().aim, pos(2));
        assert_eq!(sim.entities.projectiles.get(b.slot).unwrap().aim, pos(0));
    }

    #[test]
    fn sparse_iteration_order_keeps_hash_and_events_stable_and_reuses_buffer() {
        let (mut a, source_a, target_a, shot_a) = setup();
        let (mut b, source_b, target_b, shot_b) = setup();
        let first_a = a
            .launch_projectile(source_a, target_a, shot_a, 1_i64 << 32)
            .unwrap();
        a.launch_projectile(source_a, target_a, shot_a, 1_i64 << 32)
            .unwrap();
        let first_b = b
            .launch_projectile(source_b, target_b, shot_b, 1_i64 << 32)
            .unwrap();
        b.launch_projectile(source_b, target_b, shot_b, 1_i64 << 32)
            .unwrap();
        assert_eq!(first_a.slot, first_b.slot);
        let flight = b.entities.projectiles.remove(first_b.slot).unwrap();
        b.entities.projectiles.insert(first_b.slot, flight);
        assert_ne!(a.entities.projectiles.slots, b.entities.projectiles.slots);
        assert_eq!(a.state_hash(), b.state_hash());
        a.step(&[]).unwrap();
        b.step(&[]).unwrap();
        assert_eq!(a.state_hash(), b.state_hash());
        let buffer = a.projectile_updates.as_ptr();
        assert!(a.projectile_updates.capacity() >= 2);
        a.step(&[]).unwrap();
        b.step(&[]).unwrap();
        assert_eq!(a.projectile_updates.as_ptr(), buffer);
        assert_eq!(a.state_hash(), b.state_hash());
        for _ in 0..2 {
            a.step(&[]).unwrap();
            b.step(&[]).unwrap();
            assert_eq!(a.state_hash(), b.state_hash());
        }
    }

    #[test]
    fn destroy_commits_after_modifiers_and_reused_source_has_no_links() {
        let ini = INI.replace(
            "Eff_DealDamage(Target,40),Eff_DestroySelf",
            "Eff_DestroySelf,Eff_SetModifier(Target,Self,WeaponDamage,2)",
        );
        let compiled = compile_ini("destroy.ini", &ini).unwrap();
        let attacker = compiled.symbols.template("Attacker").unwrap();
        let target_template = compiled.symbols.template("Target").unwrap();
        let shot = compiled.symbols.template("Shot").unwrap();
        let mut sim = Sim::new(compiled.rules, 2);
        sim.step(&[
            Command::Spawn {
                template: attacker,
                house: HouseId(0),
                position: pos(0),
            },
            Command::Spawn {
                template: attacker,
                house: HouseId(0),
                position: pos(1),
            },
            Command::Spawn {
                template: target_template,
                house: HouseId(1),
                position: pos(2),
            },
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let source = sim.registry.get(ids[0]).unwrap();
        let target = sim.registry.get(ids[2]).unwrap();
        sim.step(&[Command::Despawn { entity: ids[1] }]).unwrap();
        let projectile = sim
            .launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        assert!(projectile.slot < target.slot);
        for _ in 0..4 {
            sim.step(&[]).unwrap();
        }
        assert!(!sim.is_alive_slot(projectile));
        assert_eq!(
            sim.entities
                .modifiers
                .factor(target, engine_schema::ModifierKind::WeaponDamage),
            1_i64 << 32
        );
        let reused = sim
            .launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        assert_eq!(reused.slot, projectile.slot);
        sim.step(&[]).unwrap();
        assert_eq!(
            sim.entities
                .modifiers
                .factor(target, engine_schema::ModifierKind::WeaponDamage),
            1_i64 << 32
        );
        sim.despawn_entity(reused);
    }

    #[test]
    fn target_reuse_does_not_redirect_a_projectile() {
        let (mut sim, source, target, shot) = setup();
        let projectile = sim
            .launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        let target_id = sim.registry.id(target).unwrap();
        let template = sim.template_slot(target).unwrap();
        sim.step(&[
            Command::Despawn { entity: target_id },
            Command::Spawn {
                template,
                house: HouseId(1),
                position: pos(2),
            },
        ])
        .unwrap();
        let replacement = sim
            .entities()
            .find(|&id| sim.template(id) == Some(template))
            .unwrap();
        for _ in 0..3 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.health(replacement), Some((100, 100)));
        assert!(!sim.is_alive_slot(projectile));
    }

    #[test]
    fn deterministic_state_and_moving_target_miss() {
        let (mut a, source, target, shot) = setup();
        let (mut b, source_b, target_b, shot_b) = setup();
        a.launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        b.launch_projectile(source_b, target_b, shot_b, 1_i64 << 32)
            .unwrap();
        assert_eq!(a.state_hash(), b.state_hash());
        set_position(&mut a, target, pos(3));
        set_position(&mut b, target_b, pos(3));
        for _ in 0..4 {
            a.step(&[]).unwrap();
            b.step(&[]).unwrap();
            assert_eq!(a.state_hash(), b.state_hash());
        }
        assert_eq!(a.entities.health.get(target.slot), Some(&100));
    }

    #[test]
    fn in_flight_aim_participates_in_hash() {
        let (mut sim, source, target, shot) = setup();
        let projectile = sim
            .launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        let before = sim.state_hash();
        sim.entities
            .projectiles
            .get_mut(projectile.slot)
            .unwrap()
            .aim = pos(3);
        assert_ne!(sim.state_hash(), before);
    }

    #[test]
    fn launch_firepower_participates_in_hash_before_impact() {
        let (mut a, source_a, target_a, shot_a) = setup();
        let (mut b, source_b, target_b, shot_b) = setup();
        a.launch_projectile(source_a, target_a, shot_a, 1_i64 << 32)
            .unwrap();
        b.launch_projectile(source_b, target_b, shot_b, 2_i64 << 32)
            .unwrap();
        assert_ne!(a.state_hash(), b.state_hash());
    }

    #[test]
    fn projectile_does_not_claim_or_release_ground_occupancy() {
        use engine_map::TerrainCell;
        let compiled = compile_ini("projectile.ini", INI).unwrap();
        let attacker = compiled.symbols.template("Attacker").unwrap();
        let target = compiled.symbols.template("Target").unwrap();
        let shot = compiled.symbols.template("Shot").unwrap();
        let map = Arc::new(
            StaticMap::from_cells(
                (0..3)
                    .map(|x| {
                        (
                            CellCoord { x, y: 0 },
                            TerrainCell {
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                    .collect(),
            )
            .unwrap(),
        );
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![
                HouseSetup {
                    side: 0,
                    alliance: 0
                };
                2
            ],
            map,
        )
        .unwrap();
        let center = |x| Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1_i64 << 31)),
            y: SimFixed::from_bits(1_i64 << 31),
        };
        sim.step(&[
            Command::Spawn {
                template: attacker,
                house: HouseId(0),
                position: center(0),
            },
            Command::Spawn {
                template: target,
                house: HouseId(1),
                position: center(2),
            },
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let source = sim.registry.get(ids[0]).unwrap();
        let target = sim.registry.get(ids[1]).unwrap();
        sim.launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        for _ in 0..4 {
            sim.step(&[]).unwrap();
        }
        assert!(!sim.movement.can_spawn(sim.map.as_deref(), center(0)));
        assert!(!sim.movement.can_spawn(sim.map.as_deref(), center(2)));
        assert!(sim.movement.can_spawn(sim.map.as_deref(), center(1)));
    }

    #[test]
    fn arc_height_and_time_are_ini_driven() {
        let (mut sim, source, target, shot) = setup_with("Trajectory=Arc\nHeight=2\nFlightTime=4");
        let projectile = sim
            .launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        let id = sim.registry.id(projectile).unwrap();
        sim.step(&[]).unwrap();
        assert_eq!(sim.projectile_altitude(id).unwrap().to_bits(), 3_i64 << 31);
        sim.step(&[]).unwrap();
        assert_eq!(sim.position(id), Some(pos(1)));
        assert_eq!(sim.projectile_altitude(id), Some(SimFixed::from_int(2)));
        sim.step(&[]).unwrap();
        sim.step(&[]).unwrap();
        assert_eq!(sim.entities.health.get(target.slot), Some(&60));
        assert!(!sim.is_alive(id));
    }

    #[test]
    fn guided_turns_toward_moving_target_with_limit() {
        let (mut sim, source, target, shot) =
            setup_with("Trajectory=Guided\nSpeed=0.5\nTurnRate=0.25\nLifetime=200");
        let projectile = sim
            .launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        set_position(
            &mut sim,
            target,
            Position {
                x: SimFixed::from_int(2),
                y: SimFixed::from_int(2),
            },
        );
        sim.step(&[]).unwrap();
        let flight = sim.entities.projectiles.get(projectile.slot).unwrap();
        assert_eq!(flight.heading, (1_i64 << 32, 1_i64 << 30));
        for _ in 0..199 {
            if !sim.is_alive_slot(projectile) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.entities.health.get(target.slot), Some(&60));
    }

    #[test]
    fn vertical_approaches_then_descends_while_raise_lifts_before_cruise() {
        for (profile, first_x) in [("Vertical", 1), ("Raise", 0)] {
            let config = format!("Trajectory={profile}\nHeight=2\nSpeed=1");
            let (mut sim, source, target, shot) = setup_with(&config);
            let projectile = sim
                .launch_projectile(source, target, shot, 1_i64 << 32)
                .unwrap();
            let id = sim.registry.id(projectile).unwrap();
            sim.step(&[]).unwrap();
            assert_eq!(sim.position(id), Some(pos(first_x)));
            assert_eq!(sim.projectile_altitude(id), Some(SimFixed::from_int(1)));
            for _ in 0..12 {
                if !sim.is_alive(id) {
                    break;
                }
                sim.step(&[]).unwrap();
            }
            assert!(!sim.is_alive(id));
            assert_eq!(sim.entities.health.get(target.slot), Some(&60));
        }
    }

    #[test]
    fn seeded_scatter_is_reproducible_and_changes_aim() {
        let (mut a, source, target, shot) = setup_with("Speed=0.5\nScatter=1");
        let (mut b, source_b, target_b, shot_b) = setup_with("Speed=0.5\nScatter=1");
        let first = a
            .launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        let same = b
            .launch_projectile(source_b, target_b, shot_b, 1_i64 << 32)
            .unwrap();
        let second = a
            .launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        let flight = a.entities.projectiles.get(first.slot).unwrap();
        let copied = b.entities.projectiles.get(same.slot).unwrap();
        assert_eq!(flight.aim, copied.aim);
        assert_ne!(
            flight.aim,
            a.entities.projectiles.get(second.slot).unwrap().aim
        );
        assert!((flight.aim.x.to_bits() - pos(2).x.to_bits()).abs() <= 1_i64 << 32);
        assert!(flight.aim.y.to_bits().abs() <= 1_i64 << 32);
    }

    #[test]
    fn lifetime_expires_without_emitting_impact() {
        let (mut sim, source, target, shot) = setup_with("Speed=0.5\nLifetime=2");
        let projectile = sim
            .launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        sim.step(&[]).unwrap();
        sim.step(&[]).unwrap();
        assert!(!sim.is_alive_slot(projectile));
        assert_eq!(sim.entities.health.get(target.slot), Some(&100));
    }
}
