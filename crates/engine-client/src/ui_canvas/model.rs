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
    /// Replace only chromatic material, preserving neutral metal and sprite alpha.
    pub accent: Option<[u8; 4]>,
    /// Optional source hue mask for multicolor button and frame art.
    pub accent_from: Option<[u8; 3]>,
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
    pub dialog: bool,
    pub multiplayer_only: bool,
    pub dispatch_count: Option<DispatchCount>,
    pub action: Action,
    pub image: Option<ImageSpec>,
    pub progress_image: Option<Box<ImageSpec>>,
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
    pub rail: Option<Box<ButtonRail>>,
}

/// Compact projection of an explicit subset of a named panel. The source
/// panel owns eligibility, selection, commands, labels and icon resources.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ButtonRail {
    pub rows: u16,
    pub pyramid: bool,
    pub min_significance: u8,
    pub toggle: [u32; 2],
    pub entries: BTreeMap<engine_schema::UiButtonId, RailEntry>,
    pub skins: Vec<RailSkin>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RailEntry {
    pub significance: u8,
    pub timer: Option<std::num::NonZeroU8>,
    pub required: Vec<u32>,
    pub priority: Vec<u32>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RailSkin {
    pub sides: Vec<u32>,
    pub on: ImageSpec,
    pub off: ImageSpec,
    pub top: ImageSpec,
    pub center: ImageSpec,
    pub bottom: ImageSpec,
    pub clock: ImageSpec,
}
impl ButtonRail {
    pub fn skin(&self, side: u32) -> Option<&RailSkin> {
        self.skins.iter().find(|skin| skin.sides.contains(&side))
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TextValue {
    Counter(NamedId<CounterId>),
    MatchTime,
    RouteActivity(Vec<engine_schema::TagId>),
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
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UserReadout {
    RouteActivity,
    PowerBalance,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ReadoutPreferences {
    pub hide_routes: bool,
    pub hide_power_balance: bool,
    pub hide_placement_preview: bool,
}
impl ReadoutPreferences {
    pub fn allows(self, widget: &Widget) -> bool {
        let Widget::CounterText(text) = widget else {
            return true;
        };
        match text.preference {
            Some(UserReadout::RouteActivity) => !self.hide_routes,
            Some(UserReadout::PowerBalance) => !self.hide_power_balance,
            None => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RatioTest {
    AtMost,
    Above,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TextBands {
    pub test: RatioTest,
    pub warning: u16,
    pub critical: u16,
    pub warning_color: [u8; 4],
    pub critical_color: [u8; 4],
    pub zero_color: Option<[u8; 4]>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OfflineText {
    pub flag: NamedId<CounterId>,
    pub text: String,
    pub color: [u8; 4],
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CounterText {
    pub font: FontRole,
    pub fit_width: bool,
    pub preference: Option<UserReadout>,
    pub bands: Option<TextBands>,
    pub offline: Option<OfflineText>,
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
    pub title: String,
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
    Standings(NamedId<CounterId>),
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
    pub dialog: DialogTheme,
    pub roots: Vec<NodeId>,
    pub base_size: [u32; 2],
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NodeLocation {
    pub section: String,
    pub line: usize,
    pub fields: BTreeMap<String, usize>,
}

#[derive(Clone, Default, Debug, Eq, PartialEq)]
pub struct LocalComms {
    pub chat: bool,
    pub beacon_limit: u8,
    pub replace_oldest: bool,
    pub beacon: Option<ImageSpec>,
    pub radar_beacon: Option<ImageSpec>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DialogTheme {
    pub accent: Option<[u8; 4]>,
    pub highlight: Option<[u8; 4]>,
    pub panel: Option<ImageSpec>,
    pub button: Option<ImageSpec>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MatchEnd {
    pub victory: ImageSpec,
    pub defeat: ImageSpec,
    pub ticks: u32,
    pub victory_label: String,
    pub defeat_label: String,
}

/// Font selection follows the producer of a label, never a guess based on digits.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd)]
pub enum FontRole {
    #[default]
    Body,
    Shortcut,
    Funds,
    Countdown,
    Group,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FontSource {
    System,
    Game,
    File(std::path::PathBuf),
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FontStyles(pub BTreeMap<FontRole, Vec<FontSource>>);

/// Local presentation preferences. All three multipliers are percentages of automatic size.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DisplayPreferences {
    pub borderless: bool,
    pub window_size: Option<[u32; 2]>,
    pub ui: u16,
    pub font: u16,
    pub pointer: u16,
    pub vxl_fxaa: bool,
    pub fast_forward_view_percent: u8,
    pub background_recording: bool,
    pub action_lines: bool,
    pub tooltips: bool,
}

impl DisplayPreferences {
    pub fn pointer_scale(self, height: f32) -> f32 {
        height / 1080. * f32::from(self.pointer) / 100.
    }
    pub fn font_scale(self, layout_scale: f32) -> f32 {
        layout_scale * f32::from(self.font) / f32::from(self.ui)
    }
}

impl Default for DisplayPreferences {
    fn default() -> Self {
        Self {
            borderless: false,
            window_size: None,
            ui: 100,
            font: 100,
            pointer: 100,
            vxl_fxaa: crate::geometry::DEFAULT_VXL_FXAA,
            fast_forward_view_percent: 100,
            background_recording: true,
            action_lines: true,
            tooltips: true,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CanvasConfig {
    pub match_end: Option<MatchEnd>,
    pub flags: BTreeMap<u32, ImageSpec>,
    pub display: DisplayPreferences,
    pub fonts: FontStyles,
    /// Number of projected world pixels across the full height before player zoom.
    pub world_height: u16,
    pub comms: LocalComms,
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
