# 界面与操控

[说明书](README.md) · [按键名查找](README.md#索引) · [项目文档](../README.md)

使用 `sidebar.ini` 设置按钮及其功能，使用 `ui-layout.ini` 设置布局、图像和动画。命令行选项分别为 `--sidebar` 和 `--ui-layout`。

## 侧栏按钮

- `[Panel:名称]` 定义面板。在 `[Button:名称]` 中用 `Panel` 将按钮加入面板。下例在建筑页签中添加盟军发电厂。
- `Ability` 必须指向规则中已定义的技能。添加按钮不会自动给工厂添加技能。请同时检查[生产设置](05-abilities-and-econ.md#生产单位)。

**在 [sidebar/panels.ini](../../crates/engine-client/scenarios/skirmish-pack/sidebar/panels.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/sidebar/panels.ini -->
```ini
[Panel:Construction]
LabelKey=Tip:Tab1      ; 本地化表没有对应条目时使用 Label
Context=House          ; House 或 Entity
RequireItems=yes       ; 无可显示项目时隐藏面板
Label=Build
TacticalTab=Structure  ; 对应的战术页签
```

**在 [sidebar/allied.ini](../../crates/engine-client/scenarios/skirmish-pack/sidebar/allied.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/sidebar/allied.ini -->
```ini
[Button:BuildGAPOWR]
Panel=Construction     ; 面板名称
RuleButton=BuildGAPOWR
Ability=BuildGAPOWR    ; 技能名称
Action=RequestAbility  ; 点击时请求使用技能
Cameo=POWRICON.shp     ; 按钮图像
Label=Allied Power     ; 按钮文字
```

### 面板设置

- `[Sidebar]`：`Width`、`TabHeight`、`Columns`、`Gap`、`RowHeight`、`Font`（也可用 `VERA_UI_FONT` 环境变量覆盖）。
- `[PowerMeter]`：`SupplyCounter`、`DemandCounter`；`[Resource:名]`：`Counter`、`Label`/`LabelKey`。
- `[Panel:名]`：`Context=House|Entity`、`TacticalTab=Structure|Defense|Infantry|Unit`。画布的具名网格和 `SwitchPanel(名)` 引用这里的名称；面板分组由客户端维护，规则中的 `[UiButton:名]` 仍提供排序和显隐/启用条件。
- 带 `TacticalTab` 的 House 生产面板可选 `RequireItems=yes`。没有可见项目、关联订单或待放蓝图时，该页签禁用。配置画布按钮的 `DisabledFrame` 可为此状态指定贴图帧。
- `[Button:名]`：`Panel`、`RuleButton`、`Ability`、`Action=RequestAbility|PreviewBlueprint`、`TacticalAction=Deploy|PickSelf`、`Cameo`（读取 `cameo.pal` 60×48 图标）、`TimerStatus`、`Label`/`LabelKey`。左键排队/恢复，**`Shift+左键`** 批量排队（最多 5 次），**右键**暂停进行中订单、**再右键**取消退款。
- `Deploy` 处理选中对象的上下文操作。`PickSelf` 先进入点选模式，点击的己方实体就是施法者。需要 `Context=Entity`、`Action=RequestAbility` 和无需再点选目标的主动技能。热键和画布都引用同一个按钮名，限 1–32 个 ASCII 字母、数字、下划线或连字符。指针和点击共用技能准入，实际命令仍由仿真复验。可操作对象全部失效时退出模式。
- 实战包用 [侧栏按钮](../../crates/engine-client/scenarios/skirmish-pack/sidebar.ini) 绑定技能。例如 `CommandAction(Tool.RepairBuilding)` 与 [热键](../../crates/engine-client/scenarios/skirmish-pack/hotkeys.ini) `Tool.RepairBuilding=K` 选择同一工具。自定义布局或热键引用了不存在的工具时拒绝加载。

### 字符串本地化（`--strings` / `--csf`）
- `--strings <INI>` 读取 UTF-8 `[Strings]` 表；`--csf <PATH>` 读取 RA2/YR 二进制 `.csf` 表；侧栏 `LabelKey` 优先查本地化串，缺失回退 `Label`。

## 阵营布局

- 在 `[UiLayouts]` 中用 `Faction.布局名` 列出共用此布局的国家编号。每个编号只能属于一个组。下例让五个盟军国家共用一套界面，四个苏军国家共用另一套界面。
- 需要给某个子阵营使用独立布局时，填写 `Side<N>`，将 `<N>` 替换为国家编号。例如 `Side5=Special` 会让编号 5 优先使用 `[UiLayout:Special]`。
- 先检查单独指定的布局，再检查所属组。两者均未指定时使用 `Default`。

**在 [ui/themes.ini](../../crates/engine-client/scenarios/skirmish-pack/ui/themes.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/ui/themes.ini -->
```ini
[UiLayouts]
Default=Allied              ; 默认布局名称
Faction.Allied=0,1,2,3,4    ; 共用 Allied 布局的国家编号
Faction.Soviet=5,6,7,8      ; 共用 Soviet 布局的国家编号
Faction.Yuri=9
ScaleMode=Integer           ; Fit、Integer 或 Fixed
IntegerMinViewport=520,360  ; 宽,高

[UiVariant:Yuri]
Source=Soviet
Archive=sidec02md.mix,sidec02.mix
Image.RadarArt=radary.shp
Palette.RadarArt=radaryuri.pal
Image.RadarOffline=radary.shp
Palette.RadarOffline=radaryuri.pal

[UiLayout:Allied]
Roots=AlliedSide,CommandBar,Field,SettingsOverlay
Width=800                   ; 逻辑宽度
Height=600                  ; 逻辑高度

[UiLayout:Soviet]
Roots=SovietSide,SovietCommandBar,Field,SettingsOverlay
Width=800                   ; 逻辑宽度
Height=600                  ; 逻辑高度
```

同一几何布局换一套档案时使用 `[UiVariant:新前缀]`，`Source` 指向显式声明的布局。以该布局名开头的节点、图片和内部引用一同改用新前缀，共享战场、设置浮层、规则符号和按钮文字保持原样。`Archive` 仅替换原有档案列表，`Image.图片后缀`、`Palette.图片后缀` 只覆写对应图片。变体不得递归，重名和不存在的覆写目标在编译时拒绝。展开结果受同一容量限制。实战包在 `Faction.Yuri=9` 上使用这一写法，参见[三套布局的离屏验证](../../crates/engine-client/src/window/visuals/skirmish_tests/render/canvas_capture.rs)。

窗口通过 `--ui-layout` 加载声明式画布（内置两套开箱预设：[现代矢量预设](../../crates/engine-client/src/window/hud/ui-modern-default.ini) 与 [YR 经典美术预设](../../crates/engine-client/src/window/hud/ui-yr-classic.ini)）。

- **缩放** 使用 `ScaleMode=Fit|Integer|Fixed` 与 `FixedScale`（百分比）控制缩放。整数模式可配置 `IntegerMinViewport=宽,高`，较小窗口使用适配该尺寸的倍率，其他窗口保持整数缩放。
- **节点树**：`[UiLayout:名]`（`Roots`、`Width`、`Height`）组合 `[UiRegion]`、`[UiContainer]`、`[UiWidget]`；`Type=Tactical` 为战术地图视口。
- **几何与流式排版**：`X`、`Y`、`W`、`H`（可填 `Fill`）、`Dock`、`Anchor`、`Flow`、`FlowColumns`、`Gap`、`Padding`、`Clip`、`Floating`、`Z`、`AfterGrid` / `AfterGridReserve`。

### 雷达开合

- `TransitionTicks` 指定动画的过渡时间。设为 `0` 可立即切换。下例中雷达在 32 个逻辑帧内从离线图像过渡到在线帧。开合过程中断电或恢复供电时，动画会从当前位置反向播放。
- `Mask` 指定遮罩图像，`OnlineFrame` 指定在线帧。雷达是否可用取决于[玩家的雷达条件](02-entities-and-world.md#战争迷雾和雷达条件)，动画不会延后权限变化。

**在 [ui/radar.ini](../../crates/engine-client/scenarios/skirmish-pack/ui/radar.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/ui/radar.ini -->
```ini
[UiWidget:AlliedRadar]
Type=Minimap
Mask=AlliedRadarOffline  ; 离线遮罩名称
TransitionTicks=32       ; 逻辑帧，默认 0
OnlineFrame=32           ; 在线帧号
ContentInsets=16,1,12,1  ; 左、上、右、下，单位为逻辑像素
X=0
Y=48
W=168
H=110
```

### 资金、电力和页签闪烁

- 在显示计数器的 `CounterText` 上用 `CreditTicker=yes` 开启资金跳字。分段电力柱按墙钟逐格移动，`TransitionTicks` 仅用于小地图开合。交易仍按玩家实际余额结算。
- `PulseTicks` 指定闪烁时每隔多少帧改变一次显示。下例的原生分段电力表每 16 ms 追一格，闪动间隔 48 ms，共 10 步。未选中的生产页签也可以用它提示有可放置的建筑。两项都默认关闭。

**在 [ui/allied.ini](../../crates/engine-client/scenarios/skirmish-pack/ui/allied.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/ui/allied.ini -->
```ini
[UiWidget:AlliedPowerBar]
Type=CounterBar
PulseTicks=3        ; 分段柱以 16 ms 为间隔单位
FlashFrame=4
FlashSteps=10
Optional=yes
Supply=PowerSupply  ; 供电计数器
Demand=PowerDemand  ; 用电计数器
OfflineCounter=GridOutage  ; 停电期间按零供电显示
Orientation=Vertical
```

### 控件

按钮的 `Action=RequestAbility(技能名)` 读取规则里的施法主体。玩家技能无需选中单位。普通实体技能从当前选区找第一个能执行的己方成员。配置了 [多选派发](05-abilities-and-econ.md#一次下令给多个执行者) 的技能，点击时保留本次选区。需要目标时，先在本地选点，确认后才发一条派发命令。取消选点不会产生预付、冷却或订单。

多选按钮可配置 `DispatchCount=Ready` 或 `DispatchCount=Estimated`。前者统计通过自身条件和个人费用检查的成员，后者按当前共享余额、名额及派发策略计算上限。目标未确定时仅表示上限，不能可靠预测延后支付时不显示预计数。省略此字段则不画角标。非技能按钮或没有派发策略的技能不能配置角标。

同一局内重复渲染或只改视口尺寸时，按钮共享已有的技能与条件摘要。跨逻辑帧只复用能完整跟踪的玩家输入，包含玩家计数器、标签及指定设施的存续。随机条件和实体多选重新求值。点击仍由仿真检查权限、目标、费用和冷却。切换会话或观察方会清除原来的命中区和按下记录。

- `Type=SlotGrid` 绑定 `Panel=Active|名`，支持 `RowChrome`、`ClockOverlay`、`HoldBadge`、`VisibleWhen=Condition(名)`、`TimerStatus=状态名`、`Action=RequestAbility|SwitchPanel|ToggleOverlay|CommandAction|ScrollSlotGrid`（`Optional=yes` 允许在当前规则或侧栏未定义该名时静默禁用而非报错）。 `AccentColor=R,G,B,A` 指定生产图标悬停边框色。图像按钮使用 `LabelMode=Fallback` 时，仅缺图才绘制文字。
- `CounterText` 用 `Value=MatchTime|Counter(名)` 和包含 `{value}` 的 `Format`、`Align=Left|Center|Right`、`VAlign=Top|Center|Bottom`、`TextScale`。可选 `Compare=Counter(名)` 提供 `{other}`，两个计数器都可读且主值小于比较值时使用 `BelowColor`（RGBA）。
- `CounterBar` 可以使用 `Supply` 和 `Demand` 比较供需，或使用 `Counter` 和 `Max` 显示进度。
  - `Orientation` 可选 `Horizontal` 或 `Vertical`。使用 `Segments`、`ScaleMax`、`Reserve` 和 `EndAtGrid` 调整分段、刻度与占用空间。
  - `TrackFrame`、`SupplyFrame`、`ReserveFrame` 和 `DemandFrame` 分别指定各部分图像。`ArtHeight` 与 `TileHeight` 指定高度。
- `PanelTabs` 用于切换面板。`Overlay` 支持 `Modal`、`Escape` 和 `InitiallyOpen`。
- `Slider` 的 `Target` 可填 `FxVolume`、`EvaVolume` 或 `ScoreVolume`，可选 `Label`、`Min`、`Max` 和 `Step`。
- `SidebarReadout` 支持 `FallbackMoney`、`FallbackSupply` 和 `FallbackDemand`。`HintsOnly=yes` 时只显示放置、选目标和操作反馈。
- `Minimap` 支持 `DisabledWhen=Condition(名)`。禁用或离线时，`Mask` 在组件外框绘制。可选 `ContentInsets=左,上,右,下` 按逻辑像素缩进在线小地图的绘制和拖动范围，默认四边为 `0`。缩进耗尽内容区时，小地图没有可拖动区域。
- `[UiImage:名]`：`Archive`、`Image`、`Palette`、`Frame`、`HoverFrame`、`PressedFrame`、`DisabledFrame`、`Mode=Image|Native|TileX|TileXInset|TileY|NineSlice|SplitStretchX`（`Insets=左,上,右,下`）、`Tint=r,g,b,a`、`FallbackColor=r,g,b,a`、`LabelMode=Fallback`。

## 鼠标与键盘

### M7 局内设置和用户覆盖

经典底栏默认依次是编队 1、编队 2、选择同类、部署、警戒、规划。缺少可执行命令时用 `Action=Unavailable` 和提示说明原因。战场下令方式保持不变。

| 按键 | 用途 | 可改动作 |
| --- | --- | --- |
| M / N | 前后选择 | `NextUnit` / `PreviousUnit` |
| P / Y / U | 战斗单位、军衔、血量筛选 | `Combat` / `Rank` / `Health` |
| V / A | 跟随、攻击移动 | `Follow` / `AttackMove` |
| Space | 从最近事件向前轮巡，空闲 1600 ms 后重置 | `Event` |
| Tab | 查看玩家和关系，不提交结盟 | 固定 |
| F1 至 F4 | 调用视角书签，按住 Ctrl 保存 | 固定 |
| Alt+F1 / Alt+F3 / Shift+F4 | 帮助、检查器、路径叠层 | 固定 |

P 优先选择屏内战斗单位，再按扩展到全图。Y、U 在初次选区内轮换已有类别，无选区时取屏内对象。Shift 可追加，已死亡或换代的单位不再入选。

在设置中选择按键编辑，或按 Ctrl+K。上下键选动作，字母或空格试改，冲突时保留原绑定。Backspace 将草稿恢复到包内默认值。Enter 保存，Esc 放弃。用户文件为应用配置目录下的 `VERA-Atomic/hotkeys.ini`，不写入包或原版 INI。

生产按钮的 `Cameo` 可用 SHP 或 PCX。备用图用 `AltCameo` 与可公开观察的 `AltCameoStatus` 成对声明。经典布局的 `DisabledOverlay` 用 `Mode=Native` 按原尺寸裁剪，时钟跳过第 0 帧。分段电力柱用 `PulseTicks` 指定闪动间隔（16 ms 一档），`FlashFrame` 选顶部帧，`FlashSteps` 限定次数。完整签名及嵌套菜单见[实战布局](../../crates/engine-client/scenarios/skirmish-pack/ui-layout.ini)。

### 鼠标操作

- **经典鼠标**。左键选中、左拖框选。选中后左键点地移动、点敌军攻击、点可采资源采集、再点能部署的自身部署。选中工厂后左键点地设置集结点。Shift 点单位切换选中。战场右键先退出当前工具，无工具时取消选择，右拖只平移。雷达打开后，左键下令，无可下令选择时定位镜头，右键定位镜头。
- **可选右键下令**。显式指定 `--right-click-orders` 后，普通左键选择，双击同类选择，右键下达上下文命令。小地图普通左键定位，右键下令。两种布局都用左键确认显式目标和放置，滚轮缩放，方向键平移，Shift 加速。

### 热键

使用 `--hotkeys` 指定热键文件，在 `[Hotkeys]` 中填写下表对应的键名。需要改变鼠标图案时，请参阅[战术光标](06-visuals-audio-ui.md#战术光标军衔载荷与集结点)。

| 功能 | 默认按键 | `[Hotkeys]` 覆盖键名 |
| :--- | :--- | :--- |
| 停止 / 就地警戒 / 散开 | `S` / `G` / `X` | `Stop` / `Guard` / `Scatter` |
| 部署 / 巡逻草稿 | `D` / `Z` | `Deploy` / `Route` |
| 实战包维修 / 变卖 / 切换单栋供电 | `K` / `L` / `B` | `Tool.RepairBuilding` / `Tool.SellBuilding` / `Tool.TogglePower` |
| [空闲单位欢呼](06-visuals-audio-ui.md#combat-feedback) | `C` | `Cheer` |
| 四大侧栏页签 | `Q` / `W` / `E` / `R` | `Structure` / `Defense` / `Infantry` / `Unit` |
| 选屏内/全图同类 / 回基地 / 跳事件 | `T` / `H` / `Space` | `SelectType` / `Home` / `Event` |
| 拖线 / 方阵编队 & 锁定队形 | **`F` 拖左键（+`Shift` 方阵）** / **`O`** | `FormationLine` / `FormationLock` |
| 强攻 / 强移 / 攻移 / 指定警戒区 | `Ctrl` / `Alt` / `Ctrl+Shift` / `Ctrl+Alt` + 下令键 | 固定修饰组合 |
| 编组 1–0 | `Ctrl+数字` 保存、`数字` 选中、`Shift+数字` 追加、`Alt+数字` 或双按居中 | 固定 |
| 贴边滚屏 | 默认关闭 | `EdgeScroll=yes` |

快捷键取值为单个 ASCII 字母或 `Space`，不能重复。`EdgeScroll` 接受布尔值。文件大小不能超过 65,536 字节。 快捷键编辑器只修改包内声明的工具。实战包主动将切换供电绑定到 `B`，没有增加常驻侧栏按钮。

[← 音效与 EVA](audio.md) · [说明书目录](README.md) · [预设与实例 →](07-presets-cookbook.md)

## 测试地面和友军伤害

选中带攻击能力的单位，按住 `Ctrl` 左键单击空地或可见友军。启用右键下令时用 `Ctrl` 右键。指向同组选中的一个单位时仅由其他射手开火。松开修饰键后保留已下达的指令，按 `S` 停止。`Ctrl+Shift` 为攻移，`Ctrl+Alt` 为警戒。工程师不按修饰键，直接点击受损己方建筑或可占领目标。
