// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{AbilityId, ConditionId, CounterId, StatusId};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct NodeId(pub u32);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NamedId<T> {
    pub name: String,
    /// None only when an explicitly optional binding is unavailable.
    pub id: Option<T>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScaleMode {
    Integer,
    Fit,
    Fixed,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Dock {
    None,
    Left,
    Right,
    Top,
    Bottom,
    Fill,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Anchor {
    TopLeft,
    Top,
    TopRight,
    Left,
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Length {
    Px(u32),
    Fill,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Flow {
    None,
    Row,
    Column,
    Grid { columns: u16 },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Geometry {
    pub dock: Dock,
    pub anchor: Anchor,
    pub x: i32,
    pub y: i32,
    pub width: Length,
    pub height: Length,
    pub flow: Flow,
    pub gap: u32,
    /// Left, top, right, bottom.
    pub padding: [u32; 4],
    pub clip: bool,
    pub floating: bool,
    pub z: i32,
    pub after_grid: Option<NodeId>,
    /// Optional logical-pixel reserve below a grid for following content.
    pub after_grid_reserve: Option<u32>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ImageMode {
    Native,
    Image,
    TileX,
    /// Horizontal tiling ending before the right inset.
    TileXInset,
    TileY,
    NineSlice,
    /// Preserve the left inset at native scale and stretch the remaining source.
    SplitStretchX,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ImageSpec {
    pub archive: Option<String>,
    pub image: Option<String>,
    pub palette: Option<String>,
    pub frame: u32,
    pub mode: ImageMode,
    /// NineSlice uses source insets; SplitStretchX uses left as the source
    /// split and right as the unpainted destination margin. TileXInset uses
    /// only that right destination margin. Units are logical pixels.
    pub insets: [u32; 4],
    pub fallback_color: Option<[u8; 4]>,
    /// Optional per-channel color and alpha multiplier.
    pub tint: Option<[u8; 4]>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LabelMode {
    Always,
    Fallback,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Action {
    Unavailable,
    RequestAbility(NamedId<AbilityId>),
    SwitchPanel(String),
    ToggleOverlay(NodeId),
    CommandAction(String),
    ScrollSlotGrid { grid: NodeId, delta: i32 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DispatchCount {
    Ready,
    Estimated,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Button {
    pub dispatch_count: Option<DispatchCount>,
    pub action: Action,
    pub image: Option<ImageSpec>,
    pub hover_frame: Option<u32>,
    pub pressed_frame: Option<u32>,
    pub disabled_frame: Option<u32>,
    pub label: String,
    pub label_mode: LabelMode,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PanelRef {
    Active,
    Named(String),
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SlotGrid {
    pub panel: PanelRef,
    pub origin: [i32; 2],
    pub cell_size: [u32; 2],
    pub columns: u16,
    pub pitch: [u32; 2],
    pub max_slots: u16,
    /// Hover edge, status and per-product quantity in the canvas theme.
    pub accent_color: [u8; 4],
    pub clock_overlay: Option<ImageSpec>,
    pub disabled_overlay: Option<ImageSpec>,
    pub hold_badge: Option<ImageSpec>,
    pub row_chrome: Option<ImageSpec>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TextValue {
    Counter(NamedId<CounterId>),
    MatchTime,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TextVAlign {
    Top,
    Center,
    Bottom,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CounterText {
    pub ticker: bool,
    pub value: TextValue,
    pub compare: Option<NamedId<CounterId>>,
    pub align: TextAlign,
    pub format: String,
    pub color: Option<[u8; 4]>,
    pub below_color: Option<[u8; 4]>,
    pub scale_percent: u16,
    pub valign: TextVAlign,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Orientation {
    Horizontal,
    Vertical,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BarValue {
    SupplyDemand {
        supply: NamedId<CounterId>,
        demand: NamedId<CounterId>,
        offline: Option<NamedId<CounterId>>,
    },
    CounterMax {
        counter: NamedId<CounterId>,
        max: u32,
    },
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CounterBar {
    pub value: BarValue,
    pub orientation: Orientation,
    pub segments: u16,
    pub tile_height: u32,
    pub image: Option<ImageSpec>,
    /// Optional slot grid whose last complete row bounds the meter's bottom.
    pub end_at_grid: Option<NodeId>,
    /// Optional empty, surplus, reserve and demand segment artwork and scale.
    pub segment_style: Option<SegmentStyle>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SegmentStyle {
    pub flash_frame: u32,
    pub flash_steps: u8,
    pub frames: [u32; 4],
    pub art_height: u32,
    pub scale_max: u32,
    pub reserve: u32,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Minimap {
    pub disabled_when: Option<NamedId<ConditionId>>,
    pub mask: Option<ImageSpec>,
    pub content_insets: [u32; 4],
}
impl Minimap {
    /// Inset the screen-space frame by authored logical pixels, clamped to its bounds.
    pub fn content_rect(&self, rect: [f32; 4], scale: f32) -> [f32; 4] {
        let [left, top, right, bottom] = self.content_insets.map(|value| value as f32 * scale);
        let x = (rect[0] + left).min(rect[2]);
        let y = (rect[1] + top).min(rect[3]);
        [x, y, (rect[2] - right).max(x), (rect[3] - bottom).max(y)]
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Overlay {
    pub modal: bool,
    pub close_on_escape: bool,
    pub initially_open: bool,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SliderTarget {
    Fx,
    Eva,
    Score,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Slider {
    pub target: SliderTarget,
    pub label: String,
    pub min: u8,
    pub max: u8,
    pub step: u8,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PanelTabs {
    pub orientation: Orientation,
    pub gap: u32,
}

/// Displays the active sidebar's configured resources and local status.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SidebarReadout {
    pub hints_only: bool,
    pub money: Option<NamedId<CounterId>>,
    pub supply: Option<NamedId<CounterId>>,
    pub demand: Option<NamedId<CounterId>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Widget {
    Container,
    Image(ImageSpec),
    Button(Button),
    SlotGrid(Box<SlotGrid>),
    CounterText(CounterText),
    CounterBar(CounterBar),
    Minimap(Minimap),
    Overlay(Overlay),
    Slider(Slider),
    PanelTabs(PanelTabs),
    SidebarReadout(SidebarReadout),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegionRole {
    Generic,
    Tactical,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NodeKind {
    Region(RegionRole),
    Container,
    Widget,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Node {
    pub id: NodeId,
    pub name: String,
    pub kind: NodeKind,
    pub geometry: Geometry,
    pub children: Vec<NodeId>,
    pub visible_when: Option<NamedId<ConditionId>>,
    pub timer_status: Option<NamedId<StatusId>>,
    pub transition_ticks: u16,
    pub pulse_ticks: u16,
    pub online_frame: Option<u16>,
    pub optional: bool,
    pub widget: Widget,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Layout {
    pub roots: Vec<NodeId>,
    pub base_size: [u32; 2],
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NodeLocation {
    pub section: String,
    pub line: usize,
    pub fields: BTreeMap<String, usize>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CanvasConfig {
    pub source: String,
    pub node_locations: Vec<NodeLocation>,
    pub nodes: Vec<Node>,
    pub images: BTreeMap<String, ImageSpec>,
    pub layouts: BTreeMap<String, Layout>,
    pub side_layouts: BTreeMap<u32, String>,
    pub default_layout: Option<String>,
    pub scale_mode: ScaleMode,
    /// Fixed mode scale: 100 is 1x.
    pub fixed_scale_percent: u16,
    /// Optional minimum viewport used to downscale integer mode below 1x.
    pub integer_min_viewport: Option<[u32; 2]>,
}

impl CanvasConfig {
    pub fn layout_for_side(&self, side: u32) -> Option<&Layout> {
        let name = self
            .side_layouts
            .get(&side)
            .or(self.default_layout.as_ref())?;
        self.layouts.get(name)
    }
    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id.0 as usize)
    }
    pub fn location(&self, id: NodeId) -> Option<&NodeLocation> {
        self.node_locations.get(id.0 as usize)
    }
}
