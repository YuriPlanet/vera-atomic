// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::ui_canvas::CanvasConfig;
use crate::window::hud::CanvasState;
use crate::window::minimap::Minimap;
use engine_assets::ArchiveSource;

pub(super) struct Alamo {
    pub host: SessionHost,
    pub side: u32,
    pub mcv_start: CellCoord,
    pub anchor: CellCoord,
    pub sidebar: WindowSidebar,
    pub state: CanvasState,
    pub input: String,
    pub minimap: Minimap,
    pub camera: Camera,
    pub art: retail::RetailArt,
    pub index: TerrainIndex,
    pub visual_ini: String,
}

impl Alamo {
    pub fn start(side: u32, arrange: impl FnOnce(&mut SessionHost, CellCoord)) -> Self {
        use crate::app::cncnet;

        let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").expect("set VERA_ASSET_ROOT"));
        let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
        let source = retail::open_visual_sources(&root).unwrap();
        let mix = source
            .read("multimd.mix", 1024 * 1024 * 1024)
            .unwrap()
            .unwrap();
        let map = engine_assets::mix_archive::MixArchive::from_shared(mix)
            .unwrap()
            .read("xmp29u2.map", 16 * 1024 * 1024)
            .unwrap()
            .expect("The Alamo map in multimd.mix");
        let layout_path = pack.join("ui-layout.ini");
        let input = crate::ini::read_bundle(&layout_path, 1024 * 1024).unwrap();
        let config = cncnet::parse(
            &format!("[Settings]\nSide={side}\nBases=Yes\nUnitCount=0\n"),
            "",
        )
        .unwrap();
        let (_, mut session, art) =
            cncnet::load_session_with_art_from_inputs(&root, config, &map, Some(&pack)).unwrap();
        let host = &mut session.host;
        let actual_side = host.houses()[PLAYER.0 as usize].side;
        assert_eq!(actual_side, side);
        let (mcv_name, ability_name, yard_name) = match side {
            9 => ("PCV", "PCV_Deploy", "YACNST"),
            8 => ("SMCV", "SMCV_Deploy", "NACNST"),
            _ => ("AMCV", "AMCV_Deploy", "GACNST"),
        };
        let mcv = one(host, PLAYER, mcv_name);
        let mcv_start = host.sim().position(mcv).unwrap().cell_floor();
        host.step(&[Command::RequestAbility {
            house: PLAYER,
            caster: mcv.into(),
            ability: host.symbols().ability(ability_name).unwrap(),
        }])
        .unwrap();
        until(host, 20, "MCV deploy", |host| {
            !collect(host, PLAYER, yard_name).is_empty()
        });
        while host.sim().frame() < 90 {
            host.step(&[]).unwrap();
        }
        assert_eq!(host.sim().frame(), 90);
        let yard = one(host, PLAYER, yard_name);
        arrange(host, mcv_start);
        let mut sidebar = WindowSidebar::load(&pack.join("sidebar.ini"), host).unwrap();
        sidebar.load_cameos(&art.cameo_source().unwrap());
        let config =
            CanvasConfig::compile("skirmish-pack/ui-layout.ini", &input, host.symbols()).unwrap();
        config
            .validate_sidebar(host.rules(), Some(sidebar.model()))
            .unwrap();
        let mut assets = crate::window::hud::preload(
            &config,
            Some(&layout_path),
            Some(&art.cameo_source().unwrap()),
        );
        for node in &config.nodes {
            if let crate::ui_canvas::Widget::SlotGrid(grid) = &node.widget {
                let mask = grid.disabled_overlay.as_ref().unwrap();
                let [SidebarDraw::Texture { rect, clip, .. }] =
                    &assets.draw(mask, None, [0., 0., 60., 48.], [0., 0., 60., 48.], 1.)[..]
                else {
                    panic!("retail disabled mask missing")
                };
                assert_eq!(*clip, [0., 0., 60., 48.]);
                assert!(rect[2] >= 60. && rect[3] >= 48.);
            }
        }
        let state = CanvasState::new(config, assets).unwrap();
        let anchor = host.sim().position(yard).unwrap().cell_floor();
        assert_eq!((anchor.x, anchor.y), (mcv_start.x - 1, mcv_start.y - 1));
        let index = TerrainIndex::with_art(host.terrain(), &art.terrain).unwrap();
        let camera = Camera {
            center: project_cell(
                mcv_start.x,
                mcv_start.y,
                index.height(mcv_start.x, mcv_start.y),
            ),
            size: SCREEN.map(|x| x as f32),
            zoom: 1.0,
        };
        let mut minimap = Minimap::new(host.terrain());
        minimap.set_rules(host.rules());
        minimap.set_terrain_art(host.terrain(), &art.terrain, &art.radar);
        let visual_ini = crate::visuals::VisualConfig::read(pack.join("visuals.ini")).unwrap();

        Self {
            host: session.host,
            side,
            mcv_start,
            anchor,
            sidebar,
            state,
            input,
            minimap,
            camera,
            art,
            index,
            visual_ini,
        }
    }
}
