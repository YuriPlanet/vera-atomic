// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Retail-art verification of the skirmish pack and building memory.
use super::*;
use crate::{geometry::FogRender, sprite::SpriteScene};
use engine_render_proto::fog::FogCell;
use std::{collections::BTreeSet, io::Write};

fn draw(
    camera: &Camera,
    index: &TerrainIndex,
    terrain: &StaticGeometry,
    frame: &RenderFramePacket,
    sprites: &SpriteScene,
    visuals: &SceneVisuals,
) -> Vec<u8> {
    let mut geometry = geometry::build_with_sprites(
        camera,
        index,
        terrain,
        (frame, &[], sprites),
        &BTreeSet::new(),
        None,
        &[],
    );
    let mut fog = FogRender::new(frame.fog.as_ref().unwrap().clone(), [0, 0, 0], 0.5);
    fog.shroud_mask = visuals.shroud_mask().cloned();
    fog.fog_mask = visuals.fog_mask().cloned();
    geometry.set_fog(Some(fog));
    pollster::block_on(crate::gpu::render_offscreen(camera, terrain, &geometry)).unwrap()
}

fn save(name: &str, pixels: &[u8]) {
    if let Some(root) = std::env::var_os("VERA_TEST_ARTIFACT_DIR") {
        let root = PathBuf::from(root);
        std::fs::create_dir_all(&root).unwrap();
        let mut file = std::io::BufWriter::new(std::fs::File::create(root.join(name)).unwrap());
        file.write_all(b"P6\n960 640\n255\n").unwrap();
        for pixel in pixels.as_chunks::<4>().0 {
            file.write_all(&pixel[..3]).unwrap();
        }
    }
}

#[test]
#[ignore = "requires installed retail YR assets and a GPU adapter"]
fn retail_skirmish_fog_ghost_pixels_and_reobserve() {
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let scene = SceneFile::read(&dir.join("testing/visibility.scene.ini")).unwrap();
    let overlay = std::fs::read_to_string(dir.join("testing/visibility.ini")).unwrap();
    let compiled = crate::app::skirmish::pack::compile_extra(&[("visibility.ini", &overlay)]);
    let (loaded, art) =
        load_scenario_map_with_art(&dir.join("scenario.map"), &root, &scene).unwrap();
    let mut session =
        ScenarioSession::from_compiled(std::sync::Arc::new(loaded.map), compiled, 0, Some(&scene))
            .unwrap();
    let host = &mut session.host;
    let config = VisualConfig::compile(
        "visuals.ini",
        &VisualConfig::read(dir.join("visuals.ini")).unwrap(),
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    let mut visuals = SceneVisuals::load(config, art.source(), host.map().bounds()).unwrap();
    assert!(visuals.shroud_mask().is_some() && visuals.fog_mask().is_some());
    let index = TerrainIndex::with_art(host.terrain(), &art.terrain).unwrap();
    let terrain =
        StaticGeometry::with_art(host.terrain(), &art.terrain, &CacheStats::default()).unwrap();
    let target_template = host.symbols().template("GACNST").unwrap();
    let target = host
        .sim()
        .entities()
        .find(|&id| {
            host.sim().template(id) == Some(target_template)
                && host.sim().owner(id) == Some(HouseId(1))
        })
        .unwrap();
    let unit_template = host.symbols().template("PCV").unwrap();
    let enemy_unit = host
        .sim()
        .entities()
        .find(|&id| {
            host.sim().template(id) == Some(unit_template)
                && host.sim().owner(id) == Some(HouseId(1))
        })
        .unwrap();
    let caster = find(host, "SMCV");
    let target_cell = host.sim().position(target).unwrap().cell_floor();
    let ability = host.symbols().ability("Ability_Survey").unwrap();
    let reveal = || Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability,
    };
    let initial = host.snapshot_for(HouseId(0), None);
    assert_eq!(
        initial
            .fog
            .as_ref()
            .unwrap()
            .get(target_cell.x, target_cell.y),
        FogCell::Unexplored
    );
    host.step(&[reveal()]).unwrap();
    let visible = host.snapshot_for(HouseId(0), None);
    assert!(
        visible
            .entities
            .iter()
            .any(|entity| entity.handle == Handle(target.to_wire()))
    );
    visuals
        .update_with_terrain(&visible, &[], &[], Some(&index), Some(host))
        .unwrap();
    let target_sprite = visuals
        .sprites
        .instances
        .iter()
        .find(|sprite| sprite.entity == Handle(target.to_wire()) && sprite.primary)
        .unwrap()
        .clone();
    let unit_sprite = visuals
        .sprites
        .instances
        .iter()
        .find(|sprite| sprite.entity == Handle(enemy_unit.to_wire()) && sprite.primary)
        .unwrap()
        .clone();
    let camera = camera_at(&visible, target);
    let live_pixels = draw(
        &camera,
        &index,
        &terrain,
        &visible,
        &visuals.sprites,
        &visuals,
    );
    let mut no_unit = visuals.sprites.clone();
    no_unit
        .instances
        .retain(|sprite| sprite.entity != Handle(enemy_unit.to_wire()));
    let unit_control = draw(&camera, &index, &terrain, &visible, &no_unit, &visuals);
    let unit_changed = live_pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(unit_control.as_chunks::<4>().0)
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        unit_changed > 0,
        "visible non-building unit must change rendered pixels"
    );
    for _ in 0..45 {
        host.step(&[]).unwrap();
    }
    let fogged = host.snapshot_for(HouseId(0), None);
    assert_eq!(
        fogged
            .fog
            .as_ref()
            .unwrap()
            .get(target_cell.x, target_cell.y),
        FogCell::Fog
    );
    assert!(
        !fogged
            .entities
            .iter()
            .any(|entity| entity.handle == Handle(target.to_wire()))
    );
    assert!(
        !fogged
            .entities
            .iter()
            .any(|entity| entity.handle == Handle(enemy_unit.to_wire()))
    );
    visuals
        .update_with_terrain(&fogged, &[], &[], Some(&index), Some(host))
        .unwrap();
    assert!(
        visuals
            .remembered_buildings()
            .any(|building| building.cell == [target_cell.x, target_cell.y])
    );
    assert!(
        !visuals
            .sprites
            .instances
            .iter()
            .any(|sprite| sprite.entity == Handle(enemy_unit.to_wire())
                || (sprite.entity == Handle(u64::MAX) && sprite.position == unit_sprite.position))
    );
    assert!(
        visuals
            .sprites
            .instances
            .iter()
            .any(|sprite| sprite.entity == Handle(u64::MAX)
                && sprite.position == target_sprite.position
                && !sprite.primary
                && !sprite.pickable)
    );
    let ghost_pixels = draw(
        &camera,
        &index,
        &terrain,
        &fogged,
        &visuals.sprites,
        &visuals,
    );
    let mut no_ghost = visuals.sprites.clone();
    no_ghost.instances.retain(|sprite| {
        !(sprite.entity == Handle(u64::MAX) && sprite.position == target_sprite.position)
    });
    let control = draw(&camera, &index, &terrain, &fogged, &no_ghost, &visuals);
    let changed = ghost_pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(control.as_chunks::<4>().0)
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        changed > 0,
        "remembered building must change rendered pixels"
    );
    host.step(&[reveal()]).unwrap();
    let again = host.snapshot_for(HouseId(0), None);
    visuals
        .update_with_terrain(&again, &[], &[], Some(&index), Some(host))
        .unwrap();
    assert!(
        again
            .entities
            .iter()
            .any(|entity| entity.handle == Handle(target.to_wire()))
    );
    assert!(
        visuals
            .sprites
            .instances
            .iter()
            .any(|sprite| sprite.entity == Handle(target.to_wire()) && sprite.primary)
    );
    assert!(!visuals.sprites.instances.iter().any(
        |sprite| sprite.entity == Handle(u64::MAX) && sprite.position == target_sprite.position
    ));
    let again_pixels = draw(
        &camera,
        &index,
        &terrain,
        &again,
        &visuals.sprites,
        &visuals,
    );
    for _ in 0..45 {
        host.step(&[]).unwrap();
    }
    let hidden_again = host.snapshot_for(HouseId(0), None);
    visuals
        .update_with_terrain(&hidden_again, &[], &[], Some(&index), Some(host))
        .unwrap();
    host.step(&[Command::Despawn { entity: target }]).unwrap();
    let destroyed_hidden = host.snapshot_for(HouseId(0), None);
    visuals
        .update_with_terrain(&destroyed_hidden, &[], &[], Some(&index), Some(host))
        .unwrap();
    assert!(
        visuals
            .remembered_buildings()
            .any(|building| building.cell == [target_cell.x, target_cell.y])
    );
    host.step(&[reveal()]).unwrap();
    let cleared = host.snapshot_for(HouseId(0), None);
    visuals
        .update_with_terrain(&cleared, &[], &[], Some(&index), Some(host))
        .unwrap();
    assert!(
        !cleared
            .entities
            .iter()
            .any(|entity| entity.handle == Handle(target.to_wire()))
    );
    assert!(
        !visuals
            .remembered_buildings()
            .any(|building| building.cell == [target_cell.x, target_cell.y])
    );
    assert!(!visuals.sprites.instances.iter().any(
        |sprite| sprite.entity == Handle(u64::MAX) && sprite.position == target_sprite.position
    ));
    let cleared_pixels = draw(
        &camera,
        &index,
        &terrain,
        &cleared,
        &visuals.sprites,
        &visuals,
    );
    let cleared_changed = again_pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(cleared_pixels.as_chunks::<4>().0)
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        cleared_changed > 0,
        "re-observation must clear destroyed building pixels"
    );
    for (name, image) in [
        ("01-observed", &live_pixels),
        ("02-remembered", &ghost_pixels),
        ("03-revealed", &again_pixels),
        ("04-cleared", &cleared_pixels),
    ] {
        crate::window::visuals::capture::png("visibility", name, [960, 640], image);
    }
    save("skirmish-fog-live.ppm", &live_pixels);
    save("skirmish-fog-memory.ppm", &ghost_pixels);
    save("skirmish-fog-memory-control.ppm", &control);
    save("skirmish-fog-live-no-unit.ppm", &unit_control);
    save("skirmish-fog-cleared.ppm", &cleared_pixels);
    println!(
        "target={target_cell:?} ghost_changed_pixels={changed} unit_changed_pixels={unit_changed} cleared_changed_pixels={cleared_changed} camera={:?} zoom={}",
        camera.center, camera.zoom
    );
}
