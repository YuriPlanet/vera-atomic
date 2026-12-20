// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sites are authoritative. Per-cell sums and deadlines are derived, never
//! serialized. Keep unclamped Q32 contributions until after overlap removal.
use super::{hash::Fnv, sparse_cell::SparseCellGrid, *};
use engine_schema::{CellFieldDef, CellFieldId};

const COVERAGE: usize = 65_536;
const DISPATCH: usize = 4096;
const Q: u128 = 1 << 32;
type Key = (CellCoord, CellFieldId);
#[derive(Clone, Copy)]
struct Site {
    key: Key,
    radius: u16,
    level: u32,
    start: u64,
    next: u64,
}

impl Site {
    fn duration(self, def: CellFieldDef) -> u64 {
        u64::from(self.level) * u64::from(def.lifetime_per_level)
    }
    fn remaining(self, def: CellFieldDef, frame: u64) -> u32 {
        // Lifetime-weighted merge is independent of the stepped surface value.
        let remaining = self.duration(def).saturating_sub(frame - self.start);
        (remaining / u64::from(def.lifetime_per_level)) as u32
    }
    fn steps(self, def: CellFieldDef) -> u64 {
        (self.duration(def) / u64::from(def.decay_interval)).max(1)
    }
    fn deadline(self, def: CellFieldDef, frame: u64) -> u64 {
        let interval = u64::from(def.decay_interval);
        let elapsed = (frame - self.start) / interval;
        let delta = if elapsed >= self.steps(def) {
            self.duration(def)
        } else {
            ((elapsed + 1) * interval).min(self.duration(def))
        };
        self.start.saturating_add(delta)
    }
    fn cost(radius: u16) -> usize {
        16 + (2 * usize::from(radius) + 1).pow(2)
    }
}

struct Sum {
    id: CellFieldId,
    bits: u128,
}
pub(crate) struct CellFields {
    sites: Vec<Site>,
    cells: SparseCellGrid<Sum>,
    reserved: usize,
    next: u64,
    pulse: u64,
    queued: Vec<(SlotHandle, CellFieldId)>,
    overflow: Option<u64>,
}
impl CellFields {
    pub(crate) fn new(map: Option<&StaticMap>) -> Self {
        Self {
            sites: Vec::new(),
            cells: SparseCellGrid::new(map.and_then(StaticMap::bounds)),
            reserved: 0,
            next: u64::MAX,
            pulse: u64::MAX,
            queued: Vec::new(),
            overflow: None,
        }
    }
    fn find(&self, key: Key) -> Result<usize, usize> {
        self.sites.binary_search_by_key(&key, |s| s.key)
    }
    pub(crate) fn available(&self) -> usize {
        COVERAGE - self.reserved
    }
    pub(crate) fn reservation(&self, cell: CellCoord, id: CellFieldId, radius: u16) -> usize {
        if self.find((cell, id)).is_ok() {
            0
        } else {
            Site::cost(radius)
        }
    }
    pub(crate) fn placement_cost(&self, cell: CellCoord, id: CellFieldId, radius: u16) -> usize {
        self.find((cell, id)).map_or_else(
            |_| Site::cost(radius),
            |at| 2 * Site::cost(self.sites[at].radius),
        )
    }
    fn adjust(&mut self, index: usize, id: CellFieldId, before: u128, after: u128) {
        if before == after {
            return;
        }
        let (sum, _) = self
            .cells
            .get_or_insert_with(index, id, |s| s.id, || Sum { id, bits: 0 });
        sum.bits = sum.bits - before + after;
        if sum.bits == 0 {
            self.cells.remove(index, id, |s| s.id);
        }
    }
    pub(crate) fn hash(&self, h: &mut Fnv) {
        if self.sites.is_empty() && self.queued.is_empty() {
            return;
        }
        h.u32(0x4649454c);
        h.u64(self.sites.len() as u64);
        for site in &self.sites {
            h.u32(site.key.0.x as u32);
            h.u32(site.key.0.y as u32);
            h.u32(site.key.1.0);
            h.u32(site.radius.into());
            h.u32(site.level);
            h.u64(site.start);
        }
        h.u64(self.queued.len() as u64);
        for (target, id) in &self.queued {
            h.u32(target.slot);
            h.u32(target.generation);
            h.u32(id.0);
        }
    }
}

impl Sim {
    /// Read-only cell strengths in canonical map and field order.
    pub fn visit_field_levels(&self, mut visit: impl FnMut(CellCoord, CellFieldId, u16, u16)) {
        if self.fields.cells.len() == 0 {
            return;
        }
        for (index, sums) in self.fields.cells.iter() {
            let cell = self.fields.cells.cell(index);
            for sum in sums {
                let max = self.rules.cell_fields[sum.id.0 as usize].max_level;
                let n = (sum.bits / Q).min(u128::from(max)) as u16;
                if n > 0 {
                    visit(cell, sum.id, n, max);
                }
            }
        }
    }
    pub fn field_level(&self, cell: CellCoord, id: CellFieldId) -> u16 {
        let Some(index) = self.fields.cells.index(cell) else {
            return 0;
        };
        self.fields
            .cells
            .get(index, id, |sum| sum.id)
            .map_or(0, |sum| {
                (sum.bits / Q).min(u128::from(self.rules.cell_fields[id.0 as usize].max_level))
                    as u16
            })
    }
    pub fn site_level(&self, cell: CellCoord, id: CellFieldId) -> u32 {
        self.fields.find((cell, id)).map_or(0, |at| {
            self.fields.sites[at].remaining(self.rules.cell_fields[id.0 as usize], self.frame)
        })
    }
    pub fn active_field_sites(&self) -> usize {
        self.fields.sites.len()
    }
    pub fn field_budget_exhausted(&self) -> bool {
        self.fields.overflow == Some(self.frame)
    }

    fn raster_field(&mut self, site: Site, old: Option<u64>, new: Option<u64>) {
        let (origin, id) = site.key;
        let def = self.rules.cell_fields[id.0 as usize];
        let steps = site.steps(def);
        let remaining = |when: Option<u64>| {
            when.map_or(0, |frame| {
                steps.saturating_sub((frame - site.start) / u64::from(def.decay_interval))
            })
        };
        let (before, after) = (remaining(old), remaining(new));
        if before == after {
            return;
        }
        let Some(base) = self.ground_pose_at_cell(origin) else {
            return;
        };
        let radius = i32::from(site.radius);
        let reach = u128::from(site.radius) * Q + def.radius_padding as u128;
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let (Some(x), Some(y)) = (origin.x.checked_add(dx), origin.y.checked_add(dy))
                else {
                    continue;
                };
                let cell = CellCoord { x, y };
                let Some(index) = self.fields.cells.index(cell) else {
                    continue;
                };
                let Some(pose) = self.ground_pose_at_cell(cell) else {
                    continue;
                };
                let dz =
                    (i128::from(pose.z.to_bits()) - i128::from(base.z.to_bits())).unsigned_abs();
                let dist = (((dx * dx + dy * dy) as u128) * Q * Q + dz * dz).isqrt();
                let weight = if dist == 0 {
                    u128::from(site.level) * Q
                } else if dist > reach {
                    continue;
                } else if def.linear {
                    u128::from(site.level) * Q * (reach - dist) / reach
                } else {
                    u128::from(site.level) * Q
                };
                let scale = |n| weight * u128::from(n) / u128::from(steps);
                self.fields.adjust(index, id, scale(before), scale(after));
            }
        }
    }
    fn trace_field(&self, site: Site, def: CellFieldDef) {
        let (center, field) = site.key;
        self.trace_event(RuleTraceEvent::FieldUpdate {
            field,
            center,
            radius: site.radius,
            remaining: site.remaining(def, self.frame),
            sample: self.field_level(center, field),
        });
    }

    pub(crate) fn add_field<const TRACE: bool>(
        &mut self,
        cell: CellCoord,
        id: CellFieldId,
        level: u32,
        radius: u16,
    ) {
        let key = (cell, id);
        let def = self.rules.cell_fields[id.0 as usize];
        let mut site = Site {
            key,
            radius,
            level,
            start: self.frame,
            next: 0,
        };
        let at = match self.fields.find(key) {
            Ok(at) => {
                let prev = self.fields.sites[at];
                self.raster_field(prev, Some(self.frame), None);
                site.level = prev.remaining(def, self.frame).saturating_add(level);
                site.radius = prev.radius;
                at
            }
            Err(at) => {
                self.fields.reserved += Site::cost(radius);
                self.fields.sites.insert(at, site);
                at
            }
        };
        site.next = site.deadline(def, self.frame);
        self.fields.sites[at] = site;
        self.fields.next = self.fields.next.min(site.next);
        let interval = u64::from(def.pulse_interval);
        self.fields.pulse = self.fields.pulse.min(
            self.frame
                .checked_next_multiple_of(interval)
                .unwrap_or(u64::MAX),
        );
        self.raster_field(site, None, Some(self.frame));
        if TRACE {
            self.trace_field(site, def);
        }
    }
    pub(crate) fn advance_fields<const TRACE: bool>(&mut self) {
        if self.frame < self.fields.next {
            return;
        }
        self.fields.next = u64::MAX;
        let mut kept = 0;
        for i in 0..self.fields.sites.len() {
            let mut site = self.fields.sites[i];
            if site.next <= self.frame {
                let def = self.rules.cell_fields[site.key.1.0 as usize];
                let expired = self.frame - site.start >= site.duration(def);
                self.raster_field(site, Some(self.frame - 1), (!expired).then_some(self.frame));
                if TRACE {
                    self.trace_field(site, def);
                }
                if expired {
                    self.fields.reserved -= Site::cost(site.radius);
                    continue;
                }
                site.next = site.deadline(def, self.frame);
            }
            self.fields.next = self.fields.next.min(site.next);
            self.fields.sites[kept] = site;
            kept += 1;
        }
        self.fields.sites.truncate(kept);
    }

    pub(crate) fn pulse_fields<const TRACE: bool>(
        &mut self,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        if self.frame < self.fields.pulse && self.fields.queued.is_empty() {
            return;
        }
        let mut due = std::mem::take(&mut self.fields.queued);
        if self.frame >= self.fields.pulse {
            self.fields.pulse = u64::MAX;
            let mut ready = false;
            for site in &self.fields.sites {
                let interval =
                    u64::from(self.rules.cell_fields[site.key.1.0 as usize].pulse_interval);
                ready |= self.frame.is_multiple_of(interval);
                self.fields.pulse = self
                    .fields
                    .pulse
                    .min(self.frame.saturating_add(interval - self.frame % interval));
            }
            // A single bounded slot pass includes low flying and non-exclusive actors.
            // No scan on intervening frames or for an empty field map.
            if ready && self.fields.cells.len() != 0 {
                // Keep FIFO order across frames. Coalesce missed ticks only
                // for the exact same generation and field when still queued.
                let mut pending = due.clone();
                pending.sort_unstable();
                let mut work = COVERAGE;
                'targets: for actor in self.slot_handles() {
                    let Some(cell) = self
                        .position_slot(actor)
                        .and_then(|p| self.fields.cells.index(p.cell_floor()))
                    else {
                        continue;
                    };
                    if self.topology_blueprint_pending(actor) {
                        continue;
                    }
                    for sum in self.fields.cells.entries(cell) {
                        if work == 0 || due.len() == COVERAGE {
                            break 'targets;
                        }
                        work -= 1;
                        let def = self.rules.cell_fields[sum.id.0 as usize];
                        if sum.bits >= Q
                            && self.frame.is_multiple_of(u64::from(def.pulse_interval))
                            && pending.binary_search(&(actor, sum.id)).is_err()
                        {
                            due.push((actor, sum.id))
                        }
                    }
                }
                if work == 0 || due.len() >= COVERAGE {
                    self.fields.overflow = Some(self.frame);
                }
            }
        }
        let mut sent = 0;
        for &(entity, id) in &due {
            // Reserve room for one complete event root before starting it.
            if sent >= DISPATCH
                || *fused
                || *derived > MAX_FRAME_DERIVED_EVENTS - MAX_DERIVED_EVENTS
            {
                self.fields.overflow = Some(self.frame);
                break;
            }
            sent += 1;
            if let Some(pos) = self.position_slot(entity)
                && self.field_level(pos.cell_floor(), id) > 0
                && !self.topology_blueprint_pending(entity)
            {
                let signal = self.rules.cell_fields[id.0 as usize].pulse_signal;
                self.dispatch_tile_signal::<TRACE>(entity, None, None, signal, derived, fused);
            }
        }
        due.drain(..sent);
        self.fields.queued = due;
    }
}
