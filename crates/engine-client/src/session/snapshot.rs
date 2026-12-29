// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#[cfg(test)]
use engine_render_proto::fx::{Cue, CueKind};
use engine_render_proto::{
    AimIntent, AimTarget, Entity, EntityMeter, Gauge, Handle, Identity, Layer, MeterError,
    RenderFramePacket, ResourceCell, SensorContact,
};
use engine_sim::{HouseId, UiObservationError};

use super::SessionHost;
use crate::presentation::{AudioRule, audio_triggers};
mod fog;
#[cfg(test)]
mod tests_fog;
#[cfg(test)]
mod tests_identity;

pub(super) fn render_layer(layer: engine_sim::Layer) -> Layer {
    match layer {
        engine_sim::Layer::Ground => Layer::Ground,
        engine_sim::Layer::Air => Layer::Air,
        engine_sim::Layer::Subterranean => Layer::Subterranean,
    }
}

impl SessionHost {
    #[cfg(feature = "window")]
    pub(crate) fn local_frame(&self, house: HouseId) -> RenderFramePacket {
        if self.spectating() {
            self.snapshot()
        } else {
            self.snapshot_for(house, None)
        }
    }

    #[cfg(feature = "window")]
    pub(crate) fn update_local_frame(
        &self,
        house: HouseId,
        previous: &RenderFramePacket,
        frame: &mut RenderFramePacket,
    ) {
        if self.spectating() {
            self.snapshot_observed_into(&[], 65_536, None, frame);
        } else {
            self.snapshot_for_into(house, Some(previous), frame);
        }
    }

    pub fn snapshot(&self) -> RenderFramePacket {
        self.snapshot_with_audio(&[])
    }

    pub fn snapshot_with_audio(&self, audio: &[AudioRule]) -> RenderFramePacket {
        self.snapshot_with_budget(audio, 65_536)
    }

    pub fn snapshot_for(
        &self,
        observer: HouseId,
        previous: Option<&RenderFramePacket>,
    ) -> RenderFramePacket {
        let mut frame = RenderFramePacket::default();
        self.snapshot_for_into(observer, previous, &mut frame);
        frame
    }

    pub(crate) fn snapshot_for_into(
        &self,
        observer: HouseId,
        previous: Option<&RenderFramePacket>,
        frame: &mut RenderFramePacket,
    ) {
        if self.houses().get(observer.0 as usize).is_none() {
            clear_packet(frame);
            frame.frame = self.sim.frame();
            frame.observer = Some(observer.0);
            frame.fog = fog::invalid_view(self, observer);
            frame.radar_enabled = false;
            return;
        }
        self.snapshot_observed_into(&[], 65_536, Some((observer, previous)), frame);
    }

    pub(super) fn snapshot_with_budget(
        &self,
        audio: &[AudioRule],
        meter_budget: usize,
    ) -> RenderFramePacket {
        let mut frame = RenderFramePacket::default();
        self.snapshot_observed_into(audio, meter_budget, None, &mut frame);
        frame
    }

    fn snapshot_observed_into(
        &self,
        audio: &[AudioRule],
        mut meter_budget: usize,
        pov: Option<(HouseId, Option<&RenderFramePacket>)>,
        frame: &mut RenderFramePacket,
    ) {
        let observer = pov.map(|(observer, _)| observer);
        let mut entities = std::mem::take(&mut frame.entities);
        let mut meters = std::mem::take(&mut frame.meters);
        let mut meter_errors = std::mem::take(&mut frame.meter_errors);
        entities.clear();
        meters.clear();
        meter_errors.clear();
        let mut meter_budget_exhausted = false;
        let mut visibility_budget = 65_536;
        let bounds = self.map().playable_bounds();
        let fog_enabled = self.sim.fog_mode().is_some();
        let allies = if fog_enabled {
            observer
                .and_then(|house| self.sim.fog_allied_mask(house))
                .unwrap_or(0)
        } else {
            0
        };
        let fog = observer.filter(|_| fog_enabled).and_then(|house| {
            fog::view(self, house, allies).or_else(|| fog::invalid_view(self, house))
        });
        let mut resources = Vec::new();
        let mut aim_intents = Vec::new();
        let mut sensor_contacts = Vec::new();
        // A busy sensor may drop a line but never consume normal sight work.
        let mut sensor_budget = visibility_budget;
        let mut sensor_budget_exhausted = false;
        let mut fields = Vec::new();
        self.sim.visit_field_levels(|cell, id, level, maximum| {
            if fog
                .as_ref()
                .is_none_or(|f| f.get(cell.x, cell.y) == engine_render_proto::fog::FogCell::Visible)
                && self.map().is_playable(cell) != Some(false)
            {
                fields.push(engine_render_proto::FieldCell {
                    x: cell.x,
                    y: cell.y,
                    field: id.0,
                    level,
                    maximum,
                });
            }
        });
        self.sim.visit_tile_resources(|view| {
            if fog.as_ref().is_some_and(|fog| {
                fog.get(view.cell.x, view.cell.y) != engine_render_proto::fog::FogCell::Visible
            }) {
                return;
            }
            if self.map().is_playable(view.cell) == Some(false) {
                return;
            }
            if let Some(cell) = self.map().cell(view.cell) {
                resources.push(ResourceCell {
                    x: view.cell.x,
                    y: view.cell.y,
                    height: cell.height,
                    resource: view.resource.0,
                    amount: view.amount,
                    capacity: view.capacity,
                });
            }
        });
        self.sim.visit_render_entities(|view| {
            if let Some(house) = observer
                && !sensor_budget_exhausted
            {
                use super::cues::point;
                use engine_sim::{ObservedIntent, VisibilityError};
                match view.observed_intent(house, &mut sensor_budget) {
                    Ok(Some(ObservedIntent::Orders { origin, end, owner })) => {
                        sensor_contacts.push(SensorContact::Line {
                            from: point(origin.position, origin.z),
                            to: point(end.position, end.z),
                            house: owner.0,
                        });
                    }
                    Ok(Some(ObservedIntent::Impact { end })) => {
                        sensor_contacts.push(SensorContact::Impact(point(end.position, end.z)));
                    }
                    Err(VisibilityError::BudgetExceeded) => sensor_budget_exhausted = true,
                    Ok(None) | Err(VisibilityError::InvalidObserverOrEntity) => {}
                }
            }
            if fog.as_ref().is_some_and(|fog| {
                let allied = 1_u32
                    .checked_shl(view.owner.0)
                    .is_some_and(|bit| fog.allied_houses & bit != 0);
                let cell = view.pose.position.cell_floor();
                !allied && fog.get(cell.x, cell.y) != engine_render_proto::fog::FogCell::Visible
            }) {
                return;
            }
            if view.blueprint_pending && observer.is_some_and(|house| house != view.owner) {
                return;
            }
            let (template, identity) = if let Some(house) = observer {
                let Ok(access) =
                    self.sim
                        .visibility_access(house, view.entity, &mut visibility_budget)
                else {
                    return;
                };
                let Some(appearance) = access.appearance.filter(|_| access.visible) else {
                    return;
                };
                let manual_attack = access.manual_attack;
                let identity = if access.identified {
                    let Some(owner) = appearance.owner else {
                        return;
                    };
                    Identity::Known {
                        house: owner.0,
                        controllable: access.controllable,
                        manual_attack,
                    }
                } else {
                    Identity::Appearance {
                        house: appearance.owner.map(|h| h.0),
                        manual_attack,
                    }
                };
                (appearance.template, identity)
            } else {
                (view.template, Identity::trusted(view.owner.0))
            };
            if self.map().is_playable(view.pose.position.cell_floor()) == Some(false) {
                return;
            }
            if bounds
                .and_then(|bounds| bounds.index(view.pose.position.cell_floor()))
                .is_none()
            {
                return;
            }
            let handle = Handle(view.entity.to_wire());
            // Visible orientation is physical. An outstanding order is private,
            // including when both endpoints are lit by an allied observer.
            if observer.is_none_or(|house| identity.controlled_by(house.0))
                && let Some(target) = view.aim_target()
            {
                let target = match target {
                    engine_sim::RenderAimTarget::Entity(id) => {
                        Some(AimTarget::Entity(Handle(id.to_wire())))
                    }
                    engine_sim::RenderAimTarget::Cell(cell) => Some(AimTarget::Cell {
                        x: cell.x,
                        y: cell.y,
                    }),
                    engine_sim::RenderAimTarget::Surface(target) => self
                        .sim
                        .surface_target_pose(target)
                        .map(|pose| AimTarget::Surface {
                            x: target.position.x.to_bits(),
                            y: target.position.y.to_bits(),
                            z: pose.z.to_bits(),
                            surface_id: target.node.surface.0,
                        }),
                };
                if let Some(target) = target {
                    aim_intents.push(AimIntent {
                        source: handle,
                        target,
                    });
                }
            }
            entities.push(Entity {
                handle,
                x: view.pose.position.x.to_bits(),
                y: view.pose.position.y.to_bits(),
                z: view.pose.z.to_bits(),
                layer: render_layer(view.pose.layer),
                surface_id: view.pose.surface_id,
                facing: if identity.display_house().is_some() {
                    view.facing
                } else {
                    0
                },
                identity,
                template_id: template.0,
                blueprint_pending: view.blueprint_pending,
                health: projected_health(
                    identity,
                    view.health,
                    self.rules.templates()[template.0 as usize].max_hp,
                ),
                turret_facing: view.aim_facing.filter(|_| identity.identified()),
                // A substitute must not disclose how often the actor teleported
                // before observation. Only a visible discontinuity is relevant.
                teleport_seq: if identity.identified() {
                    view.teleport_seq
                } else {
                    view.teleport_seq
                        .filter(|_| !view.teleported_this_frame)
                        .map(|_| 0)
                },
            });
            // Bindings describe the actor's internal counters, never a borrowed appearance.
            if !identity.identified() || meter_budget_exhausted {
                return;
            }
            let result = view.visit_bindings(&mut meter_budget, |value| match value {
                Ok(value) => meters.push(EntityMeter {
                    entity: handle,
                    binding: value.binding.0,
                    slot: value.slot.0,
                    counter: value.counter.0,
                    value: value.value,
                    min: value.min,
                    max: value.max,
                }),
                Err(error) => meter_errors.push(MeterError {
                    entity: handle,
                    binding: Some(error.binding.0),
                }),
            });
            match result {
                Err(UiObservationError::BudgetExceeded) => meter_budget_exhausted = true,
                Err(_) => meter_errors.push(MeterError {
                    entity: handle,
                    binding: None,
                }),
                Ok(()) => {}
            }
        });
        let mut transient_fx = self.presentation_frame_for(pov.map(|(observer, _)| observer));
        if let Some((house, previous)) = pov {
            let previous = previous.filter(|old| {
                old.observer == Some(house.0) && old.frame.checked_add(1) == Some(self.sim.frame())
            });
            fog::retain_feedback(
                &mut transient_fx.cues,
                &mut aim_intents,
                &entities,
                previous,
                fog.as_ref(),
                |template| {
                    self.rules
                        .templates()
                        .get(template as usize)
                        .is_some_and(|def| def.visibility_hidden_tag.is_none())
                },
            );
            // Neither event counts nor a precomputed sound may disclose a redaction.
            transient_fx.dropped = 0;
            transient_fx.audio_triggers.clear();
        } else {
            transient_fx.audio_triggers = audio_triggers(&transient_fx.cues, audio);
        }
        *frame = RenderFramePacket {
            frame: self.sim.frame(),
            observer: observer.map(|house| house.0),
            fog,
            radar_enabled: observer.is_none_or(|house| self.sim.radar_enabled(house)),
            entities,
            resources: resources.into(),
            fields: fields.into(),
            aim_intents: aim_intents.into(),
            sensor_contacts: sensor_contacts.into(),
            sensor_budget_exhausted,
            meters,
            meter_errors,
            meter_budget_exhausted,
            transient_fx,
        };
    }
}

fn projected_health(
    identity: Identity,
    health: Option<(i64, i64)>,
    public_max: Option<i64>,
) -> Option<Gauge> {
    let (current, maximum) = health?;
    if identity.identified() {
        return Some(Gauge { current, maximum });
    }
    // Ownerless scenery has no unit bar. Scale by the visible template so the
    // logical MaxHP cannot identify the actor even to a packet reader.
    identity.display_house()?;
    let limit = public_max.filter(|&value| value > 0 && maximum > 0)?;
    let fraction = i128::from(current.clamp(0, maximum)) * i128::from(limit) / i128::from(maximum);
    Some(Gauge {
        current: (fraction as i64).max(i64::from(current > 0)),
        maximum: limit,
    })
}

fn clear_packet(frame: &mut RenderFramePacket) {
    frame.entities.clear();
    frame.meters.clear();
    frame.meter_errors.clear();
    let entities = std::mem::take(&mut frame.entities);
    let meters = std::mem::take(&mut frame.meters);
    let meter_errors = std::mem::take(&mut frame.meter_errors);
    *frame = RenderFramePacket {
        entities,
        meters,
        meter_errors,
        ..Default::default()
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_fog_transform_still_requires_authorized_previous_source() {
        use engine_render_proto::fx::{Point, Pose};
        let actor = |handle, house, template_id| Entity {
            handle: Handle(handle),
            x: 0,
            y: 0,
            z: 0,
            layer: Layer::Ground,
            surface_id: 0,
            facing: 0,
            identity: engine_render_proto::Identity::trusted(house),
            template_id,
            blueprint_pending: false,
            health: None,
            turret_facing: None,
            teleport_seq: None,
        };
        let old = actor(1, 1, 4);
        let target = actor(2, 0, 5);
        let previous = RenderFramePacket {
            observer: Some(0),
            frame: 1,
            entities: vec![old],
            ..Default::default()
        };
        let pose = Pose {
            position: Point { x: 0, y: 0, z: 0 },
            layer: Layer::Ground,
            surface_id: 0,
        };
        let transform = Cue {
            frame: 2,
            sequence: 0,
            kind: CueKind::EntityTransformed {
                old_entity: Some(old.handle),
                old_template: 4,
                old_pose: Some(pose),
                new_entity: target.handle,
                new_template: 5,
                new_pose: pose,
            },
        };
        let mut cues = vec![transform];
        fog::retain_feedback(
            &mut cues,
            &mut Vec::new(),
            &[target],
            Some(&previous),
            None,
            |_| false,
        );
        assert!(
            cues.is_empty(),
            "target transferred to observer cannot authorize a hidden source"
        );
        let mut cues = vec![transform];
        fog::retain_feedback(&mut cues, &mut Vec::new(), &[target], None, None, |_| true);
        assert!(
            cues.is_empty(),
            "a current target cannot prove an unseen former source"
        );
        let other = Cue {
            frame: 2,
            sequence: 1,
            kind: CueKind::BlueprintPlaced {
                factory: Some(old.handle),
                entity: target.handle,
                template: 5,
                pose,
            },
        };
        let mut cues = vec![transform, other];
        fog::retain_feedback(&mut cues, &mut Vec::new(), &[target], None, None, |_| true);
        assert_eq!(cues.len(), 1);
        assert_eq!(
            cues[0].sequence, 0,
            "filtered frames must remain valid for the cue handoff"
        );
        assert!(matches!(
            cues[0].kind,
            CueKind::BlueprintPlaced { factory: None, .. }
        ));
        let mut cues = vec![transform];
        fog::retain_feedback(
            &mut cues,
            &mut Vec::new(),
            &[target],
            Some(&previous),
            None,
            |_| true,
        );
        assert_eq!(cues.len(), 1);
        assert!(matches!(
            cues[0].kind,
            CueKind::EntityTransformed {
                old_entity: None,
                old_pose: None,
                ..
            }
        ));
    }

    #[test]
    fn aim_intents_only_expose_visible_generations() {
        let entity = |handle| Entity {
            handle: Handle(handle),
            x: 0,
            y: 0,
            z: 0,
            layer: Layer::Ground,
            surface_id: 0,
            facing: 0,
            identity: engine_render_proto::Identity::trusted(0),
            template_id: 0,
            blueprint_pending: false,
            health: None,
            turret_facing: None,
            teleport_seq: None,
        };
        let mut aims = vec![
            AimIntent {
                source: Handle(1),
                target: AimTarget::Entity(Handle(2)),
            },
            AimIntent {
                source: Handle(1),
                target: AimTarget::Entity(Handle((1 << 32) | 2)),
            },
            AimIntent {
                source: Handle(9),
                target: AimTarget::Cell { x: 1, y: 2 },
            },
            AimIntent {
                source: Handle(1),
                target: AimTarget::Cell { x: 3, y: 4 },
            },
        ];
        fog::retain_feedback(
            &mut Vec::new(),
            &mut aims,
            &[entity(1), entity(2)],
            None,
            None,
            |_| true,
        );
        assert_eq!(aims.len(), 2);
        assert_eq!(aims[0].target, AimTarget::Entity(Handle(2)));
        assert_eq!(aims[1].target, AimTarget::Cell { x: 3, y: 4 });
    }

    #[test]
    fn observer_effects_do_not_disclose_hidden_damage_or_death() {
        let formerly_seen = Handle(1);
        let hidden = Handle(2);
        let previous = RenderFramePacket {
            entities: vec![Entity {
                handle: formerly_seen,
                x: 0,
                y: 0,
                z: 0,
                layer: Layer::Ground,
                surface_id: 0,
                facing: 0,
                identity: engine_render_proto::Identity::trusted(1),
                template_id: 0,
                blueprint_pending: false,
                health: None,
                turret_facing: None,
                teleport_seq: None,
            }],
            ..Default::default()
        };
        let mut cues = vec![
            Cue {
                frame: 2,
                sequence: 0,
                kind: CueKind::DamageApplied {
                    hit: engine_render_proto::fx::Hit {
                        alerts_owner: true,
                        alerts_ally: false,
                        warhead: None,
                        previous: 10,
                        current: 9,
                        maximum: 10,
                    },
                    entity: hidden,
                    template: 0,
                    pose: None,
                },
            },
            Cue {
                frame: 2,
                sequence: 1,
                kind: CueKind::EntityDestroyed {
                    contact_source: None,
                    ability: None,
                    entity: hidden,
                    template: 0,
                    pose: None,
                    warhead: Some(2),
                },
            },
            Cue {
                frame: 2,
                sequence: 2,
                kind: CueKind::DamageApplied {
                    hit: engine_render_proto::fx::Hit {
                        alerts_owner: true,
                        alerts_ally: false,
                        warhead: None,
                        previous: 10,
                        current: 9,
                        maximum: 10,
                    },
                    entity: formerly_seen,
                    template: 0,
                    pose: None,
                },
            },
            Cue {
                frame: 2,
                sequence: 3,
                kind: CueKind::EntityDestroyed {
                    contact_source: None,
                    ability: None,
                    entity: formerly_seen,
                    template: 0,
                    pose: None,
                    warhead: Some(2),
                },
            },
        ];
        fog::retain_feedback(
            &mut cues,
            &mut Vec::new(),
            &[],
            Some(&previous),
            None,
            |_| true,
        );
        assert_eq!(
            cues.iter().map(|cue| cue.sequence).collect::<Vec<_>>(),
            [0, 1]
        );
    }

    #[test]
    fn preserves_the_frame_protocol_layer_values() {
        assert_eq!(render_layer(engine_sim::Layer::Ground), Layer::Ground);
        assert_eq!(render_layer(engine_sim::Layer::Air), Layer::Air);
        assert_eq!(
            render_layer(engine_sim::Layer::Subterranean),
            Layer::Subterranean,
        );
    }
}
