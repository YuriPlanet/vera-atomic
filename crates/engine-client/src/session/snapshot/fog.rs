// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Observer-local cell snapshots and conservative transient disclosure.
use super::SessionHost;
use engine_map::CellCoord;
use engine_render_proto::{
    Entity, Handle, RenderFramePacket,
    fog::{FogCell, FogMode, FogView},
    fx::{Cue, CueKind, Point, Pose},
};
use engine_sim::HouseId;
use std::collections::BTreeSet;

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

fn point_visible(view: &FogView, point: Point) -> bool {
    let x = point.x >> 32;
    let y = point.y >> 32;
    i32::try_from(x)
        .ok()
        .zip(i32::try_from(y).ok())
        .is_some_and(|(x, y)| view.get(x, y) == FogCell::Visible)
}
fn pose_visible(view: &FogView, pose: Pose) -> bool {
    point_visible(view, pose.position)
}

/// Disclose a cue only when all identities and all points can be observed now.
pub(super) fn retain_cues(
    cues: &mut Vec<Cue>,
    entities: &[Entity],
    previous: Option<&RenderFramePacket>,
    view: &FogView,
    allow_old: impl Fn(&Entity) -> bool,
) {
    if cues.is_empty() {
        return;
    }
    let current: BTreeSet<_> = entities.iter().map(|entity| entity.handle).collect();
    let old: BTreeSet<_> = previous
        .into_iter()
        .flat_map(|frame| &frame.entities)
        .filter(|entity| allow_old(entity))
        .map(|entity| entity.handle)
        .collect();
    let destroyed: BTreeSet<_> = cues
        .iter()
        .filter_map(|cue| match cue.kind {
            CueKind::EntityDestroyed {
                entity,
                pose: Some(pose),
                ..
            } if old.contains(&entity) && pose_visible(view, pose) => Some(entity),
            _ => None,
        })
        .collect();
    let known = |id: Handle| current.contains(&id) || destroyed.contains(&id);
    let target_known = |target: Option<Handle>| target.is_none_or(known);
    let launched: BTreeSet<_> = cues
        .iter()
        .filter_map(|cue| match cue.kind {
            CueKind::ProjectileLaunched {
                projectile,
                source,
                source_pose,
                pose,
                aim,
                target,
                ..
            } if known(source)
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
        | CueKind::DamageApplied { entity, pose, .. } => {
            known(entity) && pose.is_some_and(|pose| pose_visible(view, pose))
        }
        CueKind::UnitProduced {
            entity,
            factory,
            pose,
            ..
        } => known(entity) && known(factory) && pose_visible(view, pose),
        CueKind::BlueprintPlaced { entity, pose, .. } => known(entity) && pose_visible(view, pose),
    });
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
            house: 0,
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
            source: Handle(source),
            source_template: 0,
            weapon_slot: 0,
            weapon_index: 0,
            ability: 0,
            source_pose: pose(0),
            facing: 0,
            target,
            aim: pose(aim),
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
                    projectile: Handle(4),
                    template: 0,
                    target: Some(Handle(2)),
                    pose: pose(1),
                },
            ),
            cue(
                5,
                CueKind::ProjectileArrived {
                    projectile: Handle(5),
                    template: 0,
                    target: None,
                    pose: pose(1),
                },
            ),
            cue(
                6,
                CueKind::EntityDestroyed {
                    entity: Handle(3),
                    template: 0,
                    pose: Some(pose(2)),
                    warhead: None,
                },
            ),
            cue(
                7,
                CueKind::DamageApplied {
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
                    entity: Handle(2),
                    template: 0,
                    pose: pose(2),
                },
            ),
        ];
        retain_cues(&mut cues, &visible, Some(&old), &view, |_| true);
        assert_eq!(
            cues.iter().map(|cue| cue.sequence).collect::<Vec<_>>(),
            [0, 3, 4]
        );
    }
}
