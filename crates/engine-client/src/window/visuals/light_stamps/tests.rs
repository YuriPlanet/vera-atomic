// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::window::visuals::runtime_tests::{Practice, entity, packet};
use crate::{sprite::SpriteScene, visuals::VisualConfig};
use engine_assets::{ArchiveSource, AssetError, SharedBytes};
use engine_render_proto::fog::{FogMode, FogView};
use std::sync::Arc;

fn cfg(image: &str) -> Result<VisualConfig, crate::visuals::VisualError> {
    let rules = engine_schema::compile_ini("test", "[Entity:Lamp]").unwrap();
    VisualConfig::compile(
        "visuals.ini",
        &format!("[AlphaImage:Lamp]\nImage={image}\nOffsetX=-3"),
        &rules.rules,
        &rules.symbols,
    )
}

struct Mask;
impl ArchiveSource for Mask {
    fn read(&self, _: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
        let mut bytes = Vec::new();
        for v in [0u16, 4, 2, 2] {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        for i in 0..2u32 {
            for v in [1u16, 0, 2, 2] {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
            bytes.extend_from_slice(&[0; 12]);
            bytes.extend_from_slice(&(56 + 4 * i).to_le_bytes());
        }
        bytes.extend_from_slice(&[254, 255, 0, 127, 50, 60, 70, 80]);
        Ok(Some(Arc::<[u8]>::from(bytes).into()))
    }
}

#[test]
fn light_moves_rotates_and_is_removed_at_the_observation_boundary() {
    assert!(cfg("test.pal").is_err());
    assert!(cfg("test.shp\nWhen.OwnerCounter=NoSuchPower").is_err());
    assert!(SceneVisuals::load(cfg("practice.shp").unwrap(), &Practice, None).is_err());
    let visuals = SceneVisuals::load(cfg("mask.shp").unwrap(), &Mask, None).unwrap();
    let camera = Camera {
        center: [0.; 2],
        zoom: 1.,
        size: [256.; 2],
    };
    let scene = SpriteScene::default();
    let draw = |p: &RenderFramePacket| {
        let mut geometry = Geometry::empty(&scene);
        visuals.append_light_stamps(&mut geometry, &camera, p, None);
        geometry.light_stamps
    };
    let mut p = packet(1, &[entity(0, 0, 0, 0)]);
    let first = draw(&p).pop().unwrap();
    assert_eq!(first.origin, [-5, -1]);
    assert_eq!(&*first.indices, &[127, 254, 255, 127, 127, 0, 127, 127]);
    p.entities[0].x = 1 << 32;
    p.entities[0].facing = 32768;
    let next = draw(&p).pop().unwrap();
    assert_eq!(next.origin, [25, 14]);
    assert_eq!(&next.indices[1..3], &[50, 60]);
    p.observer = Some(1);
    p.fog = Some(FogView {
        observer: 1,
        allied_houses: 2,
        mode: FogMode::ShroudAndFog,
        min: [0, 0],
        width: 2,
        height: 1,
        cells: vec![2, 1].into(),
    });
    assert!(draw(&p).is_empty());
    p.entities[0].x = 0;
    assert_eq!(draw(&p).len(), 1);
    p.observer = Some(0);
    assert!(draw(&p).is_empty());
    p.fog = None;
    p.entities[0].blueprint_pending = true;
    assert!(draw(&p).is_empty());
    p.entities[0].blueprint_pending = false;
    p.entities[0].x = 64 << 32;
    assert!(draw(&p).is_empty());
}

#[test]
#[ignore = "reads installed retail light masks"]
fn retail_light_index_plane_respects_missing_optional_art() {
    let root = std::env::var_os("VERA_ASSET_ROOT").unwrap();
    let source = crate::app::retail::open_visual_sources(std::path::Path::new(&root)).unwrap();
    // The stock INI names a test mask the archives don't ship. A mod can supply it.
    let present = source
        .read("alphatst.shp", 16 * 1024 * 1024)
        .unwrap()
        .is_some();
    let visuals =
        SceneVisuals::load(cfg("alphatst.shp\nOptional=yes").unwrap(), &source, None).unwrap();
    let (_, assets) = visuals.assets.as_ref().unwrap();
    assert_eq!(assets.alpha_masks.contains_key("alphatst.shp"), present);
    assert_eq!(
        SceneVisuals::load(cfg("alphatst.shp").unwrap(), &source, None).is_ok(),
        present
    );
    println!("ALPHATST installed={present}");
}

#[test]
fn a_projector_follows_turret_surface_roof_visibility_and_power() {
    use engine_map::{StaticMap, SurfaceCell, TerrainCell};
    use engine_sim::{Command, HouseId, HouseSetup, ScopeTarget};

    let rules = engine_schema::compile_ini(
        "fixture",
        "\
[Entity:Lamp]\n[Entity:Roof]\n\
[Counter:Supply]\nScope=House\nMin=0\nMax=2\nInitial=1\n\
[Counter:Drain]\nScope=House\nMin=0\nMax=2\nInitial=1\n",
    )
    .unwrap();
    let supply = rules.symbols.counter("Supply").unwrap();
    let config = VisualConfig::compile(
        "fixture",
        "\
[AlphaImage:Lamp]\nImage=mask.shp\nFacing=Turret\nProjectDistance=256\n\
When.OwnerCounter=Supply\nWhen.OwnerAtLeast=Drain\n\
[Illumination:Roof]\nReceiverHeight=512\n",
        &rules.rules,
        &rules.symbols,
    )
    .unwrap();
    let visuals = SceneVisuals::load(config, &Mask, None).unwrap();
    let lamp = rules.symbols.template("Lamp").unwrap().0;
    let roof = rules.symbols.template("Roof").unwrap().0;
    let floor = |height, ramp| TerrainCell {
        height,
        ramp,
        blocked: false,
        edges: 15,
        land_type: 0,
    };
    let bridge = CellCoord { x: 1, y: 0 };
    let map = StaticMap::from_cells(vec![
        (CellCoord { x: 0, y: 0 }, floor(0, 0)),
        (bridge, floor(0, 0)),
        (CellCoord { x: 0, y: 1 }, floor(0, 1)),
    ])
    .unwrap()
    .with_topology(
        vec![SurfaceCell {
            node: SurfaceNode {
                cell: bridge,
                surface: SurfaceId(1),
            },
            terrain: floor(2, 0),
        }],
        vec![],
    )
    .unwrap();
    let mut host = SessionHost::new(
        map,
        rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        vec![],
    )
    .unwrap();
    let camera = Camera {
        center: [0.; 2],
        zoom: 1.,
        size: [256.; 2],
    };
    let scene = SpriteScene::default();
    let draw = |host: &SessionHost, packet: &RenderFramePacket| {
        let mut geometry = Geometry::empty(&scene);
        visuals.append_light_stamps(&mut geometry, &camera, packet, Some(host));
        geometry.light_stamps
    };
    let half = 1 << 31;
    let mut p = packet(
        1,
        &[entity(1, lamp, half, half), entity(2, roof, 3 * half, half)],
    );
    let origin = |x, y, z| {
        let [x, y] = crate::project(x, y, z);
        [x.round() as i32 - 2, y.round() as i32 - 1]
    };
    let top = draw(&host, &p).pop().unwrap();
    assert_eq!(top.origin, origin(1.5, 0.5, 2.));
    p.entities[1].blueprint_pending = true;
    let level = (engine_math::TERRAIN_LEVEL_Q32 as f64 / crate::Q32) as f32;
    assert_eq!(draw(&host, &p)[0].origin, origin(1.5, 0.5, 2. * level));
    p.entities[0].turret_facing = Some(16384);
    assert_eq!(draw(&host, &p)[0].origin, origin(0.5, 1.5, 0.5 * level));
    p.observer = Some(0);
    p.fog = Some(FogView {
        observer: 0,
        allied_houses: 1,
        mode: FogMode::ShroudAndFog,
        min: [0, 0],
        width: 2,
        height: 2,
        cells: vec![2, 2, 1, 1].into(),
    });
    assert!(draw(&host, &p).is_empty(), "hidden receiver");
    p.entities[0].turret_facing = None;
    assert_eq!(draw(&host, &p).len(), 1);
    host.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: supply,
        delta: -1,
    }])
    .unwrap();
    assert!(draw(&host, &p).is_empty(), "power outage");
    host.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: supply,
        delta: 1,
    }])
    .unwrap();
    assert_eq!(draw(&host, &p).len(), 1);
    p.entities.clear();
    assert!(draw(&host, &p).is_empty());

    // The first set hit a real surface, but outside the narrow view.
    // None should consume a stamp, or enter the saturation count.
    use crate::geometry::MAX_LIGHT_STAMPS;
    let narrow = Camera {
        center: crate::project(1.5, 0.5, 2. * level),
        size: [32.; 2],
        ..camera
    };
    let mut p = packet(2, &[]);
    for i in 0..MAX_LIGHT_STAMPS {
        let mut actor = entity(10 + i as u64, lamp, half, half);
        actor.turret_facing = Some(16384);
        p.entities.push(actor);
    }
    p.entities.push(entity(1, lamp, half, half));
    let render = |p: &RenderFramePacket| {
        let mut g = Geometry::empty(&scene);
        visuals.append_light_stamps(&mut g, &narrow, p, Some(&host));
        (g.light_stamps.len(), g.dropped_stamps)
    };
    assert_eq!(render(&p), (1, 0));
    for actor in &mut p.entities {
        actor.turret_facing = None;
    }
    assert_eq!(render(&p), (MAX_LIGHT_STAMPS, 1));
    p.entities.truncate(1);
    assert_eq!(render(&p), (1, 0));
}

#[test]
fn checked_sweep_brakes_and_reverses_without_incremental_state() {
    for extra in [
        "Facing=Auto",
        "SpotSize=5",
        "Sweep=1,1,1",
        "ProjectDistance=-1",
        "ProjectDistance=0\nSweep=0.2,0.1,0.1",
        "ProjectDistance=10\nSweep=NaN,0.2,0.1",
        "ProjectDistance=10\nSweep=1,0,0.1",
        "ProjectDistance=10\nSweep=1,0.2,0.1,1",
    ] {
        assert!(cfg(&format!("test.shp\n{extra}")).is_err(), "{extra}");
    }
    let config = cfg("mask.shp\nProjectDistance=2000\nSweep=0.5,0.015,0.0025").unwrap();
    let spec = config.alpha_images[&0].projection.unwrap().sweep.unwrap();
    assert_eq!(sweep_angle(0, spec), -0.25);
    assert_eq!(sweep_angle(40, spec), 0.25);
    assert_eq!(sweep_angle(80, spec), -0.25);
    for t in 0..40 {
        let current = sweep_angle(t, spec);
        let next = sweep_angle(t + 1, spec);
        assert!(next >= current && next - current <= spec[1] + 0.00001);
        assert_eq!(sweep_angle(80 - t, spec), current);
    }
}

#[test]
fn stock_flash_limits_filter_warhead_masks_but_preserve_particle_motion() {
    use crate::app::skirmish::pack::{feedback_session, feedback_visuals};
    let pack = feedback_session();
    let host = &pack.host;
    let config = feedback_visuals(host);
    assert!(
        config.light_detail.combat
            && config.light_detail.flashes
            && config.light_detail.warhead_particles
    );
    for (group, coefficient) in [
        (
            "ORCA BEAG HORNET ASW PDPLANE BPLN SPYP V3Launcher_Projectile V3_PrimaryElite_Projectile DredLauncher_Projectile DRED_PrimaryElite_Projectile CMISL_Projectile CMISLElite_Projectile",
            0.8,
        ),
        ("ZEP SHAD HIND SCHP DISK JUMPJET", 0.6),
    ] {
        for name in group.split_whitespace() {
            let template = host.symbols().template(name).unwrap().0;
            let style = config.illumination(template).unwrap();
            assert_eq!(style.air_level_scale, coefficient, "{name}");
            assert_eq!(style.extra_light, 200, "{name}");
        }
    }
    let tank = host.symbols().template("MTNK").unwrap().0;
    for (level, override_flash, expected) in [
        (0, "", false),
        (1, "", true),
        (0, "AlphaImage.LightFlash=no", true),
    ] {
        let cfg = VisualConfig::compile(
            "effects",
            &format!("\
[LightDetail]\nLevel={level}\nWarheadParticles=yes\nFlashMinimum=1\n\
[Emitter:MTNK:Burn]\nMode=Point\nOnDeathWarhead=AP\nCount=1\nLifetime=5\nAlphaImage=mask.shp\n{override_flash}\n"),
            host.rules(),
            host.symbols(),
        ).unwrap();
        let particle = cfg.emitters(tank)[0].motion.as_ref().unwrap();
        assert_eq!(particle.mask.is_some(), expected);
    }
}

#[test]
fn particle_flash_follows_motion_without_hiding_non_flashing_lights() {
    let compile = |level: u8, hide: &str, flash: &str| {
        let rules = engine_schema::compile_ini("fixture", "[Entity:Lamp]\n").unwrap();
        VisualConfig::compile(
            "fixture",
            &format!(
                "\
[LightDetail]\nLevel={level}\nFlashMinimum=1\nHideFlashes={hide}\n\
[Emitter:Lamp:Light]\nMode=Point\nPeriod=7\nCount=1\nLifetime=4\nVelocity=96,0,16\n\
AlphaImage=mask.shp\nAlphaImage.LightFlash={flash}\n\
[AlphaImage:Lamp]\nSpotSize=80\n"
            ),
            &rules.rules,
            &rules.symbols,
        )
    };
    assert!(compile(3, "no", "yes").is_err());
    let camera = Camera {
        center: [0.; 2],
        zoom: 1.,
        size: [512.; 2],
    };
    let scene = SpriteScene::default();
    for (level, hide, flash, count) in [
        (1, "no", "yes", 2),
        (0, "no", "yes", 1),
        (2, "yes", "yes", 1),
        (0, "yes", "no", 2),
    ] {
        let mut visuals =
            SceneVisuals::load(compile(level, hide, flash).unwrap(), &Mask, None).unwrap();
        let mut p = packet(1, &[entity(1, 0, 0, 0)]);
        let mut draw = |packet: &RenderFramePacket| {
            visuals.update(packet, &[], &[]).unwrap();
            let mut geometry = Geometry::empty(&scene);
            visuals.append_light_stamps(&mut geometry, &camera, packet, None);
            geometry.light_stamps
        };
        let first = draw(&p);
        assert_eq!(first.len(), count);
        assert_eq!(first.last().unwrap().size, [323, 161]);
        p.frame = 2;
        let next = draw(&p);
        assert_eq!(next.len(), count);
        if count == 2 {
            assert_ne!(first[0].origin, next[0].origin);
        }
        p.frame = 5;
        assert_eq!(draw(&p).len(), 1);
    }
}
