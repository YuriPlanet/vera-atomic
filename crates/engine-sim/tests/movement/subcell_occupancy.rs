// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Public-INI subcell scenarios; no retail trajectory is changed by this suite.
#[path = "subcell_occupancy/admission.rs"]
mod admission;
#[path = "subcell_occupancy/common.rs"]
mod common;
#[path = "subcell_occupancy/diagonal.rs"]
mod diagonal;
#[path = "subcell_occupancy/footprint_transform.rs"]
mod footprint_transform;
#[path = "subcell_occupancy/lifecycle.rs"]
mod lifecycle;
#[path = "subcell_occupancy/movement.rs"]
mod movement;
#[path = "subcell_occupancy/straight.rs"]
mod straight;
