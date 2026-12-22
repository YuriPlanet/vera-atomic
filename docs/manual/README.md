# VERA Atomic INI 说明书

[项目主页](../../README.md) · [开发文档](../README.md) · [索引](#索引)

本说明书介绍 VERA Atomic 的 INI 功能及用法。初次使用时，建议先在[沙盒中修改初始资金](01-quickstart.md#在沙盒中修改初始资金)。要修改现有遭遇战，请打开[遭遇战包](../../crates/engine-client/scenarios/skirmish-pack/)，按下表选择配置文件。

## 目录

| 主题 | 内容 |
| --- | --- |
| [入门与配置文件](01-quickstart.md) | 如何修改初始资金，加载多个 INI 文件，使用局内调试和录像。 |
| [单位、建筑与地图](02-entities-and-world.md) | 设置生命值、标签、占地、资源、出生位置与战争迷雾。 |
| [移动与寻路](03-movement-and-map.md) | 调整速度、转弯、子格、通行规则、桥梁和飞行。 |
| [战斗与事件](04-combat-and-status.md) | 设置护甲、目标选择、范围效果、状态及事件响应。 |
| [技能、生产与经济](05-abilities-and-econ.md) | 配置多次选点、队列、费用、采矿和电脑玩家。 |
| [单位外观与战场效果](06-visuals-audio-ui.md) | 使用 SHP 和 VXL，指定动作、阴影、动画、光标与迷雾边缘。 |
| [音效与 EVA](audio.md) | 播放音效、切换阵营语音和设置音乐播放列表。 |
| [界面与操控](interface.md) | 设置生产按钮、阵营布局、雷达动画、键位和鼠标。 |
| [预设与实例](07-presets-cookbook.md) | 使用 YR-Core、自定义预设，添加护盾、生产奖励、油井与科技研发。 |
| [YR 风格 INI 编译器](yr-compiler.md) | 修改盟苏单位、注册新单位，生成独立遭遇战包。 |

## 如何阅读本说明书

- 每个功能先说明效果和限制，再列出所在文件及可用的设置。`[Entity:Scout]` 中的 `Scout` 是示例名称。修改名称时，请同时修改引用它的地方。
- **静态编译**表示该段可单独交给规则编译器。要在游戏中看到效果，可能还需要放置单位、添加按钮或指定素材。
- **原稿节选**只列出相关部分。点击代码上方的文件名可以查看完整配置及其引用。运行结果和测试条件见各页链接。
- 行尾分号后是注释。示例值只有在标明“默认”时才表示省略该键时的值。帧数一般指逻辑帧，标准速度下每秒 15 帧。美术帧编号从 0 开始。
- `House` 是玩家槽，`Side` 表示国家或阵营，`Alliance` 表示同盟。`Self`、`Source` 和 `Target` 的含义由触发事件决定，见[选择器](04-combat-and-status.md#actorselector角色选择器与-modifierkind修饰器种类)。

> [!NOTE]
> 说明书描述 Atomic 原生配置。相同的节名可以出现在不同文件中。例如 `rules.ini` 中的 `[FogOfWar]` 决定谁能看见目标，`visuals.ini` 中的同名节决定迷雾如何显示。

## 索引

按键名或节名查找。星号表示同一组设置。

| 节名或键名 | 功能 |
| --- | --- |
| `@Preset`、`PresetBinding`、`PresetCompat` | [自定义预设](07-presets-cookbook.md#自定义预设) |
| `#include` | [包含其他文件](01-quickstart.md#包含其他文件) |
| `@PublicBinding`、`--presets` | [导出规则包](01-quickstart.md#导出规则包) |
| `Ability`、`ChargeTime`、`Cooldown`、`CostMode` | [技能设置](05-abilities-and-econ.md#技能设置) |
| `Animation`、`AnimationBinding` | [独立 SHP 动画与持续发射器](06-visuals-audio-ui.md#独立-shp-动画与持续发射器) |
| `Armor`、`Verses`、`Warhead` | [护甲和弹头](04-combat-and-status.md#护甲和弹头) |
| `Attachment`、`Blueprint`、`Container` | [运输、挂点和变形](02-entities-and-world.md#运输挂点和变形) |
| `Audio`、`Cue`、`Sound` | [播放设置](audio.md#播放设置) |
| `AutoNameTag`、`EntityDefaults` | [自动添加同名标签](02-entities-and-world.md#自动添加同名标签) |
| `TacticalFeedback`、`PassengerFrame`、`EmptyFrame` | [指令线、名称、消息与载荷](06-visuals-audio-ui.md#tactical-feedback) |
| `Badge`、`Cursor`、`Pips`、`RallyLine` | [战术光标、军衔、载荷与集结点](06-visuals-audio-ui.md#战术光标军衔载荷与集结点) |
| `BeamVisual` | [程序光束与地表染色](06-visuals-audio-ui.md#程序光束与地表染色) |
| `Button`、`Panel`、`Sidebar` | [侧栏按钮](interface.md#侧栏按钮) |
| `CastStep`、`CaptureArea`、`TargetGroup` | [多次选点](05-abilities-and-econ.md#多次选点) |
| `CellPlacement`、`CellQuery` | [搜索地格和放置对象](02-entities-and-world.md#搜索地格和放置对象) |
| `Commander`、`Order` | [遭遇战 AI](05-abilities-and-econ.md#遭遇战-ai) |
| `Condition`、`Cond_*` | [条件列表](04-combat-and-status.md#条件列表) |
| `Counter`、`Scope` | [计数器](02-entities-and-world.md#计数器) |
| `CounterBar`、`CounterText`、`PulseTicks` | [资金、电力和页签闪烁](interface.md#资金电力和页签闪烁) |
| `DataLink`、`OnSourceLost` | [产物继承工厂效果](05-abilities-and-econ.md#产物继承工厂效果) |
| `Eff_*`、`Effect` | [效果列表](04-combat-and-status.md#效果列表) |
| `ElevationModel` | [高地修正](04-combat-and-status.md#高地修正) |
| `Entity`、`Footprint`、`Vitality` | [单位和建筑可用的设置](02-entities-and-world.md#单位和建筑可用的设置) |
| `Event`、`On*` | [事件列表](04-combat-and-status.md#事件列表) |
| `Event`、`Side.* (EVA)` | [缺电提示](audio.md#缺电提示) |
| `Faction.*`、`Side<N>`、`UiLayouts` | [阵营布局](interface.md#阵营布局) |
| `Filter`、`SearchArea`、`TargetFilter` | [搜索目标](04-combat-and-status.md#搜索目标) |
| `FireFLH`、`FirePivot`、`TurretOffset3D` | [载具和炮塔](06-visuals-audio-ui.md#载具和炮塔) |
| `FogOfWar`、`RadarCondition`、`Vision.Radius` | [战争迷雾和雷达条件](02-entities-and-world.md#战争迷雾和雷达条件) |
| `FogImage`、`ShroudImage` | [战争迷雾、建筑残影与雷达](06-visuals-audio-ui.md#战争迷雾建筑残影与雷达) |
| `GroundContact`、`Lifetime`、`TerrainStep` | [飞行与弹道设置](03-movement-and-map.md#飞行与弹道设置) |
| `Hotkeys`、`EdgeScroll` | [热键](interface.md#热键) |
| `House`、`Spawn` | [初始单位](02-entities-and-world.md#初始单位) |
| `Layer`、`Shadow`、`When.*` | [建筑主体、地基与状态槽](06-visuals-audio-ui.md#建筑主体地基与状态槽) |
| `AtomicMap`、`TileSet`、`Tile`、`Biome`、`Fill`、`Paint`、`Appearance` | [地块、色板与区域外观](02-entities-and-world.md#mixed-tiles) |
| `Lighting`、`Illumination`、`TerrainShadow` | [地图光照与对象阴影](06-visuals-audio-ui.md#地图光照与对象阴影) |
| `Locomotor`、`SpeedPerTick`、`TurnSpeed` | [速度和转向](03-movement-and-map.md#速度和转向) |
| `Minimap`、`OnlineFrame`、`TransitionTicks` | [雷达开合](interface.md#雷达开合) |
| `MusicPlaylist`、`Tracks` | [播放列表](audio.md#播放列表) |
| `PassageRules`、`Prospective` | [通行规则](03-movement-and-map.md#通行规则) |
| `Pathfinding`、`CornerMode`、`GroupFormation` | [寻路设置](03-movement-and-map.md#寻路设置) |
| `QueueManager`、`Concurrency`、`ExitOffsets` | [共用工厂和并行生产](05-abilities-and-econ.md#共用工厂和并行生产) |
| `RouteCycle` | [采矿和卸货](05-abilities-and-econ.md#采矿和卸货) |
| `Sequence`、`Action.*`、`FacingCount` | [步兵动作](06-visuals-audio-ui.md#步兵动作) |
| `Shield.*`、`StandardShield` | [给单位添加护盾](07-presets-cookbook.md#给单位添加护盾) |
| `Status`、`Duration`、`Pulse` | [周期性效果](04-combat-and-status.md#周期性效果) |
| `SubCellSlots`、`Teleport` | [瞬移与共享子格](03-movement-and-map.md#瞬移与共享子格) |
| `SurfaceLink`、`SurfaceSpan` | [桥梁和隧道](03-movement-and-map.md#桥梁和隧道) |
| `Tag`、`Tags` | [标签](02-entities-and-world.md#标签) |
| `TerrainAnimation`、`SmudgeVisual` | [地表动画与痕迹](06-visuals-audio-ui.md#地表动画与痕迹) |
| `TileEffect`、`Visibility` | [状态、隐形和地格效果的设置](04-combat-and-status.md#状态隐形和地格效果的设置) |
| `TileResource` | [矿石生长和扩散](02-entities-and-world.md#矿石生长和扩散) |
| `UiWidget`、`SlotGrid`、`Slider` | [控件](interface.md#控件) |
| `ValueExpr`、`DamageContext` | [数值表达式](04-combat-and-status.md#数值表达式) |
| `Visual`、`VisualPreset`、`YRInfantry`、`YRVehicle` | [视觉预设](06-visuals-audio-ui.md#视觉预设) |
| `vera-yr`、`Owner`、`BuildTimeMultiplier` | [离线编译器字段索引](yr-compiler.md#字段索引) |
| `YR-Core` | [YR-Core 遭遇战预设](07-presets-cookbook.md#yr-core-遭遇战预设) |
