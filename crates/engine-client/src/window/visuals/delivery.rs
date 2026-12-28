// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Derive a service pose from an observed route. The simulation owns the
//! occupied cell and payment. Only the visible body crosses the loading ramp.
use super::*;

#[derive(Clone, Copy)]
struct Visit {
    offset: [i32; 2],
    ticks: u64,
    progress: u64,
    leaving: bool,
    last: u64,
    template: u32,
    teleport: Option<u64>,
}

impl Visit {
    fn pose(self, entity: &Entity) -> Entity {
        let mut view = *entity;
        let [x, y] = self.offset.map(|v| i64::from(v) << 24);
        let ratio =
            |v: i64| (i128::from(v) * i128::from(self.progress) / i128::from(self.ticks)) as i64;
        view.x = view.x.saturating_add(ratio(x));
        view.y = view.y.saturating_add(ratio(y));
        view
    }
}

#[derive(Clone, Default)]
pub(super) struct Services {
    pub(super) depots: BTreeMap<Handle, bool>,
    pub(super) parked: BTreeMap<Handle, Vec<engine_sim::EntityId>>,
    visits: BTreeMap<Handle, Visit>,
    observer: Option<u32>,
}
impl Services {
    pub(super) fn observe(
        &mut self,
        host: Option<&SessionHost>,
        frame: &RenderFramePacket,
        config: Option<&VisualConfig>,
    ) {
        self.depots.clear();
        self.parked.clear();
        let Some((host, config)) = host.zip(config).filter(|(_, c)| c.delivery_layers) else {
            self.visits.clear();
            return;
        };
        if frame.observer != self.observer {
            self.visits.clear();
            self.observer = frame.observer;
        }
        let now = frame.frame;
        let current = now == host.sim().frame()
            && frame
                .fog
                .as_ref()
                .is_none_or(|fog| frame.observer == Some(fog.observer));
        for actor in frame.entities.iter().filter(|e| e.identity.identified()) {
            let Some(id) = engine_sim::EntityId::from_wire(actor.handle.0) else {
                continue;
            };
            // Reuse the authorized traversal. Ground visits never borrow
            // the collector's delivery timer or its animated reverse pose.
            if current && let Some(site) = host.sim().parked_service_site(id) {
                self.parked
                    .entry(Handle(site.to_wire()))
                    .or_default()
                    .push(id);
            }
            if let Some((depot, docked)) = host.sim().route_delivery(id) {
                let mut ready = docked;
                if let Some([x, y, ticks]) = config
                    .definition(actor.template_id)
                    .and_then(|d| d.dock_motion)
                {
                    let elapsed = host.sim().route_service_ticks(id);
                    ready = elapsed.is_some_and(|age| age >= ticks as u64);
                    if let Some(age) = elapsed {
                        self.visits.insert(
                            actor.handle,
                            Visit {
                                offset: [x, y],
                                ticks: ticks as u64,
                                progress: age.min(ticks as u64),
                                leaving: false,
                                last: now,
                                template: actor.template_id,
                                teleport: actor.teleport_seq,
                            },
                        );
                    }
                }
                *self.depots.entry(Handle(depot.to_wire())).or_default() |= ready;
            } else if let Some(visit) = self.visits.get_mut(&actor.handle)
                && visit.last <= now
                && visit.template == actor.template_id
                && visit.teleport == actor.teleport_seq
            {
                visit.leaving = true;
                visit.progress = visit.progress.saturating_sub(now - visit.last);
                visit.last = now;
            }
        }
        self.visits
            .retain(|_, v| v.last == now && (!v.leaving || v.progress != 0));
    }
    pub(super) fn pose(&self, actor: &Entity) -> Option<Entity> {
        self.visits
            .get(&actor.handle)
            .map(|visit| visit.pose(actor))
    }
    pub(super) fn servicing(&self, handle: Handle) -> bool {
        self.visits
            .get(&handle)
            .is_some_and(|v| !v.leaving && v.progress == v.ticks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backing_preserves_outward_heading_and_leaves_the_logical_pose_unchanged() {
        let mut actor = super::super::super::runtime_tests::entity(1, 0, 4 << 32, 1 << 32);
        actor.facing = 16384;
        let mut visit = Visit {
            offset: [-256, 0],
            ticks: 10,
            progress: 0,
            leaving: false,
            last: 0,
            template: 0,
            teleport: None,
        };
        for progress in [0, 5, 10, 5, 0] {
            visit.progress = progress;
            let view = visit.pose(&actor);
            assert_eq!(view.facing, actor.facing);
            assert_eq!(view.x, (4 << 32) - ((progress as i64) << 32) / 10);
            assert_eq!(actor.x, 4 << 32);
        }
    }
}
