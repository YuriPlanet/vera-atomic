// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolved presentation geometry shared by drawing and input.
use super::{
    Anchor, CanvasConfig, Dock, Flow, Length, Node, NodeId, NodeKind, RegionRole, ScaleMode,
    SlotGrid, Widget,
};
use std::collections::BTreeMap;

#[cfg(test)]
#[path = "layout/tests.rs"]
pub(crate) mod tests;

/// A half-open rectangle in screen pixels: left, top, right, bottom.
pub type Rect = [f32; 4];

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedSlot {
    pub index: u16,
    pub rect: Rect,
    pub clip: Rect,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedNode {
    pub id: NodeId,
    pub rect: Rect,
    pub clip: Rect,
    pub z: i32,
    pub slots: Vec<PlacedSlot>,
    /// Number of complete grid rows that fit, and their lower edge in screen pixels.
    pub grid: Option<PlacedGrid>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedGrid {
    /// First complete row in the authored grid, before any top clipping.
    pub first_row: u16,
    pub full_rows: u16,
    pub last_row_bottom: f32,
}

/// A snapshot for one viewport, side and set of visible nodes.
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasLayout {
    pub viewport: [u32; 2],
    pub scale: f32,
    pub tactical: Rect,
    /// Stable paint order. Reverse this order for hit testing.
    pub nodes: Vec<PlacedNode>,
    /// First node whose slot geometry exceeded the bounded layout allowance.
    pub layout_budget_exceeded: Option<NodeId>,
    /// Slots considered while resolving this layout, charged to each HUD frame.
    pub slot_work: usize,
}

impl CanvasLayout {
    pub fn resolve(config: &CanvasConfig, viewport: [u32; 2], side: u32) -> Option<Self> {
        Self::resolve_filtered(config, viewport, side, |_| true)
    }

    /// Hidden nodes and their descendants neither draw nor consume dock space.
    pub fn resolve_filtered(
        config: &CanvasConfig,
        viewport: [u32; 2],
        side: u32,
        visible: impl Fn(NodeId) -> bool,
    ) -> Option<Self> {
        Self::resolve_session(config, viewport, side, false, visible)
    }

    /// A local match never implicitly becomes multiplayer when it gains more houses.
    pub fn resolve_session(
        config: &CanvasConfig,
        viewport: [u32; 2],
        side: u32,
        multiplayer: bool,
        visible: impl Fn(NodeId) -> bool,
    ) -> Option<Self> {
        let visible = |id| {
            visible(id)
                && (multiplayer
                    || !matches!(config.node(id).map(|n|&n.widget),Some(Widget::Button(b)) if b.multiplayer_only))
        };
        let layout = config.layout_for_side(side)?;
        if viewport.contains(&0) || layout.base_size.contains(&0) {
            return None;
        }
        let fit = (viewport[0] as f32 / layout.base_size[0] as f32)
            .min(viewport[1] as f32 / layout.base_size[1] as f32);
        let scale = match config.scale_mode {
            ScaleMode::Integer => {
                let downscale = config.integer_min_viewport.map(|size| {
                    (viewport[0] as f32 / size[0] as f32).min(viewport[1] as f32 / size[1] as f32)
                });
                downscale
                    .filter(|&scale| scale < 1.0)
                    .unwrap_or_else(|| fit.floor().max(1.0))
            }
            ScaleMode::Fit => fit,
            ScaleMode::Fixed => f32::from(config.fixed_scale_percent) / 100.0,
        };
        let scale = scale * (f32::from(config.display.ui) / 100.0);
        if !scale.is_finite() || scale <= 0.0 {
            return None;
        }
        let screen = [
            0.0,
            0.0,
            viewport[0] as f32 / scale,
            viewport[1] as f32 / scale,
        ];
        let mut order = BTreeMap::new();
        collect_order(config, &layout.roots, &mut order, &mut Vec::new(), &visible);
        let mut reserved: BTreeMap<NodeId, f32> = BTreeMap::new();
        for node in &config.nodes {
            if !order.contains_key(&node.id) || !visible(node.id) {
                continue;
            }
            if let Some(grid) = node.geometry.after_grid {
                let need = node
                    .geometry
                    .after_grid_reserve
                    .map(|value| value as f32)
                    .or_else(|| {
                        if let Length::Px(height) = node.geometry.height {
                            Some((node.geometry.y as f32 + height as f32).max(0.0))
                        } else {
                            None
                        }
                    });
                let Some(need) = need else { continue };
                reserved
                    .entry(grid)
                    .and_modify(|current| *current = current.max(need))
                    .or_insert(need);
            }
        }
        let mut engine = Builder {
            config,
            visible: &visible,
            scale,
            nodes: Vec::new(),
            tactical: screen,
            has_tactical: false,
            visits: 0,
            grid_bottom: BTreeMap::new(),
            pending: Vec::new(),
            reserved,
            slot_budget: super::budget::MAX_HUD_QUADS,
            layout_budget_exceeded: None,
        };
        engine.children(
            &layout.roots,
            ChildrenFrame {
                bounds: screen,
                clip: screen,
                flow: Flow::None,
                depth: 0,
                gap: 0.0,
                roots: true,
                parent_z: 0,
            },
        );
        engine.flush();
        // Each parent is a stacking context; a child cannot escape its root layer.
        engine
            .nodes
            .sort_by(|a, b| order.get(&a.id).cmp(&order.get(&b.id)));
        Some(Self {
            viewport,
            scale,
            tactical: scale_rect(engine.tactical, scale),
            nodes: engine.nodes,
            layout_budget_exceeded: engine.layout_budget_exceeded,
            slot_work: super::budget::MAX_HUD_QUADS - engine.slot_budget,
        })
    }

    pub fn node(&self, id: NodeId) -> Option<&PlacedNode> {
        self.nodes.iter().find(|node| node.id == id)
    }

    /// Return the topmost eligible node. Both its rectangle and effective clip apply.
    pub fn hit(&self, point: [f32; 2], mut accepts: impl FnMut(NodeId) -> bool) -> Option<NodeId> {
        self.nodes
            .iter()
            .rev()
            .find(|node| {
                accepts(node.id) && contains(node.rect, point) && contains(node.clip, point)
            })
            .map(|node| node.id)
    }

    pub fn hit_slot(&self, id: NodeId, point: [f32; 2]) -> Option<u16> {
        self.node(id)?
            .slots
            .iter()
            .rev()
            .find(|slot| contains(slot.rect, point) && contains(slot.clip, point))
            .map(|slot| slot.index)
    }

    pub fn screen_to_logical(&self, point: [f32; 2]) -> [f32; 2] {
        [point[0] / self.scale, point[1] / self.scale]
    }
}

pub fn contains(rect: Rect, point: [f32; 2]) -> bool {
    point[0] >= rect[0] && point[0] < rect[2] && point[1] >= rect[1] && point[1] < rect[3]
}

/// Intersect two half-open rectangles; disjoint inputs produce an empty rectangle.
pub fn intersect(a: Rect, b: Rect) -> Rect {
    let x = a[0].max(b[0]);
    let y = a[1].max(b[1]);
    [x, y, a[2].min(b[2]).max(x), a[3].min(b[3]).max(y)]
}

fn scale_rect(rect: Rect, scale: f32) -> Rect {
    rect.map(|value| (value * scale).round())
}

fn collect_order(
    config: &CanvasConfig,
    ids: &[NodeId],
    order: &mut BTreeMap<NodeId, Vec<(i32, usize)>>,
    path: &mut Vec<(i32, usize)>,
    visible: &impl Fn(NodeId) -> bool,
) {
    if path.len() > 32 || order.len() >= 4096 {
        return;
    }
    for (index, &id) in ids.iter().enumerate() {
        if order.contains_key(&id) || !visible(id) {
            continue;
        }
        if let Some(node) = config.node(id) {
            path.push((node.geometry.z, index));
            order.insert(id, path.clone());
            collect_order(config, &node.children, order, path, visible);
            path.pop();
        }
    }
}

fn size(length: Length, available: f32) -> f32 {
    match length {
        Length::Px(n) => n as f32,
        Length::Fill => available.max(0.0),
    }
}

fn extent(length: Length, available: f32, offset: i32) -> f32 {
    match length {
        Length::Fill => (available - offset.unsigned_abs() as f32).max(0.0),
        Length::Px(value) => value as f32,
    }
}

fn inset(rect: Rect, padding: [u32; 4]) -> Rect {
    let left = (rect[0] + padding[0] as f32).min(rect[2]);
    let top = (rect[1] + padding[1] as f32).min(rect[3]);
    [
        left,
        top,
        (rect[2] - padding[2] as f32).max(left),
        (rect[3] - padding[3] as f32).max(top),
    ]
}

fn place(node: &Node, bounds: Rect, flow_origin: Option<[f32; 2]>) -> Rect {
    let g = &node.geometry;
    let mut w = extent(g.width, bounds[2] - bounds[0], g.x);
    let mut h = extent(g.height, bounds[3] - bounds[1], g.y);
    if matches!(g.dock, Dock::Left | Dock::Right) {
        w = w.min(bounds[2] - bounds[0]);
    }
    if matches!(g.dock, Dock::Top | Dock::Bottom) {
        h = h.min(bounds[3] - bounds[1]);
    }
    let (ax, ay) = match g.anchor {
        Anchor::TopLeft => (0.0, 0.0),
        Anchor::Top => (0.5, 0.0),
        Anchor::TopRight => (1.0, 0.0),
        Anchor::Left => (0.0, 0.5),
        Anchor::Center => (0.5, 0.5),
        Anchor::Right => (1.0, 0.5),
        Anchor::BottomLeft => (0.0, 1.0),
        Anchor::Bottom => (0.5, 1.0),
        Anchor::BottomRight => (1.0, 1.0),
    };
    let (x, y) = if let Some([x, y]) = flow_origin {
        (bounds[0] + x, bounds[1] + y)
    } else {
        (
            bounds[0] + (bounds[2] - bounds[0] - w) * ax,
            bounds[1] + (bounds[3] - bounds[1] - h) * ay,
        )
    };
    let mut x = x + g.x as f32;
    let mut y = y + g.y as f32;
    if matches!(g.width, Length::Fill) {
        x = x.clamp(bounds[0], (bounds[2] - w).max(bounds[0]));
    }
    if matches!(g.height, Length::Fill) {
        y = y.clamp(bounds[1], (bounds[3] - h).max(bounds[1]));
    }
    [x, y, x + w, y + h]
}

fn dock_area(remaining: Rect, node: &Node) -> (Rect, Rect) {
    let g = &node.geometry;
    let w = size(g.width, remaining[2] - remaining[0]).min(remaining[2] - remaining[0]);
    let h = size(g.height, remaining[3] - remaining[1]).min(remaining[3] - remaining[1]);
    let (area, next) = match g.dock {
        Dock::Left => (
            [remaining[0], remaining[1], remaining[0] + w, remaining[3]],
            [remaining[0] + w, remaining[1], remaining[2], remaining[3]],
        ),
        Dock::Right => (
            [remaining[2] - w, remaining[1], remaining[2], remaining[3]],
            [remaining[0], remaining[1], remaining[2] - w, remaining[3]],
        ),
        Dock::Top => (
            [remaining[0], remaining[1], remaining[2], remaining[1] + h],
            [remaining[0], remaining[1] + h, remaining[2], remaining[3]],
        ),
        Dock::Bottom => (
            [remaining[0], remaining[3] - h, remaining[2], remaining[3]],
            [remaining[0], remaining[1], remaining[2], remaining[3] - h],
        ),
        Dock::None | Dock::Fill => (remaining, remaining),
    };
    (area, if g.floating { remaining } else { next })
}

struct Builder<'a, F> {
    config: &'a CanvasConfig,
    visible: &'a F,
    scale: f32,
    nodes: Vec<PlacedNode>,
    tactical: Rect,
    has_tactical: bool,
    visits: usize,
    grid_bottom: BTreeMap<NodeId, f32>,
    pending: Vec<Pending>,
    reserved: BTreeMap<NodeId, f32>,
    slot_budget: usize,
    layout_budget_exceeded: Option<NodeId>,
}

struct Pending {
    id: NodeId,
    grid: NodeId,
    rect: Rect,
    clip: Rect,
    depth: usize,
    z: i32,
}

#[derive(Clone, Copy)]
struct ChildrenFrame {
    bounds: Rect,
    clip: Rect,
    flow: Flow,
    depth: usize,
    gap: f32,
    roots: bool,
    parent_z: i32,
}

impl<F: Fn(NodeId) -> bool> Builder<'_, F> {
    fn children(&mut self, ids: &[NodeId], frame: ChildrenFrame) {
        let ChildrenFrame {
            bounds,
            clip,
            flow,
            depth,
            gap,
            roots,
            parent_z,
        } = frame;
        if depth > 32 {
            return;
        }
        let config = self.config;
        let mut remaining = bounds;
        let mut x = 0.0f32;
        let mut y = 0.0f32;
        let mut line = 0.0f32;
        let mut index = 0usize;
        let mut grid_w = 0.0f32;
        let mut grid_h = 0.0f32;
        if matches!(flow, Flow::Grid { .. }) {
            for id in ids {
                if let Some(node) = config.node(*id).filter(|_| (self.visible)(*id)) {
                    grid_w = grid_w.max(size(node.geometry.width, bounds[2] - bounds[0]));
                    grid_h = grid_h.max(size(node.geometry.height, bounds[3] - bounds[1]));
                }
            }
        }
        // Tactical roots use the area left by all explicitly docked roots, even if listed first.
        for tactical in [false, true] {
            if !roots && tactical {
                break;
            }
            for &id in ids {
                let Some(node) = config.node(id) else {
                    continue;
                };
                if !(self.visible)(id)
                    || (roots
                        && matches!(node.kind, NodeKind::Region(RegionRole::Tactical)) != tactical)
                {
                    continue;
                }
                if self.visits >= 4096 {
                    return;
                }
                self.visits += 1;
                let dock_bounds = if node.geometry.floating {
                    bounds
                } else {
                    remaining
                };
                let (area, next) = dock_area(dock_bounds, node);
                if !node.geometry.floating && node.geometry.after_grid.is_none() {
                    remaining = next;
                }
                let w = size(node.geometry.width, area[2] - area[0]);
                let h = size(node.geometry.height, area[3] - area[1]);
                let origin = match flow {
                    Flow::None => None,
                    Flow::Row => {
                        if x > 0.0 && x + w > bounds[2] - bounds[0] {
                            x = 0.0;
                            y += line + gap;
                            line = 0.0;
                        }
                        let result = [x, y];
                        x += w + gap;
                        line = line.max(h);
                        Some(result)
                    }
                    Flow::Column => {
                        if y > 0.0 && y + h > bounds[3] - bounds[1] {
                            y = 0.0;
                            x += line + gap;
                            line = 0.0;
                        }
                        let result = [x, y];
                        y += h + gap;
                        line = line.max(w);
                        Some(result)
                    }
                    Flow::Grid { columns } if columns > 0 => {
                        let columns = usize::from(columns);
                        let result = [
                            (index % columns) as f32 * (grid_w + gap),
                            (index / columns) as f32 * (grid_h + gap),
                        ];
                        index += 1;
                        Some(result)
                    }
                    Flow::Grid { .. } => continue,
                };
                let rect = place(node, area, origin);
                let z = if roots {
                    node.geometry.z
                } else {
                    parent_z.saturating_add(node.geometry.z.max(0))
                };
                if let Some(grid) = node.geometry.after_grid {
                    self.pending.push(Pending {
                        id,
                        grid,
                        rect,
                        clip,
                        depth,
                        z,
                    });
                } else {
                    self.commit(id, rect, clip, depth, z);
                }
            }
        }
        if roots && !self.has_tactical {
            self.tactical = remaining;
        }
    }

    fn commit(&mut self, id: NodeId, rect: Rect, clip: Rect, depth: usize, z: i32) {
        let config = self.config;
        let Some(node) = config.node(id) else { return };
        if matches!(node.kind, NodeKind::Region(RegionRole::Tactical)) {
            self.tactical = intersect(rect, clip);
            self.has_tactical = true;
        }
        let content_clip = if node.geometry.clip {
            intersect(clip, rect)
        } else {
            clip
        };
        let (slots, grid) = match &node.widget {
            Widget::SlotGrid(grid) => {
                let reserve = self.reserved.get(&id).copied().unwrap_or(0.0);
                let mut exceeded = false;
                let (slots, grid) = slots(
                    grid,
                    rect,
                    content_clip,
                    self.scale,
                    reserve,
                    &mut self.slot_budget,
                    &mut exceeded,
                );
                if exceeded && self.layout_budget_exceeded.is_none() {
                    self.layout_budget_exceeded = Some(id);
                }
                self.grid_bottom
                    .insert(id, grid.last_row_bottom / self.scale);
                (slots, Some(grid))
            }
            _ => (Vec::new(), None),
        };
        self.nodes.push(PlacedNode {
            id,
            rect: scale_rect(rect, self.scale),
            clip: scale_rect(content_clip, self.scale),
            z,
            slots,
            grid,
        });
        self.children(
            &node.children,
            ChildrenFrame {
                bounds: inset(rect, node.geometry.padding),
                clip: content_clip,
                flow: node.geometry.flow,
                depth: depth + 1,
                gap: node.geometry.gap as f32,
                roots: false,
                parent_z: z,
            },
        );
    }

    fn flush(&mut self) {
        while !self.pending.is_empty() {
            let previous = self.pending.len();
            let pending = std::mem::take(&mut self.pending);
            let mut resolved = 0;
            for mut item in pending {
                if let Some(&bottom) = self.grid_bottom.get(&item.grid) {
                    let height = item.rect[3] - item.rect[1];
                    // X stays in its authored holder; Y is relative to the grid's last complete row.
                    let geometry = self.config.node(item.id).map(|node| &node.geometry);
                    let offset = geometry.map_or(0, |geometry| geometry.y) as f32;
                    if geometry.is_some_and(|geometry| geometry.height == Length::Fill) {
                        item.rect[1] = (bottom + offset).min(item.rect[3]);
                    } else {
                        item.rect[1] = bottom + offset;
                        item.rect[3] = item.rect[1] + height;
                    }
                    self.commit(item.id, item.rect, item.clip, item.depth, item.z);
                    resolved += 1;
                } else {
                    self.pending.push(item);
                }
            }
            if resolved == 0 || self.pending.len() > previous + 4096 {
                break;
            }
        }
    }
}

fn slots(
    grid: &SlotGrid,
    rect: Rect,
    clip: Rect,
    scale: f32,
    reserve: f32,
    slot_budget: &mut usize,
    exceeded: &mut bool,
) -> (Vec<PlacedSlot>, PlacedGrid) {
    let empty = PlacedGrid {
        first_row: 0,
        full_rows: 0,
        last_row_bottom: rect[1] * scale,
    };
    // The observer-authorized subset determines a rail's footprint at draw time.
    if grid.rail.is_some()
        || grid.columns == 0
        || grid.pitch.contains(&0)
        || grid.cell_size.contains(&0)
    {
        return (Vec::new(), empty);
    }
    let clip = intersect(clip, rect);
    let origin_y = rect[1] + grid.origin[1] as f32;
    let available = clip[3] - origin_y - grid.cell_size[1] as f32;
    let rows_fit = if available >= 0.0 {
        (available / grid.pitch[1] as f32).floor() as u32 + 1
    } else {
        0
    };
    let slots_max = u32::from(grid.max_slots.min(1024));
    let rows_needed = slots_max.div_ceil(u32::from(grid.columns));
    let rows_with_tail = if reserve > 0.0 {
        ((clip[3] - rect[1] - reserve).max(0.0) / grid.pitch[1] as f32).floor() as u32
    } else {
        rows_fit
    };
    let first_row = ((clip[1] - origin_y) / grid.pitch[1] as f32)
        .ceil()
        .max(0.0) as u32;
    let end_row = rows_fit
        .min(rows_with_tail)
        .min(first_row.saturating_add(rows_needed))
        .min(u32::from(u16::MAX));
    let first_row = first_row.min(end_row);
    let full_rows = (end_row - first_row) as u16;
    let metrics = PlacedGrid {
        first_row: first_row as u16,
        full_rows,
        last_row_bottom: (rect[1] + end_row as f32 * grid.pitch[1] as f32) * scale,
    };
    let mut result = Vec::new();
    for index in 0..grid.max_slots.min(1024) {
        if index / grid.columns >= full_rows {
            break;
        }
        if *slot_budget == 0 {
            *exceeded = true;
            break;
        }
        *slot_budget -= 1;
        let x = rect[0]
            + grid.origin[0] as f32
            + f32::from(index % grid.columns) * grid.pitch[0] as f32;
        let y = rect[1]
            + grid.origin[1] as f32
            + (first_row + u32::from(index / grid.columns)) as f32 * grid.pitch[1] as f32;
        let cell = [
            x,
            y,
            x + grid.cell_size[0] as f32,
            y + grid.cell_size[1] as f32,
        ];
        let visible = intersect(cell, clip);
        if visible[2] > visible[0] && visible[3] > visible[1] {
            result.push(PlacedSlot {
                index,
                rect: scale_rect(cell, scale),
                clip: scale_rect(visible, scale),
            });
        }
    }
    (result, metrics)
}
