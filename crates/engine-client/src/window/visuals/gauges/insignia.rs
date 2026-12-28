// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Status artwork is an overlay. Consume only the observer's disclosed, visible entities.
use super::*;
use crate::{
    geometry::OverlayTexture,
    session::SessionHost,
    visuals::{OverlayArt, PipSource, Pips},
    window::visuals::{SceneVisuals, observe},
};
use engine_render_proto::Entity;
use engine_sim::{EntityId, ScopeTarget};

// Cap the actual overlay quads, including boards, health, badges and cargo.
const MAX_OVERLAYS: usize = engine_sim::MAX_ENTITIES * 24;

type Material<'a> = (&'a OverlayArt, u16, i16, u8);
#[derive(Default)]
pub(super) struct Batches<'a> {
    // Stable material order, contiguous quads and one submission per distinct frame.
    groups: std::collections::BTreeMap<Material<'a>, Vec<[f32; 2]>>,
    count: usize,
}

impl<'a> Batches<'a> {
    fn add(&mut self, art: &'a OverlayArt, frame: u16, point: [f32; 2]) {
        if self.count < MAX_OVERLAYS {
            self.groups
                .entry((art, frame, 0, 1))
                .or_default()
                .push(point);
            self.count += 1;
        }
    }
    pub(super) fn numbers(
        &mut self,
        scene: &'a SceneVisuals,
        bar: &crate::visuals::HealthBar,
        origin: [f32; 2],
        (hp, max): (i64, i64),
    ) {
        let Some(d) = scene.config().and_then(|c| c.insignia.digits.as_ref()) else {
            return;
        };
        // A missing glyph must not change the apparent value of the counter.
        if max <= 0 {
            return;
        }
        const DIGITS: usize = 2 * (i64::MAX.ilog10() as usize + 1) + 1;
        let mut glyphs = [(0, [0.; 2]); DIGITS];
        let mut size = 0;
        for (i, point) in d.layout(bar, hp, max, origin) {
            if self.count + size >= MAX_OVERLAYS || scene.overlay_frame(&d.art, i).is_none() {
                return;
            }
            glyphs[size] = (i, point);
            size += 1;
        }
        for &(i, p) in &glyphs[..size] {
            self.add(&d.art, i, p);
        }
    }
    pub(super) fn health(
        &mut self,
        scene: &SceneVisuals,
        b: &'a crate::visuals::HealthBar,
        [x, y]: [f32; 2],
        (hp, max): (i64, i64),
        selected: bool,
    ) -> bool {
        let (filled, frame) = b.fill(hp, max);
        if scene.overlay_frame(&b.art, frame).is_none() {
            return false;
        }
        if selected && let Some((art, i, [dx, dy])) = &b.board {
            if scene.overlay_frame(art, *i).is_none() {
                return false;
            }
            self.add(art, *i, [x + f32::from(*dx), y + f32::from(*dy)]);
        }
        let [step, dy] = b.spacing;
        let run = (frame, step, filled);
        if dy == 0 && b.empty.is_none() && scene.strips.get(&b.art, run).is_some() {
            if self.count < MAX_OVERLAYS {
                self.groups
                    .entry((&b.art, frame, step, filled))
                    .or_default()
                    .push([x + f32::from(b.offset[0]), y + f32::from(b.offset[1])]);
                self.count += 1;
            }
            return true;
        }
        for i in 0..b.slots {
            let Some(index) = (if i < filled { Some(frame) } else { b.empty }) else {
                break;
            };
            self.add(
                &b.art,
                index,
                std::array::from_fn(|k| {
                    [x, y][k] + f32::from(b.offset[k]) + f32::from(i) * f32::from(b.spacing[k])
                }),
            );
        }
        true
    }
    pub(super) fn observe(
        &mut self,
        scene: &'a SceneVisuals,
        host: &SessionHost,
        frame: &RenderFramePacket,
        entity: &Entity,
        (origin, badge): ([f32; 2], [f32; 2]),
        (selected, hovered): (bool, bool),
    ) {
        let Some(config) = scene.config() else {
            return;
        };
        if !crate::window::controls::tactical::disclosed(frame, entity) {
            return;
        }
        let Some(owner) = entity.identity.known_house().map(engine_sim::HouseId) else {
            return;
        };
        let layout = &config.insignia;
        let center = |id| {
            let [dx, dy] = super::super::center_delta(host.sim(), id);
            let offset = project(dx, dy, 0.);
            [origin[0] + offset[0], origin[1] + offset[1]]
        };
        if layout.owner_marks.iter().any(Option::is_some)
            && let Some(id) = EntityId::from_wire(entity.handle.0)
            && let Some(binding) = host.sim().owner_binding(id)
        {
            let index = usize::from(binding == engine_sim::OwnerBinding::Permanent);
            if let Some(m) = &layout.owner_marks[index] {
                let rise = layout.health.get(&entity.template_id).map_or(0, |h| h.rise);
                let mut at = if rise > 0 {
                    let [x, y] = center(id);
                    [x, y - f32::from(rise)]
                } else {
                    [
                        origin[0],
                        origin[1] + project(0., 0., f32::from(m.height) / 256.)[1],
                    ]
                };
                at[0] += f32::from(m.offset[0]);
                at[1] += f32::from(m.offset[1]);
                self.add(
                    &m.art,
                    ((frame.frame / m.ticks) % u64::from(m.frames)) as u16,
                    at,
                );
            }
        }

        if !layout.cycles.is_empty()
            && entity.identity.identified()
            && let Some(id) = EntityId::from_wire(entity.handle.0)
        {
            for b in &layout.cycles {
                if host.sim().status_visible_to(
                    frame.observer.map(engine_sim::HouseId),
                    id,
                    b.status,
                ) && let Some(phase) = host.sim().observe_status_cycle(id, b.status)
                {
                    let anchor = if b.center { center(id) } else { origin };
                    self.add(
                        &b.art,
                        b.index(frame.frame, phase),
                        std::array::from_fn(|i| anchor[i] + f32::from(b.offset[i])),
                    );
                }
            }
        }
        for b in layout
            .badges
            .iter()
            .filter(|b| observe::has_tag(Some(host), entity, b.tag))
        {
            self.add(
                &b.art,
                b.frame,
                std::array::from_fn(|i| badge[i] + f32::from(b.offset[i])),
            );
        }
        // The row follows the body's projected position, independently of
        // the sprite crop, rank marker, health art and selection bracket.
        let local = crate::window::sidebar::LOCAL_HOUSE;
        if (selected || hovered)
            && let Some(style) = layout.pips.get(&entity.template_id)
            && (selected || style.show_on_hover)
            && (owner == local
                || style.include_allies && host.sim().houses_are_allied(owner, local) == Some(true))
            && let Some(id) = EntityId::from_wire(entity.handle.0)
            && host.sim().owner(id) == Some(owner)
        {
            self.cargo(
                style,
                std::array::from_fn(|i| origin[i] + f32::from(style.offset[i])),
                |counter| host.sim().counter(ScopeTarget::Entity(id), counter),
                host.sim().container_slots(id),
                host.sim().owner_link_count(id),
            );
        }
    }
    fn cargo(
        &mut self,
        p: &'a Pips,
        base: [f32; 2],
        value: impl Fn(engine_schema::CounterId) -> Option<i64>,
        occupants: impl Iterator<Item = engine_schema::TemplateId>,
        links: usize,
    ) {
        let mut frames = [p.empty; 64];
        match &p.source {
            PipSource::OwnerLinks { filled, excess } => {
                frames[..links.min(p.slots as usize)].fill(Some(*filled));
                if links > p.slots as usize
                    && let Some(excess) = excess
                {
                    self.add(
                        &p.art,
                        *excess,
                        [base[0] + f32::from(p.slots) * f32::from(p.step[0]), base[1]],
                    );
                }
            }
            PipSource::Passengers {
                fallback,
                frames: art,
            } => {
                for (slot, passenger) in frames.iter_mut().take(p.slots as usize).zip(occupants) {
                    *slot = Some(*art.get(&passenger.0).unwrap_or(fallback));
                }
            }
            PipSource::Counters(counters) => {
                let mut used = 0;
                for &(counter, min, max, frame) in counters.iter().rev() {
                    let Some(amount) = value(counter) else {
                        return;
                    };
                    let range = i128::from(max) - i128::from(min);
                    let amount = i128::from(amount.clamp(min, max)) - i128::from(min);
                    let count = ((amount * i128::from(p.slots) + range / 2) / range) as usize;
                    let end = (used + count).min(p.slots as usize);
                    frames[used..end].fill(Some(frame));
                    used = end;
                }
            }
        }
        for i in 0..p.slots {
            let Some(frame) = frames[i as usize] else {
                continue;
            };
            self.add(
                &p.art,
                frame,
                [
                    base[0] + f32::from(i % p.columns) * f32::from(p.step[0]),
                    base[1] + f32::from(i / p.columns) * f32::from(p.step[1]),
                ],
            );
        }
    }
    pub(super) fn submit(self, geometry: &mut Geometry<'_>, scene: &SceneVisuals) {
        for ((art, index, step, count), points) in self.groups {
            let Some(frame) = (if count == 1 {
                scene.overlay_frame(art, index)
            } else {
                scene.strips.get(art, (index, step, count))
            }) else {
                continue;
            };
            let (w, h) = (frame.width as f32, frame.height as f32);
            for [x, y] in points {
                let first_width = w - f32::from(step) * f32::from(count - 1);
                let l = x.round() - (first_width * 0.5).floor();
                let t = y.round() - (h * 0.5).floor();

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
pub(in crate::window::visuals) fn append_scale_pips(geometry: &mut Geometry<'_>, health: bool) {
    use crate::{visuals::VisualConfig, window::visuals::runtime_tests::Practice};
    let rules = engine_schema::compile_ini(
        "r", "[Counter:Stock]\nScope=Entity\nMin=0\nMax=20\nInitial=0\n[Entity:Hauler]\nCounters=Stock\n",
    ).unwrap();
    let config = VisualConfig::compile(
        "v", "[Pips:Hauler]\nCounter=Stock\nImage=practice.shp\nPalette=practice.pal\nSlots=5\nOffset=0,0\nSpacing=4,5\nFullFrames=2\n[HealthBar:Health]\nTemplates=Hauler\nImage=practice.shp\nPalette=practice.pal\nOffset=-16,-6\nSpacing=2,0\nSlots=17\nGreenFrame=1\nYellowFrame=2\nRedFrame=0\n",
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
    let bar = scene
        .config()
        .unwrap()
        .insignia
        .health
        .values()
        .next()
        .unwrap();
    let mut batches = Batches::default();
    for i in 0..20_000 {
        let point = [(i % 200) as f32 * 9. - 904., (i / 200) as f32 * 10. - 507.];
        if health {
            assert!(batches.health(&scene, bar, point, (100, 100), true));
        } else {
            batches.cargo(style, point, |_| Some(i % 21), std::iter::empty(), 0);
        }
    }
    if health {
        assert_eq!(batches.count, 20_000);
    }
    batches.submit(geometry, &scene);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selected_health_strips_keep_their_anchor_across_camera_axes() {
        let sprites = SpriteScene::default();
        let mut geometry = Geometry::empty(&sprites);
        append_scale_pips(&mut geometry, true);
        assert_eq!(geometry.textures.len(), 20_000);
        // Every strip starts at the same offset from its owner, including
        // odd-sized art on the negative side of either screen axis.
        for (i, strip) in geometry.textures.iter().enumerate() {
            let [left, top, _, _] = strip.rect;
            let first_width = strip.frame.width - 2 * 16;
            assert_eq!(
                left + (first_width / 2) as f32,
                (i % 200) as f32 * 9. - 920.
            );
            assert_eq!(
                top + (strip.frame.height / 2) as f32,
                (i / 200) as f32 * 10. - 513.
            );
        }
    }

    #[test]
    fn twenty_thousand_selected_loads_batch_by_material() {
        let sprites = SpriteScene::default();
        let mut geometry = Geometry::empty(&sprites);
        append_scale_pips(&mut geometry, false);
        assert_eq!(geometry.textures.len(), 100_000);
        assert_eq!(geometry.commands.len(), 2);
        geometry.set_world_clip([0., 0., 100., 100.]);
        geometry.append_texture(geometry.textures.last().unwrap().clone());
        assert_eq!(geometry.commands.len(), 3);
    }
}
