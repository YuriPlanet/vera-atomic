// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Real-simulation captures of the six pure-INI units on the coastal skirmish map.
use super::*;
mod grip;
mod stages;
use engine_render_proto::{
    Layer,
    fx::{Cue, CueKind, Point, Pose},
};
use engine_schema::LandType;
use engine_sim::{AbilityTarget, Position};

const OUT_W: f32 = 560.;
const OUT_H: f32 = 340.;

fn clear_sim(w: &mut World) {
    clear_except(w, &Default::default());
}

fn clear_except(w: &mut World, keep: &std::collections::BTreeSet<EntityId>) {
    let cmds: Vec<Command> = w
        .host
        .sim()
        .entities()
        .filter(|entity| !keep.contains(entity))
        .map(|entity| Command::Despawn { entity })
        .collect();
    if !cmds.is_empty() {
        w.host.step(&cmds).unwrap();
    }
    w.frame.entities.clear();
    w.frame.transient_fx.cues.clear();
}
fn snap(w: &mut World) {
    w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
}
fn cam(w: &mut World, id: Option<EntityId>, zoom: f32, dy: f32) {
    if let Some(id) = id
        && let Some(e) = w
            .frame
            .entities
            .iter()
            .find(|e| e.handle == Handle(id.to_wire()))
    {
        let q = crate::Q32 as f32;
        w.camera.center = project(e.x as f32 / q, e.y as f32 / q, e.z as f32 / q);
    }
    w.camera.center[1] += dy;
    w.camera.zoom = zoom;
    w.camera.size = [OUT_W, OUT_H];
}
fn cam_pair(w: &mut World, a: EntityId, b: EntityId, zoom: f32, dy: f32) {
    let q = crate::Q32 as f32;
    let get = |w: &World, id: EntityId| {
        w.frame
            .entities
            .iter()
            .find(|e| e.handle == Handle(id.to_wire()))
            .map(|e| [e.x as f32 / q, e.y as f32 / q, e.z as f32 / q])
    };
    if let (Some(a), Some(b)) = (get(w, a), get(w, b)) {
        w.camera.center = project((a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5, a[2]);
    }
    w.camera.center[1] += dy;
    w.camera.zoom = zoom;
    w.camera.size = [OUT_W, OUT_H];
}
fn is_water(w: &World, x: i32, y: i32) -> bool {
    let map = w.host.map();
    map.is_playable(CellCoord { x, y }) == Some(true)
        && map
            .cell(CellCoord { x, y })
            .is_some_and(|t| t.land_type == LandType::Water as u8 && !t.blocked)
}
fn is_land(w: &World, x: i32, y: i32) -> bool {
    let map = w.host.map();
    map.is_playable(CellCoord { x, y }) == Some(true)
        && map
            .cell(CellCoord { x, y })
            .is_some_and(|t| t.land_type != LandType::Water as u8 && !t.blocked)
}
fn find_water_path(w: &World) -> Option<(CellCoord, CellCoord)> {
    w.host.map().cells().map(|(c, _)| c).find_map(|c| {
        let target = CellCoord {
            x: c.x + 6,
            y: c.y + 3,
        };
        ((0..=6).all(|d| is_water(w, c.x + d, c.y + d / 2))).then_some((c, target))
    })
}
fn spawn_at(w: &mut World, name: &str, owner: HouseId, cell: CellCoord) -> EntityId {
    let old = w.anchor;
    w.anchor = cell;
    let id = beams::spawn(w, name, owner, [0, 0]);
    w.anchor = old;
    id
}
fn spawn_air(w: &mut World, name: &str, owner: HouseId, x: i32, y: i32) -> EntityId {
    use engine_math::SimFixed;
    let center = |v: i32| SimFixed::from_bits((i64::from(v) << 32) + (1 << 31));
    let template = w.host.symbols().template(name).unwrap();
    let before: Vec<EntityId> = w.host.sim().entities().collect();
    w.host
        .step(&[Command::Spawn {
            house: owner,
            template,
            position: Position {
                x: center(x),
                y: center(y),
            },
        }])
        .unwrap();
    w.host
        .sim()
        .entities()
        .find(|id| {
            !before.contains(id)
                && w.host.sim().template(*id) == Some(template)
                && w.host.sim().owner(*id) == Some(owner)
        })
        .unwrap()
}
fn fire_once(w: &mut World, attacker: EntityId, target: EntityId) {
    w.host
        .step(&[Command::ForceAttack {
            house: PLAYER,
            entities: vec![attacker],
            target: AbilityTarget::Entity(target),
        }])
        .unwrap();
    // A shot may commit on the command tick. Do not discard that batch.
    snap(w);
}
#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_pure_ini_units_individual_gifs() {
    let mut w = World::map_view(
        "xmp03t4.map",
        "[Settings]\nSide=8\nBases=Yes\nUnitCount=0\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n",
        "SMCV",
        "SMCV_Deploy",
        "NACNST",
        |_| {},
    );
    w.host.enable_presentation();
    w.mask(FogCell::Visible, FogCell::Visible);
    let base_anchor = w.anchor;
    // Preserve both real houses and their bases between shots. With a single
    // participant the next slot belongs to the passive map owner.
    let initial = w.host.sim().entities().collect();

    // 1. YAYARD: water placement plus the corrected retail build-up sequence.
    let (water_cell, _) = find_water_path(&w).expect("water cell");
    w.anchor = base_anchor;
    w.frame.entities.clear();
    w.frame.transient_fx.cues.clear();
    let old = w.anchor;
    w.anchor = water_cell;
    let yard_idx = w.add_display("YAYARD", [0.5, 0.5, 0.0], 0, Layer::Ground);
    w.anchor = old;
    let yard_handle = w.frame.entities[yard_idx].handle;
    let yard_template = w.frame.entities[yard_idx].template_id;
    let yard_pose = Pose {
        position: Point {
            x: w.frame.entities[yard_idx].x,
            y: w.frame.entities[yard_idx].y,
            z: w.frame.entities[yard_idx].z,
        },
        layer: Layer::Ground,
        surface_id: 0,
    };
    w.frame.entities[yard_idx].health = Some(engine_render_proto::Gauge {
        current: 1500,
        maximum: 1500,
    });
    w.camera.center = project_cell(
        water_cell.x,
        water_cell.y,
        w.index.height(water_cell.x, water_cell.y),
    );
    w.camera.size = [OUT_W, OUT_H];
    w.camera.zoom = 1.9;
    w.camera.center[1] += 8.;
    let mut first_yard = None;
    for i in 0..70u32 {
        w.frame.frame += 2;
        w.frame.transient_fx.cues.clear();
        if i == 0 {
            w.frame.transient_fx.cues.push(Cue {
                frame: w.frame.frame,
                sequence: 1,
                kind: CueKind::BlueprintPlaced {
                    factory: None,
                    entity: yard_handle,
                    template: yard_template,
                    pose: yard_pose,
                },
            });
        }
        let pixels = w.draw_sample("yayard", &format!("{i:03}"), matches!(i, 0 | 15 | 69));
        if i == 0 {
            first_yard = pixels;
        } else if i == 69 {
            assert!(
                first_yard.take().unwrap() != pixels.unwrap(),
                "shipyard build-up did not change the image"
            );
        }
    }

    // 2. YHVR: real Move order across water, diagonal path, real wake and facing.
    let (start, goal) = find_water_path(&w).expect("diagonal water track");
    w.anchor = start;
    let hover = beams::spawn(&mut w, "YHVR", PLAYER, [0, 0]);
    let before = w.host.sim().position(hover).unwrap();
    w.host
        .step(&[Command::Move {
            house: PLAYER,
            entities: vec![hover],
            target: goal,
            append: false,
        }])
        .unwrap();
    snap(&mut w);
    for i in 0..60u32 {
        if i > 0 {
            w.host.step(&[]).unwrap();
            snap(&mut w);
        }
        cam(&mut w, Some(hover), 1.9, -2.);
        w.draw_sample("yhvr", &format!("{i:03}"), i.is_multiple_of(15) || i == 59);
    }
    let after = w.host.sim().position(hover).unwrap();
    assert_ne!(after.x, before.x);
    assert_ne!(
        after.y, before.y,
        "hover must travel diagonally, not horizontally"
    );

    // 3. AEGIS: real Attack against an air target, visible guided missile sprite.
    clear_except(&mut w, &initial);
    w.anchor = base_anchor;
    // Traverse the known water track inside the ship's actual sight. A fog
    // override on an earlier render packet cannot authorize a target.
    let (sail, to) = find_water_path(&w).expect("water");
    let beag = spawn_air(&mut w, "BEAG", OPPONENT, to.x, to.y);
    w.host
        .step(&[Command::Move {
            house: OPPONENT,
            entities: vec![beag],
            target: sail,
            append: false,
        }])
        .unwrap();
    for _ in 0..48 {
        if w.host.sim().spatial_pose(beag).is_some_and(|p| {
            p.layer == engine_sim::Layer::Air && p.z > engine_math::SimFixed::from_bits(0)
        }) {
            break;
        }
        w.host.step(&[]).unwrap();
    }
    let aegis = spawn_at(&mut w, "AEGIS", PLAYER, sail);
    snap(&mut w);
    assert!(
        w.frame
            .entities
            .iter()
            .any(|entity| entity.handle == Handle(beag.to_wire()) && entity.layer == Layer::Air),
        "air target not visible at {:?} from {sail:?}",
        w.host.sim().spatial_pose(beag)
    );
    let hp0 = w.host.sim().health(beag).unwrap().0;
    fire_once(&mut w, aegis, beag);
    let mut aegis_fired = false;
    let mut aegis_hit = false;
    for i in 0..400u32 {
        if i > 0 {
            w.host.step(&[]).unwrap();
            snap(&mut w);
        }
        if w.frame.transient_fx.cues.iter().any(|c| matches!(c.kind, CueKind::WeaponFired { source, .. } if source == Handle(aegis.to_wire()))) {
            aegis_fired = true;
            break;
        }
    }
    assert!(aegis_fired, "AEGIS never fired (waited 400 ticks)");
    for i in 0..50u32 {
        if i > 0 {
            w.host.step(&[]).unwrap();
            snap(&mut w);
        }
        let was_hit = aegis_hit;
        aegis_hit |= w
            .frame
            .transient_fx
            .cues
            .iter()
            .any(|c| matches!(c.kind, CueKind::ProjectileArrived { .. }))
            || w.host.sim().health(beag).map(|h| h.0).unwrap_or(0) < hp0;
        cam_pair(&mut w, aegis, beag, 1.3, -4.);
        w.draw_sample(
            "aegis",
            &format!("{i:03}"),
            i.is_multiple_of(15) || was_hit != aegis_hit,
        );
        if aegis_hit && i > 20 {
            break;
        }
    }
    assert!(aegis_hit, "AEGIS projectile never hit");
    assert!(w.host.sim().health(beag).map(|h| h.0).unwrap_or(0) < hp0);

    // 4. DRED: real Attack against a ground target at 8..12 cells, double salvo.
    clear_except(&mut w, &initial);
    w.anchor = base_anchor;
    let (sail, _) = find_water_path(&w).expect("water");
    let dred = spawn_at(&mut w, "DRED", PLAYER, sail);
    let land_target = w
        .host
        .map()
        .cells()
        .map(|(c, _)| c)
        .find(|c| {
            let dx = c.x - sail.x;
            let dy = c.y - sail.y;
            is_land(&w, c.x, c.y) && (12..=16).contains(&(dx * dx + dy * dy).isqrt())
        })
        .expect("land target 12..16 cells from water");
    let tank = spawn_at(&mut w, "HTNK", OPPONENT, land_target);
    let spot = (0..4)
        .map(|d| {
            [1, -1, 2, -2].map(|k| {
                if d < 2 {
                    CellCoord {
                        x: land_target.x + k,
                        y: land_target.y + if d == 0 { 1 } else { -1 },
                    }
                } else {
                    CellCoord {
                        x: land_target.x + if d == 2 { 1 } else { -1 },
                        y: land_target.y + k,
                    }
                }
            })[d as usize]
        })
        .find(|c| is_land(&w, c.x, c.y))
        .unwrap();
    let _watch = spawn_at(&mut w, "SMCV", PLAYER, spot);
    snap(&mut w);
    let hp0 = w.host.sim().health(tank).unwrap().0;
    fire_once(&mut w, dred, tank);
    let mut dred_fired = 0u32;
    let mut dred_hit = false;
    let mut after_fire = false;
    for i in 0..450u32 {
        if i > 0 {
            w.host.step(&[]).unwrap();
            snap(&mut w);
        }
        for c in &w.frame.transient_fx.cues {
            if matches!(c.kind, CueKind::WeaponFired { source, .. } if source == Handle(dred.to_wire()))
            {
                dred_fired += 1;
            }
        }
        if w.host.sim().health(tank).unwrap().0 < hp0 {
            dred_hit = true;
        }
        if dred_fired > 0 && i < 450 {
            after_fire = true;
        }
        if after_fire {
            break;
        }
    }
    assert!(dred_fired >= 1, "DRED never fired");
    for i in 0..310u32 {
        w.host.step(&[]).unwrap();
        snap(&mut w);
        for c in &w.frame.transient_fx.cues {
            if matches!(c.kind, CueKind::WeaponFired { source, .. } if source == Handle(dred.to_wire()))
            {
                dred_fired += 1;
            }
        }
        if w.host.sim().health(tank).unwrap().0 < hp0 {
            dred_hit = true;
        }
        cam_pair(&mut w, dred, tank, 0.83, -18.);
        w.draw_sample("dred", &format!("{i:03}"), i.is_multiple_of(15) || dred_hit);
        if dred_hit && dred_fired >= 2 && i > 15 {
            break;
        }
    }
    assert!(
        dred_fired >= 2,
        "DRED must fire a two-missile salvo, got {dred_fired}"
    );
    assert!(dred_hit, "DRED missiles never hit");
    assert!(w.host.sim().health(tank).unwrap().0 < hp0);

    // 5. V3: real Attack and staged release from a land vehicle.
    clear_except(&mut w, &initial);
    w.anchor = base_anchor;
    let v3 = beams::spawn(&mut w, "V3", PLAYER, [4, 6]);
    let v3_target = beams::spawn(&mut w, "HTNK", OPPONENT, [12, 8]);
    let _watch = beams::spawn(&mut w, "ENGINEER", PLAYER, [10, 8]);
    snap(&mut w);
    let hp0 = w.host.sim().health(v3_target).unwrap().0;
    fire_once(&mut w, v3, v3_target);
    let mut v3_fired = false;
    for i in 0..400u32 {
        if i > 0 {
            w.host.step(&[]).unwrap();
            snap(&mut w);
        }
        if w.frame.transient_fx.cues.iter().any(|c| matches!(c.kind, CueKind::WeaponFired { source, .. } if source == Handle(v3.to_wire()))) {
            v3_fired = true;
            break;
        }
    }
    assert!(v3_fired, "V3 never fired (waited 400 ticks)");
    let mut v3_hit = false;
    for i in 0..310u32 {
        if i > 0 {
            w.host.step(&[]).unwrap();
            snap(&mut w);
        }
        v3_hit |= w.host.sim().health(v3_target).unwrap().0 < hp0;
        cam_pair(&mut w, v3, v3_target, 1.15, -2.);
        w.draw_sample("v3", &format!("{i:03}"), i.is_multiple_of(15) || v3_hit);
        if v3_hit && i > 15 {
            break;
        }
    }
    assert!(v3_hit, "V3 rocket never hit");
    assert!(w.host.sim().health(v3_target).unwrap().0 < hp0);

    // 6. IVAN: real cast, real State_IvanBomb status on Rhino, countdown then explosion.
    clear_except(&mut w, &initial);
    w.anchor = base_anchor;
    let ivan = beams::spawn(&mut w, "IVAN", PLAYER, [4, 2]);
    let rhino = beams::spawn(&mut w, "HTNK", OPPONENT, [7, 2]);
    snap(&mut w);
    let bomb_ability = w.host.symbols().ability("IVAN_Bomber").unwrap();
    w.host
        .step(&[Command::RequestAbility {
            house: PLAYER,
            caster: ivan.into(),
            ability: bomb_ability,
        }])
        .unwrap();
    let cast = w.host.sim().cast_sessions(ivan)[0].id;
    w.host
        .step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: PLAYER,
            caster: ivan.into(),
            cast,
            target: AbilityTarget::Entity(rhino),
        }])
        .unwrap();
    let bomb_status = engine_schema::StatusId(
        w.host
            .symbols()
            .iter()
            .find(|s| s.kind == engine_schema::RuleKind::Status && s.name == "State_IvanBomb")
            .unwrap()
            .id,
    );
    let hp0 = w.host.sim().health(rhino).unwrap().0;
    let mut planted = false;
    let mut exploded = false;
    let mut frame_no = 0u32;
    let mut last_phase = None;
    for i in 0..520u32 {
        w.host.step(&[]).unwrap();
        snap(&mut w);
        if !planted {
            planted = w
                .host
                .sim()
                .active_statuses(rhino)
                .any(|s| s == bomb_status);
        }
        let hp = w.host.sim().health(rhino).map(|h| h.0).unwrap_or(0);
        if planted && hp < hp0 {
            exploded = true;
        }
        // Capture plant, periodic countdown frames, and every explosion frame.
        let capture = (!planted && i % 3 == 0)
            || (planted && !exploded && i % 24 == 0)
            || (exploded && i % 2 == 0 && frame_no < 120);
        if capture {
            cam(&mut w, Some(rhino), 1.85, -2.);
            let phase = (planted, exploded);
            w.draw_sample("ivan", &format!("{frame_no:03}"), last_phase != Some(phase));
            last_phase = Some(phase);
            frame_no += 1;
        }
        if exploded && frame_no > 20 {
            break;
        }
    }
    assert!(
        planted,
        "State_IvanBomb status was never applied to the Rhino"
    );
    assert!(exploded, "State_IvanBomb never exploded for damage");
    assert!(w.host.sim().health(rhino).map(|h| h.0).unwrap_or(0) < hp0);
}
