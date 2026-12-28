// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! src/infantry.cpp::Take_Damage (NotHuman, InfDeath=10), src/anim.cpp::Middle
//! and src/smudtype.cpp::Can_Place_Here (existing smudges and overlays).
use super::*;
use crate::sprite::SpriteFrame;
use engine_map::{SurfaceId, SurfaceNode};
use engine_schema::{RuleKind, SurfaceMask};

pub(super) struct Battering {
    pub art: Vec<Arc<SpriteFrame>>,
    pub mark_name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Case {
    Dog,
    Open,
    Burned(u64),
    Ore,
}

pub(super) fn promote(w: &mut World, actor: EntityId) {
    // Set up experience through the trusted scenario command. Promotion and
    // combat still use the pack's CounterChanged events and weapon selection.
    let target = ScopeTarget::Entity(actor);
    let goal = 6 * counter(&w.host, target, "Economy_StandardPrice");
    w.host
        .step(&[Command::AddCounter {
            target,
            counter: w.host.symbols().counter("Rank_Experience").unwrap(),
            delta: goal - counter(&w.host, target, "Rank_Experience"),
        }])
        .unwrap();
}

pub(super) fn ore(w: &World) -> [i32; 2] {
    let mut at = None;
    let map = w.host.map();
    let open = |cell| {
        map.is_playable(cell) == Some(true)
            && map
                .cell(cell)
                .is_some_and(|tile| !tile.blocked && tile.ramp == 0)
            && !w.host.sim().debug_node_occupied(SurfaceNode {
                cell,
                surface: SurfaceId(0),
            })
    };
    w.host.sim().visit_tile_resources(|r| {
        let from = cell(r.cell.x - 1, r.cell.y);
        let offset = [r.cell.x - w.anchor.x, r.cell.y - w.anchor.y];
        if at.is_none()
            && r.amount > 0
            && offset[0].abs() + offset[1].abs() > 20
            && open(from)
            && open(r.cell)
            && map.can_cross_surfaces(from, r.cell, SurfaceMask::GROUND.0)
        {
            at = Some(offset);
        }
    });
    at.expect("missing walkable ore and adjacent melee cell")
}

impl Battering {
    pub(super) fn fight(&self, w: &mut World, attacker: EntityId, at: [i32; 2], case: Case) -> u64 {
        let symbols = w.host.symbols();
        let elite = symbols.tag("Rank_Elite").unwrap();
        let ranked = matches!(case, Case::Burned(_));
        assert_eq!(
            w.host.sim().has_tag(ScopeTarget::Entity(attacker), elite),
            ranked
        );
        // Punch and PunchE use the same Battering hit in the standard table.
        // The pack shares Punch across the rank-dependent stat modifiers.
        let punch = symbols.ability("Punch").unwrap().0;
        let battering = symbols
            .iter()
            .find(|s| s.kind == RuleKind::Warhead && s.name == "Battering")
            .unwrap()
            .id;
        let victim = match case {
            Case::Dog => "ADOG",
            Case::Open => "E2",
            Case::Burned(_) | Case::Ore => "ENGINEER",
        };
        let target = beams::spawn(w, victim, OPPONENT, at);
        let handle = Handle(target.to_wire());
        let site = (w.anchor.x + at[0], w.anchor.y + at[1]);
        w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
        sample(w);
        let seen = *w
            .frame
            .entities
            .iter()
            .find(|e| e.handle == handle && e.identity.identified())
            .unwrap();
        let command = [Command::ForceAttack {
            house: PLAYER,
            entities: vec![attacker],
            target: AbilityTarget::Entity(target),
        }];
        let mut killed = None;
        let (mut starts, mut stops) = (0, 0);
        for tick in 0..196 {
            w.host.step(if tick == 0 { &command } else { &[] }).unwrap();
            w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
            let now = w.frame.frame;
            for cue in &w.frame.transient_fx.cues {
                if let CueKind::EntityDestroyed {
                    entity,
                    pose,
                    warhead,
                    ..
                } = cue.kind
                    && entity == handle
                {
                    assert!(killed.is_none(), "duplicate {case:?} death");
                    assert_eq!((cue.frame, warhead), (now, Some(battering)));
                    let p = pose.unwrap().position;
                    assert_eq!(((p.x >> 32) as i32, (p.y >> 32) as i32), site);
                    assert!(!w.host.sim().is_alive(target));
                    assert_eq!(w.frame.transient_fx.cues.iter().filter(|event| {
                        matches!(event.kind, CueKind::WeaponFired { source, target: Some(hit), ability, .. }
                            if source == Handle(attacker.to_wire()) && hit == handle && ability == punch)
                    }).count(), 1, "{case:?} lethal hit");
                    killed = Some(now);
                }
            }
            // A second observation of the same packet must not duplicate clips,
            // stamps or their audio start and stop transitions.
            for _ in 0..2 {
                sample(w);
                for sound in w
                    .visuals
                    .animation_pool
                    .take_sounds()
                    .into_iter()
                    .filter(|s| s.name == "Anim_InfBattering")
                {
                    starts += usize::from(sound.start);
                    stops += usize::from(!sound.start);
                }
                let age = killed.map(|start| now - start);
                self.check_clip(w, case, &seen, age);
                if let Some(age) = age {
                    self.check_ground(w, case, site, age);
                }
            }
            if let Some(start) = killed
                && now == start + 61
            {
                let expected = usize::from(case != Case::Dog);
                assert_eq!((starts, stops), (expected, expected), "{case:?}");
                return start;
            }
        }
        panic!("{case:?} failed to finish at {site:?}, killed={killed:?}");
    }

    fn check_clip(
        &self,
        w: &mut World,
        case: Case,
        seen: &engine_render_proto::Entity,
        age: Option<u64>,
    ) {
        let parts = &w.visuals.sprites.instances;
        let mut clips = parts
            .iter()
            .filter(|p| self.art.iter().any(|image| Arc::ptr_eq(image, &p.frame)));
        if let Some(age) = age.filter(|&n| n < 60 && case != Case::Dog) {
            let part = clips.next().expect("missing BRUTDIE");
            assert_eq!(part.band, crate::sprite::DisplayBand::Ground);
            assert!(Arc::ptr_eq(&part.frame, &self.art[age as usize]));
            assert!(!part.primary && !part.pickable);
        }
        assert!(
            clips.next().is_none(),
            "unexpected BRUTDIE {case:?} {age:?}"
        );
        let Some(age) = age else { return };
        let mut bodies = parts.iter().filter(|p| {
            p.entity == seen.handle
                && !p.frame.darken()
                && !self.art.iter().any(|image| Arc::ptr_eq(image, &p.frame))
        });
        if case == Case::Dog && age < 15 {
            let body = bodies.next().expect("missing ADOG Die1");
            let (config, assets) = w.visuals.assets.as_mut().unwrap();
            let pose = crate::visuals::VisualPose::Frame {
                index: 86 + age as u32,
            };
            let image = assets.resolve_frame(config, seen, pose).unwrap();
            assert!(
                Arc::ptr_eq(&body.frame, &image.frame),
                "DogSequence.Die1 at {age}"
            );
            assert!(!body.primary && !body.pickable);
        }
        assert!(bodies.next().is_none(), "extra corpse {case:?} at {age}");
    }

    fn check_ground(&self, w: &World, case: Case, site: (i32, i32), age: u64) {
        if case == Case::Ore && age == 30 {
            assert!(
                w.frame
                    .resources
                    .iter()
                    .any(|r| (r.x, r.y) == site && r.amount > 0),
                "expected visible resource at BRUTDIE midpoint on {site:?}"
            );
        }
        let now = w.frame.frame;
        let marked = |frame| {
            w.visuals
                .smudges
                .has_ground_art(site, &self.mark_name, frame, &w.visuals.sprites)
        };
        assert_eq!(
            marked(now),
            case == Case::Open && age == 30,
            "new stamp {case:?} age={age} at {site:?}"
        );
        match case {
            Case::Open if age >= 30 => assert!(marked(now - age + 30), "lost scorch at {age}"),
            Case::Burned(previous) => {
                assert!(marked(previous), "overwrote previous scorch at {age}")
            }
            _ => {}
        }
    }
}
