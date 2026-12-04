// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Local formation membership. Handles include generations and never enter the simulation.
use engine_map::CellCoord;
use engine_render_proto::Handle;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FormationPointer {
    Sample,
    Pause,
    Cancel,
}

pub(crate) fn formation_pointer(modal: bool, over_world: bool) -> FormationPointer {
    if modal {
        FormationPointer::Cancel
    } else if over_world {
        FormationPointer::Sample
    } else {
        FormationPointer::Pause
    }
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum Release {
    Cancel,
    Ordinary,
    Order,
}

pub(crate) fn release(
    path: &crate::formation_line::FormationPath,
    still_available: bool,
) -> Release {
    if !still_available {
        Release::Cancel
    } else if path.is_order() {
        Release::Order
    } else {
        Release::Ordinary
    }
}

fn preview_due(dirty: bool, previous: Option<std::time::Instant>, now: std::time::Instant) -> bool {
    dirty
        && previous.is_none_or(|at| {
            now.saturating_duration_since(at) >= std::time::Duration::from_millis(33)
        })
}

fn accepts_cell(
    index: &engine_client::terrain::TerrainIndex,
    cell: CellCoord,
    air_only: bool,
) -> bool {
    if air_only {
        index.contains_cell(cell.x, cell.y)
    } else {
        index.is_walkable_cell(cell.x, cell.y)
    }
}

#[derive(Default)]
pub(super) struct FormationLocks {
    members: BTreeMap<Handle, (u64, CellCoord)>,
    next_group: u64,
}

impl FormationLocks {
    pub(super) fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    pub(super) fn retain(&mut self, live: &BTreeSet<Handle>) {
        self.members.retain(|handle, _| live.contains(handle));
    }

    pub(super) fn toggle(&mut self, units: &[(Handle, CellCoord)]) -> bool {
        if units.len() < 2 {
            return false;
        }
        let existing = self.members.get(&units[0].0).map(|entry| entry.0);
        if existing.is_some()
            && units
                .iter()
                .all(|(h, _)| self.members.get(h).map(|e| e.0) == existing)
        {
            for (handle, _) in units {
                self.members.remove(handle);
            }
            return false;
        }
        self.next_group = self.next_group.wrapping_add(1);
        // Group identifiers only need to distinguish groups currently held locally.
        while self
            .members
            .values()
            .any(|entry| entry.0 == self.next_group)
        {
            self.next_group = self.next_group.wrapping_add(1);
        }
        for &(handle, cell) in units {
            self.members.insert(handle, (self.next_group, cell));
        }
        true
    }

    pub(super) fn seeds(
        &self,
        units: &[(Handle, CellCoord)],
        target: CellCoord,
    ) -> Option<Vec<CellCoord>> {
        if units.len() < 2 {
            return None;
        }
        let mut groups: BTreeMap<u64, (i64, i64, i64, i64, i64)> = BTreeMap::new();
        let mut total_x = 0i64;
        let mut total_y = 0i64;
        for &(handle, current) in units {
            let &(group, saved) = self.members.get(&handle)?;
            let sum = groups.entry(group).or_default();
            sum.0 += i64::from(current.x);
            sum.1 += i64::from(current.y);
            sum.2 += i64::from(saved.x);
            sum.3 += i64::from(saved.y);
            sum.4 += 1;
            total_x += i64::from(current.x);
            total_y += i64::from(current.y);
        }
        let count = i64::try_from(units.len()).ok()?;
        units
            .iter()
            .map(|(handle, _)| {
                let &(group, saved) = self.members.get(handle)?;
                let (cx, cy, sx, sy, n) = groups[&group];
                let x = i64::from(target.x)
                    + (cx.div_euclid(n) - total_x.div_euclid(count))
                    + i64::from(saved.x)
                    - sx.div_euclid(n);
                let y = i64::from(target.y)
                    + (cy.div_euclid(n) - total_y.div_euclid(count))
                    + i64::from(saved.y)
                    - sy.div_euclid(n);
                Some(CellCoord {
                    x: i32::try_from(x).ok()?,
                    y: i32::try_from(y).ok()?,
                })
            })
            .collect()
    }
}

impl crate::App {
    pub(crate) fn formation_composition(&self) -> (usize, bool) {
        use engine_client::session::input::InputCapability;
        let count = self.formation_units(InputCapability::Movable).len();
        let air = count != 0 && self.formation_units(InputCapability::AirMovable).len() == count;
        (count, air)
    }

    pub(crate) fn refresh_formation_selection(&mut self) {
        if !matches!(
            self.world_pressed.as_ref(),
            Some(crate::WorldPress::Formation { .. })
        ) {
            return;
        }
        let (current_count, current_air) = self.formation_composition();
        if let Some(crate::WorldPress::Formation {
            count,
            air_only,
            dirty,
            preview,
            ..
        }) = &mut self.world_pressed
            && (*count != current_count || *air_only != current_air)
        {
            *count = current_count;
            *air_only = current_air;
            *dirty = true;
            if current_count < 2 {
                preview.clear();
            }
        }
    }

    pub(crate) fn refresh_formation_preview(
        &mut self,
        camera: &engine_client::Camera,
        now: std::time::Instant,
    ) {
        let Some(mut pressed) = self.world_pressed.take() else {
            return;
        };
        if let crate::WorldPress::Formation {
            path,
            count,
            air_only,
            preview,
            dirty,
            preview_at,
            ..
        } = &mut pressed
            && preview_due(*dirty, *preview_at, now)
        {
            *preview = self.formation_preview(camera, path, *count, *air_only);
            *preview_at = Some(now);
            *dirty = false;
        }
        self.world_pressed = Some(pressed);
    }

    pub(crate) fn formation_units(
        &self,
        capability: engine_client::session::input::InputCapability,
    ) -> Vec<(Handle, CellCoord)> {
        let Some(input) = self
            .session
            .host
            .input_frame(&self.frame, crate::window_sidebar::LOCAL_HOUSE)
        else {
            return Vec::new();
        };
        let selected: BTreeSet<_> = input
            .selected(&self.selected, capability)
            .into_iter()
            .map(|id| Handle(id.to_wire()))
            .collect();
        let mut units: Vec<_> = self
            .frame
            .entities
            .iter()
            .filter(|e| selected.contains(&e.handle))
            .map(|e| {
                (
                    e.handle,
                    CellCoord {
                        x: (e.x >> 32) as i32,
                        y: (e.y >> 32) as i32,
                    },
                )
            })
            .collect();
        units.sort_unstable_by_key(|entry| entry.0);
        units
    }

    pub(crate) fn toggle_formation_lock(&mut self) {
        let units = self.formation_units(engine_client::session::input::InputCapability::Movable);
        let live = self
            .frame
            .entities
            .iter()
            .filter(|e| e.house == crate::window_sidebar::LOCAL_HOUSE.0)
            .map(|e| e.handle)
            .collect();
        self.formation_locks.retain(&live);
        if units.len() < 2 {
            return;
        }
        let locked = self.formation_locks.toggle(&units);
        if let Some(sidebar) = &mut self.sidebar {
            let feedback = if locked {
                crate::window_sidebar::Feedback::FormationLocked
            } else {
                crate::window_sidebar::Feedback::FormationUnlocked
            };
            sidebar.set_feedback(feedback, self.frame.frame);
        }
    }

    fn formation_cells(&self, seeds: &[CellCoord], air_only: bool) -> Option<Vec<CellCoord>> {
        let ((min_x, min_y), (max_x, max_y)) = self.terrain_index.cell_bounds()?;
        crate::formation_line::unique_cells(
            seeds,
            seeds.len(),
            (
                CellCoord { x: min_x, y: min_y },
                CellCoord { x: max_x, y: max_y },
            ),
            |cell| accepts_cell(&self.terrain_index, cell, air_only),
        )
    }

    fn queue_formation_cells(
        &mut self,
        units: &[(Handle, CellCoord)],
        cells: Vec<CellCoord>,
        use_assignment: bool,
    ) -> bool {
        let pairs = if use_assignment {
            let Some(pairs) = crate::formation_line::assign(units, &cells) else {
                return false;
            };
            pairs
        } else {
            units.iter().map(|unit| unit.0).zip(cells).collect()
        };
        let mut commands = Vec::with_capacity(pairs.len());
        for (handle, target) in pairs {
            let Some(entity) = engine_sim::EntityId::from_wire(handle.0) else {
                return false;
            };
            commands.push(engine_sim::Command::Move {
                house: crate::window_sidebar::LOCAL_HOUSE,
                entities: vec![entity],
                target,
                append: false,
            });
        }
        if commands.is_empty() {
            return false;
        }
        let first = match &commands[0] {
            engine_sim::Command::Move { target, .. } => *target,
            _ => return false,
        };
        self.orders
            .push_back(crate::window_input::PendingInput::Moves(commands));
        let point = engine_client::project_cell(
            first.x,
            first.y,
            self.terrain_index.height(first.x, first.y),
        );
        self.controls
            .flash(point, crate::window_controls::CursorKind::Move);
        true
    }

    pub(crate) fn issue_locked_formation(
        &mut self,
        target: CellCoord,
        capability: engine_client::session::input::InputCapability,
    ) -> Option<bool> {
        let units = self.formation_units(capability);
        let seeds = self.formation_locks.seeds(&units, target)?;
        let air_only = capability == engine_client::session::input::InputCapability::AirMovable;
        let Some(cells) = self.formation_cells(&seeds, air_only) else {
            return Some(false);
        };
        Some(self.queue_formation_cells(&units, cells, false))
    }

    pub(crate) fn formation_path_cells(
        &self,
        camera: &engine_client::Camera,
        path: &crate::formation_line::FormationPath,
        count: usize,
        air_only: bool,
    ) -> Option<Vec<CellCoord>> {
        if count < 2 || !path.is_order() {
            return None;
        }
        let seeds: Option<Vec<_>> = path
            .points(count)
            .into_iter()
            .map(|point| {
                if let Some((x, y)) = self.terrain_index.pick_cell(camera, camera.screen(point)) {
                    return Some(CellCoord { x, y });
                }
                let x = point[0] / (2.0 * engine_client::HALF_WIDTH)
                    + point[1] / (2.0 * engine_client::HALF_HEIGHT);
                let y = point[1] / (2.0 * engine_client::HALF_HEIGHT)
                    - point[0] / (2.0 * engine_client::HALF_WIDTH);
                (x.is_finite() && y.is_finite()).then_some(CellCoord {
                    x: x.floor() as i32,
                    y: y.floor() as i32,
                })
            })
            .collect();
        self.formation_cells(&seeds?, air_only)
    }

    pub(crate) fn formation_preview(
        &self,
        camera: &engine_client::Camera,
        path: &crate::formation_line::FormationPath,
        count: usize,
        air_only: bool,
    ) -> Vec<[f32; 2]> {
        self.formation_path_cells(camera, path, count, air_only)
            .unwrap_or_default()
            .into_iter()
            .map(|cell| {
                engine_client::project_cell(
                    cell.x,
                    cell.y,
                    self.terrain_index.height(cell.x, cell.y),
                )
            })
            .collect()
    }

    pub(crate) fn issue_formation_path(
        &mut self,
        camera: &engine_client::Camera,
        path: &crate::formation_line::FormationPath,
    ) -> bool {
        let units = self.formation_units(engine_client::session::input::InputCapability::Movable);
        let air_only = !units.is_empty()
            && self
                .formation_units(engine_client::session::input::InputCapability::AirMovable)
                .len()
                == units.len();
        let Some(cells) = self.formation_path_cells(camera, path, units.len(), air_only) else {
            return false;
        };
        self.queue_formation_cells(&units, cells, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn c(x: i32, y: i32) -> CellCoord {
        CellCoord { x, y }
    }

    #[test]
    fn formation_pauses_over_hud_and_cancels_for_modal() {
        assert_eq!(formation_pointer(false, true), FormationPointer::Sample);
        assert_eq!(formation_pointer(false, false), FormationPointer::Pause);
        assert_eq!(formation_pointer(false, true), FormationPointer::Sample);
        assert_eq!(formation_pointer(true, false), FormationPointer::Cancel);
        assert_eq!(formation_pointer(true, true), FormationPointer::Cancel);
    }
    #[test]
    fn groups_preserve_offsets_and_generation() {
        let mut locks = FormationLocks::default();
        let a = [(Handle(1), c(0, 0)), (Handle(2), c(1, 0))];
        let b = [(Handle(3), c(5, 0)), (Handle(4), c(6, 0))];
        assert!(locks.toggle(&a));
        assert!(locks.toggle(&b));
        let all = [a[0], a[1], b[0], b[1]];
        assert_eq!(
            locks.seeds(&all, c(10, 10)).unwrap(),
            vec![c(7, 10), c(8, 10), c(12, 10), c(13, 10)]
        );
        assert!(!locks.toggle(&a));
        assert!(locks.seeds(&all, c(10, 10)).is_none());
        locks.retain(&[Handle(3)].into_iter().collect());
        assert!(
            locks
                .seeds(&[(Handle(3), c(5, 0)), (Handle(4), c(6, 0))], c(0, 0))
                .is_none()
        );
    }

    #[test]
    fn offsets_are_translation_invariant_across_zero() {
        let a = [(Handle(1), c(0, 0)), (Handle(2), c(1, 0))];
        let b = [(Handle(1), c(-1, -1)), (Handle(2), c(0, -1))];
        let mut first = FormationLocks::default();
        let mut second = FormationLocks::default();
        first.toggle(&a);
        second.toggle(&b);
        assert_eq!(first.seeds(&a, c(10, 10)), second.seeds(&b, c(10, 10)));
    }

    #[test]
    fn capture_survives_key_release_and_modal_cancels_without_fallback() {
        let mut path = crate::formation_line::FormationPath::new([0.0, 0.0], false);
        assert_eq!(release(&path, true), Release::Ordinary);
        path.push([100.0, 0.0]);
        assert_eq!(release(&path, true), Release::Order);
        assert_eq!(release(&path, false), Release::Cancel);
        let block = crate::formation_line::FormationPath::new([0.0, 0.0], true);
        assert_eq!(release(&block, true), Release::Order);
    }

    #[test]
    fn preview_rebuild_is_coalesced_to_the_refresh_interval() {
        let at = std::time::Instant::now();
        assert!(preview_due(true, None, at));
        assert!(!preview_due(
            true,
            Some(at),
            at + std::time::Duration::from_millis(32)
        ));
        assert!(preview_due(
            true,
            Some(at),
            at + std::time::Duration::from_millis(33)
        ));
        assert!(!preview_due(
            false,
            Some(at),
            at + std::time::Duration::from_secs(1)
        ));
    }

    #[test]
    fn air_only_can_use_blocked_existing_cell_but_mixed_selection_cannot() {
        let terrain = engine_render_proto::TerrainPacket {
            cells: vec![engine_render_proto::Cell {
                x: 0,
                y: 0,
                height: 0,
                blocked: true,
            }],
        };
        let index = engine_client::terrain::TerrainIndex::new(&terrain);
        assert!(accepts_cell(&index, c(0, 0), true));
        assert!(!accepts_cell(&index, c(0, 0), false));
        assert!(!accepts_cell(&index, c(1, 0), true));
    }
}
