// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Water movement observations. All rendering, fog, lifetime and budget
//! handling belong to the same clip pool as other animation emissions.
use crate::visuals::Wake;
use engine_render_proto::Handle;
use std::collections::BTreeMap;

pub(super) fn water(
    host: Option<&crate::session::SessionHost>,
    surface: u16,
    x: i64,
    y: i64,
) -> bool {
    let node = engine_map::SurfaceNode {
        surface: engine_map::SurfaceId(surface),
        cell: engine_map::CellCoord {
            x: (x >> 32) as i32,
            y: (y >> 32) as i32,
        },
    };
    host.and_then(|h| h.map().surface_cell(node))
        .is_some_and(|cell| cell.land_type == engine_schema::LandType::Water as u8)
}

#[derive(Clone, Copy)]
struct Trail {
    point: [f32; 3],
    wet: bool,
    frame: u64,
    template: u32,
}

#[derive(Default, Clone)]
pub(super) struct Wakes(BTreeMap<Handle, Trail>);

impl Wakes {
    pub fn reset(&mut self) {
        self.0.clear();
    }
    pub fn retain(&mut self, now: u64) {
        self.0.retain(|_, item| item.frame == now);
    }

    pub fn track(
        &mut self,
        entity: &engine_render_proto::Entity,
        host: Option<&crate::session::SessionHost>,
        position: [f32; 3],
        now: u64,
        style: Wake,
    ) -> Option<(usize, [f32; 3])> {
        let (clip, origin) = self.observe(
            entity.handle,
            entity.template_id,
            position,
            water(host, entity.surface_id, entity.x, entity.y),
            now,
            style,
        )?;
        // A long hull may already be over water while its stern is on shore.
        if origin != position
            && !water(
                host,
                entity.surface_id,
                (f64::from(origin[0]) * crate::Q32) as i64,
                (f64::from(origin[1]) * crate::Q32) as i64,
            )
        {
            return None;
        }
        Some((clip, origin))
    }

    fn observe(
        &mut self,
        handle: Handle,
        template: u32,
        point: [f32; 3],
        wet: bool,
        frame: u64,
        style: Wake,
    ) -> Option<(usize, [f32; 3])> {
        let previous = self.0.insert(
            handle,
            Trail {
                point,
                wet,
                frame,
                template,
            },
        )?;
        if !wet || previous.template != template || previous.frame.checked_add(1) != Some(frame) {
            return None;
        }
        if !previous.wet {
            return style.entry.map(|clip| (clip, point));
        }
        if !frame.is_multiple_of(u64::from(style.interval)) || previous.point[..2] == point[..2] {
            return None;
        }
        let mut origin = point;
        if style.behind != 0 {
            let dx = previous.point[0] - point[0];
            let dy = previous.point[1] - point[1];
            let scale = f32::from(style.behind) / (256. * dx.hypot(dy));
            origin[0] += dx * scale;
            origin[1] += dy * scale;
        }
        Some((style.clip, origin))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wake_uses_motion_and_cadence_once_per_observed_generation() {
        let mut wakes = Wakes::default();
        let id = Handle(0x100000001);
        let style = Wake {
            clip: 2,
            interval: 8,
            behind: 128,
            entry: Some(3),
        };
        let mut sample = |id, x, wet, frame| wakes.observe(id, 0, [x, 2., 0.], wet, frame, style);
        assert_eq!(sample(id, 0., false, 5), None);
        assert_eq!(sample(id, 1., true, 6), Some((3, [1., 2., 0.])));
        assert_eq!(sample(id, 1.01, true, 7), None);
        assert_eq!(sample(id, 1.02, true, 8), Some((2, [1.02 - 0.5, 2., 0.])));
        assert_eq!(sample(id, 1.02, true, 8), None);
        assert_eq!(sample(id, 2., true, 16), None);
        assert_eq!(sample(id, 2., true, 23), None);
        assert_eq!(sample(id, 2., true, 24), None);
        assert_eq!(sample(id, 2., false, 25), None);
        assert_eq!(sample(Handle(0x200000001), 2., true, 26), None);
        wakes.retain(27);
        assert!(wakes.0.is_empty());
    }
}
