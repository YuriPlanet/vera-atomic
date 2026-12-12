// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Status artwork is an overlay. Consume only the observer's disclosed, visible entities.
use super::*;
use crate::{
    geometry::OverlayTexture,
    session::SessionHost,
    visuals::{OverlayArt, Pips},
    window::visuals::{SceneVisuals, observe},
};
use engine_render_proto::{Entity, fog::FogCell};
use engine_sim::{EntityId, ScopeTarget};

// Bound a full scene of badges and five cargo slots per entity.
const MAX_OVERLAYS: usize = engine_sim::MAX_ENTITIES * 6;

#[derive(Default)]
pub(super) struct Batches<'a> {
    // Stable material order, contiguous quads and one submission per distinct frame.
    groups: std::collections::BTreeMap<(&'a OverlayArt, u16), Vec<[f32; 2]>>,
    count: usize,
}

impl<'a> Batches<'a> {
    fn add(&mut self, art: &'a OverlayArt, frame: u16, point: [f32; 2]) {
        if self.count < MAX_OVERLAYS {
            self.groups.entry((art, frame)).or_default().push(point);
            self.count += 1;
        }
    }
    pub(super) fn observe(
        &mut self,
        scene: &'a SceneVisuals,
        host: &SessionHost,
        frame: &RenderFramePacket,
        entity: &Entity,
        anchor: [f32; 2],
        selected: bool,
    ) {
        let Some(config) = scene.config() else {
            return;
        };
        if entity.blueprint_pending
            || frame.fog.as_ref().is_some_and(|fog| {
                fog.get((entity.x >> 32) as i32, (entity.y >> 32) as i32) != FogCell::Visible
            })
        {
            return;
        }
        let layout = &config.insignia;
        let point = |offset: [i16; 2]| {
            [
                anchor[0] + f32::from(offset[0]),
                anchor[1] + f32::from(offset[1]),
            ]
        };
        if let Some(b) = layout
            .badges
            .iter()
            .find(|b| observe::has_tag(Some(host), entity, b.tag))
        {
            self.add(&b.art, b.frame, point(b.offset));
        }
        if selected
            && entity.house == crate::window::sidebar::LOCAL_HOUSE.0
            && frame.observer.is_none_or(|owner| owner == entity.house)
            && let Some(style) = layout.pips.get(&entity.template_id)
            && let Some(id) = EntityId::from_wire(entity.handle.0)
        {
            self.cargo(style, point(style.offset), |counter| {
                host.sim().counter(ScopeTarget::Entity(id), counter)
            });
        }
    }
    fn cargo(
        &mut self,
        p: &'a Pips,
        base: [f32; 2],
        value: impl Fn(engine_schema::CounterId) -> Option<i64>,
    ) {
        let mut frames = [p.empty; 64];
        let mut used = 0;
        for &(counter, min, max, frame) in p.counters.iter().rev() {
            let Some(amount) = value(counter) else {
                return;
            };
            let range = i128::from(max) - i128::from(min);
            let amount = i128::from(amount.clamp(min, max)) - i128::from(min);
            let count = ((amount * i128::from(p.slots) + range / 2) / range) as usize;
            let end = (used + count).min(p.slots as usize);
            frames[used..end].fill(frame);
            used = end;
        }
        for i in 0..p.slots {
            self.add(
                &p.art,
                frames[i as usize],
                [
                    base[0] + f32::from(i % p.columns) * f32::from(p.step[0]),
                    base[1] + f32::from(i / p.columns) * f32::from(p.step[1]),
                ],
            );
        }
    }
    pub(super) fn submit(self, geometry: &mut Geometry<'_>, scene: &SceneVisuals) {
        for ((art, index), points) in self.groups {
            let Some(frame) = scene.overlay_frame(art, index) else {
                continue;
            };
            let (w, h) = (frame.width as f32, frame.height as f32);
            for [x, y] in points {
                let l = (x - w / 2.).round();
                let t = (y - h / 2.).round();
                geometry.append_texture(OverlayTexture {
                    frame: frame.clone(),
                    rect: [l, t, l + w, t + h],
                    uv: [0., 0., 1., 1.],
                });
            }
        }
    }
}

#[cfg(test)]
pub(in crate::window::visuals) fn append_scale_pips(geometry: &mut Geometry<'_>) {
    use crate::{visuals::VisualConfig, window::visuals::runtime_tests::Practice};
    let rules = engine_schema::compile_ini(
        "r", "[Counter:Stock]\nScope=Entity\nMin=0\nMax=20\nInitial=0\n[Entity:Hauler]\nCounters=Stock\n",
    ).unwrap();
    let config = VisualConfig::compile(
        "v", "[Pips:Hauler]\nCounter=Stock\nImage=practice.shp\nPalette=practice.pal\nSlots=5\nOffset=0,0\nSpacing=4,5\nFullFrames=2\n",
        &rules.rules, &rules.symbols,
    ).unwrap();
    let scene = SceneVisuals::load(config, &Practice, None).unwrap();
    let style = scene
        .config()
        .unwrap()
        .insignia
        .pips
        .values()
        .next()
        .unwrap();
    let mut batches = Batches::default();
    for i in 0..20_000 {
        let point = [(i % 200) as f32 * 9. - 904., (i / 200) as f32 * 10. - 507.];
        batches.cargo(style, point, |_| Some(i % 21));
    }
    batches.submit(geometry, &scene);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn twenty_thousand_selected_loads_batch_by_material() {
        let sprites = SpriteScene::default();
        let mut geometry = Geometry::empty(&sprites);
        append_scale_pips(&mut geometry);
        assert_eq!(geometry.textures.len(), 100_000);
        assert_eq!(geometry.commands.len(), 2);
        geometry.set_world_clip([0., 0., 100., 100.]);
        geometry.append_texture(geometry.textures.last().unwrap().clone());
        assert_eq!(geometry.commands.len(), 3);
    }
}
