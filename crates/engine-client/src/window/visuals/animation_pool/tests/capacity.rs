// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::window::visuals::runtime_tests::entity;

#[test]
fn a_live_attachment_and_an_arrival_share_the_last_slot_and_recover() {
    let text =
        format!("{CONFIG}[AnimationBinding:Ring]\nTrigger=Attached\nSubject=Tank\nAnimList=Hit\n");
    let (config, mut assets, bounds, shell, tank) = fixture(&text);
    for open in 0..=2 {
        let mut pool = Pool::default();
        for id in 0..MAX_ANIMATIONS - open {
            assert_eq!(pool.emit(0, 0, [0.; 3], id as u32), 0);
        }
        let mut packet = RenderFramePacket {
            entities: vec![entity(7, tank, 0, 0)],
            ..Default::default()
        };
        for now in [1, 2] {
            packet.frame = now;
            let event = Cue {
                frame: now,
                sequence: 0,
                kind: CueKind::ProjectileArrived {
                    contact_land: None,
                    projectile: Handle(10),
                    template: shell,
                    pose: pose(0, 0),
                    target: None,
                },
            };
            let mut scene = SpriteScene::default();
            let observation = pool.begin(&config, &packet, None);
            let refused = pool
                .update(
                    &config,
                    &mut assets,
                    &mut scene,
                    Input {
                        observation,
                        cues: &[event],
                        muzzles: &BTreeMap::new(),
                        bounds: Some(bounds),
                    },
                )
                .unwrap();
            assert_eq!(refused, if now == 1 { 2 - open } else { 0 });
            assert_eq!(pool.replaces(&event), now == 2 || open == 2);
            let attached = pool
                .instances
                .iter()
                .filter(|a| a.attached.is_some())
                .count();
            assert_eq!(attached, usize::from(now == 2 || open > 0));
            // A successfully admitted hit from frame one lasts through frame two.
            let survivors = 2 + usize::from(open == 2);
            assert_eq!(
                pool.len(),
                if now == 1 { MAX_ANIMATIONS } else { survivors }
            );
            assert_eq!(scene.instances.len(), pool.len());
        }
    }
}

#[test]
fn static_beam_refusal_counts_only_live_requests_and_never_draws_a_marker() {
    let text = "[BeamVisual:Line]\nKind=Electric\nFollowSource=no\nHouseColor=no\n\
                [StaticBeam:Tank]\nStyle=Line\nFrom=-128,0,120\nTo=128,0,120\n";
    let (config, _, bounds, _, tank) = fixture(text);
    let mut view = SceneVisuals::load(config, &Source, Some(bounds)).unwrap();
    let mut frame = RenderFramePacket::default();
    for step in 0..=2 {
        let count = MAX_ACTIVE_EFFECTS - 1 + step;
        frame.frame = step as u64;
        frame.entities = (1..=count).map(|i| entity(i as u64, tank, 0, 0)).collect();
        let mut pending = entity(1 + count as u64, tank, 0, 0);
        pending.blueprint_pending = true;
        frame.entities.push(pending);
        let refused = view.update(&frame, &[], &[]).unwrap();
        assert_eq!(refused, count.saturating_sub(MAX_ACTIVE_EFFECTS));
        assert_eq!(view.frame_beams.len(), count.min(MAX_ACTIVE_EFFECTS));
        assert_eq!(view.hidden_entities().len(), count + 1);
        assert!(view.sprites.instances.is_empty());
    }
}
