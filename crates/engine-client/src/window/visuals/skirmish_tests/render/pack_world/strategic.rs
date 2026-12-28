// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Exercise real command, snapshot, lighting, overlay and GPU paths together.
use super::*;
use crate::window::controls::ControlGroups;
use engine_sim::{AbilityCaster, OwnerBinding, ScopeTarget};

mod charge;

fn local() -> World {
    let mut w = World::match_view(
        "[Settings]\nSide=9\nColor=1\nBases=Yes\nUnitCount=0\nAIPlayers=1\nSuperWeapons=Yes\n[HouseHandicaps]\nMulti2=1\n",
        "PCV",
        "PCV_Deploy",
        "YACNST",
    );
    w.host.enable_presentation();
    w.camera.center = project_cell(
        w.anchor.x + 4,
        w.anchor.y + 4,
        w.index.height(w.anchor.x, w.anchor.y),
    );
    w
}

fn observe(w: &mut World, house: HouseId, reset: bool) {
    w.frame = w.host.snapshot_for(house, (!reset).then_some(&w.frame));
    w.visuals
        .update_with_terrain(
            &w.frame,
            &w.frame.transient_fx.cues,
            &[],
            Some(&w.index),
            Some(&w.host),
        )
        .unwrap();
}

fn overlay(w: &mut World, select: Option<EntityId>) -> Vec<u8> {
    w.render_focus(
        true,
        Some(selection::Focus {
            health_numbers: false,
            selected: &select.map(|id| Handle(id.to_wire())).into_iter().collect(),
            hover: None,
            groups: &ControlGroups::default(),
        }),
    )
}

fn record(w: &World, group: &str, i: u64, rgba: &[u8]) {
    capture::png(
        group,
        &format!("{i:04}"),
        w.camera.size.map(|x| x as u32),
        rgba,
    );
}

#[test]
#[ignore = "installed skirmish art and GPU"]
fn retail_strategic_control_links() {
    let mut w = local();
    let line_color = w
        .visuals
        .config()
        .unwrap()
        .representative_color(PLAYER.0)
        .unwrap();
    let victim = beams::spawn(&mut w, "AMCV", OPPONENT, [6, 4]);
    let source = beams::spawn(&mut w, "YURIPR", PLAYER, [2, 5]);
    // InitialScanSpread distributes initial acquisition over ticks 0 through 15.
    for _ in 0..15 {
        if w.host.sim().owner_bound(victim) {
            break;
        }
        w.host.step(&[]).unwrap();
    }
    let Some(OwnerBinding::Temporary { since, .. }) = w.host.sim().owner_binding(victim) else {
        panic!("not controlled")
    };
    let mut rings = Vec::new();
    for i in 0..30 {
        if i > 0 {
            w.host.step(&[]).unwrap();
        }
        observe(&mut w, PLAYER, i == 0);
        let age = w.frame.frame - since;
        let base = w.render_scene();
        assert_eq!(age, i);
        let view = overlay(
            &mut w,
            match i {
                24..=26 => Some(source),
                27.. => Some(victim),
                _ => None,
            },
        );
        let line = link_pixels(line_color, &view);
        if (20..24).contains(&i) {
            assert_eq!(line, 0);
        } else {
            assert!(line > 100, "link at {age}");
        }
        if i < 24 {
            let mark = mark_pixels(line_color, &base, &view);
            assert!(mark.len() > 24, "missing temporary ring at {age}");
            if i >= 8 {
                assert_eq!(mark, rings[i as usize % 8]);
            } else {
                rings.push(mark);
            }
        }
        record(&w, "links", i, &view);
    }
    verify_cycle(&rings);
    // Same instant, no inherited permissions for the previous owner.
    observe(&mut w, OPPONENT, true);
    let hidden = overlay(&mut w, None);
    assert_eq!(link_pixels(line_color, &hidden), 0);
    assert!(mark_pixels(line_color, &w.render_scene(), &hidden).is_empty());
    observe(&mut w, PLAYER, true);
    assert!(link_pixels(line_color, &overlay(&mut w, Some(source))) > 100);
    w.host.step(&[Command::Despawn { entity: source }]).unwrap();
    observe(&mut w, PLAYER, false);
    let view = overlay(&mut w, None);
    record(&w, "links", 30, &view);
    assert!(!w.host.sim().owner_bound(victim));
    assert_eq!(w.host.sim().owner(victim), Some(OPPONENT));
    assert_eq!(link_pixels(line_color, &view), 0);
    assert!(mark_pixels(line_color, &w.render_scene(), &view).is_empty());
    // Same vehicle, permanent claim. No controller link or stale temporary mark.
    power(&mut w);
    let dominator = beams::place(&mut w, "YAPPET", [0, 5]);
    for _ in 0..9000 {
        w.host.step(&[]).unwrap();
    }
    launch(&mut w, dominator.into(), "PsychicDominatorSpecial", [6, 4]);
    // Frame the elevated clip as well as the capture ring on the ground.
    w.camera.size = [560., 480.];
    w.camera.center[1] -= 40.;
    let mut claims = Vec::new();
    for i in 0..=28 {
        if i > 0 {
            w.host.step(&[]).unwrap();
        }
        observe(&mut w, PLAYER, i == 0);
        let base = w.render_scene();
        let view = overlay(&mut w, None);
        record(&w, "claim", i, &view);
        if i == 18 {
            let parts = |name: &str| {
                let id = w.host.symbols().template(name).unwrap().0;
                let entity = w
                    .frame
                    .entities
                    .iter()
                    .find(|e| e.template_id == id)
                    .unwrap();
                let item = w
                    .visuals
                    .sprites
                    .instances
                    .iter()
                    .find(|s| s.entity == entity.handle && s.primary)
                    .unwrap();
                assert_eq!(item.band, crate::sprite::DisplayBand::Air);
                assert!(item.pick_through && !item.frame.writes_depth());
                let [x, y, z] = item.position;
                let top = crate::project(x, y, z)[1] + item.frame.offset_y as f32;
                top + item.frame.height as f32 / 2.
            };
            let rise = parts("Superweapon_DominatorRing") - parts("Superweapon_DominatorOrigin");
            assert!(
                (rise - 108.).abs() < 18.,
                "projected head/ring separation {rise}"
            );
        }
        assert_eq!(link_pixels(line_color, &view), 0);
        let mark = mark_pixels(line_color, &base, &view);
        assert_eq!(
            w.host.sim().owner_binding(victim),
            (i >= 13).then_some(OwnerBinding::Permanent)
        );
        if i < 13 {
            assert!(mark.is_empty());
        } else {
            assert!(mark.len() > 24);
            if i < 21 {
                claims.push(mark);
            } else {
                assert_eq!(mark, claims[(i - 21) as usize]);
            }
        }
    }
    verify_cycle(&claims);
    assert!(claims.iter().all(|a| !rings.contains(a)));
}

// Recognize the actual house tint and its thirty-one authored highlights.
fn in_link(color: [u8; 3], pixel: &[u8]) -> bool {
    if pixel[0] < color[0] || pixel[1] < color[1] || pixel[2] < color[2] {
        return false;
    }
    (0..32u16).any(|i| pixel[..3] == color.map(|c| c + (u16::from(255 - c) * i / 32) as u8))
}
fn link_pixels(line_color: [u8; 3], view: &[u8]) -> usize {
    view.as_chunks::<4>()
        .0
        .iter()
        .filter(|p| in_link(line_color, p.as_slice()))
        .count()
}

fn mark_pixels(line_color: [u8; 3], base: &[u8], view: &[u8]) -> Vec<(usize, [u8; 3])> {
    base.as_chunks::<4>()
        .0
        .iter()
        .zip(view.as_chunks::<4>().0.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b && !in_link(line_color, b.as_slice()))
        .map(|(i, (_, p))| (i, [p[0], p[1], p[2]]))
        .collect()
}

fn verify_cycle<T: PartialEq>(marks: &[T]) {
    assert_eq!(marks.len(), 8);
    for (i, mark) in marks.iter().enumerate() {
        assert!(!marks[..i].contains(mark));
    }
}

fn launch(w: &mut World, caster: AbilityCaster, name: &str, at: [i32; 2]) {
    request(w, caster, name);
    confirm(w, caster, at);
}

fn request(w: &mut World, caster: AbilityCaster, name: &str) {
    let ability = w.host.symbols().ability(name).unwrap();
    w.host
        .step(&[Command::RequestAbility {
            house: PLAYER,
            caster,
            ability,
        }])
        .unwrap();
}
fn confirm(w: &mut World, caster: AbilityCaster, at: [i32; 2]) {
    let cast = w
        .host
        .sim()
        .cast_sessions(caster)
        .first()
        .unwrap_or_else(|| panic!("{caster:?}: {:?}", w.host.sim().diagnostics()))
        .id;
    w.host
        .step(&[Command::SelectAbilityTarget {
            house: PLAYER,
            caster,
            cast,
            attempt: 0,
            stage: 0,
            target: AbilityTarget::Cell(CellCoord {
                x: w.anchor.x + at[0],
                y: w.anchor.y + at[1],
            }),
        }])
        .unwrap();
}

#[test]
#[ignore = "installed skirmish art and GPU"]
fn retail_strategic_lighting() {
    let mut w = local();
    power(&mut w);
    let silo = beams::place(&mut w, "NAMISL", [-3, 0]);
    let weather = beams::place(&mut w, "GAWEAT", [5, 1]);
    let dominator = beams::place(&mut w, "YAPPET", [0, 5]);
    for _ in 0..9000 {
        w.host.step(&[]).unwrap();
    }
    launch(&mut w, silo.into(), "NukeSpecial", [10, 10]);
    let start = w.host.sim().frame();
    // Ascent ends at 190 ticks, the 25 lepton/tick fall lands at 1002.
    for i in 1..=1054 {
        match i {
            579 => request(&mut w, weather.into(), "LightningStormSpecial"),
            580 => confirm(&mut w, weather.into(), [10, 10]),
            992 => request(&mut w, dominator.into(), "PsychicDominatorSpecial"),
            993 => confirm(&mut w, dominator.into(), [10, 10]),
            _ => {
                w.host.step(&[]).unwrap();
            }
        }
        assert_eq!(w.host.sim().frame(), start + i);
        let expected = match i {
            1002..=1045 => {
                let phase = (i - 1001) as f32;
                let alpha = if phase <= 30. {
                    phase / 30.
                } else {
                    (45. - phase) / 15.
                };
                Some([0.75, 0.50, 0.25].map(|gain| 1. + gain * alpha))
            }
            830..=1001 => Some([0.30, 0.40, 0.75]),
            1046..=1052 => Some([0.85, 0.20, 0.30]),
            _ => None,
        };
        assert_eq!(
            w.visuals
                .config()
                .unwrap()
                .scene_override(w.host.sim())
                .map(|l| l.rgb),
            expected,
            "profile at {i}"
        );
        if (828..=831).contains(&i) || i >= 960 {
            observe(&mut w, PLAYER, i == 828 || i == 960);
            let view = overlay(&mut w, None);
            record(&w, "sky", i, &view);
            // Top-layer clouds cross this building. Keep the real composite
            // and measure its underlying light in a second draw of the same tick.
            let full = w.visuals.sprites.clone();
            w.visuals
                .sprites
                .instances
                .retain(|s| s.band != crate::sprite::DisplayBand::Top);
            let under = if w.visuals.sprites.instances.len() != full.instances.len() {
                overlay(&mut w, None)
            } else {
                view.clone()
            };
            w.visuals.sprites = full;
            let roof = |pixels: &[u8]| {
                pixels
                    .as_chunks::<2240>()
                    .0
                    .iter()
                    .skip(111)
                    .take(76)
                    .flat_map(|row| row[411 * 4..526 * 4].iter().copied())
                    .collect::<Vec<_>>()
            };
            let building = roof(&under);
            if i == 1011 {
                let covered = roof(&view)
                    .iter()
                    .zip(&building)
                    .filter(|(a, b)| a.abs_diff(**b) > 20)
                    .count();
                assert!(covered > 2000, "missing cloud over roof: {covered}");
            }
            let [r, g, b] = mean_rgb(&building);
            let valid = match i {
                1031 => r > 140 && g > 110 && b > 85,
                1002..=1045 => r > g && g > b,
                830..=1001 => b > r && b > g && r < 65,
                1046..=1052 => r > 2 * g && r > b + 30,
                _ => r > g && g > b && r < 2 * g,
            };
            assert!(valid, "frame {i}, RGB {r} {g} {b}");
        }
    }
}

fn mean_rgb(view: &[u8]) -> [usize; 3] {
    let mut sums = [0; 3];
    for p in view.as_chunks::<4>().0.iter() {
        for k in 0..3 {
            sums[k] += p[k] as usize;
        }
    }
    sums.map(|n| n / (view.len() / 4))
}

fn power(w: &mut World) {
    w.host
        .step(&[Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: w.host.symbols().counter("Power_Supply").unwrap(),
            delta: 2000,
        }])
        .unwrap();
}

#[test]
#[ignore = "installed skirmish art and GPU"]
fn retail_strategic_overload_slots() {
    let mut w = local();
    let line_color = w
        .visuals
        .config()
        .unwrap()
        .representative_color(PLAYER.0)
        .unwrap();
    let targets =
        [[5, 3], [5, 4], [5, 5], [5, 6]].map(|at| beams::spawn(&mut w, "AMCV", OPPONENT, at));
    let source = beams::spawn(&mut w, "MIND", PLAYER, [2, 5]);
    let mut stages = [false; 5];
    let mut full = None;
    for i in 0..=65 {
        if i != 0 {
            w.host.step(&[]).unwrap();
        }
        observe(&mut w, PLAYER, i == 0);
        let n = w.host.sim().owner_link_count(source);
        stages[n] = true;
        if n == 4 {
            full.get_or_insert(i);
        }
        let ready = full.is_some_and(|t| t <= 30);
        if i == 30 || i == 60 {
            let expected = match (i, ready) {
                (30, false) => 500,
                (60, true) => 452,
                _ => 450,
            };
            assert_eq!(
                w.host.sim().health(source),
                Some((expected, 500)),
                "i={i} fourth={full:?}"
            );
        }
        let mut slots = vec![0; 3];
        slots[..n.min(3)].fill(1);
        if n > 3 {
            slots.push(3);
        }
        selection::verify_strip(
            &w,
            Handle(source.to_wire()),
            [-5, 10],
            &slots,
            "pips.shp",
            5,
            (3, None),
        );
        let view = overlay(&mut w, Some(source));
        record(&w, "overload", i, &view);
    }
    assert!(stages[1..].iter().all(|&seen| seen));
    // A full chain at the first or second 30-tick poll starts the same 60-tick cycle.
    // Always observe health at the next two regeneration pulses after that poll.
    let fourth = full.unwrap();
    assert!(fourth <= 45);
    let check = if fourth <= 30 { 30 } else { 60 };
    let until = (check / 14 + 2) * 14;
    for _ in 65..until {
        w.host.step(&[]).unwrap();
    }
    assert_eq!(w.host.sim().health(source), Some((500 - 50 + 2, 500)));
    for _ in 0..600 {
        w.host.step(&[]).unwrap();
        if w.host.sim().health(source).is_none() {
            break;
        }
    }
    assert!(w.host.sim().health(source).is_none());
    observe(&mut w, PLAYER, true);
    for id in targets {
        assert_eq!(w.host.sim().owner(id), Some(OPPONENT));
        assert!(!w.host.sim().owner_bound(id));
    }
    let view = overlay(&mut w, None);
    assert_eq!(link_pixels(line_color, &view), 0);
    assert!(mark_pixels(line_color, &w.render_scene(), &view).is_empty());
}

#[test]
#[ignore = "installed skirmish art and GPU"]
fn retail_strategic_bolt() {
    let mut w = local();
    power(&mut w);
    let weather = beams::place(&mut w, "GAWEAT", [5, 1]);
    for _ in 0..9000 {
        w.host.step(&[]).unwrap();
    }
    launch(&mut w, weather.into(), "LightningStormSpecial", [5, 6]);
    w.camera.center = project_cell(
        w.anchor.x + 5,
        w.anchor.y + 6,
        w.index.height(w.anchor.x + 5, w.anchor.y + 6),
    );
    let config = w.visuals.config().unwrap();
    for (name, expected) in [
        ("Superweapon_StormBolt", "anim.pal"),
        ("Superweapon_StormCloud", "uniturb.pal"),
        ("Superweapon_DominatorOrigin", "anim.pal"),
        ("Superweapon_DominatorRing", "anim.pal"),
    ] {
        let id = w.host.symbols().template(name).unwrap().0;
        assert_eq!(config.definition(id).unwrap().palette, expected, "{name}");
        assert!(config.illumination(id).unwrap().intensity_only);
    }
    w.camera.center[1] -= 130.;
    w.camera.size = [620., 460.];
    w.camera.zoom = 1.25;
    let mut strike = [0; 3];
    for i in 1..=304 {
        w.host.step(&[]).unwrap();
        if i < 278 {
            continue;
        }
        observe(&mut w, PLAYER, i == 278);
        let view = w.render_scene();
        record(&w, "bolt", i, &view);
        if (288..=294).contains(&i) {
            // Isolate the first central strike from the adjacent scatter strikes.
            let flash = view
                .as_chunks::<{ 620 * 4 }>()
                .0
                .iter()
                .skip(198)
                .take(200)
                .flat_map(|row| row[261 * 4..367 * 4].as_chunks::<4>().0.iter())
                .filter(|p| p[2] > 150 && p[1] > 130 && p[2] > p[0])
                .count();
            if (290..293).contains(&i) {
                strike[(i - 290) as usize] = flash;
            } else {
                assert_eq!(flash, 0, "leaked strike at {i}");
            }
            let [r, g, b] = mean_rgb(&view);
            assert!(b > g && b > r, "storm tint missing at {i}");
        }
    }
    // Two full frames, then a shorter fading stroke before the cloud clears.
    let [first, second, tail] = strike;
    assert!(
        first > 1200 && second > 1200 && tail > 600 && tail < first.min(second),
        "{strike:?}"
    );
}
