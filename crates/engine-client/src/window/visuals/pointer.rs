// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Overlay is last in HUD order. Display zoom and camera shake never move the click.
use super::*;
use crate::{
    geometry::OverlayTexture,
    visuals::{CursorState, OverlayArt},
};
use std::{sync::Arc, time::Instant};

impl SceneVisuals {
    pub(in crate::window) fn overlay_frame(
        &self,
        art: &OverlayArt,
        index: u16,
    ) -> Option<&Arc<crate::sprite::SpriteFrame>> {
        self.assets.as_ref()?.1.overlay_frame(art, index)
    }

    pub(crate) fn placement_cells(
        &self,
        geometry: &mut Geometry<'_>,
        cells: &[crate::sidebar_render::PreviewCell],
        preview_visible: bool,
    ) {
        let art = self
            .config()
            .and_then(|c| c.tactical.as_ref()?.placement.as_ref())
            .map(|variants| &variants[usize::from(preview_visible)]);
        if art.is_some_and(|image| image.opacity == 0) {
            return;
        }
        for cell in cells {
            let Some(image) =
                art.and_then(|a| self.overlay_frame(a, if cell.valid { 0 } else { 2 }))
            else {
                crate::sidebar_render::append_footprint(geometry, std::slice::from_ref(cell));
                continue;
            };
            let [x, y] = crate::project_cell(cell.x, cell.y, cell.height);
            let (w, h) = (image.width as f32 / 2., image.height as f32 / 2.);
            geometry.append_texture(OverlayTexture {
                frame: image.clone(),
                rect: [x - w, y - h, x + w, y + h],
                uv: [0., 0., 1., 1.],
            });
        }
    }
    pub(crate) fn append_pointer(
        &mut self,
        geometry: &mut Geometry<'_>,
        camera: &Camera,
        position: [f32; 2],
        state: Option<CursorState>,
        scale: f32,
        now: Instant,
    ) -> bool {
        let Some(state) = state else {
            self.pointer = None;
            return false;
        };
        let start = match self.pointer {
            Some((last, start)) if last == state => start,
            _ => {
                self.pointer = Some((state, now));
                now
            }
        };
        let Some(clip) = self.config().and_then(|c| c.cursors.clips.get(&state)) else {
            return false;
        };
        let Some(image) =
            self.overlay_frame(&clip.art, clip.frame(now.saturating_duration_since(start)))
        else {
            return false;
        };
        let Some([dx, dy]) = clip.hotspot([image.width, image.height]) else {
            return false;
        };
        let extent = [image.width, image.height].map(|n| (n as f32 * scale).round().max(1.));
        let x = position[0].round() - (dx * extent[0] / image.width as f32).round();
        let y = position[1].round() - (dy * extent[1] / image.height as f32).round();
        let [l, t] = camera.world([x, y]);
        let [r, b] = camera.world([x + extent[0], y + extent[1]]);
        geometry.append_texture(OverlayTexture {
            frame: image.clone(),
            rect: [l, t, r, b],
            uv: [0., 0., 1., 1.],
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::runtime_tests::Practice;
    use super::*;
    use std::time::Duration;
    #[test]
    fn pointer_uses_physical_hotspot_restarts_and_falls_back() {
        let c = engine_schema::compile_ini("r", "[Entity:Unit]\n").unwrap();
        let text = "[CursorAssets]\nImage=practice.shp\nPalette=practice.pal\n[Cursor:Select]\nStart=0\nFrames=2\nTicks=4\nHotspot=Center,Far\n[Cursor:Move]\nImage=absent.shp\nPalette=practice.pal\nStart=0\nHotspot=0,0\n";
        let config = VisualConfig::compile("v", text, &c.rules, &c.symbols).unwrap();
        let mut scene = SceneVisuals::load(config, &Practice, None).unwrap();
        let camera = Camera {
            size: [80., 70.],
            zoom: 2.,
            center: [4., 3.],
        };
        let sprites = SpriteScene::default();
        let mut draws = Geometry::empty(&sprites);
        let now = Instant::now();
        let mut add = |state, t| {
            scene.append_pointer(
                &mut draws,
                &camera,
                [32., 21.],
                state,
                1.,
                now + Duration::from_millis(t),
            )
        };
        assert!(add(Some(CursorState::Select), 0));
        assert!(add(Some(CursorState::Select), 64));
        assert!(!add(Some(CursorState::Move), 65));
        assert!(add(Some(CursorState::Select), 66));
        assert!(!add(None, 67));
        assert_eq!(draws.textures.len(), 3);
        assert!(scene.append_pointer(
            &mut draws,
            &camera,
            [32., 21.],
            Some(CursorState::Select),
            2.,
            now
        ));
        let [x, y, r, b] = draws.textures[3].rect;
        assert_eq!(camera.screen([x, y]), [22., -1.]);
        assert_eq!(camera.screen([r, b]), [44., 21.]);
        let [x, y, r, b] = draws.textures[0].rect;
        assert_eq!(camera.screen([x, y]), [27., 10.]);
        assert_eq!(camera.screen([r, b]), [38., 21.]);
        assert!(!Arc::ptr_eq(
            &draws.textures[0].frame,
            &draws.textures[1].frame
        ));
        assert!(Arc::ptr_eq(
            &draws.textures[0].frame,
            &draws.textures[2].frame
        ));
    }
}
