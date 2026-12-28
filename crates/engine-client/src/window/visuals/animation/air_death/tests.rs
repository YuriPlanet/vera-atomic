// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::super::{Animation, MAX_DEATH_CLIPS};
use super::*;
use crate::visuals::VisualConfig;
use crate::window::visuals::{
    SceneVisuals,
    runtime_tests::{Practice, entity, packet},
};
use engine_map::{CellCoord, StaticMap, SurfaceCell, SurfaceId, SurfaceNode, TerrainCell};
use engine_render_proto::{
    Handle, Identity,
    fog::{FogMode, FogView},
    fx::{Cue, CueKind, Point, Pose},
};
use engine_schema::compile_ini;
use engine_sim::HouseSetup;

const INI: &str = "\
[Visual:Flyer]
Kind=SHP
Image=practice.shp
Palette=practice.pal
Sequence=Flight
[Sequence:Flight]
Action.Ready.Start=0
Action.Die1.Start=15
Action.Die1.Stride=0
AirDeath.Speed=25
Action.AirDeathStart.Start=0
Action.AirDeathStart.Frames=8
Action.AirDeathStart.Stride=0
Action.AirDeathStart.Ticks=3
Action.AirDeathFalling.Start=8
Action.AirDeathFalling.Stride=0
Action.AirDeathFinish.Start=9
Action.AirDeathFinish.Frames=6
Action.AirDeathFinish.Stride=0
Action.AirDeathFinish.Ticks=3
[Animation:Flash]
Image=practice.shp
Palette=practice.pal
Frames=1
TicksPerFrame=2
YSortAdjust=17
[AnimationBinding:Burst]
Trigger=EntityDestroyed
Subject=Flyer
AnimList=Flash
";

const LEPTON: i64 = 1 << 24;

fn room() -> SessionHost {
    let cell = |height| TerrainCell {
        height,
        ramp: 0,
        blocked: false,
        edges: 15,
        land_type: 0,
    };
    let bridge = CellCoord { x: 1, y: 0 };
    let map = StaticMap::from_cells(vec![(CellCoord { x: 0, y: 0 }, cell(0)), (bridge, cell(0))])
        .unwrap()
        .with_topology(
            vec![SurfaceCell {
                node: SurfaceNode {
                    cell: bridge,
                    surface: SurfaceId(1),
                },
                terrain: cell(2),
            }],
            vec![],
        )
        .unwrap();
    let mut host = SessionHost::new(
        map,
        compile_ini("r", "[Entity:Flyer]\n").unwrap(),
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        vec![],
    )
    .unwrap();
    host.step(&[]).unwrap();
    host
}

fn scene(host: &SessionHost, text: &str) -> SceneVisuals {
    let cfg = VisualConfig::compile("v", text, host.rules(), host.symbols()).unwrap();
    SceneVisuals::load(cfg, &Practice, host.map().bounds()).unwrap()
}

fn flyer(host: &SessionHost, height: i64, bridge: bool) -> Entity {
    let x = if bridge { 384 } else { 128 };
    let mut e = entity(
        41,
        host.symbols().template("Flyer").unwrap().0,
        x * LEPTON,
        128 * LEPTON,
    );
    e.layer = Layer::Air;
    e.z = height * LEPTON;
    e
}

fn destroy(frame: u64, e: Entity) -> Cue {
    Cue {
        frame,
        sequence: e.handle.0 as u32,
        kind: CueKind::EntityDestroyed {
            contact_source: None,
            ability: None,
            entity: e.handle,
            template: e.template_id,
            pose: Some(Pose {
                position: Point {
                    x: e.x,
                    y: e.y,
                    z: e.z,
                },
                layer: e.layer,
                surface_id: e.surface_id,
            }),
            warhead: None,
        },
    }
}

fn witness(view: &mut SceneVisuals, host: &SessionHost, e: Entity) {
    let now = host.sim().frame();
    let cfg = &view.assets.as_ref().unwrap().0;
    view.animation.sample(cfg, e, now - 1, None);
}

fn draw(view: &mut SceneVisuals, host: &SessionHost, e: Entity) {
    let now = host.sim().frame();
    let cue = destroy(now, e);
    for _ in 0..2 {
        assert_eq!(
            view.update_with_terrain(&packet(now, &[]), &[cue], &[], None, Some(host))
                .unwrap(),
            0
        );
        // Redrawing the observed packet must not enqueue a second explosion.
        assert_eq!(
            view.sprites
                .instances
                .iter()
                .filter(|s| s.frame.sort_adjust() == 17.)
                .count(),
            1
        );
    }
}

fn body(view: &mut SceneVisuals, e: Entity, z: i64, index: u32) {
    let mut bodies = view
        .sprites
        .instances
        .iter()
        .filter(|s| s.entity == e.handle);
    let sprite = bodies.next().expect("missing detached death");
    assert!(bodies.next().is_none());
    assert!(!sprite.pickable && !sprite.primary && !sprite.ignore_fog);
    assert_eq!(sprite.position[2], z as f32 / 256.);
    let (cfg, assets) = view.assets.as_mut().unwrap();
    let expected = assets
        .resolve_frame(cfg, &e, VisualPose::Frame { index })
        .unwrap();
    assert_eq!(sprite.frame.rgba(), expected.frame.rgba());
}

#[test]
fn air_death_speed_requires_positive_leptons_and_three_complete_actions() {
    let host = room();
    for speed in ["0", "-1", "1.5", "65536"] {
        assert!(
            VisualConfig::compile(
                "v",
                &INI.replace("Speed=25", &format!("Speed={speed}")),
                host.rules(),
                host.symbols()
            )
            .is_err()
        );
    }
    for action in ["AirDeathStart", "AirDeathFalling", "AirDeathFinish"] {
        let text = INI
            .lines()
            .filter(|line| !line.starts_with(&format!("Action.{action}.")))
            .collect::<Vec<_>>()
            .join("\n");
        let err = VisualConfig::compile("v", &text, host.rules(), host.symbols())
            .err()
            .unwrap();
        assert!(
            err.to_string()
                .contains(&format!("AirDeath.Speed requires Action.{action}"))
        );
    }
}

#[test]
fn air_death_lands_on_the_observed_support_before_or_after_start_finishes() {
    let host = room();
    let hash = host.sim().state_hash();
    for (height, bridge, floor, touch) in [
        (500, false, 0, 20u64),
        (750, false, 0, 30),
        (500, true, 208, 12),
        (100, true, 0, 4),
        (1, false, 0, 1),
    ] {
        let e = flyer(&host, height, bridge);
        let mut view = scene(&host, INI);
        witness(&mut view, &host, e);
        draw(&mut view, &host, e);
        body(&mut view, e, height, 0);
        for age in 1..=touch + 18 {
            view.update_with_terrain(&packet(host.sim().frame() + age, &[]), &[], &[], None, None)
                .unwrap();
            if age == touch + 18 {
                assert!(view.animation.deaths.is_empty());
                assert!(view.sprites.instances.iter().all(|s| s.entity != e.handle));
                continue;
            }
            let frame = if age >= touch {
                9 + (age - touch) / 3
            } else if age < 24 {
                age / 3
            } else {
                8
            };
            body(
                &mut view,
                e,
                (height - 25 * age as i64).max(floor),
                frame as u32,
            );
        }
    }
    assert_eq!(hash, host.sim().state_hash());
}

#[test]
fn air_death_blows_up_once_without_inventing_an_owner_or_a_descent() {
    let host = room();
    let airborne = flyer(&host, 500, false);
    let ground = Entity {
        layer: Layer::Ground,
        z: 0,
        ..airborne
    };
    let unknown = Entity {
        identity: Identity::Appearance {
            house: None,
            manual_attack: false,
        },
        ..airborne
    };
    for observed in [
        None,
        Some(unknown),
        Some(Entity {
            blueprint_pending: true,
            ..airborne
        }),
        Some(Entity { z: 0, ..airborne }),
    ] {
        let mut view = scene(&host, INI);
        if let Some(e) = observed {
            witness(&mut view, &host, e);
        }
        draw(&mut view, &host, observed.unwrap_or(airborne));
        assert!(view.animation.deaths.is_empty());
    }
    for (actor, text) in [
        (ground, INI.to_owned()),
        (airborne, INI.replace("AirDeath.Speed=25", "")),
    ] {
        let mut view = scene(&host, &text);
        witness(&mut view, &host, actor);
        draw(&mut view, &host, actor);
        body(&mut view, actor, actor.z / LEPTON, 15);
    }
}

#[test]
fn air_death_loses_sight_on_hidden_cells_or_viewer_change_and_respects_reload() {
    let host = room();
    let now = host.sim().frame();
    let e = flyer(&host, 500, false);
    let mut frame = packet(now, &[]);
    frame.observer = Some(0);
    frame.fog = Some(FogView {
        observer: 0,
        allied_houses: 1,
        mode: FogMode::ShroudAndFog,
        min: [0, 0],
        width: 1,
        height: 1,
        cells: vec![FogCell::Visible as u8].into(),
    });
    let mut before = scene(&host, INI);
    witness(&mut before, &host, e);
    let cue = destroy(now, e);
    before
        .update_with_terrain(&frame, &[cue], &[], None, Some(&host))
        .unwrap();
    body(&mut before, e, 500, 0);
    for (text, preserve) in [
        (INI.to_owned(), true),
        (INI.replace("Speed=25", "Speed=50"), false),
        (INI.replace("AirDeath.Speed=25", ""), false),
    ] {
        let mut after = scene(&host, &text);
        after.copy_transients(&before);
        after
            .update_with_terrain(&frame, &[cue], &[], None, Some(&host))
            .unwrap();
        assert_eq!(after.animation.deaths.len(), usize::from(preserve));
    }
    let mut hidden = frame.clone();
    hidden.fog.as_mut().unwrap().cells = vec![FogCell::Fog as u8].into();
    let mut denied = scene(&host, INI);
    witness(&mut denied, &host, e);
    denied
        .update_with_terrain(&hidden, &[cue], &[], None, Some(&host))
        .unwrap();
    assert!(denied.animation.deaths.is_empty());
    let mut changed = frame.clone();
    changed.observer = Some(1);
    changed.fog.as_mut().unwrap().observer = 1;
    for lost in [hidden, changed] {
        let mut after = scene(&host, INI);
        after.copy_transients(&before);
        after
            .update_with_terrain(&lost, &[], &[], None, Some(&host))
            .unwrap();
        assert!(after.animation.deaths.is_empty());
        after
            .update_with_terrain(&frame, &[], &[], None, Some(&host))
            .unwrap();
        assert!(after.animation.deaths.is_empty());
    }
}

#[test]
fn air_death_uses_one_of_the_existing_512_slots_across_all_three_stages() {
    let mut host = room();
    let now = host.sim().frame();
    let view = scene(&host, INI);
    let config = view.config().unwrap();
    let mut animation = Animation::default();
    let mut e = flyer(&host, 750, false);
    for age in 0..=48 {
        let frame = now + age;
        animation.begin(frame, Some(config));
        if matches!(age, 0 | 24 | 30 | 47 | 48) {
            let count = if age == 0 { MAX_DEATH_CLIPS + 1 } else { 1 };
            for index in 0..count {
                e.handle = Handle(1 + age * 1024 + index as u64);
                animation.sample(config, e, frame - 1, None);
                let rejected =
                    animation.capture(config, &destroy(frame, e), frame, true, Some(&host), None);
                assert_eq!(
                    rejected,
                    usize::from(index == MAX_DEATH_CLIPS || (age > 0 && age < 48))
                );
            }
        }
        assert_eq!(
            animation.deaths.len(),
            if age == 48 { 1 } else { MAX_DEATH_CLIPS }
        );
        host.step(&[]).unwrap();
    }
}
