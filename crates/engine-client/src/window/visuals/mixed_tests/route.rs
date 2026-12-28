// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Use the same sessions and recordings as the geometry comparison.
use super::*;
use crate::session::SessionHost;
use engine_map::theater::Biomes;
use engine_sim::{Command, EntityId, HouseId};

pub(super) fn cross(
    scene: &mut SceneVisuals,
    host: &mut SessionHost,
    index: &TerrainIndex,
    id: EntityId,
    biomes: &Biomes,
) {
    let initial = host.sim().position(id).unwrap();
    assert!(initial.cell_floor().x < 5);
    let mut visited = BTreeSet::new();
    let destination = CellCoord { x: 27, y: 3 };
    let mut arrived = false;
    // Keep the first order and its 64-tick observation. Continue across the
    // rest of the strip. Both maps must produce the same replay hash stream.
    for tick in 0..=2048 {
        let frame = host.snapshot();
        assert_eq!(
            scene
                .update_with_terrain(
                    &frame,
                    &frame.transient_fx.cues,
                    &[],
                    Some(index),
                    Some(host)
                )
                .unwrap(),
            0
        );
        let position = host.sim().position(id).unwrap();
        let cell = position.cell_floor();
        let profile = &biomes[&cell];
        let mut instances = scene
            .sprites
            .instances
            .iter()
            .filter(|item| item.entity.0 == id.to_wire() && item.primary);
        let body = instances.next().expect("missing moving body");
        assert!(instances.next().is_none(), "duplicate body at {cell:?}");
        assert!(
            body.opacity > 0.
                && body
                    .frame
                    .rgba()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[3] > 0),
            "transparent mover at {cell:?} in {profile}, tick {tick}"
        );
        if visited.insert(profile) {
            eprintln!("mixed-map route entered {profile} at {cell:?} on tick {tick}");
        }
        if tick == 0 && biomes.values().any(|name| name != profile) {
            verify_derrick(scene, &frame);
        }
        if cell == destination {
            arrived = true;
            break;
        }
        if tick == 64 {
            assert_ne!(initial, position);
        }
        let order = match tick {
            0 => Some(CellCoord { x: 9, y: 3 }),
            64 => Some(destination),
            _ => None,
        }
        .map(|target| Command::Move {
            house: HouseId(0),
            entities: vec![id],
            target,
            append: false,
        });
        host.step(order.as_slice()).unwrap();
    }
    assert!(arrived, "mover stopped at {:?}", host.sim().position(id));
    assert_eq!(visited, biomes.values().collect::<BTreeSet<_>>());
}

fn verify_derrick(scene: &mut SceneVisuals, frame: &RenderFramePacket) {
    let (cfg, assets) = scene.assets.as_mut().unwrap();
    // The derrick straddles two biomes. The explicit override of its anchor
    // owns the whole object, including the mounted components.
    let unit = frame
        .entities
        .iter()
        .find(|e| e.x >> 32 == 14 && e.y >> 32 == 5)
        .unwrap();
    let (local, _scope) = assets.at(cfg, 14, 5);
    assert_eq!(
        local.definition(unit.template_id).unwrap().palette,
        "unitsno.pal"
    );
    let layers = local.layers(unit.template_id);
    assert!(layers.iter().any(|l| l.visual.palette == "unitsno.pal"));
    assert!(
        scene
            .sprites
            .instances
            .iter()
            .any(|p| p.entity == unit.handle && p.primary && p.opacity > 0.)
    );
}
