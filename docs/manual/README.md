# VERA Atomic 原生 INI 配置手册

[项目主页](../../README.md) · [开发文档](../README.md) · [索引](#索引)

本手册面向只写 INI 的作者。先选一个目标，再沿着下面的链接查看配置和完整原稿。

- **改一局遭遇战**。先找[配置文件](01-getting-started.md#选择文件)，对照[实战包目录](../../crates/engine-client/scenarios/skirmish-pack/README.md)修改相应模块，再[同步到启动器](01-getting-started.md#cncnet-自选图手测)。
- **验证一个机制**。从[修改初始资金](01-getting-started.md#修改初始资金)试起，按需换用[遭遇战包的专题场景](01-getting-started.md#自动化场景)。战斗结果以规则和录像为准，画面、声音分别在表现配置里调整。
- **复用一套玩法**。先看[YR-Core 预设](09-presets-and-examples.md#yr-core)，按需写[自定义预设](09-presets-and-examples.md#自定义预设)。需要分发时，可[导出预设库与运行规则](09-presets-and-examples.md#导出遭遇战预设库)。
- **导入已有内容**。地图见[统一战区与地块](02-entities-and-world.md#mixed-tiles)，盟苏规则的增量改写见[离线编译器](10-yr-compiler.md)。局内只加载转换后的原生配置。

## 目录

| 主题 | 内容 |
| --- | --- |
| [01 入门与配置文件](01-getting-started.md) | 如何修改初始资金，加载多个 INI 文件，使用局内调试和录像。 |
| [02 单位、建筑与地图](02-entities-and-world.md) | 设置生命值、标签、占地、资源、出生位置与战争迷雾。 |
| [03 移动与寻路](03-movement-and-pathfinding.md) | 调整速度、转弯、子格、通行规则、桥梁和飞行。 |
| [04 战斗与事件](04-combat-and-events.md) | 设置护甲、目标选择、范围效果、状态及事件响应。 |
| [05 技能、生产与经济](05-abilities-production-and-economy.md) | 配置多次选点、队列、费用、采矿和电脑玩家。 |
| [06 单位外观与战场效果](06-battlefield-visuals.md) | 使用 SHP 和 VXL，指定动作、阴影、动画、光标与迷雾边缘。 |
| [07 音效与 EVA](07-audio-and-eva.md) | 播放音效、切换阵营语音和设置音乐播放列表。 |
| [08 界面与操控](08-interface-and-controls.md) | 设置生产按钮、阵营布局、雷达动画、键位和鼠标。 |
| [09 预设与实例](09-presets-and-examples.md) | 使用 YR-Core、自定义预设，添加护盾、生产奖励、油井与科技研发。 |
| [10 YR 风格 INI 编译器](10-yr-compiler.md) | 修改盟苏单位、注册新单位，生成独立遭遇战包。 |

## 如何阅读本说明书

- 每个功能先说明效果和限制，再列出所在文件及可用的设置。`[Entity:Scout]` 中的 `Scout` 是示例名称。修改名称时，请同时修改引用它的地方。
- **静态编译**表示该段可单独交给规则编译器。要在游戏中看到效果，可能还需要放置单位、添加按钮或指定素材。
- **原稿节选**只列出相关部分。点击代码上方的文件名可以查看完整配置及其引用。运行结果和测试条件见各页链接。
- 行尾分号后是注释。示例值只有在标明“默认”时才表示省略该键时的值。帧数一般指逻辑帧，标准速度下每秒 15 帧。美术帧编号从 0 开始。
- `House` 是玩家槽，`Side` 表示国家或阵营，`Alliance` 表示同盟。`Self`、`Source` 和 `Target` 的含义由触发事件决定，见[选择器](04-combat-and-events.md#actorselector角色选择器与-modifierkind修饰器种类)。

> [!NOTE]
> 说明书描述 Atomic 原生配置。相同的节名可以出现在不同文件中。例如 `rules.ini` 中的 `[FogOfWar]` 决定谁能看见目标，`visuals.ini` 中的同名节决定迷雾如何显示。

## 索引

按首个键名排序。星号表示同一组设置。相同名字在规则和表现文件中可以有不同含义。

### 特殊符号与 A–C

| 节名或键名 | 功能 |
| --- | --- |
| `#include` | [包含其他文件](01-getting-started.md#包含其他文件) |
| `@Preset`、`PresetBinding`、`PresetCompat` | [自定义预设](09-presets-and-examples.md#自定义预设) |
| `@PublicBinding`、`--presets` | [导出规则包](01-getting-started.md#导出规则包) |
| `AbandonWhen` | [持续授权与撤单](05-abilities-production-and-economy.md#order-revoke) |
| `Ability`、`ChargeTime`、`TriggerMode`、`Burst` | [技能设置](05-abilities-production-and-economy.md#技能设置) |
| `Aim.*`、`TurretTracking.*`、`FixedTurret.*` | [瞄准轴与选敌](04-combat-and-events.md#自动选择技能) |
| `Animation`、`AnimationBinding` | [独立 SHP 动画与持续发射器](06-battlefield-visuals.md#独立-shp-动画与持续发射器) |
| `Armor`、`Verses`、`Warhead` | [护甲和弹头](04-combat-and-events.md#护甲和弹头) |
| `Assist.*`、`Contributors`、`WeaponRelay.*` | [协作网络](04-combat-and-events.md#协作与来源占用) |
| `AssistEffect.*`、`TargetMuzzle` | [协作表现](06-battlefield-visuals.md#协作表现) |
| `AtomicMap`、`TileSet`、`Tile`、`Biome`、`Fill`、`Paint`、`Appearance` | [地块、色板与区域外观](02-entities-and-world.md#mixed-tiles) |
| `Attachment`、`Container`、`CargoSize` | [运输、挂点和变形](02-entities-and-world.md#运输挂点和变形) |
| `Audio`、`Sound`、`Duration` | [播放设置](07-audio-and-eva.md#播放设置) |
| `AutoNameTag`、`EntityDefaults` | [自动添加同名标签](02-entities-and-world.md#自动添加同名标签) |
| `Badge`、`Cursor`、`Pips`、`RallyLine` | [战术光标、军衔、载荷与集结点](06-battlefield-visuals.md#战术光标军衔载荷与集结点) |
| `BeamVisual` | [程序光束与地表染色](06-battlefield-visuals.md#程序光束与地表染色) |
| `Blueprint`、`Placement.ProviderFilter`、`Placement.Range` | [落位与视野](02-entities-and-world.md#落位范围与可见性) |
| `Button`、`Panel`、`Sidebar` | [侧栏按钮](08-interface-and-controls.md#侧栏按钮) |
| `Calc`、`Trunc` | [编译期定点运算](09-presets-and-examples.md#编译期定点运算) |
| `CastStep`、`CaptureArea`、`TargetGroup` | [多次选点](05-abilities-production-and-economy.md#多次选点) |
| `CellField`、`Eff_AddField` | [连续强度的地格场](02-entities-and-world.md#具有连续强度的地格场) |
| `CellPlacement`、`CellQuery` | [搜索地格和放置对象](02-entities-and-world.md#搜索地格和放置对象) |
| `Clock.*`、`PublicTimer`、`When.Binding` | [公开计时和控制标记](06-battlefield-visuals.md#全局光照关联标记与计时) |
| `Commander`、`Order` | [遭遇战 AI](05-abilities-production-and-economy.md#遭遇战-ai) |
| `Condition`、`Cond_*` | [条件列表](04-combat-and-events.md#条件列表) |
| `Cond_FramePhase`、`OnPeriodicTick` | [全局相位与周期事件](04-combat-and-events.md#事件列表) |
| `Container.Sling*`、`Container.NestedFire` | [外吊与嵌套](02-entities-and-world.md#外吊与嵌套) |
| `CooldownKey`、`Cooldown` | [共享冷却](05-abilities-production-and-economy.md#多个技能共用冷却) |
| `Cost`、`CostScope`、`CostMode`、`CostScale` | [开工锁价、多账户与退款](05-abilities-production-and-economy.md#费用和取消订单) |
| `Counter`、`Scope` | [计数器](02-entities-and-world.md#计数器) |
| `CounterBar`、`CounterText`、`PulseTicks` | [资金、电力和页签闪烁](08-interface-and-controls.md#资金电力和页签闪烁) |
| `Cue`、`AnimationSound`、`Emitted` | [音效事件绑定](07-audio-and-eva.md#事件绑定) |

### D–H

| 节名或键名 | 功能 |
| --- | --- |
| `DataLink`、`OnSourceLost` | [产物继承工厂效果](05-abilities-production-and-economy.md#产物继承工厂效果) |
| `Dispatch`、`DataLink.Forward` | [多选与命令转发](05-abilities-production-and-economy.md#一次下令给多个执行者) |
| `DispatchCount`、`RequestAbility` | [技能按钮与角标](08-interface-and-controls.md#控件) |
| `Eff_*`、`Effect` | [效果列表](04-combat-and-events.md#效果列表) |
| `Eff_Distribute`、`Eff_EmitAt` | [即时分发与派生弹体](04-combat-and-events.md#命中后派生投射物) |
| `Eff_LinkEntities`、`Eff_VisitLinks` | [已有实体之间建链](05-abilities-production-and-economy.md#已有实体之间建链) |
| `Eff_TransformEntity`、`Inherit` | [变形、乘员和计数器继承](02-entities-and-world.md#实体变形) |
| `ElevationModel` | [高地修正](04-combat-and-events.md#高地修正) |
| `Entity`、`Footprint`、`Vitality` | [单位和建筑可用的设置](02-entities-and-world.md#单位和建筑可用的设置) |
| `Event`、`Side.* (EVA)` | [缺电提示](07-audio-and-eva.md#缺电提示) |
| `Event`、`On*` | [事件列表](04-combat-and-events.md#事件列表) |
| `Faction.*`、`Side<N>`、`UiLayouts` | [阵营布局](08-interface-and-controls.md#阵营布局) |
| `FactoryExit`、`FactoryDoorTicks`、`DockMotion` | [出厂与交货表现](06-battlefield-visuals.md#工厂出口和交货) |
| `FieldLevel`、`SiteLevel`、`HeightAboveSupport` | [地格场如何结算](04-combat-and-events.md#地格场如何结算) |
| `Filter`、`SearchArea`、`TargetFilter` | [搜索目标](04-combat-and-events.md#搜索目标) |
| `FireFLH`、`FirePivot`、`TurretOffset3D` | [载具和炮塔](06-battlefield-visuals.md#载具和炮塔) |
| `FogImage`、`ShroudImage` | [战争迷雾、建筑残影与雷达](06-battlefield-visuals.md#战争迷雾建筑残影与雷达) |
| `FogOfWar`、`RadarCondition`、`Vision.Radius` | [战争迷雾和雷达条件](02-entities-and-world.md#战争迷雾和雷达条件) |
| `GroundContact`、`Lifetime`、`TerrainStep` | [飞行与弹道设置](03-movement-and-pathfinding.md#飞行与弹道设置) |
| `HealthBar`、`GroupOffset`、`Amount.*`、`Range.*` | [分格血条和战术反馈](06-battlefield-visuals.md#m7-feedback) |
| `Hotkeys`、`Camera` | [热键](08-interface-and-controls.md#热键) |
| `House`、`Spawn` | [初始单位](02-entities-and-world.md#初始单位) |

### I–R

| 节名或键名 | 功能 |
| --- | --- |
| `LaunchLink`、`LaunchDelay`、`ClimbHeight` | [分段发射](03-movement-and-pathfinding.md#悬浮与待发阶段) |
| `Layer`、`Shadow`、`When.*` | [建筑主体、地基与状态槽](06-battlefield-visuals.md#建筑主体地基与状态槽) |
| `Lighting`、`Illumination`、`TerrainShadow` | [地图光照与对象阴影](06-battlefield-visuals.md#地图光照与对象阴影) |
| `Locomotor`、`SpeedPerTick`、`TurnSpeed` | [速度和转向](03-movement-and-pathfinding.md#速度和转向) |
| `Minimap`、`OnlineFrame`、`TransitionTicks` | [雷达开合](08-interface-and-controls.md#雷达开合) |
| `MusicPlaylist`、`Tracks` | [播放列表](07-audio-and-eva.md#播放列表) |
| `Note`、`NoteKey`、`AltCameo`、`Unavailable` | [生产按钮说明](08-interface-and-controls.md#生产按钮说明) |
| `OnPostHeal`、`HealAmount` | [实际治疗与经验继承](04-combat-and-events.md#实际治疗与经验继承) |
| `PassageRules`、`Prospective` | [通行规则](03-movement-and-pathfinding.md#通行规则) |
| `PassengerFrame`、`EmptyFrame`、`FullFrames` | [载客与弹药](06-battlefield-visuals.md#载客与弹药) |
| `Pathfinding`、`CornerMode`、`GroupFormation` | [寻路设置](03-movement-and-pathfinding.md#寻路设置) |
| `ProductPlacement`、`Exit` | [完工产品交接](05-abilities-production-and-economy.md#product-handoff) |
| `QueueManager`、`Concurrency`、`ExitOffsets` | [共用工厂和并行生产](05-abilities-production-and-economy.md#共用工厂和并行生产) |
| `Reserve.*` | [实物支持的资金](02-entities-and-world.md#实物支持的资金) |
| `RouteCycle` | [采矿和卸货](05-abilities-production-and-economy.md#采矿和卸货) |

### S–Z

| 节名或键名 | 功能 |
| --- | --- |
| `Sequence`、`Action.*`、`FacingCount` | [步兵动作](06-battlefield-visuals.md#步兵动作) |
| `Service.*`、`Vacancy` | [停靠、补给与补员](05-abilities-production-and-economy.md#服务槽与自动补充) |
| `Share`、`Eff_TransferCounterScaled` | [按余额提取](05-abilities-production-and-economy.md#按余额提取) |
| `Shield.*`、`StandardShield` | [给单位添加护盾](09-presets-and-examples.md#给单位添加护盾) |
| `Site.*`、`YRMobileRefinery` | [从属采集与迁矿](05-abilities-production-and-economy.md#从属采集与迁矿) |
| `SpatialRange`、`PanLimit`、`MoveLoop` | [声源、连续声音与播报](07-audio-and-eva.md#声源连续声音与播报) |
| `Status`、`Duration`、`Pulse` | [周期性效果](04-combat-and-events.md#周期性效果) |
| `SubCellSlots`、`Teleport` | [瞬移与共享子格](03-movement-and-pathfinding.md#瞬移与共享子格) |
| `Subject`、`GrantTag` | [施法主体和授权](05-abilities-production-and-economy.md#施法主体和授权) |
| `SurfaceLink`、`SurfaceSpan` | [桥梁和隧道](03-movement-and-pathfinding.md#桥梁和隧道) |
| `TacticalFeedback`、`TargetLineTicks`、`Name.*` | [指令线、名称与消息](06-battlefield-visuals.md#tactical-feedback) |
| `Tag`、`Tags` | [标签](02-entities-and-world.md#标签) |
| `TerrainAnimation`、`SmudgeVisual` | [地表动画与痕迹](06-battlefield-visuals.md#地表动画与痕迹) |
| `TileEffect`、`Visibility` | [状态、隐形和地格效果的设置](04-combat-and-events.md#状态隐形和地格效果的设置) |
| `TileResource`、`GrowthBatch`、`SpreadBatch` | [矿石生长和扩散](02-entities-and-world.md#矿石生长和扩散) |
| `TrainUnit.SalvageShare`、`TrainUnit.SalvageCap` | [出厂价值与回收](05-abilities-production-and-economy.md#出厂价值与回收) |
| `UiVariant`、`ScaleMode` | [阵营布局](08-interface-and-controls.md#阵营布局) |
| `UiWidget`、`SlotGrid`、`Slider` | [控件](08-interface-and-controls.md#控件) |
| `ValueExpr`、`DamageContext` | [数值表达式](04-combat-and-events.md#数值表达式) |
| `vera-yr`、`Owner`、`BuildTimeMultiplier` | [离线编译器字段索引](10-yr-compiler.md#字段索引) |
| `VisibleSeat`、`FirePorts` | [可见车位与射口](06-battlefield-visuals.md#可见车位与射口) |
| `Visual`、`VisualPreset`、`YRInfantryStyle`、`YRVehicleStyle` | [视觉预设](06-battlefield-visuals.md#视觉预设) |
| `YR-Core` | [YR-Core 遭遇战预设](09-presets-and-examples.md#yr-core-遭遇战预设) |
| `YRLoadPassengers`、`YRCloneOnRelease`、`YRInfiltrationResponse` | [出厂派生与设施交互](09-presets-and-examples.md#出厂派生设施交互与挂接) |
| `YRPassengerWeapon`、`YRHoverTravel`、`YRRocketLaunch` | [换装、悬浮与发射](09-presets-and-examples.md#yr-core-换装悬浮与发射) |
| `YRFixedLabGrant`、`YRRandomLabGrant` | [按设施实例授予资格](09-presets-and-examples.md#lab-grant) |
