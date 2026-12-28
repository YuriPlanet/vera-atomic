// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Reuse the window's world preparation for retail offscreen evidence.
use crate::{
    app::retail::RetailArt,
    geometry::{CacheStats, StaticGeometry},
    session::SessionHost,
    sprite::{self, SpriteScene},
    terrain::TerrainIndex,
    visuals::VisualConfig,
    window::visuals::{SceneLighting, SceneVisuals},
};
use engine_render_proto::RenderFramePacket;

pub(super) fn scene(
    host: &SessionHost,
    frame: &RenderFramePacket,
    art: &RetailArt,
    index: &TerrainIndex,
    text: &str,
    colors: &[u32],
) -> (StaticGeometry, SceneVisuals, SpriteScene) {
    let mut config = VisualConfig::compile_for_theater(
        "skirmish-pack/visuals.ini",
        text,
        host.rules(),
        host.symbols(),
        Some(&art.theater),
    )
    .unwrap();
    config.apply_house_color_indices(colors);
    let mut visuals = SceneVisuals::load(config, art.source(), host.map().bounds()).unwrap();
    visuals.set_map_overlays(art.map_overlays.clone());
    visuals
        .update_with_terrain(
            frame,
            &frame.transient_fx.cues,
            &[],
            Some(index),
            Some(host),
        )
        .unwrap();
    let mut terrain =
        StaticGeometry::with_art(host.terrain(), &art.terrain, &CacheStats::default()).unwrap();
    let mut lighting = SceneLighting::from_map(visuals.config(), art.lighting);
    lighting.update(frame, visuals.config());
    lighting.relight(&mut terrain, host.terrain());
    assert!(
        visuals.shroud_mask().is_some() && visuals.fog_mask().is_some(),
        "real pack fog assets must resolve"
    );
    let mut sprites = visuals.sprites.clone();
    lighting.apply(index, &mut sprites);

    (terrain, visuals, sprites)
}

pub(super) fn prepare(
    host: &SessionHost,
    frame: &RenderFramePacket,
    art: &RetailArt,
    index: &TerrainIndex,
    text: &str,
) -> (StaticGeometry, SceneVisuals, SpriteScene) {
    let (terrain, visuals, sprites) = scene(host, frame, art, index, text, &[]);
    // XMP29U2 has non-neutral lighting. Other retail maps used by scene()
    // can legitimately leave every vertex and sprite at unit intensity.
    assert!(
        terrain
            .texture_vertices()
            .iter()
            .any(|vertex| vertex.lighting != [1.0; 4]),
        "map lighting must reach terrain vertices"
    );
    assert!(
        sprites
            .instances
            .iter()
            .any(|sprite| sprite.lighting != [1.0; 4]),
        "map lighting must reach world sprites"
    );
    if frame
        .entities
        .iter()
        .any(|e| Some(e.template_id) == host.symbols().template("GACNST").map(|t| t.0))
    {
        pads::check(
            host,
            frame,
            index,
            &terrain,
            visuals.config().unwrap().clone(),
            art,
        );
    }
    (terrain, visuals, sprites)
}

// Keep the actual retail scene unchanged. Replace only the isolated render packet.
mod pads;
