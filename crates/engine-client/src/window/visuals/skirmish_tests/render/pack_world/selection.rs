// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Use the normal observer, gauges and sprite batches on a stationary retail
//! frame. Toggle only the pointer/selection between reads of each snapshot.
use super::*;
use crate::{
    geometry::Geometry,
    sprite::SpriteScene,
    window::{
        controls::{
            ControlGroups,
            tactical::{Feedback, Hud, Orders},
        },
        visuals::append_meters_excluding,
    },
};
use engine_sim::ScopeTarget;
mod marks;

pub(super) struct Focus<'a> {
    pub(super) health_numbers: bool,
    pub selected: &'a BTreeSet<Handle>,
    pub(super) hover: Option<Handle>,
    pub(super) groups: &'a ControlGroups,
}

impl Focus<'_> {
    pub(super) fn append(
        self,
        geom: &mut Geometry<'_>,
        camera: &Camera,
        frame: &RenderFramePacket,
        scene: &SceneVisuals,
        (host, index): (&SessionHost, &TerrainIndex),
        sprites: &SpriteScene,
    ) {
        let mut hud = Hud {
            producer: None,
            health_numbers: self.health_numbers,
            style: scene.config().unwrap().tactical.as_ref().unwrap(),
            frame,
            groups: self.groups,
            hidden: scene.hidden_entities(),
            clip: [0., 0., camera.size[0], camera.size[1]],
            draws: Vec::new(),
        };
        Feedback::default().append_lines(
            geom,
            camera,
            &hud,
            Orders {
                scene,
                sim: host.sim(),
                terrain: index,
                selection: self.selected,
            },
        );
        append_meters_excluding(
            geom,
            camera,
            frame,
            sprites,
            (scene.hidden_entities(), Some((scene, host))),
            &[],
            (self.selected, self.hover, Some(&mut hud)),
        );
        crate::sidebar_render::append_sidebar(geom, camera, &hud.draws);
    }
}

fn diff(a: &[u8], b: &[u8]) -> Vec<usize> {
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .enumerate()
        .filter_map(|(i, (a, b))| (a != b).then_some(i))
        .collect()
}

#[test]
#[ignore = "retail assets and offscreen GPU"]
fn retail_skirmish_unit_group_rank_and_cargo() {
    let mut w = World::alamo();
    let miner = beams::spawn(&mut w, "HARV", PLAYER, [5, 4]);
    prepare(
        &mut w,
        miner,
        &[
            ("Rank_Experience", 10_000),
            ("Counter_WarGem", 16),
            ("Counter_WarOre", 16),
        ],
    );
    check_status(&mut w, miner, "Rank_Elite", 17, "selection");
    verify_rows(&w, Handle(miner.to_wire()), [-15, 10], &[5, 5, 2, 2, 0]);
    w.host.step(&[Command::Despawn { entity: miner }]).unwrap();
    let infantry = beams::spawn(&mut w, "E2", PLAYER, [5, 4]);
    prepare(&mut w, infantry, &[("Rank_Experience", 300)]);
    check_status(&mut w, infantry, "Rank_Veteran", 8, "selection-foot");
    w.host
        .step(&[Command::Despawn { entity: infantry }])
        .unwrap();
    review_rows(&mut w);
    for (ty, shift) in [("GGI", -6), ("GGI_FormDeployed", -6), ("BRUTE", -8)] {
        let unit = beams::spawn(&mut w, ty, PLAYER, [5, 4]);
        let member = Handle(unit.to_wire());
        let id = frame_for(&mut w, member);
        let binding = &w.visuals.config().unwrap().insignia.health[&id];
        assert_eq!(binding.shift, shift);
        let team = ControlGroups::with_number(member, 1);
        w.camera.zoom = 2.;
        let pixels = w.render_focus(
            true,
            Some(Focus {
                health_numbers: false,
                selected: &BTreeSet::from([member]),
                hover: None,
                groups: &team,
            }),
        );
        capture::png("selection-foot", ty, [320, 180], &pixels);
        let top = 118 - (27 - shift) as usize * 2;
        assert_eq!(&pixels[(top * 320 + 154) * 4..][..3], &[252; 3]);
        assert_eq!(&pixels[(top * 320 + 126) * 4..][..3], &[240, 248, 64]);
        w.host.step(&[Command::Despawn { entity: unit }]).unwrap();
    }
    let yard = w.yard;
    review_structure(&mut w, yard, "selection-yard", 4, 6, true);
    let plant = beams::place(&mut w, "NAPOWR", [-3, 0]);
    let tower = beams::place(&mut w, "TESLA", [5, 4]);
    let isolated = beams::place(&mut w, "TESLA", [2, 6]);
    for _ in 0..80 {
        w.host.step(&[]).unwrap();
    }
    review_structure(
        &mut w,
        Handle(plant.to_wire()),
        "selection-plant",
        2,
        3,
        true,
    );
    review_structure(
        &mut w,
        Handle(tower.to_wire()),
        "selection-cover",
        1,
        5,
        false,
    );
    review_structure(
        &mut w,
        Handle(isolated.to_wire()),
        "selection-tower",
        1,
        5,
        true,
    );
}
fn prepare(w: &mut World, unit: EntityId, fills: &[(&str, i64)]) {
    let commands = fills
        .iter()
        .map(|&(name, delta)| Command::AddCounter {
            target: ScopeTarget::Entity(unit),
            counter: w.host.symbols().counter(name).unwrap(),
            delta,
        })
        .collect::<Vec<_>>();
    w.host.step(&commands).unwrap();
}

fn frame_for(w: &mut World, member: Handle) -> u32 {
    w.frame = w.host.snapshot_for(PLAYER, None);
    let e = w
        .frame
        .entities
        .iter()
        .find(|e| e.handle == member)
        .unwrap();
    let a = |n: i64| n as f32 / crate::Q32 as f32;
    w.camera.center = project(a(e.x), a(e.y), a(e.z));
    w.camera.center[1] -= 14.;
    w.camera.size = [320., 180.];
    w.visuals
        .update_with_terrain(&w.frame, &[], &[], Some(&w.index), Some(&w.host))
        .unwrap();
    e.template_id
}

fn check_status(w: &mut World, unit: EntityId, rank_name: &str, slots: u8, group: &str) {
    let member = Handle(unit.to_wire());
    let target = ScopeTarget::Entity(unit);
    assert!(
        w.host
            .sim()
            .has_tag(target, w.host.symbols().tag(rank_name).unwrap())
    );
    let template = frame_for(w, member);
    let colors = w
        .visuals
        .config()
        .unwrap()
        .insignia
        .health
        .get(&template)
        .unwrap();
    assert_eq!(colors.slots, slots);
    let team = ControlGroups::with_number(member, 9);
    let none = ControlGroups::default();
    let sel = BTreeSet::from([member]);
    let empty = BTreeSet::new();
    assert!(w.visuals.fallback_selection(&w.frame, &sel).is_empty());

    for (i, zoom) in [1., 1.5, 2.].into_iter().enumerate() {
        w.camera.zoom = zoom;
        let mut draw = |title: &str, selected, hover, groups| {
            let pixels = w.render_focus(
                true,
                Some(Focus {
                    health_numbers: false,
                    selected,
                    hover,
                    groups,
                }),
            );
            capture::png(group, &format!("{i}-{title}"), [320, 180], &pixels);
            pixels
        };
        let idle = draw("idle", &empty, None, &team);
        let hover = draw("hover", &empty, Some(member), &none);
        let selected = draw("select", &sel, None, &none);
        let annotated = draw("group", &sel, None, &team);
        let numbered = draw("hover-group", &empty, Some(member), &team);
        // Compare the identical frame with just the badge binding muted.
        let saved = std::mem::take(&mut w.visuals.assets.as_mut().unwrap().0.insignia.badges);
        let unranked = w.render_focus(
            true,
            Some(Focus {
                health_numbers: false,
                selected: &sel,
                hover: None,
                groups: &team,
            }),
        );
        let unranked_idle = w.render_focus(
            true,
            Some(Focus {
                health_numbers: false,
                selected: &empty,
                hover: None,
                groups: &team,
            }),
        );
        w.visuals.assets.as_mut().unwrap().0.insignia.badges = saved;
        let rank = diff(&annotated, &unranked);
        assert!(rank.len() > 10);
        assert_eq!(rank, diff(&idle, &unranked_idle));
        let bar = diff(&idle, &hover);
        let brackets = diff(&hover, &selected);
        let digits = diff(&selected, &annotated);
        let foot = slots == 8;
        let sy = (90. + 14. * zoom) as usize;
        let bbox = |indices: &[usize]| {
            let (a, b) = indices
                .iter()
                .fold((320, 0), |(a, b), p| (a.min(p % 320), b.max(p % 320)));
            [
                a,
                indices[0] / 320,
                b - a + 1,
                indices.last().unwrap() / 320 - indices[0] / 320 + 1,
            ]
        };
        let verify_bounds =
            |[x, y, w, h]: [usize; 4], dx: i32, dy: i32, width: i32, height: i32| {
                // At half pixels the rasterizer chooses a boundary sample.
                for (p, origin, q) in [
                    (x, 160, dx),
                    (y, sy, dy),
                    (x + w, 160, dx + width),
                    (y + h, sy, dy + height),
                ] {
                    assert!(
                        (p as f32 - origin as f32 - q as f32 * zoom).abs() <= 0.5,
                        "{p} origin={origin} offset={q} z={zoom}"
                    );
                }
            };
        verify_bounds(bbox(&digits), -17, if foot { -27 } else { -24 }, 11, 13);
        verify_bounds(
            bbox(&brackets),
            if foot { -7 } else { -17 },
            if foot { -27 } else { -28 },
            2 * i32::from(slots) + 2,
            4,
        );
        if zoom == 1. {
            // PIPBRD contributes only the one-pixel white rim at native zoom.
            let x = if foot { 153 } else { 143 };
            let y = sy - if foot { 27 } else { 28 };
            let width = 2 * usize::from(slots) + 2;
            let mut white = Vec::new();
            for row in 0..4 {
                for col in 0..width {
                    let at = (row + y) * 320 + x + col;
                    if col == 0 || col + 1 == width || row == 0 || row == 3 {
                        assert_eq!(&selected[4 * at..4 * at + 3], &[252; 3]);
                        white.push(at);
                    } else {
                        assert!(bar.binary_search(&at).is_ok());
                    }
                }
            }
            assert_eq!(brackets, white);
            assert_eq!(digits, diff(&hover, &numbered));
            let y0 = sy - if foot { 27 } else { 24 };
            let mut label = Vec::new();
            let mut yellow = 0;
            for row in 0..13 {
                for col in 0..11 {
                    let at = (y0 + row) * 320 + 143 + col;
                    let rgb = &annotated[4 * at..4 * at + 3];
                    if rgb == [240, 248, 64] {
                        yellow += 1;
                    } else {
                        assert!((1..10).contains(&col) && (1..12).contains(&row));
                        assert_eq!(rgb, [0; 3]);
                    }
                    label.push(at);
                }
            }
            assert_eq!(yellow, 78);
            // A black fill pixel may replace a black pixel of the sprite.
            assert!(digits.iter().all(|px| label.binary_search(px).is_ok()));
            assert!(digits.len() >= 78);
        } else {
            assert_eq!(digits, diff(&hover, &numbered));
        }
        assert!(digits.iter().all(|px| bar.binary_search(px).is_err()));
        assert!(rank.iter().all(|px| bar.binary_search(px).is_err()
            && brackets.binary_search(px).is_err()
            && digits.binary_search(px).is_err()));
        eprintln!(
            "status zoom={zoom} bar+load={} border={} number={} rank={}",
            bar.len(),
            brackets.len(),
            digits.len(),
            rank.len()
        );
    }
}

// Verify the actual emitted quads including the odd-height PIPS2 canvas.
// Moving the health board must not move the cargo row.
fn verify_rows(w: &World, member: Handle, offset: [i32; 2], frames: &[u16]) {
    verify_strip(
        w,
        member,
        offset,
        frames,
        "pips2.shp",
        4,
        (18, Some([8, 15])),
    );
}
pub(super) fn verify_strip(
    w: &World,
    member: Handle,
    offset: [i32; 2],
    frames: &[u16],
    image: &str,
    step: i32,
    (last, expected): (u16, Option<[i32; 2]>),
) {
    use std::sync::Arc;
    let frame = &w.frame;
    let scene = &w.visuals;
    let entity = frame.entities.iter().find(|e| e.handle == member).unwrap();
    let binding = &scene.config().unwrap().insignia.pips[&entity.template_id];
    assert_eq!(binding.art.image, image);
    let first = scene.overlay_frame(&binding.art, 0).unwrap();
    let [width, height] = [first.width as i32, first.height as i32];
    if let Some(size) = expected {
        assert_eq!([width, height], size);
    }
    let project_raw = |a: i64| a as f32 / crate::Q32 as f32;
    let [x, y] = project(
        project_raw(entity.x),
        project_raw(entity.y),
        project_raw(entity.z),
    );
    let mut wanted: Vec<_> = frames
        .iter()
        .enumerate()
        .map(|(n, &index)| {
            (
                x.round() as i32 + offset[0] + step * n as i32 - width / 2,
                y.round() as i32 + offset[1] - height / 2,
                index,
            )
        })
        .collect();
    wanted.sort_unstable();
    for (chosen, hovered) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut geom = Geometry::empty(&scene.sprites);
        let selected = if chosen {
            BTreeSet::from([member])
        } else {
            BTreeSet::new()
        };
        append_meters_excluding(
            &mut geom,
            &w.camera,
            frame,
            &scene.sprites,
            (scene.hidden_entities(), Some((scene, &w.host))),
            &[],
            (&selected, hovered.then_some(member), None),
        );
        let mut row: Vec<_> = geom
            .textures
            .iter()
            .filter_map(|t| {
                let index = (0..=last).find(|&k| {
                    scene
                        .overlay_frame(&binding.art, k)
                        .is_some_and(|art| Arc::ptr_eq(&t.frame, art))
                })?;
                let [l, t, r, b] = t.rect;
                assert_eq!([r - l, b - t], [width as f32, height as f32]);
                Some((l as i32, t as i32, index))
            })
            .collect();
        row.sort_unstable();
        if !chosen && !hovered {
            assert!(row.is_empty());
        } else {
            assert_eq!(
                row, wanted,
                "{:?} chosen={chosen} hovered={hovered}",
                entity.template_id
            );
        }
    }
}

fn review_rows(w: &mut World) {
    // These are production visual definitions. Only spawn, payload and
    // selection are controlled; no test-only frame tables are mounted.
    for (ty, offset, expected) in [
        ("CMIN", [-15, 10], &[0, 0, 0, 0, 0][..]),
        ("SLAV", [-4, 10], &[0, 0, 0]),
        ("SHAD", [-15, 10], &[0, 0, 0, 0, 0]),
        ("BFRT", [-15, 10], &[0, 0, 0, 0, 0]),
        ("ORCA", [-15, 7], &[13]),
        ("BEAG", [-15, 7], &[13]),
    ] {
        let unit = beams::spawn(w, ty, PLAYER, [5, 4]);
        let member = Handle(unit.to_wire());
        frame_for(w, member);
        verify_rows(w, member, offset, expected);
        let pixels = w.render_focus(
            true,
            Some(Focus {
                health_numbers: false,
                selected: &BTreeSet::from([member]),
                hover: None,
                groups: &ControlGroups::default(),
            }),
        );
        capture::png("selection", ty, [320, 180], &pixels);
        eprintln!("{ty} first={offset:?} row={expected:?}");
        w.host.step(&[Command::Despawn { entity: unit }]).unwrap();
    }
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_satellite_body_and_pick_follow_the_placed_foundation() {
    let mut w = World::match_view(
        "[Settings]\nSide=0\nColor=1\nBases=Yes\nUnitCount=0\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n",
        "AMCV",
        "AMCV_Deploy",
        "GACNST",
    );
    w.host.enable_presentation();
    beams::place(&mut w, "GAPOWR", [-2, 0]);
    let id = beams::place(&mut w, "GASPYSAT", [2, 6]);
    for _ in 0..80 {
        w.host.step(&[]).unwrap();
    }
    let handle = Handle(id.to_wire());
    review_structure(&mut w, handle, "selection-satellite", 2, 5, true);
    let body = w
        .visuals
        .sprites
        .instances
        .iter()
        .find(|s| s.entity == handle && s.primary && !s.frame.darken())
        .unwrap();
    let [x, y, z] = body.position;
    assert_eq!([x, y], [w.anchor.x as f32 + 2.5, w.anchor.y as f32 + 6.5]);
    // The retail crop starts at (40,16) within a 186x102 canvas centered on the north corner.
    let corner = project(x - 0.5, y - 0.5, z);
    let origin = project(x, y, z);
    assert_eq!(
        [
            origin[0] + body.frame.offset_x as f32 - corner[0],
            origin[1] + body.frame.offset_y as f32 - corner[1],
        ],
        [40. - 93., 16. - 51.]
    );
    let middle = w.camera.screen(project(x + 0.5, y + 0.5, z));
    assert_eq!(
        crate::sprite::pick(&w.camera, &w.index, &w.visuals.sprites, middle),
        Some(handle)
    );
}

fn review_structure(w: &mut World, member: Handle, group: &str, rows: i32, rise: i32, roof: bool) {
    let id = frame_for(w, member);
    let bar = &w.visuals.config().unwrap().insignia.health[&id];
    assert_eq!(i32::from(bar.slots), rows * 15 / 2);
    assert_eq!(i32::from(bar.rise), rise * 15);
    let mut hover_pixels = None;
    w.camera.zoom = 1.;
    w.camera.size = [440., 360.];
    for (title, chosen, hover) in [
        ("plain", false, None),
        ("hover", false, Some(member)),
        ("chosen", true, None),
    ] {
        let selected = if chosen {
            BTreeSet::from([member])
        } else {
            BTreeSet::new()
        };
        let pixels = w.render_focus(
            true,
            Some(Focus {
                health_numbers: false,
                selected: &selected,
                hover,
                groups: &ControlGroups::with_number(member, 0),
            }),
        );
        capture::png(group, title, [440, 360], &pixels);
        if hover.is_some() {
            hover_pixels = Some(pixels);
        } else if chosen {
            let before = hover_pixels.as_ref().unwrap();
            let mask = diff(before, &pixels);
            assert!(mask.len() > 25);
            let left = (220 - rows * 30 + 4) as usize;
            let top = (194 + (rows - 1) * 15 - rise * 15 + 11) as usize;
            for y in top..top + 13 {
                for x in left..left + 10 {
                    let p = 4 * (y * 440 + x);
                    assert_eq!(&before[p..p + 3], &pixels[p..p + 3]);
                    if x == left || x == left + 9 || y == top || y == top + 12 {
                        assert_eq!(&pixels[p..p + 3], &[240, 248, 64], "{group} {x},{y}");
                    }
                }
            }
            // An adjacent construction yard obscures only the rear roof corner of the nearer coil.
            assert_eq!(
                mask.iter()
                    .any(|p| p / 440 < (194 - 15 * rise - 8) as usize),
                roof,
                "{group}"
            );
            assert!(
                mask.iter()
                    .any(|p| p / 440 >= (194 + rows * 15 - 2) as usize)
            );
        }
    }
}
