// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Match-only canvas state. Geometry and actions never enter the simulation hash.
#[path = "window_hud/assets.rs"]
pub(super) mod assets;
#[cfg(test)]
pub(crate) use assets::preload;
#[path = "window_hud/draw.rs"]
mod draw;
#[path = "window_hud/frame.rs"]
mod frame;
#[path = "window_hud/input.rs"]
mod input;
#[path = "window_hud/state.rs"]
mod state;
use draw::{DrawContext, canvas_draws};
pub(crate) use frame::{FrameContext, draw_for_frame};
pub(crate) use state::CanvasState;
use state::{Capture, LocalAction, selected_caster};

#[cfg(test)]
#[path = "window_hud/tests.rs"]
mod tests;
