// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Physical drive phases, route geometry, and independent pause reasons.

use super::{CellLease, Unit, corner_arc::ArcProgress};

#[derive(Clone, Copy)]
enum DrivePhase {
    // The route and order queues remain the authoritative indication of idle.
    Step {
        lease: Option<CellLease>,
    },
    Arc {
        progress: ArcProgress,
        lease: Option<CellLease>,
    },
    // A teleport can clear a lease while preserving the old retreat bit until
    // the following action. Keep that state so its V54 hash remains stable.
    Retreat {
        lease: Option<CellLease>,
    },
}

impl Default for DrivePhase {
    fn default() -> Self {
        Self::Step { lease: None }
    }
}

#[derive(Clone, Copy, Default)]
enum RouteGeometry {
    #[default]
    CellSteps,
    Straight,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::movement::{CellCoord, SubSlot, corner_arc, straight};
    use crate::{Command, HouseId, HouseSetup, Position, Sim};
    use engine_map::{StaticMap, TerrainCell};
    use engine_schema::compile_ini;
    use std::sync::Arc;

    fn lease(x: i32) -> CellLease {
        CellLease {
            cell: CellCoord { x, y: 2 },
            surface: engine_map::SurfaceId(0),
            slot: SubSlot::Whole,
        }
    }

    #[test]
    fn forward_reservation_and_pause_reasons_survive_route_changes() {
        let mut unit = Unit::default();
        let held = lease(2);
        unit.set_reserved(Some(held));
        unit.set_straight(true);
        unit.set_surface_paused(true);
        unit.set_combat_paused(true);
        assert!(unit.straight());
        assert_eq!(unit.reserved(), Some(held));
        assert!(unit.surface_paused() && unit.combat_paused());

        unit.clear_arc_and_straight();
        assert!(!unit.straight());
        assert_eq!(unit.reserved(), Some(held));
        assert!(unit.surface_paused() && unit.combat_paused());

        unit.set_surface_paused(false);
        assert!(!unit.surface_paused());
        assert!(unit.combat_paused());
        unit.begin_retreat();
        assert!(unit.retreat());
        assert_eq!(unit.finish_retreat(), held);
        assert_eq!(unit.reserved(), None);
        assert!(unit.combat_paused());
    }

    #[test]
    fn curve_reservation_and_relocation_preserve_the_recorded_state() {
        let mut unit = Unit::default();
        let from = CellCoord { x: 1, y: 2 };
        let turn = CellCoord { x: 2, y: 2 };
        let next = CellCoord { x: 2, y: 3 };
        let arc = corner_arc::candidate(from, turn, next, straight::center(from), 1_i64 << 31)
            .expect("corner is valid");
        let held = lease(2);
        unit.set_reserved(Some(held));
        unit.set_arc(Some(arc));
        unit.set_surface_paused(true);
        assert!(unit.arc().is_some());
        assert_eq!(unit.reserved(), Some(held));
        unit.release_invalid_reservation();
        assert!(unit.arc().is_some());
        assert_eq!(unit.reserved(), None);
        assert!(unit.surface_paused());
        unit.clear_relocated_route();
        assert!(unit.arc().is_none());
        assert!(unit.surface_paused());
    }

    #[test]
    fn relocation_keeps_a_retreat_bit_after_clearing_its_lease() {
        let mut unit = Unit::default();
        unit.set_reserved(Some(lease(3)));
        unit.begin_retreat();
        unit.set_combat_paused(true);
        unit.clear_relocated_route();
        assert!(unit.retreat());
        assert_eq!(unit.reserved(), None);
        assert!(unit.combat_paused());
    }

    #[test]
    fn replacement_move_keeps_retreat_latched_when_a_pending_yield_is_cancelled() {
        let compiled = compile_ini(
            "pending-yield-retreat.ini",
            "[Pathfinding]\nCornerMode=Strict\n\
             [Locomotor:Ground]\nMode=Ground\nSpeedPerTick=1.5625\nTurnSpeed=0.5\n\
             [Entity:Mover]\nLocomotor=Ground\n[Entity:Wall]\n",
        )
        .unwrap();
        let mover = compiled.symbols.template("Mover").unwrap();
        let wall = compiled.symbols.template("Wall").unwrap();
        let ground = TerrainCell {
            ramp: 0,
            land_type: 0,
            height: 0,
            blocked: false,
            edges: 15,
        };
        let map = Arc::new(
            StaticMap::from_cells(
                (0..9)
                    .flat_map(|y| (0..9).map(move |x| (CellCoord { x, y }, ground)))
                    .collect(),
            )
            .unwrap(),
        );
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map,
        )
        .unwrap();
        let spawn = |template, cell| Command::Spawn {
            template,
            house: HouseId(0),
            position: Position::at_cell_center(cell),
        };
        let start = CellCoord { x: 5, y: 4 };
        let diagonal = CellCoord { x: 6, y: 5 };
        sim.step(&[spawn(mover, CellCoord { x: 4, y: 5 }), spawn(mover, start)])
            .unwrap();
        sim.step(&[]).unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let requester = sim.registry.get(ids[0]).unwrap();
        let yielding = sim.registry.get(ids[1]).unwrap();
        let mut forbidden: Vec<_> = (-1..=1)
            .flat_map(|dy| {
                (-1..=1).filter_map(move |dx| {
                    let cell = CellCoord {
                        x: start.x + dx,
                        y: start.y + dy,
                    };
                    (cell != start && cell != diagonal).then_some(cell)
                })
            })
            .collect();
        forbidden.sort_unstable();
        assert!(sim.request_local_yield(requester, start, &forbidden));
        assert_eq!(
            sim.movement
                .units
                .get(yielding.slot)
                .unwrap()
                .reserved_cell(),
            Some(diagonal)
        );

        sim.step(&[spawn(wall, CellCoord { x: 6, y: 4 })]).unwrap();
        let unit = sim.movement.units.get(yielding.slot).unwrap();
        assert!(unit.retreat());
        assert_eq!(unit.reserved_cell(), Some(diagonal));
        assert_eq!(sim.position(ids[1]), Some(Position::at_cell_center(start)));

        let goal = CellCoord { x: 3, y: 4 };
        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![ids[1]],
            target: goal,
            append: false,
        }])
        .unwrap();
        let unit = sim.movement.units.get(yielding.slot).unwrap();
        assert!(unit.retreat());
        assert!(unit.straight());
        assert_eq!(unit.reserved(), None);
        assert_eq!(
            sim.position(ids[1]),
            Some(Position::at_cell_center(CellCoord { x: 4, y: 4 }))
        );
        sim.step(&[]).unwrap();
        assert_eq!(sim.position(ids[1]), Some(Position::at_cell_center(goal)));
        assert!(sim.movement.units.get(yielding.slot).unwrap().retreat());
    }

    #[test]
    fn resuming_surface_keeps_arc_and_new_straight_route() {
        let compiled = compile_ini(
            "surface-resume-arc.ini",
            "[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=0.125\nTurnSpeed=0.5\nCornerArc=CellArc\n\
             [Entity:Mover]\nLocomotor=Ground\n",
        )
        .unwrap();
        let mover = compiled.symbols.template("Mover").unwrap();
        let ground = TerrainCell {
            ramp: 0,
            land_type: 0,
            height: 0,
            blocked: false,
            edges: 15,
        };
        let map = Arc::new(
            StaticMap::from_cells(
                (0..8)
                    .flat_map(|y| (0..8).map(move |x| (CellCoord { x, y }, ground)))
                    .collect(),
            )
            .unwrap(),
        );
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map,
        )
        .unwrap();
        let from = CellCoord { x: 1, y: 2 };
        let turn = CellCoord { x: 2, y: 2 };
        let next = CellCoord { x: 2, y: 3 };
        let arc = corner_arc::candidate(from, turn, next, straight::center(from), 1_i64 << 31)
            .expect("corner is valid");
        sim.step(&[Command::Spawn {
            template: mover,
            house: HouseId(0),
            position: Position::at_cell_center(turn),
        }])
        .unwrap();
        let id = sim.entities().next().unwrap();
        let actor = sim.registry.get(id).unwrap();
        sim.install_movement_order(actor, vec![next], false, super::super::OrderKind::Move);
        let mut pose = sim.spatial_pose_slot(actor).unwrap();
        pose.position = arc.curve.start;
        sim.commit_spatial_pose(actor, pose);
        let unit = sim.movement.units.get_mut(actor.slot).unwrap();
        unit.path =
            super::super::route::Route::Flat(std::collections::VecDeque::from([turn, next]));
        unit.set_arc(Some(arc));
        unit.set_surface_paused(true);
        sim.movement.active.set(actor.slot as usize, true);

        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![id],
            target: CellCoord { x: 5, y: 2 },
            append: false,
        }])
        .unwrap();
        let unit = sim.movement.units.get(actor.slot).unwrap();
        assert!(!unit.surface_paused());
        assert!(unit.arc().is_some());
        assert!(unit.straight());
        assert_eq!(unit.reserved(), None);
        sim.step(&[]).unwrap();
        let unit = sim.movement.units.get(actor.slot).unwrap();
        assert!(unit.arc().is_some());
        assert!(unit.straight());
        assert_ne!(sim.position(id), Some(arc.curve.start));
    }
}

#[derive(Clone, Copy, Default)]
enum Pause {
    #[default]
    Running,
    Surface,
    Combat,
    SurfaceAndCombat,
}

#[derive(Clone, Copy, Default)]
pub(super) struct DriveState {
    phase: DrivePhase,
    geometry: RouteGeometry,
    pause: Pause,
}

impl Unit {
    /// Cancel the active curve and direct segment while retaining any lease.
    pub(super) fn clear_arc_and_straight(&mut self) {
        self.drive.phase = match self.drive.phase {
            DrivePhase::Arc { lease, .. } => DrivePhase::Step { lease },
            phase => phase,
        };
        self.drive.geometry = RouteGeometry::CellSteps;
    }

    /// Clear an invalid transition, preserving an already active arc.
    pub(super) fn release_invalid_reservation(&mut self) {
        self.drive.phase = match self.drive.phase {
            DrivePhase::Arc { progress, .. } => DrivePhase::Arc {
                progress,
                lease: None,
            },
            _ => DrivePhase::Step { lease: None },
        };
        self.drive.geometry = RouteGeometry::CellSteps;
    }

    /// Teleport clears the active route and lease, retaining pause reasons.
    pub(super) fn clear_relocated_route(&mut self) {
        self.guide = None;
        self.clear_arc_and_straight();
        self.set_reserved(None);
    }

    pub(super) fn arc(&self) -> Option<ArcProgress> {
        match self.drive.phase {
            DrivePhase::Arc { progress, .. } => Some(progress),
            _ => None,
        }
    }

    pub(super) fn set_arc(&mut self, progress: Option<ArcProgress>) {
        self.drive.phase = match (self.drive.phase, progress) {
            (DrivePhase::Step { lease } | DrivePhase::Arc { lease, .. }, Some(progress)) => {
                DrivePhase::Arc { progress, lease }
            }
            (DrivePhase::Arc { lease, .. }, None) => DrivePhase::Step { lease },
            (phase, None) => phase,
            _ => unreachable!("arc cannot overlap an active retreat"),
        };
    }

    pub(super) fn take_arc(&mut self) -> Option<ArcProgress> {
        let progress = self.arc();
        self.set_arc(None);
        progress
    }

    pub(super) fn straight(&self) -> bool {
        matches!(self.drive.geometry, RouteGeometry::Straight)
    }

    pub(super) fn set_straight(&mut self, straight: bool) {
        self.drive.geometry = if straight {
            RouteGeometry::Straight
        } else {
            RouteGeometry::CellSteps
        };
    }

    pub(super) fn reserved(&self) -> Option<CellLease> {
        match self.drive.phase {
            DrivePhase::Step { lease }
            | DrivePhase::Arc { lease, .. }
            | DrivePhase::Retreat { lease } => lease,
        }
    }

    pub(super) fn set_reserved(&mut self, lease: Option<CellLease>) {
        self.drive.phase = match self.drive.phase {
            DrivePhase::Step { .. } => DrivePhase::Step { lease },
            DrivePhase::Arc { progress, .. } => DrivePhase::Arc { progress, lease },
            DrivePhase::Retreat { .. } => DrivePhase::Retreat { lease },
        };
    }

    pub(super) fn take_reserved(&mut self) -> Option<CellLease> {
        let lease = self.reserved();
        self.set_reserved(None);
        lease
    }

    pub(super) fn retreat(&self) -> bool {
        matches!(self.drive.phase, DrivePhase::Retreat { .. })
    }

    pub(super) fn begin_retreat(&mut self) {
        self.drive.phase = match self.drive.phase {
            DrivePhase::Step { lease: Some(lease) } => DrivePhase::Retreat { lease: Some(lease) },
            DrivePhase::Retreat { lease } => DrivePhase::Retreat { lease },
            _ => unreachable!("retreat requires a reserved step"),
        };
    }

    pub(super) fn finish_retreat(&mut self) -> CellLease {
        let DrivePhase::Retreat { lease: Some(lease) } = self.drive.phase else {
            unreachable!("retreat requires a reserved step");
        };
        self.drive.phase = DrivePhase::Step { lease: None };
        lease
    }

    pub(super) fn surface_paused(&self) -> bool {
        matches!(self.drive.pause, Pause::Surface | Pause::SurfaceAndCombat)
    }

    pub(super) fn set_surface_paused(&mut self, paused: bool) {
        self.drive.pause = match (paused, self.combat_paused()) {
            (false, false) => Pause::Running,
            (true, false) => Pause::Surface,
            (false, true) => Pause::Combat,
            (true, true) => Pause::SurfaceAndCombat,
        };
    }

    pub(super) fn combat_paused(&self) -> bool {
        matches!(self.drive.pause, Pause::Combat | Pause::SurfaceAndCombat)
    }

    pub(super) fn set_combat_paused(&mut self, paused: bool) {
        self.drive.pause = match (self.surface_paused(), paused) {
            (false, false) => Pause::Running,
            (true, false) => Pause::Surface,
            (false, true) => Pause::Combat,
            (true, true) => Pause::SurfaceAndCombat,
        };
    }
}
