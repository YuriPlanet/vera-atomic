// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::fx::CueKind;

#[test]
#[ignore = "requires the local retail YR assets and offscreen adapter"]
fn retail_skirmish_lasher_has_one_integrated_gun_through_rotation_and_firing() {
    let mut w = World::alamo();
    w.host.enable_presentation();
    let tank = beams::spawn(&mut w, "LTNK", PLAYER, [5, 5]);
    let actor = Handle(tank.to_wire());
    w.frame = w.host.snapshot_for(PLAYER, None);
    let body = w.frame.entities.iter().find(|e| e.handle == actor).unwrap();
    w.camera.center = crate::project_entity(body);
    w.camera.center[1] -= 12.;
    w.camera.size = [448., 320.];
    w.camera.zoom = 4.;
    let capture = std::env::var_os("VERA_TEST_ARTIFACT_DIR").is_some();
    let mut poses = std::collections::BTreeSet::new();
    let base = w.frame.frame;
    for step in 0..8u16 {
        w.frame.frame = base + u64::from(step);
        w.frame
            .entities
            .iter_mut()
            .find(|e| e.handle == actor)
            .unwrap()
            .turret_facing = Some(step * 8192);
        w.visuals
            .update_with_terrain(&w.frame, &[], &[], Some(&w.index), Some(&w.host))
            .unwrap();
        let mut pieces = w
            .visuals
            .sprites
            .instances
            .iter()
            .filter(|s| s.entity == actor);
        assert_eq!(
            pieces
                .clone()
                .filter(|s| s.frame.projected_shadow())
                .count(),
            2,
            "hull + one mount shadow"
        );
        assert_eq!(
            pieces.clone().filter(|s| s.pickable).count(),
            2,
            "hull + one pickable mount"
        );
        let turret = pieces.find(|s| s.pickable && !s.primary).unwrap();
        poses.insert(turret.frame.rgba().to_vec());
        check_receiver(&w, actor, step);
        if capture {
            let pixels = w.render_scene();
            capture::png("lasher", &format!("view-{step}"), [448, 320], &pixels);
        }
    }
    assert_eq!(
        poses.len(),
        8,
        "all turret directions must reach the renderer"
    );
    // Return to the authoritative session for a real weapon discharge.
    let command = Command::ForceAttack {
        house: PLAYER,
        entities: vec![tank],
        target: AbilityTarget::Cell(cell(w.anchor.x + 8, w.anchor.y + 5)),
    };
    let mut shot = None;
    let mut kicked = false;
    for i in 0..130 {
        w.host
            .step(if i == 8 {
                std::slice::from_ref(&command)
            } else {
                &[]
            })
            .unwrap();
        if i < 8 {
            continue;
        }
        w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
        let cues = &w.frame.transient_fx.cues;
        if cues
            .iter()
            .any(|c| matches!(c.kind,CueKind::WeaponFired{source,..}if source==actor))
        {
            shot = Some(i);
        }
        w.visuals
            .update_with_terrain(&w.frame, cues, &[], Some(&w.index), Some(&w.host))
            .unwrap();
        if let Some(start) = shot {
            assert_eq!(
                w.visuals
                    .sprites
                    .instances
                    .iter()
                    .filter(|p| p.entity == actor && p.pickable)
                    .count(),
                2
            );
            let rock = w
                .visuals
                .body_samples
                .iter()
                .find(|s| s.entity.handle == actor && !s.turret)
                .and_then(|s| s.rock)
                .map(|(_, v)| v)
                .unwrap_or_default();
            kicked |= rock != [0; 2];
            if capture && i == start {
                let pixels = w.render_scene();
                capture::png("lasher", "fire", [448, 320], &pixels);
            }
            if i >= start + 6 {
                break;
            }
        }
    }
    assert!(
        shot.is_some() && kicked,
        "the integrated gun must keep the real shot and hull reaction"
    );
}

// Compare exactly at the original depth-tested pixels, before any AA.
// Moving parts deliberately do not own static depth, so a later projected
// mask must never be able to darken the hull or gun.
fn check_receiver(w: &World, actor: Handle, step: u16) {
    let render = |included: bool, shadows: bool| {
        let scene = crate::sprite::SpriteScene {
            instances: w
                .visuals
                .sprites
                .instances
                .iter()
                .filter(|p| {
                    included && p.entity == actor && (shadows || !p.frame.projected_shadow())
                })
                .cloned()
                .collect(),
        };
        let frame = RenderFramePacket::default();
        let mut geom = geometry::build_with_sprites(
            &w.camera,
            &w.index,
            &w.terrain,
            (&frame, &[], &scene),
            &Default::default(),
            None,
            &[],
        );
        geom.vxl_fxaa = false;
        w.gpu.render(&w.camera, &w.terrain, &geom)
    };
    let floor = render(false, false);
    let tank = render(true, false);
    let composite = render(true, true);
    let mut body = 0;
    let mut shadow = 0;
    let mut leaked = 0;
    for ((empty, unit), shaded) in floor
        .as_chunks::<4>()
        .0
        .iter()
        .zip(tank.as_chunks::<4>().0)
        .zip(composite.as_chunks::<4>().0)
    {
        if unit != empty {
            body += 1;
            leaked += usize::from(unit != shaded);
        } else if unit != shaded {
            shadow += 1;
        }
    }
    eprintln!("turret {step} body={body} floor shadow={shadow} covered body={leaked}");
    assert_eq!(
        leaked, 0,
        "projected mask painted over an opaque vehicle at heading {step}"
    );
    assert!(
        body > 3000 && shadow > 20,
        "missing vehicle or ground shadow at heading {step}"
    );
}
