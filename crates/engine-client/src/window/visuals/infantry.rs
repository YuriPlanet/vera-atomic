// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Select client animation actions from visible state and the occupied surface.
use crate::{
    session::SessionHost,
    visuals::{VisualDef, VisualPose},
};
use engine_map::{CellCoord, SurfaceId, SurfaceNode};
use engine_render_proto::{Entity, Layer};
use engine_schema::LandType;
use std::collections::HashMap;

const CHUNK_SIDE: i32 = 64;

#[derive(Default)]
pub(super) struct WaterIndex {
    chunks: HashMap<(u16, i32, i32), Vec<[i32; 4]>>,
}

impl WaterIndex {
    pub fn new(host: &SessionHost, needed: bool) -> Self {
        let mut result = Self::default();
        if !needed {
            return result;
        }
        for span in host
            .rules()
            .surface_spans
            .iter()
            .filter(|span| span.land_type == LandType::Water)
        {
            let rect = [span.from.0, span.from.1, span.to.0, span.to.1];
            for y in span.from.1.div_euclid(CHUNK_SIDE)..=span.to.1.div_euclid(CHUNK_SIDE) {
                for x in span.from.0.div_euclid(CHUNK_SIDE)..=span.to.0.div_euclid(CHUNK_SIDE) {
                    result
                        .chunks
                        .entry((span.surface_id, x, y))
                        .or_default()
                        .push(rect);
                }
            }
        }
        result
    }

    fn contains(&self, surface: u16, cell: CellCoord) -> bool {
        self.chunks
            .get(&(
                surface,
                cell.x.div_euclid(CHUNK_SIDE),
                cell.y.div_euclid(CHUNK_SIDE),
            ))
            .is_some_and(|rects| {
                rects
                    .iter()
                    .any(|r| (r[0]..=r[2]).contains(&cell.x) && (r[1]..=r[3]).contains(&cell.y))
            })
    }
}

fn wet(host: Option<&SessionHost>, water: Option<&WaterIndex>, entity: &Entity) -> bool {
    if entity.layer != Layer::Ground {
        return false;
    }
    let Some(host) = host else {
        return false;
    };
    let cell = CellCoord {
        x: (entity.x >> 32) as i32,
        y: (entity.y >> 32) as i32,
    };
    let node = SurfaceNode {
        surface: SurfaceId(entity.surface_id),
        cell,
    };
    if let Some(terrain) = host.map().surface_cell(node) {
        return terrain.land_type == LandType::Water as u8;
    }
    if entity.surface_id == 0 {
        return false;
    }
    water.is_some_and(|index| index.contains(entity.surface_id, cell))
}

/// Reactions use only successive visible observations. Losing sight resets the clock.
pub(super) fn reaction(
    seq: &crate::visuals::InfantrySequence,
    now: u64,
    stance: (bool, Option<u64>),
    idle_since: u64,
    moving: Option<u64>,
    firing: Option<u64>,
) -> Option<VisualPose> {
    let duration = |action| seq.layout(action).map_or(0, |l| l.duration());
    let fire = firing
        .and_then(|start| now.checked_sub(start))
        .filter(|&elapsed| elapsed < duration(4).max(duration(29)));
    {
        let (prone, since) = stance;
        let age = since.map_or(now.saturating_add(duration(5).max(duration(7))), |start| {
            now.saturating_sub(start)
        });
        if prone {
            let down = duration(5);
            if age < down {
                return seq.action_pose(5, age);
            }
            if let Some(elapsed) = firing
                .filter(|&start| since.is_none_or(|change| start >= change))
                .and_then(|start| now.checked_sub(start))
                .filter(|&n| n < duration(8))
            {
                return seq.action_pose(8, elapsed);
            }
            return if let Some(start) = moving {
                seq.action_pose(6, (age - down).min(now.saturating_sub(start)))
            } else {
                seq.action_pose(2, age - down)
            };
        }
        if age < duration(7) {
            return seq.action_pose(7, age);
        }
    }
    let delay = u64::from(seq.idle_interval);
    if delay > 0 && moving.is_none() && fire.is_none() {
        let elapsed = now.saturating_sub(idle_since);
        let cycle = delay + duration(9).max(duration(10));
        let action = if elapsed / cycle % 2 == 1 && seq.layout(10).is_some() {
            10
        } else {
            9
        };
        let stage = (elapsed % cycle).checked_sub(delay)?;
        if stage < duration(action) {
            return seq.action_pose(usize::from(action), stage);
        }
    }
    None
}

pub(super) fn pose(
    host: Option<&SessionHost>,
    water: Option<&WaterIndex>,
    def: &VisualDef,
    entity: &Entity,
    now: u64,
    firing: Option<u64>,
    moving: Option<u64>,
) -> VisualPose {
    if let Some(&(action, _)) = def
        .action_tags
        .iter()
        .find(|(_, tag)| super::observe::has_tag(host, entity, *tag))
    {
        return VisualPose::Action {
            action,
            elapsed_frames: now,
        };
    }
    let uses_water = def.infantry.as_ref().is_some_and(|sequence| {
        [16, 17, 22]
            .into_iter()
            .any(|action| sequence.layout(action).is_some())
    });
    let base = def.pose_on_surface(now, firing, moving, uses_water && wet(host, water, entity));
    if let Some(seq) = &def.infantry
        && (seq.layout(38).is_some() || seq.layout(39).is_some())
        && let Some(host) = host
        && let Some(id) = engine_sim::EntityId::from_wire(entity.handle.0)
        && let Some((loading, loaded)) = host.sim().route_activity(id)
    {
        match base {
            VisualPose::Action { action: 0 | 1, .. } if loading.is_some() => {
                return seq
                    .action_pose(38, loading.unwrap_or_default())
                    .unwrap_or(base);
            }
            VisualPose::Action {
                action: 3,
                elapsed_frames,
            } if loaded => return seq.action_pose(39, elapsed_frames).unwrap_or(base),
            _ => {}
        }
    }
    base
}

pub(super) fn death_selection(
    host: Option<&SessionHost>,
    water: Option<&WaterIndex>,
    def: &VisualDef,
    entity: &Entity,
    warhead: Option<u32>,
) -> Option<(Option<u8>, u64)> {
    if let Some(layout) = warhead.and_then(|id| def.inf_death_warheads.get(&id)) {
        return Some((None, layout.duration()));
    }
    if let Some(sequence) = &def.infantry {
        let action = if sequence.layout(20).is_some() && wet(host, water, entity) {
            20
        } else {
            11
        };
        if let Some(layout) = sequence.layout(action) {
            return Some((Some(action), layout.duration()));
        }
    }
    def.inf_death.map(|layout| (None, layout.duration()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_map::{StaticMap, TerrainCell};
    use engine_render_proto::Handle;
    use engine_schema::compile_ini;
    use engine_sim::HouseSetup;

    fn entity(surface_id: u16) -> Entity {
        Entity {
            handle: Handle(1),
            x: 1_i64 << 31,
            y: 1_i64 << 31,
            z: 0,
            layer: Layer::Ground,
            surface_id,
            facing: 0,
            identity: engine_render_proto::Identity::trusted(0),
            template_id: 0,
            blueprint_pending: false,
            health: None,
            turret_facing: None,
            teleport_seq: None,
        }
    }

    #[test]
    fn posture_changes_play_transitions_only_when_observed() {
        let compiled = compile_ini("rules", "[Tag:Cover]\n[Entity:Actor]").unwrap();
        let raw = "[Visual:Actor]\nKind=SHP\nImage=x.shp\nPalette=x.pal\nSequence=Pose\nProneTag=Cover\n[Sequence:Pose]\nAction.Ready.Start=0\nAction.Down.Start=1\nAction.Up.Start=2\nAction.Crawl.Start=3\nAction.Prone.Start=4\nAction.FireProne.Start=5\n";
        let parse = |ini: &str| {
            crate::visuals::VisualConfig::compile("v", ini, &compiled.rules, &compiled.symbols)
        };
        assert!(parse(&raw.replace("Tag=Cover", "Tag=Unknown")).is_err());
        assert!(parse(&raw.replace("Action.Up.Start=2\n", "")).is_err());
        let cfg = parse(raw).unwrap();
        let seq = cfg.definition(0).unwrap().infantry.as_ref().unwrap();
        let check = |stance, moving, fire| match reaction(seq, 10, stance, 0, moving, fire) {
            Some(VisualPose::Action { action, .. }) => Some(action),
            _ => None,
        };
        assert_eq!(check((true, Some(10)), None, Some(10)), Some(5));
        assert_eq!(check((false, Some(10)), None, Some(10)), Some(7));
        assert_eq!(check((true, Some(10)), None, None), Some(5));
        assert_eq!(check((true, None), None, None), Some(2));
        assert_eq!(check((true, None), Some(9), None), Some(6));
        assert_eq!(check((true, None), None, Some(10)), Some(8));
        assert_eq!(check((false, Some(10)), None, None), Some(7));
        assert_eq!(check((false, None), None, None), None);
    }

    #[test]
    fn deployed_sequence_aims_at_each_committed_point_then_holds_the_last_bearing() {
        use engine_render_proto::fx::{Cue, CueKind, Point, Pose};
        let compiled = compile_ini("rules", "[Entity:Actor]").unwrap();
        let cfg=crate::visuals::VisualConfig::compile("v",
        "[Visual:Actor]\nKind=SHP\nImage=x.shp\nPalette=x.pal\nSequence=Pose\n[Sequence:Pose]\nAction.Deployed.Start=292\nAction.DeployedFire.Start=315\nAction.DeployedFire.Stride=6\nAction.DeployedFire.Frames=6",
        &compiled.rules,&compiled.symbols).unwrap();
        let mut animation = super::super::animation::Animation::default();
        let actor = entity(0);
        let origin = Pose {
            position: Point {
                x: actor.x,
                y: actor.y,
                z: 0,
            },
            layer: actor.layer,
            surface_id: 0,
        };
        for (i, (dx, dy)) in [
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
            (-1, -1),
            (0, -1),
            (1, -1),
        ]
        .into_iter()
        .enumerate()
        {
            let start = i as u64 * 7;
            let cue = Cue {
                frame: start,
                sequence: 0,
                kind: CueKind::WeaponFired {
                    port: None,
                    source: actor.handle,
                    source_template: 0,
                    ability: 0,
                    source_pose: origin,
                    facing: 0,
                    target: None,
                    aim: Pose {
                        position: Point {
                            x: actor.x + dx,
                            y: actor.y + dy,
                            z: 0,
                        },
                        ..origin
                    },
                },
            };
            for elapsed in 0..=6 {
                let now = start + elapsed;
                animation.begin(now, Some(&cfg));
                if elapsed == 0 {
                    animation.capture(&cfg, &cue, now, true, None, None);
                }
                let sample = animation.sample(&cfg, actor, now, None);
                let expected = i as u16 * 8192;
                assert_eq!(sample.entity.facing, expected);
                assert_eq!(animation.muzzle_facing(&cfg, &cue, now), Some(expected));
                let def = cfg.definition(0).unwrap();
                let VisualPose::Action {
                    action,
                    elapsed_frames,
                } = def.pose(now, sample.firing_since)
                else {
                    panic!()
                };
                assert_eq!(action, if elapsed < 6 { 29 } else { 28 });
                let seq = def.infantry.as_ref().unwrap();
                let slot = (13 - i) % 8;
                let frame = if elapsed < 6 {
                    315 + slot * 6 + elapsed as usize
                } else {
                    292 + slot
                };
                assert_eq!(
                    seq.frame(seq.layout(action).unwrap(), expected, elapsed_frames),
                    Some(frame as u32)
                );
                animation.finish(now);
            }
        }
    }

    #[test]
    fn water_uses_the_actual_surface_and_never_water_beneath_a_deck() {
        let rules = compile_ini("rules.ini", "[Entity:Scout]\n[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=0,0\nTo=0,0\nHeight=1\nLandType=Clear\n[SurfaceSpan:Pool]\nSurfaceId=8\nFrom=0,0\nTo=0,0\nHeight=2\nLandType=Water\n").unwrap();
        let map = StaticMap::from_cells(
            (0..2)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                            land_type: LandType::Water as u8,
                        },
                    )
                })
                .collect(),
        )
        .unwrap();
        let host = SessionHost::new(
            map,
            rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            vec![],
        )
        .unwrap();
        let water = WaterIndex::new(&host, true);
        assert!(WaterIndex::new(&host, false).chunks.is_empty());
        assert!(water.contains(8, CellCoord { x: 0, y: 0 }));
        assert!(!water.contains(7, CellCoord { x: 0, y: 0 }));
        assert!(!water.contains(8, CellCoord { x: 1, y: 0 }));
        assert!(wet(Some(&host), Some(&water), &entity(0)));
        assert!(!wet(Some(&host), Some(&water), &entity(7)));
        assert!(wet(Some(&host), Some(&water), &entity(8)));
        assert!(!wet(Some(&host), Some(&water), &entity(9)));
        let mut airborne = entity(0);
        airborne.layer = Layer::Air;
        assert!(!wet(Some(&host), Some(&water), &airborne));

        let text = "[Visual:Scout]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nSequence=Rig\n[Sequence:Rig]\nAction.Ready.Start=0\nMove.Start=1\nMove.Frames=2\nFire.Start=3\nFire.Frames=4\nInfDeath.Start=7\nInfDeath.Frames=2\nAction.WetDie1.Start=9\nAction.WetDie1.Frames=3\nAction.WetDie1.Ticks=2\n";
        let config = crate::visuals::VisualConfig::compile(
            "visuals.ini",
            text,
            host.rules(),
            host.symbols(),
        )
        .unwrap();
        let def = config
            .definition(host.symbols().template("Scout").unwrap().0)
            .unwrap();
        assert_eq!(
            def.pose_on_surface(11, Some(10), None, true),
            VisualPose::Firing { elapsed_frames: 1 }
        );
        assert_eq!(
            def.pose_on_surface(11, None, Some(10), true),
            VisualPose::Moving { elapsed_frames: 1 }
        );
        assert_eq!(
            death_selection(Some(&host), Some(&water), def, &entity(0), None),
            Some((Some(20), 6))
        );

        // Exercise the same surface choice through scene construction and the
        // death-cue lifetime, using synthetic SHP frames and no game assets.
        use engine_render_proto::{
            RenderFramePacket,
            fx::{Cue, CueKind, Point, Pose},
        };
        let scene_text = text.replace("unit.shp", "practice.shp").replace("unit.pal", "practice.pal")
            .replace("Action.Ready.Start=0\n", "Action.Ready.Start=0\nAction.Tread.Start=2\nAction.Tread.Stride=0\nAction.Swim.Start=3\nAction.Swim.Stride=0\nAction.WetAttack.Start=4\nAction.WetAttack.Stride=0\n");
        let config = crate::visuals::VisualConfig::compile(
            "visual.ini",
            &scene_text,
            host.rules(),
            host.symbols(),
        )
        .unwrap();
        let mut scene = super::super::SceneVisuals::load(
            config,
            &super::super::runtime_tests::Practice,
            host.map().bounds(),
        )
        .unwrap();
        let mut actor = entity(0);
        actor.template_id = host.symbols().template("Scout").unwrap().0;
        actor.teleport_seq = Some(0);
        let packet = |frame, entities| RenderFramePacket {
            frame,
            entities,
            ..Default::default()
        };
        scene
            .update_with_terrain(&packet(1, vec![actor]), &[], &[], None, Some(&host))
            .unwrap();
        let selected = scene
            .sprites
            .instances
            .iter()
            .find(|item| item.primary)
            .unwrap()
            .frame
            .clone();
        let (config, assets) = scene.assets.as_mut().unwrap();
        let tread = assets
            .resolve_frame(
                config,
                &actor,
                VisualPose::Action {
                    action: 16,
                    elapsed_frames: 1,
                },
            )
            .unwrap()
            .frame;
        assert!(std::sync::Arc::ptr_eq(&selected, &tread));
        actor.x += 1_i64 << 29;
        scene
            .update_with_terrain(&packet(2, vec![actor]), &[], &[], None, Some(&host))
            .unwrap();
        let selected = scene
            .sprites
            .instances
            .iter()
            .find(|item| item.primary)
            .unwrap()
            .frame
            .clone();
        let (config, assets) = scene.assets.as_mut().unwrap();
        let swim = assets
            .resolve_frame(
                config,
                &actor,
                VisualPose::Action {
                    action: 17,
                    elapsed_frames: 0,
                },
            )
            .unwrap()
            .frame;
        assert!(std::sync::Arc::ptr_eq(&selected, &swim));
        let at = Pose {
            position: Point {
                x: actor.x,
                y: actor.y,
                z: actor.z,
            },
            layer: actor.layer,
            surface_id: actor.surface_id,
        };
        let fire = Cue {
            frame: 3,
            sequence: 0,
            kind: CueKind::WeaponFired {
                port: None,
                source: actor.handle,
                source_template: actor.template_id,
                ability: 0,
                source_pose: at,
                facing: actor.facing,
                target: None,
                aim: at,
            },
        };
        scene
            .update_with_terrain(&packet(3, vec![actor]), &[fire], &[], None, Some(&host))
            .unwrap();
        let selected = scene
            .sprites
            .instances
            .iter()
            .find(|item| item.primary)
            .unwrap()
            .frame
            .clone();
        let (config, assets) = scene.assets.as_mut().unwrap();
        let attack = assets
            .resolve_frame(
                config,
                &actor,
                VisualPose::Action {
                    action: 22,
                    elapsed_frames: 0,
                },
            )
            .unwrap()
            .frame;
        assert!(std::sync::Arc::ptr_eq(&selected, &attack));
        let cue = Cue {
            frame: 4,
            sequence: 0,
            kind: CueKind::EntityDestroyed {
                ability: None,
                entity: actor.handle,
                template: actor.template_id,
                pose: Some(at),
                warhead: None,
            },
        };
        for frame in 4..10 {
            scene
                .update_with_terrain(
                    &packet(frame, vec![]),
                    if frame == 4 {
                        std::slice::from_ref(&cue)
                    } else {
                        &[]
                    },
                    &[],
                    None,
                    Some(&host),
                )
                .unwrap();
            assert!(
                scene
                    .sprites
                    .instances
                    .iter()
                    .any(|item| item.entity == actor.handle),
                "wet death disappeared at {frame}"
            );
        }
        scene
            .update_with_terrain(&packet(10, vec![]), &[], &[], None, Some(&host))
            .unwrap();
        assert!(
            !scene
                .sprites
                .instances
                .iter()
                .any(|item| item.entity == actor.handle)
        );
        assert_eq!(
            death_selection(Some(&host), Some(&water), def, &entity(7), None),
            Some((None, 2))
        );
        let only_wet = text.replace("InfDeath.Start=7\nInfDeath.Frames=2\n", "");
        let scene_wet = only_wet
            .replace("unit.shp", "practice.shp")
            .replace("unit.pal", "practice.pal");
        let config = crate::visuals::VisualConfig::compile(
            "visual.ini",
            &scene_wet,
            host.rules(),
            host.symbols(),
        )
        .unwrap();
        let mut dry_scene = super::super::SceneVisuals::load(
            config,
            &super::super::runtime_tests::Practice,
            host.map().bounds(),
        )
        .unwrap();
        let mut dry = entity(7);
        dry.template_id = host.symbols().template("Scout").unwrap().0;
        dry_scene
            .update_with_terrain(&packet(1, vec![dry]), &[], &[], None, Some(&host))
            .unwrap();
        let dry_cue = Cue {
            frame: 2,
            sequence: 0,
            kind: CueKind::EntityDestroyed {
                ability: None,
                entity: dry.handle,
                template: dry.template_id,
                pose: Some(Pose {
                    position: Point {
                        x: dry.x,
                        y: dry.y,
                        z: dry.z,
                    },
                    layer: dry.layer,
                    surface_id: dry.surface_id,
                }),
                warhead: None,
            },
        };
        dry_scene
            .update_with_terrain(&packet(2, vec![]), &[dry_cue], &[], None, Some(&host))
            .unwrap();
        assert!(
            !dry_scene
                .sprites
                .instances
                .iter()
                .any(|item| item.entity == dry.handle)
        );
        let config = crate::visuals::VisualConfig::compile(
            "visuals.ini",
            &only_wet,
            host.rules(),
            host.symbols(),
        )
        .unwrap();
        let def = config
            .definition(host.symbols().template("Scout").unwrap().0)
            .unwrap();
        assert_eq!(
            death_selection(Some(&host), Some(&water), def, &entity(7), None),
            None
        );
        assert_eq!(
            death_selection(Some(&host), Some(&water), def, &entity(0), None),
            Some((Some(20), 6))
        );
    }

    #[test]
    fn visible_tag_selects_authored_action_in_the_scene() {
        use crate::visuals::{VisualConfig, VisualPose};
        use engine_math::SimFixed;
        use engine_sim::{Command, HouseId, Position};
        let compiled =
            compile_ini("rules.ini", "[Tag:Perform]\n[Entity:Scout]\nTags=Perform\n").unwrap();
        let template = compiled.symbols.template("Scout").unwrap();
        let map = StaticMap::from_cells(vec![(
            CellCoord { x: 0, y: 0 },
            TerrainCell {
                ramp: 0,
                height: 0,
                blocked: false,
                edges: 15,
                land_type: 0,
            },
        )])
        .unwrap();
        let host = SessionHost::new(
            map,
            compiled,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            vec![Command::Spawn {
                template,
                house: HouseId(0),
                position: Position {
                    x: SimFixed::from_bits(1_i64 << 31),
                    y: SimFixed::from_bits(1_i64 << 31),
                },
            }],
        )
        .unwrap();
        let text = "[Visual:Scout]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nSequence=Rig\nActionTag.Cheer=Perform\n[Sequence:Rig]\nAction.Ready.Start=0\nAction.Ready.Stride=0\nAction.Cheer.Start=1\nAction.Cheer.Stride=0\n";
        let config =
            VisualConfig::compile("visual.ini", text, host.rules(), host.symbols()).unwrap();
        let entity = host.snapshot().entities[0];
        assert_eq!(
            pose(
                Some(&host),
                None,
                config.definition(template.0).unwrap(),
                &entity,
                1,
                None,
                None
            ),
            VisualPose::Action {
                action: 32,
                elapsed_frames: 1
            }
        );
        let mut scene = super::super::SceneVisuals::load(
            config,
            &super::super::runtime_tests::Practice,
            host.map().bounds(),
        )
        .unwrap();
        let frame = host.snapshot();
        scene
            .update_with_terrain(&frame, &[], &Vec::<Option<i64>>::new(), None, Some(&host))
            .unwrap();
        let selected = scene
            .sprites
            .instances
            .iter()
            .find(|sprite| sprite.entity == entity.handle && sprite.primary)
            .unwrap()
            .frame
            .clone();
        let (config, assets) = scene.assets.as_mut().unwrap();
        let expected = assets
            .resolve_frame(
                config,
                &entity,
                VisualPose::Action {
                    action: 32,
                    elapsed_frames: frame.frame,
                },
            )
            .unwrap()
            .frame;
        assert!(std::sync::Arc::ptr_eq(&selected, &expected));
    }
}
