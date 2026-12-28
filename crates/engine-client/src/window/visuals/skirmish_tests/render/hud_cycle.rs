// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Drive the same canvas and click routing as a match, including small screens.
use super::*;
use crate::{gpu::TestRenderer, sidebar::GridVisual, ui_canvas::NodeId, window::visuals::capture};

pub(super) struct Review<'a> {
    pub host: &'a mut SessionHost,
    pub state: CanvasState,
    pub sidebar: WindowSidebar,
    pub camera: Camera,
    pub terrain: &'a StaticGeometry,
    pub minimap: Minimap,
    pub visuals: &'a SceneVisuals,
    pub side: u32,
    pub name: &'a str,
}

const OFF: [f32; 2] = [-1.; 2];
const SMALL: [u32; 2] = [520, 360];

fn has(draws: &[SidebarDraw], key: &str) -> bool {
    draws.iter().any(|d|matches!(d,SidebarDraw::Text{text,..}|SidebarDraw::ClippedText{text,..} if text.contains(key)))
}

impl Review<'_> {
    fn node(&self, role: &str) -> NodeId {
        let name = hud_id(self.side, role);
        self.state
            .config
            .nodes
            .iter()
            .find(|n| n.name == name)
            .unwrap()
            .id
    }
    fn draw(&mut self, cursor: [f32; 2], tactical: Option<TacticalAbility>) -> Vec<SidebarDraw> {
        let selection = BTreeSet::new();
        let frame = self.host.snapshot_for(PLAYER, None);
        let draws = draw_for_frame(
            &mut self.state,
            FrameContext {
                host: self.host,
                frame: &frame,
                selection: &selection,
                camera: &self.camera,
                sidebar: Some(&mut self.sidebar),
                minimap: Some(&mut self.minimap),
                visuals: Some(self.visuals),
                cursor,
                settings: Default::default(),
                side: self.side,
                target: None,
                tactical,
            },
        )
        .unwrap();
        self.state.commit_presented(false);
        self.sidebar.commit_canvas_presented(&selection);
        assert!(!self.state.presented_budget_exceeded());
        assert!(
            !has(&draws, "diplomacy"),
            "image and fallback must be exclusive"
        );
        draws
    }
    fn pixels(&self, gpu: &TestRenderer, draws: &[SidebarDraw], label: &str) -> Vec<u8> {
        let sprites = crate::sprite::SpriteScene::default();
        let mut geometry = geometry::Geometry::empty(&sprites);
        crate::sidebar_render::append_sidebar_with_font(
            &mut geometry,
            &self.camera,
            draws,
            self.sidebar.font_path(),
        );
        let rgba = gpu.render(&self.camera, self.terrain, &geometry);
        let [w, h] = self.camera.size.map(|x| x as u32);
        let mut strip = Vec::with_capacity(168 * h as usize * 4);
        for row in rgba.chunks_exact(w as usize * 4) {
            strip.extend_from_slice(&row[row.len() - 168 * 4..]);
        }
        capture::png(
            &format!("hud-{}-{w}x{h}", self.name),
            label,
            [168, h],
            &strip,
        );
        strip
    }
    fn icon(&self) -> GridVisual {
        self.sidebar
            .canvas_grid_visuals(
                self.node("slots"),
                self.host.sim().frame(),
                &BTreeSet::new(),
            )
            .unwrap()[0]
            .clone()
    }
    fn click(&mut self, point: [f32; 2], right: bool) -> Command {
        let selection = BTreeSet::new();
        let grid = self.node("slots");
        let hit = self
            .sidebar
            .presented_grid_hit(grid, point, right, &selection)
            .unwrap();
        let mut commands = self
            .sidebar
            .fresh_grid_click(grid, point, right, self.host, &selection, hit, false);
        assert_eq!(commands.len(), 1);
        commands.pop().unwrap()
    }
    fn sizes(&mut self) {
        let pitch = if self.side == 0 { 63. } else { 64. };
        let tail = if self.side == 0 { 33. } else { 25. };
        for [w, h] in [[800, 600], [640, 480], [574, 401], SMALL] {
            self.camera.size = [w as f32, h as f32];
            self.draw(OFF, None);
            let layout = self.state.layout.as_ref().unwrap();
            let scale = h as f32 / 1080.;
            assert_eq!(layout.scale, scale);
            let id = self.node("slots");
            let grid = layout.node(id).unwrap();
            let slots = &grid.slots;
            let n = ((h as f32 / scale - 227. - tail) / 50.).floor() as usize;
            assert_eq!(slots.len(), 2 * n, "{} at {w}x{h}", self.name);
            for (i, slot) in slots.iter().enumerate() {
                let x = w as f32 + (-168. + 22. + (i % 2) as f32 * pitch) * scale;
                let y = (228. + 50. * (i / 2) as f32) * scale;
                for (value, expected) in
                    slot.rect
                        .into_iter()
                        .zip([x, y, x + 60. * scale, y + 48. * scale])
                {
                    assert!(
                        (value - expected).abs() <= 1.,
                        "{w}x{h} slot {i} {value} != {expected}"
                    );
                }
                assert_eq!(slot.clip, slot.rect);
                let [left, top, right, _] = slot.rect;
                assert_eq!(layout.hit_slot(id, [left, top]), Some(i as u16));
                assert_ne!(layout.hit_slot(id, [right, top]), Some(i as u16));
            }
            for key in [
                "diplomacy",
                "options",
                "repair_btn",
                "sell_btn",
                "prev",
                "next",
            ] {
                let node = self.node(key);
                let [x, y, r, b] = layout.node(node).unwrap().clip;
                assert!(
                    x < r && y < b && r <= w as f32 && b <= h as f32,
                    "{} {key} {w}x{h}",
                    self.name
                );
                assert_eq!(
                    self.state.hit([(x + r) * 0.5, (y + b) * 0.5]),
                    Some(node),
                    "{key}"
                );
            }
        }
    }
    fn button_pixels(&mut self, gpu: &TestRenderer) {
        let idle = self.draw(OFF, None);
        let normal = self.pixels(gpu, &idle, "idle");
        for (tool, suffix) in [
            (
                TacticalAbility::pick("Structure_Repair").unwrap(),
                "repair_btn",
            ),
            (TacticalAbility::pick("Structure_Sell").unwrap(), "sell_btn"),
        ] {
            let drawn = self.draw(OFF, Some(tool));
            let active = self.pixels(gpu, &drawn, suffix);
            let [left, y, right, b] = self
                .state
                .layout
                .as_ref()
                .unwrap()
                .node(self.node(suffix))
                .unwrap()
                .rect;
            let mut changed = 0;
            for (i, (a, d)) in normal
                .as_chunks::<4>()
                .0
                .iter()
                .zip(active.as_chunks::<4>().0.iter())
                .enumerate()
            {
                if a != d {
                    let x = (i % 168) as f32 + self.camera.size[0] - 168.;
                    let row = (i / 168) as f32;
                    assert!(
                        (left..right).contains(&x) && (y..b).contains(&row),
                        "{suffix} changed ({x},{row})"
                    );
                    changed += 1;
                }
            }
            assert!(
                changed as f32 > 50. * self.state.layout.as_ref().unwrap().scale.powi(2),
                "{} {suffix} only changed {changed} pixels",
                self.name
            );
        }
        let reset = self.draw(OFF, None);
        assert_eq!(self.pixels(gpu, &reset, "off"), normal);
    }
    pub(super) fn check(mut self) {
        self.camera.size = [1920., 1080.];
        let gpu = TestRenderer::new();
        menu::check(
            &gpu,
            &mut self.state,
            FrameContext {
                host: self.host,
                frame: &self.host.snapshot_for(PLAYER, None),
                selection: &BTreeSet::new(),
                camera: &self.camera,
                sidebar: Some(&mut self.sidebar),
                minimap: Some(&mut self.minimap),
                visuals: Some(self.visuals),
                cursor: OFF,
                settings: Default::default(),
                side: self.side,
                target: None,
                tactical: None,
            },
        );
        self.button_pixels(&gpu);
        self.sizes();
        self.button_pixels(&gpu);
        let scale = SMALL[1] as f32 / 1080.;
        let point = [SMALL[0] as f32 - 116. * scale, 252. * scale];
        let tip = self.draw(point, None);
        let (product, price, duration) = match self.side {
            0 => ("GAPOWR_Build", 800, 486),
            8 => ("NAPOWR_Build", 600, 378),
            9 => ("YAPOWR_Build", 600, 378),
            _ => unreachable!(),
        };
        assert!(has(&tip, &format!("${price}")));
        assert!(!has(&tip, "QUEUE") && !has(&tip, "BUILDING"));
        let accent = if self.side == 0 {
            [164. / 255., 210. / 255., 1., 1.]
        } else {
            [1., 1., 0., 1.]
        };
        let edges = tip
            .iter()
            .filter(|d| matches!(d,SidebarDraw::Rect{color,..} if *color==accent))
            .count();
        assert_eq!(edges, 4);
        let start = self.click(point, false);
        assert!(
            matches!(start,Command::RequestAbility{ability,..} if Some(ability)==self.host.symbols().ability(product))
        );
        self.host.step(&[start]).unwrap();
        let mut last = 0.;
        for i in 0..=18 {
            if i > 0 {
                for _ in (duration * (i - 1) / 18)..(duration * i / 18) {
                    self.host.step(&[]).unwrap();
                }
            }
            let d = self.draw(OFF, None);
            let v = self.icon();
            assert!(v.quantity.is_none());
            if i < 18 {
                assert!(
                    !v.held && !v.ready && v.caption.is_none(),
                    "{product} {i}: {v:?}"
                );
                let progress = v.progress.unwrap();
                assert!(progress >= last);
                last = progress;
            } else {
                assert!(
                    v.ready && v.progress.is_none() && v.caption.is_some(),
                    "{product} {i}: {v:?}"
                );
                assert!(has(&d, v.caption.as_ref().unwrap()));
            }
            self.pixels(&gpu, &d, &format!("stage-{i:02}"));
            if i == 9 {
                let hold = self.click(point, true);
                assert!(matches!(hold, Command::SetOperationHold { held: true, .. }));
                self.host.step(&[hold]).unwrap();
                let d = self.draw(OFF, None);
                let held = self.icon();
                assert!(held.held && !held.ready && held.caption.is_some());
                assert!(has(&d, held.caption.as_ref().unwrap()));
                self.pixels(&gpu, &d, "hold");
                for _ in 0..5 {
                    self.host.step(&[]).unwrap();
                }
                self.draw(OFF, None);
                assert_eq!(self.icon().progress, held.progress);
                let resume = self.click(point, false);
                assert!(matches!(
                    resume,
                    Command::SetOperationHold { held: false, .. }
                ));
                self.host.step(&[resume]).unwrap();
            }
        }
    }
}
