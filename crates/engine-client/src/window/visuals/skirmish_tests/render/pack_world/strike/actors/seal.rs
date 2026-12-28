// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! SealSequence and the primary/secondary split in src/infantry.cpp
//! (Do_Action, Firing_AI) and src/techno.cpp (SelectNavalTargeting).
use super::*;
use engine_map::{SurfaceId, SurfaceNode};
use engine_render_proto::fx::ChargePhase;
use engine_schema::{LandType, SurfaceMask};

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_seal_crosses_the_coast_and_uses_a_visible_ship_contact() {
    let mut w = World::map_view(
        "xmp35u4.map",
        "[Settings]\nSide=0\nBases=Yes\nUnitCount=0\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n",
        "AMCV",
        "AMCV_Deploy",
        "GACNST",
        |_| {},
    );
    w.host.enable_presentation();
    w.camera.size = [240., 176.];
    w.camera.zoom = 2.;
    let [inland, dry, wet, ship, escort] = coast(&w);
    let seal = spawn(&mut w, "GHOST", PLAYER, dry);
    inspect(&mut w);
    assert!(shows(&mut w, seal, "Ready"));
    let infantry = spawn(&mut w, "ENGINEER", OPPONENT, inland);
    strike(&mut w, seal, infantry, "FireUp", 164);

    let movement = [Command::Move {
        house: PLAYER,
        entities: vec![seal],
        target: wet,
        append: false,
    }];
    let mut swam = false;
    for tick in 0..220 {
        w.host
            .step(if tick == 0 { &movement } else { &[] })
            .unwrap();
        inspect(&mut w);
        swam |= shows(&mut w, seal, "Swim");
        if w.host.sim().position(seal).unwrap().cell_floor() == wet && shows(&mut w, seal, "Tread")
        {
            break;
        }
    }
    assert!(swam && shows(&mut w, seal, "Tread"));
    assert_eq!(w.host.sim().position(seal).unwrap().cell_floor(), wet);
    let infantry = spawn(&mut w, "ENGINEER", OPPONENT, inland);
    strike(&mut w, seal, infantry, "WetAttack", 436);
    w.host.step(&[Command::Despawn { entity: seal }]).unwrap();
    inspect(&mut w);

    // The transport sees the destroyer before a new swimmer approaches.
    // A one-shot kill must not rely on an unseen simulation-only handle.
    spawn(&mut w, "LCRF", PLAYER, escort);
    inspect(&mut w);
    let destroyer = spawn(&mut w, "DEST", OPPONENT, ship);
    inspect(&mut w);
    assert!(visible(&w, destroyer));
    let swimmer = spawn(&mut w, "GHOST", PLAYER, wet);
    strike(&mut w, swimmer, destroyer, "SecondaryFire", 292);
}

fn spawn(w: &mut World, name: &str, house: HouseId, at: CellCoord) -> EntityId {
    let offset = [at.x - w.anchor.x, at.y - w.anchor.y];
    beams::spawn(w, name, house, offset)
}

fn visible(w: &World, id: EntityId) -> bool {
    w.frame
        .entities
        .iter()
        .any(|e| e.handle == Handle(id.to_wire()) && e.identity.identified())
}

// The URBAN road on XMP35U4 meets the water directly. Keep this animation
// fixture independent of how the converter classifies beach tiles.
fn coast(w: &World) -> [CellCoord; 5] {
    let map = w.host.map();
    let lane = [50, 51, 52, 53, 54, 55].map(|y| cell(63, y));
    let terrain = [
        ("ENGINEER", LandType::Clear),
        ("GHOST", LandType::Road),
        ("GHOST", LandType::Water),
        ("GHOST", LandType::Water),
        ("DEST", LandType::Water),
        ("LCRF", LandType::Water),
    ];
    for (at, (name, land)) in lane.into_iter().zip(terrain) {
        let tile = map.cell(at).unwrap();
        assert_eq!(tile.land_type, land as u8, "XMP35U4 at {at:?}");
        assert_eq!(map.is_playable(at), Some(true));
        assert!(
            !w.host.sim().debug_node_occupied(SurfaceNode {
                cell: at,
                surface: SurfaceId(0),
            }),
            "occupied {name} position at {at:?}"
        );
        assert!(
            engine_sim::template_terrain_allows_cell(
                w.host.rules(),
                w.host.symbols().template(name).unwrap(),
                tile,
                false
            ),
            "{name} cannot occupy {at:?}"
        );
    }
    let surfaces = SurfaceMask::GROUND.0 | SurfaceMask::WATER.0;
    for edge in lane[1..=4].windows(2) {
        assert!(
            map.can_cross_surfaces(edge[0], edge[1], surfaces),
            "blocked edge {edge:?}"
        );
    }
    let [inland, dry, wet, _, ship, escort] = lane;
    [inland, dry, wet, ship, escort]
}

fn strike(w: &mut World, actor: EntityId, target: EntityId, action: &str, first: u32) {
    let secondary = action == "SecondaryFire";
    let ability = w
        .host
        .symbols()
        .ability(if secondary { "Sapper" } else { "MP5" })
        .unwrap();
    let lead = if secondary { 0 } else { 3 };
    let source = Handle(actor.to_wire());
    let victim = Handle(target.to_wire());
    let attack = [Command::Attack {
        house: PLAYER,
        entities: vec![actor],
        target,
    }];
    let mut start = None;
    let mut fired = false;
    let mut pixels = 0;
    let mut finishing_swim = false;
    for tick in 0..120 {
        let before = w.host.sim().position(actor).unwrap();
        if tick != 0 {
            w.host
                .step(if tick == 1 && start.is_none() {
                    &attack
                } else {
                    &[]
                })
                .unwrap();
        }
        let exposed = visible(w, target);
        inspect(w);
        let now = w.frame.frame;
        let mut shot = false;
        for cue in &w.frame.transient_fx.cues {
            match cue.kind {
                CueKind::Charge {
                    source: id,
                    ability: gun,
                    phase: ChargePhase::Started,
                    ..
                } if id == source => {
                    assert!(!secondary && start.is_none());
                    assert_eq!(gun, ability.0);
                    start = Some(now);
                }
                CueKind::WeaponFired {
                    source: id,
                    ability: gun,
                    target: hit,
                    ..
                } if id == source => {
                    assert!(
                        exposed && !fired,
                        "{action} requires a previously visible target"
                    );
                    assert_eq!((gun, hit), (ability.0, Some(victim)));
                    if secondary {
                        start = Some(now);
                    }
                    assert!(start.is_some(), "missing {action} wind-up");
                    shot = true;
                    fired = true;
                }
                _ => {}
            }
        }
        let Some(begin) = start else { continue };
        let age = now - begin;
        assert_eq!(shot, age == lead, "{action} release at age {age}");
        if age < lead {
            assert_eq!(w.host.sim().charge_elapsed(actor, ability), Some(age));
            assert!(visible(w, target));
        }
        if shot {
            assert!(!w.host.sim().is_alive(target));
            assert!(w.frame.transient_fx.cues.iter().any(|cue| {
                matches!(cue.kind, CueKind::EntityDestroyed { entity, .. } if entity == victim)
            }));
            assert!(!w.host.sim().has_tag(
                ScopeTarget::Entity(actor),
                w.host.symbols().tag("Rank_Prone").unwrap()
            ));
        }
        if age >= 6 {
            // Sapper closes to contact. After its six attack stages finish,
            // the swimmer can still be completing the current movement step.
            if secondary && w.host.sim().position(actor) != Some(before) {
                assert!(shows(w, actor, "Swim"), "expected swimming at age {age}");
                finishing_swim = true;
                continue;
            }
            assert_eq!(
                finishing_swim, secondary,
                "unexpected motion after {action}"
            );
            let idle = if action == "FireUp" { "Ready" } else { "Tread" };
            assert!(
                fired && pixels > 0 && shows(w, actor, idle),
                "{action} pixels={pixels}, expected {idle}"
            );
            return;
        }
        let body = body_showing(w, actor, action, Some((first, age as u32)))
            .unwrap_or_else(|| panic!("{action} missing SEAL stage {age}"));
        if age >= lead && pixels == 0 {
            let entity = w
                .frame
                .entities
                .iter()
                .find(|e| e.handle == source)
                .unwrap();
            w.camera.center = crate::project_entity(entity);
            pixels = visible_pixels(w, body);
            eprintln!("GHOST {action} f{now} age={age} body pixels={pixels}");
        }
    }
    panic!("no completed {action}, charge={start:?}, fired={fired}");
}

fn visible_pixels(w: &mut World, body: usize) -> usize {
    let scene = w.render_scene();
    // Exclude the subtraction probe from the real match's capacity witness.
    let audit = w.visuals.audit.take();
    let opacity = std::mem::replace(&mut w.visuals.sprites.instances[body].opacity, 0.);
    let without = w.render_scene();
    w.visuals.sprites.instances[body].opacity = opacity;
    w.visuals.audit = audit;
    scene
        .as_chunks::<4>()
        .0
        .iter()
        .zip(without.as_chunks::<4>().0)
        .filter(|(a, b)| a != b)
        .count()
}
