// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Observer-local cell snapshots and conservative transient disclosure.
use super::SessionHost;
use engine_map::CellCoord;
use engine_render_proto::{
    AimIntent, AimTarget, Entity, Handle, RenderFramePacket,
    fog::{FogCell, FogMode, FogView},
    fx::{Cue, CueKind, Point, Pose},
};
use engine_sim::HouseId;
use std::collections::{HashMap, HashSet};

pub(super) fn invalid_view(host: &SessionHost, observer: HouseId) -> Option<FogView> {
    let bounds = host.map().playable_bounds()?;
    let min = bounds.min();
    Some(FogView {
        observer: observer.0,
        allied_houses: 0,
        mode: FogMode::ShroudAndFog,
        min: [min.x, min.y],
        width: bounds.width() as u32,
        height: bounds.height() as u32,
        cells: vec![FogCell::Unexplored as u8; bounds.len()].into(),
    })
}

pub(super) fn view(host: &SessionHost, observer: HouseId, mask: u32) -> Option<FogView> {
    let mode = match host.sim().fog_mode()? {
        engine_schema::FogMode::ShroudAndFog => FogMode::ShroudAndFog,
        engine_schema::FogMode::ShroudOnly => FogMode::ShroudOnly,
        engine_schema::FogMode::FogOnly => FogMode::FogOnly,
    };
    let bounds = host.map().playable_bounds()?;
    let min = bounds.min();
    let mut cells = Vec::with_capacity(bounds.len());
    for y in 0..bounds.height() {
        for x in 0..bounds.width() {
            let cell = CellCoord {
                x: min.x + x as i32,
                y: min.y + y as i32,
            };
            let state = if host.map().is_playable(cell) == Some(true) {
                match host.sim().fog_cell_with_mask(mask, cell) {
                    engine_sim::FogCell::Unexplored => FogCell::Unexplored,
                    engine_sim::FogCell::Fog => FogCell::Fog,
                    engine_sim::FogCell::Visible => FogCell::Visible,
                }
            } else {
                FogCell::Unexplored
            };
            cells.push(state as u8);
        }
    }
    let allied_houses = host.sim().allied_houses_mask(observer)?;
    Some(FogView {
        observer: observer.0,
        allied_houses,
        mode,
        min: [min.x, min.y],
        width: bounds.width() as u32,
        height: bounds.height() as u32,
        cells: cells.into(),
    })
}

fn point_visible(view: Option<&FogView>, point: Point) -> bool {
    let Some(view) = view else {
        return true;
    };
    let x = point.x >> 32;
    let y = point.y >> 32;
    i32::try_from(x)
        .ok()
        .zip(i32::try_from(y).ok())
        .is_some_and(|(x, y)| view.get(x, y) == FogCell::Visible)
}
fn pose_visible(view: Option<&FogView>, pose: Pose) -> bool {
    point_visible(view, pose.position)
}

/// Disclose a cue only when all identities and all points can be observed now.
pub(super) fn retain_feedback(
    cues: &mut Vec<Cue>,
    aims: &mut Vec<AimIntent>,
    entities: &[Entity],
    previous: Option<&RenderFramePacket>,
    view: Option<&FogView>,
    safe_without_current_view: impl Fn(u32) -> bool,
) {
    if cues.is_empty() && aims.is_empty() {
        return;
    }
    // Lookup only. Preserve the original packet order. Share one current index
    // between commands and effects, and only consult history on removals.
    // A visible substitute cannot authorize a cue carrying its actual weapon,
    // template, hit totals, production history or cause of death.
    let current: HashMap<_, _> = entities.iter().map(|e| (e.handle, e)).collect();
    let identified = |id: Handle| current.get(&id).is_some_and(|e| e.identity.identified());
    aims.retain(|intent| {
        identified(intent.source)
            && match intent.target {
                AimTarget::Entity(target) => current.contains_key(&target),
                AimTarget::Cell { x, y } => {
                    view.is_none_or(|fog| fog.get(x, y) == FogCell::Visible)
                }
                AimTarget::Surface { x, y, .. } => {
                    let (cx, cy) = ((x >> 32) as i32, (y >> 32) as i32);
                    view.is_none_or(|fog| fog.get(cx, cy) == FogCell::Visible)
                }
            }
    });
    if cues.is_empty() {
        return;
    }
    let need_history = cues.iter().any(|c| {
        matches!(
            c.kind,
            CueKind::EntityDestroyed { .. } | CueKind::EntityTransformed { .. }
        )
    });
    let old: HashMap<_, _> = previous
        .filter(|_| need_history)
        .into_iter()
        .flat_map(|frame| &frame.entities)
        .filter(|entity| {
            entity.identity.identified() && safe_without_current_view(entity.template_id)
        })
        .map(|entity| (entity.handle, entity))
        .collect();
    // Disabling the cell mask does not disclose cloaked actors, blueprints
    // or hidden target handles. A no-map event need not have a position.
    let permitted =
        |pose: Option<Pose>| view.is_none() || pose.is_some_and(|p| pose_visible(view, p));
    let destroyed: HashSet<_> = cues
        .iter()
        .filter_map(|cue| match cue.kind {
            CueKind::EntityDestroyed { entity, pose, .. }
                if old.contains_key(&entity) && permitted(pose) =>
            {
                Some(entity)
            }
            _ => None,
        })
        .collect();
    let known = |id: Handle| identified(id) || destroyed.contains(&id);
    let target_known = |target: Option<Handle>| target.is_none_or(known);
    let launched: HashSet<_> = cues
        .iter()
        .filter_map(|cue| match cue.kind {
            // A short-lived projectile can leave the world before the snapshot.
            // A cloak-capable one requires its own observed identity, even when
            // shooter, destination and the entire flight path are visible.
            CueKind::ProjectileLaunched {
                projectile,
                template,
                source,
                source_pose,
                pose,
                aim,
                target,
                ..
            } if (known(projectile)
                || (!current.contains_key(&projectile) && safe_without_current_view(template)))
                && known(source)
                && target_known(target)
                && pose_visible(view, source_pose)
                && pose_visible(view, pose)
                && point_visible(view, aim) =>
            {
                Some(projectile)
            }
            _ => None,
        })
        .collect();
    cues.retain(|cue| match cue.kind {
        CueKind::Distributed {
            source,
            origin,
            source_pose,
            aim,
            target,
            ..
        } => {
            known(source)
                && target_known(origin)
                && target_known(target)
                && pose_visible(view, source_pose)
                && pose_visible(view, aim)
        }
        CueKind::Assisted {
            source,
            source_pose,
            receiver,
            destination,
            ..
        } => {
            known(source)
                && known(receiver)
                && pose_visible(view, source_pose)
                && pose_visible(view, destination)
        }
        CueKind::Charge {
            source,
            source_pose,
            ..
        } => known(source) && pose_visible(view, source_pose),
        CueKind::WeaponFired {
            source,
            source_pose,
            aim,
            target,
            ..
        } => {
            known(source)
                && target_known(target)
                && pose_visible(view, source_pose)
                && pose_visible(view, aim)
        }
        CueKind::ProjectileLaunched { projectile, .. } => launched.contains(&projectile),
        CueKind::ProjectileArrived {
            projectile,
            target,
            pose,
            ..
        } => {
            (known(projectile) || launched.contains(&projectile))
                && target_known(target)
                && pose_visible(view, pose)
        }
        CueKind::EntityDestroyed { entity, pose, .. }
        | CueKind::DamageApplied { entity, pose, .. } => known(entity) && permitted(pose),
        CueKind::UnitProduced {
            entity,
            factory,
            pose,
            ..
        } => known(entity) && known(factory) && pose_visible(view, pose),
        CueKind::Emitted {
            entity,
            template,
            pose,
        } => {
            current
                .get(&entity)
                .is_some_and(|e| e.identity.identified() && e.template_id == template)
                && pose_visible(view, pose)
        }
        CueKind::BlueprintPlaced { entity, pose, .. } => known(entity) && pose_visible(view, pose),
        CueKind::EntityTransformed {
            old_entity,
            old_template,
            old_pose,
            new_entity,
            new_template,
            new_pose,
        } => {
            let target = current.get(&new_entity).filter(|entity| {
                entity.identity.identified() && entity.template_id == new_template
            });
            let source = old_entity
                .and_then(|id| old.get(&id))
                .filter(|entity| entity.template_id == old_template);
            target.is_some()
                && source.is_some()
                && old_pose.is_some_and(|old_pose| {
                    previous.is_some_and(|frame| {
                        let Some(mask) = view else {
                            return true;
                        };
                        if frame.observer != Some(mask.observer)
                            || frame.frame.checked_add(1) != Some(cue.frame)
                        {
                            return false;
                        }
                        frame.fog.as_ref().is_some_and(|old_view| {
                            old_view.observer == mask.observer
                                && pose_visible(Some(old_view), old_pose)
                        }) && pose_visible(view, old_pose)
                            && pose_visible(view, new_pose)
                    })
                })
        }
    });
    for (sequence, cue) in cues.iter_mut().enumerate() {
        cue.sequence = sequence as u32;
        if let CueKind::EntityDestroyed { contact_source, .. } = &mut cue.kind {
            // Observing a victim never grants sight of the mover. Keep only
            // its current identified generation, not a historical slot.
            *contact_source = contact_source.filter(|id| identified(*id));
        }
        if let CueKind::BlueprintPlaced { factory, .. } = &mut cue.kind {
            *factory = factory.filter(|id| identified(*id));
        }
        if let CueKind::EntityTransformed {
            old_entity,
            old_pose,
            ..
        } = &mut cue.kind
        {
            *old_entity = None;
            *old_pose = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_render_proto::Layer;

    fn entity(id: u64) -> Entity {
        Entity {
            handle: Handle(id),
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
        }
    }
    fn pose(x: i64) -> Pose {
        Pose {
            position: Point {
                x: x << 32,
                y: 0,
                z: 0,
            },
            layer: Layer::Ground,
            surface_id: 0,
        }
    }
    fn cue(sequence: u32, kind: CueKind) -> Cue {
        Cue {
            frame: 2,
            sequence,
            kind,
        }
    }
    fn shot(source: u64, target: Option<Handle>, aim: i64) -> CueKind {
        CueKind::WeaponFired {
            burst_index: 0,
            port: None,
            source: Handle(source),
            source_template: 0,
            ability: 0,
            source_pose: pose(0),
            facing: 0,
            target,
            aim: pose(aim),
        }
    }
    #[test]
    fn illumination_never_substitutes_for_an_observable_attack_or_support_endpoint() {
        use crate::presentation::{AudioKey, AudioRule, audio_triggers};
        use engine_render_proto::fx::ChargePhase;
        let mask = FogView {
            observer: 0,
            allied_houses: 1,
            mode: FogMode::ShroudAndFog,
            min: [0, 0],
            width: 3,
            height: 1,
            cells: vec![2, 2, 0].into(),
        };
        let charge = |id| CueKind::Charge {
            source: Handle(id),
            source_template: 0,
            source_pose: pose(0),
            ability: 0,
            phase: ChargePhase::Started,
        };
        let assist = |id, receiver, x| CueKind::Assisted {
            source: Handle(id),
            source_template: 0,
            source_pose: pose(0),
            ability: 0,
            facing: 0,
            receiver: Handle(receiver),
            destination: pose(x),
        };
        let audio = [
            AudioRule {
                key: AudioKey::Charge(0),
                sound: 1,
            },
            AudioRule {
                key: AudioKey::Assist(0),
                sound: 2,
            },
            AudioRule {
                key: AudioKey::Weapon(0),
                sound: 3,
            },
        ];
        for view in [None, Some(&mask)] {
            let mut cues = vec![
                cue(0, charge(9)),
                cue(1, charge(1)),
                cue(2, assist(9, 2, 1)),
                cue(3, assist(1, 9, 1)),
                cue(4, assist(1, 2, 1)),
                cue(5, shot(1, Some(Handle(9)), 1)),
                cue(6, shot(1, Some(Handle(2)), 1)),
                cue(
                    7,
                    CueKind::UnitProduced {
                        entity: Handle(1),
                        template: 0,
                        factory: Handle(9),
                        pose: pose(0),
                    },
                ),
            ];
            if view.is_some() {
                cues.push(cue(8, assist(1, 2, 2)));
            }
            retain_feedback(
                &mut cues,
                &mut Vec::new(),
                &[entity(1), entity(2)],
                None,
                view,
                |_| true,
            );
            assert_eq!(cues.len(), 3);
            assert_eq!(
                audio_triggers(&cues, &audio)
                    .iter()
                    .map(|t| (t.sequence, t.sound))
                    .collect::<Vec<_>>(),
                [(0, 1), (1, 2), (2, 3)]
            );
        }
    }

    #[test]
    fn a_visible_casualty_does_not_disclose_an_unseen_or_reused_contact_source() {
        for source in [1, 3, (1u64 << 32) | 1] {
            let mut cues = vec![cue(
                0,
                CueKind::EntityDestroyed {
                    contact_source: Some(Handle(source)),
                    ability: None,
                    entity: Handle(2),
                    template: 0,
                    pose: Some(pose(0)),
                    warhead: None,
                },
            )];
            retain_feedback(
                &mut cues,
                &mut Vec::new(),
                &[entity(1), entity(2)],
                None,
                None,
                |_| true,
            );
            let CueKind::EntityDestroyed { contact_source, .. } = cues[0].kind else {
                unreachable!()
            };
            assert_eq!(contact_source, (source == 1).then_some(Handle(source)));
        }
    }

    #[test]
    fn cues_require_all_endpoints_and_ids_to_be_disclosable() {
        let view = FogView {
            observer: 0,
            allied_houses: 1,
            mode: FogMode::ShroudAndFog,
            min: [0, 0],
            width: 3,
            height: 1,
            cells: vec![2, 2, 1].into(),
        };
        let visible = [entity(1), entity(2)];
        let old = RenderFramePacket {
            observer: Some(0),
            frame: 1,
            entities: vec![entity(3), entity(5)],
            ..Default::default()
        };
        let mut cues = vec![
            cue(0, shot(1, Some(Handle(2)), 1)),
            cue(1, shot(1, Some(Handle(9)), 1)),
            cue(2, shot(1, None, 2)),
            cue(
                3,
                CueKind::ProjectileLaunched {
                    projectile: Handle(4),
                    template: 0,
                    source: Handle(1),
                    source_pose: pose(0),
                    source_facing: 0,
                    target: Some(Handle(2)),
                    pose: pose(0),
                    aim: pose(1).position,
                },
            ),
            cue(
                4,
                CueKind::ProjectileArrived {
                    contact_land: None,
                    projectile: Handle(4),
                    template: 0,
                    target: Some(Handle(2)),
                    pose: pose(1),
                },
            ),
            cue(
                5,
                CueKind::ProjectileArrived {
                    contact_land: None,
                    projectile: Handle(5),
                    template: 0,
                    target: None,
                    pose: pose(1),
                },
            ),
            cue(
                6,
                CueKind::EntityDestroyed {
                    contact_source: None,
                    ability: None,
                    entity: Handle(3),
                    template: 0,
                    pose: Some(pose(2)),
                    warhead: None,
                },
            ),
            cue(
                7,
                CueKind::DamageApplied {
                    hit: engine_render_proto::fx::Hit {
                        alerts_owner: true,
                        alerts_ally: false,
                        warhead: None,
                        previous: 10,
                        current: 9,
                        maximum: 10,
                    },
                    entity: Handle(3),
                    template: 0,
                    pose: Some(pose(1)),
                },
            ),
            cue(
                8,
                CueKind::UnitProduced {
                    entity: Handle(2),
                    template: 0,
                    pose: pose(1),
                    factory: Handle(9),
                },
            ),
            cue(
                9,
                CueKind::BlueprintPlaced {
                    factory: None,
                    entity: Handle(2),
                    template: 0,
                    pose: pose(2),
                },
            ),
        ];
        // An emitted marker may sound only with a currently disclosed handle,
        // the same template, and a visible point. An old frame is insufficient.
        let mut emitted = vec![];
        for (id, template, x) in [(1, 0, 1), (1, 0, 2), (1, 99, 1), (3, 0, 1)] {
            emitted.push(cue(
                emitted.len() as u32,
                CueKind::Emitted {
                    entity: Handle(id),
                    template,
                    pose: pose(x),
                },
            ));
        }
        retain_feedback(
            &mut emitted,
            &mut Vec::new(),
            &visible,
            Some(&old),
            Some(&view),
            |_| true,
        );
        assert_eq!(emitted.len(), 1);
        assert_eq!(emitted[0].sequence, 0);
        let mut placements = vec![
            cue(
                10,
                CueKind::BlueprintPlaced {
                    factory: Some(Handle(9)),
                    entity: Handle(2),
                    template: 0,
                    pose: pose(1),
                },
            ),
            cue(
                11,
                CueKind::BlueprintPlaced {
                    factory: Some(Handle(1)),
                    entity: Handle(2),
                    template: 0,
                    pose: pose(1),
                },
            ),
        ];
        retain_feedback(
            &mut placements,
            &mut Vec::new(),
            &visible,
            Some(&old),
            Some(&view),
            |_| true,
        );
        assert!(matches!(
            placements[0].kind,
            CueKind::BlueprintPlaced { factory: None, .. }
        ));
        assert!(matches!(
            placements[1].kind,
            CueKind::BlueprintPlaced {
                factory: Some(Handle(1)),
                ..
            }
        ));
        retain_feedback(
            &mut cues,
            &mut Vec::new(),
            &visible,
            Some(&old),
            Some(&view),
            |_| true,
        );
        assert_eq!(
            cues.iter().map(|cue| cue.sequence).collect::<Vec<_>>(),
            [0, 1, 2]
        );
        assert!(matches!(
            cues[0].kind,
            CueKind::WeaponFired {
                target: Some(Handle(2)),
                ..
            }
        ));
        assert!(matches!(
            cues[1].kind,
            CueKind::ProjectileLaunched {
                projectile: Handle(4),
                ..
            }
        ));
        assert!(matches!(
            cues[2].kind,
            CueKind::ProjectileArrived {
                projectile: Handle(4),
                ..
            }
        ));
    }

    #[test]
    fn transform_requires_prior_source_proof_and_visible_enemy_endpoints() {
        let view = FogView {
            observer: 0,
            allied_houses: 1,
            mode: FogMode::ShroudAndFog,
            min: [0, 0],
            width: 3,
            height: 1,
            cells: vec![2, 2, 0].into(),
        };
        let mut enemy = entity(3);
        enemy.identity = engine_render_proto::Identity::trusted(1);
        enemy.template_id = 4;
        let mut own = entity(4);
        own.template_id = 4;
        let mut target = entity(2);
        target.identity = engine_render_proto::Identity::trusted(1);
        target.template_id = 5;
        let mut transferred = entity(5);
        transferred.template_id = 5;
        let old = RenderFramePacket {
            observer: Some(0),
            frame: 1,
            fog: Some(view.clone()),
            entities: vec![enemy, own],
            ..Default::default()
        };
        let transform = |sequence, source, old_template, old_x, dest, new_x| {
            cue(
                sequence,
                CueKind::EntityTransformed {
                    old_entity: Some(Handle(source)),
                    old_template,
                    old_pose: Some(pose(old_x)),
                    new_entity: Handle(dest),
                    new_template: 5,
                    new_pose: pose(new_x),
                },
            )
        };
        let mut cues = vec![
            transform(0, 3, 4, 0, 2, 1),
            transform(1, 3, 4, 2, 2, 1),
            transform(2, 9, 4, 2, 5, 1),
            transform(3, 4, 4, 2, 5, 1),
            transform(4, 3, 4, 2, 5, 1),
            transform(5, 3, 99, 0, 2, 1),
            transform(6, 4, 4, 0, 5, 1),
        ];
        retain_feedback(
            &mut cues,
            &mut Vec::new(),
            &[target, transferred],
            Some(&old),
            Some(&view),
            |_| true,
        );
        assert_eq!(
            cues.iter().map(|cue| cue.sequence).collect::<Vec<_>>(),
            [0, 1]
        );
        for (cue, expected) in cues.iter().zip([target.handle, transferred.handle]) {
            assert!(matches!(cue.kind,
                CueKind::EntityTransformed { new_entity, .. } if expected == new_entity));
        }
        assert!(cues.iter().all(|cue| matches!(
            cue.kind,
            CueKind::EntityTransformed {
                old_entity: None,
                old_pose: None,
                ..
            }
        )));
        let mut wrong_observer = old.clone();
        wrong_observer.observer = Some(1);
        let mut cues = vec![transform(0, 3, 4, 0, 2, 1)];
        retain_feedback(
            &mut cues,
            &mut Vec::new(),
            &[target],
            Some(&wrong_observer),
            Some(&view),
            |_| true,
        );
        assert!(cues.is_empty());
        let mut hidden = vec![transform(0, 3, 4, 0, 2, 1)];
        retain_feedback(
            &mut hidden,
            &mut Vec::new(),
            &[target],
            Some(&old),
            Some(&view),
            |template| template != enemy.template_id,
        );
        assert!(
            hidden.is_empty(),
            "hidden source template must not be exposed"
        );
    }
}
