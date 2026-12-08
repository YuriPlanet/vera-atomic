// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Optional same-frame retail canvas evidence using the window's actual draw path.
use super::*;
use crate::ui_canvas::CanvasConfig;
use crate::window::hud::{CanvasState, FrameContext, draw_for_frame};
use crate::window::minimap::Minimap;
use engine_assets::ArchiveSource;

fn archive_has(source: &dyn ArchiveSource, archive: &str, name: &str) -> bool {
    source
        .read(archive, 1024 * 1024 * 1024)
        .ok()
        .flatten()
        .and_then(|bytes| engine_assets::mix_archive::MixArchive::from_shared(bytes).ok())
        .is_some_and(|mix| mix.read(name, 4 * 1024 * 1024).ok().flatten().is_some())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn capture(
    output: &Path,
    host: &SessionHost,
    frame: &RenderFramePacket,
    camera: &Camera,
    index: &TerrainIndex,
    terrain: &StaticGeometry,
    visuals: &SceneVisuals,
    selected: &BTreeSet<Handle>,
    sidebar: &mut WindowSidebar,
    minimap: &mut Minimap,
    source: &dyn ArchiveSource,
) {
    std::fs::create_dir_all(output).unwrap();
    let input = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/window/hud/ui-yr-classic.ini"
    ));
    let config = CanvasConfig::compile("ui-yr-classic.ini", input, host.symbols()).unwrap();
    let assets = crate::window::hud::preload(&config, None, Some(source));
    let mut state = CanvasState::new(config, assets).unwrap();
    let mut evidence = String::new();
    for (side, name) in [(0, "Allied"), (1, "Soviet"), (2, "Yuri")] {
        let mut roles = Vec::new();
        for role in ["Header", "Radar", "Row", "Tab0"] {
            let key = format!("{name}{role}");
            let spec = state.config.images.get(&key).expect("configured role");
            let frames = state.assets.frame_count(spec);
            let rendered = matches!(state.assets.draw(spec, None, [0.0, 0.0, 16.0, 16.0],
                [0.0, 0.0, 16.0, 16.0], 1.0).first(), Some(SidebarDraw::Texture { image, .. })
                if image.rgba().as_chunks::<4>().0.iter().any(|pixel| pixel[3] != 0));
            roles.push(format!("{role}: frames={frames} real_texture={rendered}"));
        }
        let draws = draw_for_frame(
            &mut state,
            FrameContext {
                host,
                frame,
                selection: selected,
                camera,
                sidebar: Some(&mut *sidebar),
                minimap: Some(&mut *minimap),
                visuals: Some(visuals),
                cursor: [-1.0, -1.0],
                fx: 100,
                eva: 100,
                side,
                target: None,
            },
        )
        .unwrap();
        let texture_count = draws
            .iter()
            .filter(|draw| matches!(draw, SidebarDraw::Texture { .. }))
            .count();
        let cameo_count = draws
            .iter()
            .filter(|draw| matches!(draw, SidebarDraw::Cameo { .. }))
            .count();
        let mut geometry = geometry::build_with_sprites(
            camera,
            index,
            terrain,
            (frame, &[], &visuals.sprites),
            selected,
            None,
            &[],
        );
        append_effects(&mut geometry, camera, index, visuals, frame.frame);
        append_meters(
            &mut geometry,
            camera,
            frame,
            &visuals.sprites,
            &meter_colors(visuals.config()),
            (selected, None),
        );
        geometry.set_world_clip(state.layout.as_ref().unwrap().tactical);
        crate::sidebar_render::append_sidebar_with_font(
            &mut geometry,
            camera,
            &draws,
            sidebar.font_path(),
        );
        let capture = pollster::block_on(profile_offscreen(camera, terrain, &geometry, 1)).unwrap();
        assert!(capture.draw_calls.terrain > 0 && capture.draw_calls.opaque_sprites > 0);
        let file = format!("{}.ppm", name.to_ascii_lowercase());
        write_ppm(&output.join(&file), &capture.rgba);
        let line = format!(
            "{name}: frame={} image={file} textures={texture_count} cameos={cameo_count}; {}",
            frame.frame,
            roles.join(", ")
        );
        println!("{line}");
        evidence.push_str(&line);
        evidence.push('\n');
        if side == 2 {
            let yuri_shell = archive_has(source, "sidec02md.mix", "side1.shp");
            let common_shell = archive_has(source, "sidec02.mix", "side1.shp");
            let origin = format!(
                "Yuri source: sidec02md.mix/radary.shp={}, sidec02md.mix/radaryuri.pal={}, sidec02md.mix/side1.shp={yuri_shell}, sidec02.mix/side1.shp={common_shell}; shared Soviet shell fallback={}",
                archive_has(source, "sidec02md.mix", "radary.shp"),
                archive_has(source, "sidec02md.mix", "radaryuri.pal"),
                !yuri_shell && common_shell
            );
            println!("{origin}");
            evidence.push_str(&origin);
            evidence.push('\n');
        }
    }
    std::fs::write(output.join("assets.txt"), evidence).unwrap();
}
