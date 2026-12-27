// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Match-only canvas state. Geometry and actions never enter the simulation hash.
pub(super) mod assets;
#[cfg(test)]
pub(crate) use assets::preload;
mod cameo;
pub(super) mod dialog;
mod draw;
mod frame;
mod input;
mod motion;
mod power_bar;
mod rail;
mod state;
use draw::{DrawContext, canvas_draws};
pub(crate) use frame::{FrameContext, draw_for_frame};
pub(crate) use state::CanvasState;
use state::{Capture, LocalAction};

#[cfg(test)]
mod readout_tests;
#[cfg(test)]
mod tests;
