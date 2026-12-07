// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{
    geometry::{CacheStats, StaticGeometry},
    terrain::TerrainIndex,
    window::visuals::SceneLighting,
};
use engine_assets::{AssetError, SharedBytes};

struct EmptySource;
impl ArchiveSource for EmptySource {
    fn read(&self, _: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
        Ok(None)
    }
}

fn visual_file(text: &str) -> Option<IniFile> {
    Some(IniFile {
        name: "visuals.ini".into(),
        text: text.into(),
    })
}

fn prepare_candidate(
    reload: &SandboxReload,
    host: &crate::session::SessionHost,
    frame: &RenderFramePacket,
    visuals: &SceneVisuals,
    text: Option<&str>,
) -> Result<PreparedReload, Box<dyn Error>> {
    reload.prepare(
        ConfigFiles {
            rules: super::tests::rule(
                "[Locomotor:OverlayWalk]\nMode=GroundTrack\nSpeed=0.5\n[UiPanel:Lab]\n",
            ),
            visuals: text.and_then(visual_file),
            ..Default::default()
        },
        CurrentSandbox {
            terrain: None,
            host,
            frame,
            visual_alpha: &host.visual_alpha(),
            visuals,
            sidebar: None,
            audio: None,
            selected: &BTreeSet::new(),
            viewport: None,
            recording: true,
        },
        || Ok(EmptySource),
        || Ok(EmptySource),
    )
}

#[test]
fn paused_f5_relights_and_removing_section_restores_neutral() {
    let (mut reload, active) = super::tests::sandbox();
    let host = &active.host;
    let frame = host.snapshot();
    let frame_number = frame.frame;
    let hash = host.sim().state_hash();
    let initial = "[Lighting]\nAmbient=.5\nRed=.8\nGreen=.7\nBlue=.6\n";
    reload.accepted.visuals = visual_file(initial);
    let config = reload
        .accepted
        .visual_config(host.rules(), host.symbols())
        .unwrap()
        .unwrap();
    let mut visuals = SceneVisuals::load(config, &EmptySource, host.map().bounds()).unwrap();
    visuals.update(&frame, &[], &host.visual_alpha()).unwrap();
    let terrain = host.terrain();
    let index = TerrainIndex::new(terrain);
    let mut geometry = StaticGeometry::new(terrain, &CacheStats::default());
    let mut lighting = SceneLighting::new(visuals.config().unwrap().lighting());
    lighting.update(&frame, visuals.config());
    lighting.relight(&mut geometry, terrain);
    let initial_color = geometry.vertices()[0].color;
    let mut sprites = visuals.sprites.clone();
    lighting.apply(&index, &mut sprites);
    assert_eq!(sprites.instances[0].lighting, [0.8, 0.7, 0.6, 0.5]);

    let candidate = prepare_candidate(
        &reload,
        host,
        &frame,
        &visuals,
        Some("[Lighting]\nAmbient=.75\nRed=.4\n"),
    )
    .unwrap();
    assert!(candidate.world.is_none());
    reload.accepted = candidate.files;
    visuals = candidate.visuals.unwrap();
    let ranges = lighting.reconfigure(visuals.config(), &frame, &mut geometry, terrain);
    assert_eq!(ranges.len(), 1);
    assert_eq!(ranges[0], 0..geometry.terrain_vertex_count());
    assert_ne!(geometry.vertices()[0].color, initial_color);
    let mut sprites = visuals.sprites.clone();
    lighting.apply(&index, &mut sprites);
    assert_eq!(sprites.instances[0].lighting, [0.4, 1.0, 1.0, 0.75]);

    let unlit = geometry.vertices()[0].color;
    let candidate = prepare_candidate(&reload, host, &frame, &visuals,
        Some("[Lighting]\nAmbient=.75\nRed=.4\n[Illumination:Scout]\nLightVisibility=256\nLightIntensity=.25\n"))
        .unwrap();
    reload.accepted = candidate.files;
    visuals = candidate.visuals.unwrap();
    assert!(
        !lighting
            .reconfigure(visuals.config(), &frame, &mut geometry, terrain)
            .is_empty()
    );
    assert!(geometry.vertices()[0].color[0] > unlit[0]);
    let candidate = prepare_candidate(
        &reload,
        host,
        &frame,
        &visuals,
        Some("[Lighting]\nAmbient=.75\nRed=.4\n"),
    )
    .unwrap();
    reload.accepted = candidate.files;
    visuals = candidate.visuals.unwrap();
    assert!(
        !lighting
            .reconfigure(visuals.config(), &frame, &mut geometry, terrain)
            .is_empty()
    );
    assert_eq!(geometry.vertices()[0].color, unlit);

    let bad = prepare_candidate(
        &reload,
        host,
        &frame,
        &visuals,
        Some("[Lighting]\nAmbient=NaN\n"),
    );
    assert!(bad.err().unwrap().to_string().contains("visuals.ini:2"));
    let candidate = prepare_candidate(&reload, host, &frame, &visuals, None).unwrap();
    assert!(candidate.world.is_none());
    visuals = candidate.visuals.unwrap();
    let ranges = lighting.reconfigure(visuals.config(), &frame, &mut geometry, terrain);
    assert_eq!(ranges.len(), 1);
    assert_eq!(ranges[0], 0..geometry.terrain_vertex_count());
    assert!(visuals.config().is_none());
    let plain = StaticGeometry::new(terrain, &CacheStats::default());
    assert_eq!(geometry.vertices(), plain.vertices());
    let mut sprites = visuals.sprites.clone();
    lighting.apply(&index, &mut sprites);
    assert_eq!(sprites.instances[0].lighting, [1.0; 4]);
    assert_eq!(host.sim().frame(), frame_number);
    assert_eq!(host.sim().state_hash(), hash);
}
