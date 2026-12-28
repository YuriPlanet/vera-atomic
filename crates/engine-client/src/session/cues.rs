// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Map simulation observations into client-independent presentation cues.
use super::{SessionHost, snapshot::render_layer};
use engine_math::SimFixed;
use engine_render_proto::Handle;
use engine_render_proto::fx::{Cue, CueFrame, CueKind, Point, Pose};
use engine_sim::{EntityId, Position, PresentationEvent};

pub(super) fn point(position: Position, z: SimFixed) -> Point {
    Point {
        x: position.x.to_bits(),
        y: position.y.to_bits(),
        z: z.to_bits(),
    }
}

fn pose(value: engine_sim::SpatialPose) -> Pose {
    Pose {
        position: point(value.position, value.z),
        layer: render_layer(value.layer),
        surface_id: value.surface_id,
    }
}

fn handle(id: EntityId) -> Handle {
    Handle(id.to_wire())
}

fn cue_kind(
    event: PresentationEvent,
    observer: Option<engine_sim::HouseId>,
    allies: u32,
) -> CueKind {
    use engine_render_proto::fx::ChargePhase;
    match event {
        PresentationEvent::Assisted {
            source,
            source_template,
            source_pose,
            ability,
            facing,
            receiver,
            destination,
        } => CueKind::Assisted {
            source: handle(source),
            source_template: source_template.0,
            source_pose: pose(source_pose),
            ability: ability.0,
            facing,
            receiver: handle(receiver),
            destination: pose(destination),
        },
        PresentationEvent::Charge {
            source,
            source_template,
            source_pose,
            ability,
            phase,
        } => CueKind::Charge {
            source_template: source_template.0,
            source: handle(source),
            source_pose: pose(source_pose),
            ability: ability.0,
            phase: match phase {
                engine_sim::ChargePhase::Started => ChargePhase::Started,
                engine_sim::ChargePhase::Ready => ChargePhase::Ready,
                engine_sim::ChargePhase::Interrupted => ChargePhase::Interrupted,
            },
        },
        PresentationEvent::Distributed {
            source,
            source_template,
            ability,
            origin,
            source_pose,
            target,
            aim,
        } => CueKind::Distributed {
            source: handle(source),
            source_template: source_template.0,
            ability: ability.0,
            origin: origin.map(handle),
            source_pose: pose(source_pose),
            target: target.map(handle),
            aim: pose(aim),
        },
        PresentationEvent::WeaponFired {
            burst_index,
            port,
            source,
            source_template,
            ability,
            source_pose,
            facing,
            target,
            aim,
        } => CueKind::WeaponFired {
            burst_index,
            port,
            source: handle(source),
            source_template: source_template.0,
            ability: ability.0,
            source_pose: pose(source_pose),
            facing,
            target: target.map(handle),
            aim: pose(aim),
        },
        PresentationEvent::ProjectileLaunched {
            projectile,
            template,
            source,
            source_pose,
            source_facing,
            target,
            pose: projectile_pose,
            aim,
            aim_z,
        } => CueKind::ProjectileLaunched {
            projectile: handle(projectile),
            template: template.0,
            source: handle(source),
            source_pose: pose(source_pose),
            source_facing,
            target: target.map(handle),
            pose: pose(projectile_pose),
            aim: point(aim, aim_z),
        },
        PresentationEvent::ProjectileArrived {
            contact_land,
            projectile,
            template,
            pose: projectile_pose,
            target,
        } => CueKind::ProjectileArrived {
            contact_land,
            projectile: handle(projectile),
            template: template.0,
            pose: pose(projectile_pose),
            target: target.map(handle),
        },
        PresentationEvent::EntityDestroyed {
            contact_source,
            ability,
            entity,
            template,
            pose: place,
            warhead,
        } => CueKind::EntityDestroyed {
            contact_source: contact_source.map(handle),
            ability: ability.map(|id| id.0),
            entity: handle(entity),
            template: template.0,
            pose: place.map(pose),
            warhead: warhead.map(|id| id.0),
        },
        PresentationEvent::EntityTransformed {
            old_entity,
            old_template,
            old_pose,
            new_entity,
            new_template,
            new_pose,
        } => CueKind::EntityTransformed {
            old_entity: Some(handle(old_entity)),
            old_template: old_template.0,
            old_pose: Some(pose(old_pose)),
            new_entity: handle(new_entity),
            new_template: new_template.0,
            new_pose: pose(new_pose),
        },
        PresentationEvent::DamageApplied {
            alert_owner,
            entity,
            template,
            pose: place,
            warhead,
            previous,
            current,
            maximum,
            ..
        } => CueKind::DamageApplied {
            entity: handle(entity),
            template: template.0,
            pose: place.map(pose),
            hit: engine_render_proto::fx::Hit {
                alerts_owner: alert_owner.is_some() && alert_owner == observer,
                alerts_ally: alert_owner
                    .is_some_and(|owner| Some(owner) != observer && allies & (1 << owner.0) != 0),
                warhead: warhead.map(|id| id.0),
                previous,
                current,
                maximum,
            },
        },
        PresentationEvent::Emitted {
            entity,
            template,
            pose: place,
        } => CueKind::Emitted {
            entity: handle(entity),
            template: template.0,
            pose: pose(place),
        },
        PresentationEvent::UnitProduced {
            entity,
            template,
            pose: place,
            factory,
        } => CueKind::UnitProduced {
            entity: handle(entity),
            template: template.0,
            pose: pose(place),
            factory: handle(factory),
        },
        PresentationEvent::BlueprintPlaced {
            factory,
            entity,
            template,
            pose: place,
        } => CueKind::BlueprintPlaced {
            factory: factory.map(handle),
            entity: handle(entity),
            template: template.0,
            pose: pose(place),
        },
    }
}

impl SessionHost {
    /// Start a new observer epoch before publishing any subsequent frames.
    pub fn enable_presentation(&mut self) {
        self.sim.set_presentation_enabled(true);
    }

    /// Read the most recently committed frame without consuming it.
    pub fn presentation_frame(&self) -> CueFrame {
        self.presentation_frame_for(None)
    }

    pub(super) fn presentation_frame_for(&self, observer: Option<engine_sim::HouseId>) -> CueFrame {
        let frame = self.sim.frame();
        let allies = observer
            .and_then(|viewer| self.sim.allied_houses_mask(viewer))
            .unwrap_or(0);
        let cues = self
            .sim
            .presentation_events()
            .iter()
            .copied()
            .enumerate()
            .map(|(sequence, event)| Cue {
                frame,
                sequence: sequence as u32,
                kind: cue_kind(event, observer, allies),
            })
            .collect();
        CueFrame {
            frame,
            cues,
            audio_triggers: Vec::new(),
            dropped: self.sim.presentation_dropped(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_render_proto::Layer;
    use engine_schema::{AbilityId, TemplateId};

    #[test]
    fn captured_poses_and_missed_arrival_survive_mapping() {
        let source = EntityId::from_wire((3_u64 << 32) | 2).unwrap();
        let target = EntityId::from_wire((5_u64 << 32) | 4).unwrap();
        let projectile = EntityId::from_wire((7_u64 << 32) | 6).unwrap();
        let source_pose = engine_sim::SpatialPose {
            position: Position {
                x: SimFixed::from_bits(-11),
                y: SimFixed::from_bits(12),
            },
            z: SimFixed::from_bits(13),
            layer: engine_sim::Layer::Ground,
            surface_id: 2,
        };
        let air = engine_sim::SpatialPose {
            z: SimFixed::from_bits(15),
            layer: engine_sim::Layer::Air,
            ..source_pose
        };
        let cue_kind = |event| cue_kind(event, None, 0);
        let fire = cue_kind(PresentationEvent::WeaponFired {
            burst_index: 1,
            port: Some(3),
            source,
            source_template: TemplateId(1),
            ability: AbilityId(4),
            source_pose,
            facing: 123,
            target: Some(target),
            aim: air,
        });
        assert!(matches!(fire, CueKind::WeaponFired { burst_index: 1, .. }));
        assert!(
            matches!(fire, CueKind::WeaponFired { ability: 4, source: Handle(id), source_pose: Pose { position: Point { x: -11, y: 12, z: 13 }, surface_id: 2, .. }, facing: 123, target: Some(Handle(target_id)), aim: Pose { position: Point { z: 15, .. }, .. }, .. } if id == source.to_wire() && target_id == target.to_wire())
        );
        let launch = cue_kind(PresentationEvent::ProjectileLaunched {
            projectile,
            template: TemplateId(5),
            source,
            source_pose,
            source_facing: 123,
            target: Some(target),
            pose: air,
            aim: Position {
                x: SimFixed::from_bits(33),
                y: SimFixed::from_bits(-44),
            },
            aim_z: SimFixed::from_bits(55),
        });
        assert!(matches!(
            launch,
            CueKind::ProjectileLaunched {
                pose: Pose {
                    position: Point { z: 15, .. },
                    layer: Layer::Air,
                    ..
                },
                aim: Point {
                    x: 33,
                    y: -44,
                    z: 55
                },
                ..
            }
        ));
        let ground_launch = cue_kind(PresentationEvent::ProjectileLaunched {
            projectile,
            template: TemplateId(5),
            source,
            source_pose,
            source_facing: 123,
            target: None,
            pose: air,
            aim: Position {
                x: SimFixed::from_bits(33),
                y: SimFixed::from_bits(-44),
            },
            aim_z: SimFixed::from_bits(55),
        });
        assert!(matches!(
            ground_launch,
            CueKind::ProjectileLaunched {
                target: None,
                aim: Point {
                    x: 33,
                    y: -44,
                    z: 55
                },
                ..
            }
        ));
        let impact = cue_kind(PresentationEvent::ProjectileArrived {
            contact_land: Some(3),
            projectile,
            template: TemplateId(5),
            pose: air,
            target: None,
        });
        assert!(
            matches!(impact, CueKind::ProjectileArrived { contact_land: Some(3), target: None, projectile: Handle(id), .. } if id == projectile.to_wire())
        );
        let transformed = cue_kind(PresentationEvent::EntityTransformed {
            old_entity: source,
            old_template: TemplateId(1),
            old_pose: source_pose,
            new_entity: target,
            new_template: TemplateId(9),
            new_pose: air,
        });
        assert!(matches!(transformed, CueKind::EntityTransformed {
            old_entity: Some(Handle(old)), old_template: 1,
            old_pose: Some(Pose { position: Point { x: -11, y: 12, z: 13 }, .. }),
            new_entity: Handle(new), new_template: 9,
            new_pose: Pose { position: Point { z: 15, .. }, layer: Layer::Air, .. },
        } if old == source.to_wire() && new == target.to_wire()));
    }

    #[test]
    fn snapshot_exports_health_meters_and_authored_audio_from_real_fire() {
        use crate::presentation::{AudioKey, AudioRule};
        use engine_map::{CellCoord, StaticMap, TerrainCell};
        use engine_render_proto::Gauge;
        use engine_schema::compile_ini;
        use engine_sim::{Command, HouseId, HouseSetup};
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
        let ini = "[Tag:Target]\n[Counter:Charge]\nScope=Entity\nMin=0\nMax=20\nInitial=7\n[UiBinding:Broken]\n[UiBinding:Meter]\nSource=EntityCounter(Charge)\nVisualSlot=Bar\n[UiSlot:Bar]\n[Entity:Shooter]\nAbilities=Fire\n[Entity:Victim]\nVitality.MaxHP=100\nTags=Target\nCounters=Charge\nUiBindings=Broken,Meter\n[SearchArea:Acquisition]\nRadius=8\n[Filter:Enemy]\nAllowRelation=Enemy\nRequireTags=Target\n[Ability:Fire]\nTriggerMode=Auto\nSearchArea=Acquisition\nTargetFilter=Enemy\nCooldown=100\nEffects=Eff_DealDamage(Target,10)\n";
        let compiled = compile_ini("presentation.ini", ini).unwrap();
        let shooter = compiled.symbols.template("Shooter").unwrap();
        let victim = compiled.symbols.template("Victim").unwrap();
        let weapon = compiled.rules.templates()[shooter.0 as usize].abilities[0].0;
        let mut session = SessionHost::new(
            map,
            compiled,
            vec![
                HouseSetup {
                    side: 0,
                    alliance: 0,
                },
                HouseSetup {
                    side: 0,
                    alliance: 1,
                },
            ],
            Vec::new(),
        )
        .unwrap();
        session.enable_presentation();
        let spawn = |template, house, x| Command::Spawn {
            template,
            house: HouseId(house),
            position: Position {
                x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
                y: SimFixed::from_bits((2_i64 << 32) + (1 << 31)),
            },
        };
        session
            .step(&[
                spawn(shooter, 0, 1),
                spawn(victim, 1, 3),
                spawn(victim, 1, 5),
            ])
            .unwrap();
        let hash = session.sim().state_hash();
        let rules = [AudioRule {
            key: AudioKey::Weapon(weapon),
            sound: 42,
        }];
        let frame = session.snapshot_with_audio(&rules);
        assert_eq!(frame, session.snapshot_with_audio(&rules));
        assert_eq!(session.sim().state_hash(), hash);
        let shooter_view = frame
            .entities
            .iter()
            .find(|e| e.template_id == shooter.0)
            .unwrap();
        assert_eq!(
            (shooter_view.health, shooter_view.teleport_seq),
            (None, Some(0))
        );
        let damaged = frame
            .entities
            .iter()
            .find(|e| {
                e.health
                    == Some(Gauge {
                        current: 90,
                        maximum: 100,
                    })
            })
            .unwrap();
        assert_eq!(
            frame
                .meters
                .iter()
                .filter(|meter| meter.entity == damaged.handle)
                .map(|meter| (meter.value, meter.min, meter.max))
                .collect::<Vec<_>>(),
            [(7, 0, 20)]
        );
        assert_eq!(frame.meter_errors.len(), 2);
        assert!(!frame.meter_budget_exhausted);
        assert_eq!(frame.transient_fx.audio_triggers.len(), 1);
        assert_eq!(frame.transient_fx.audio_triggers[0].sound, 42);
        assert_eq!(
            frame.transient_fx.audio_triggers[0].position.x,
            shooter_view.x
        );
        assert!(session.snapshot().transient_fx.audio_triggers.is_empty());
        let limited = session.snapshot_with_budget(&[], 2);
        assert_eq!(limited.meters.len(), 1);
        assert_eq!(limited.meter_errors.len(), 1);
        assert!(limited.meter_budget_exhausted);
    }
}
