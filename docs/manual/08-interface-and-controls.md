# 界面与操控

[说明书](README.md) · [按键名查找](README.md#索引) · [项目文档](../README.md)

使用 `sidebar.ini` 设置按钮及其功能，使用 `ui-layout.ini` 设置布局、图像和动画。命令行选项分别为 `--sidebar` 和 `--ui-layout`。

## 多选目标命令

框选乘客后左键点可进入的运输载具，技能光标表示存在可用的上下文动作。默认[登机配置](../../crates/engine-client/scenarios/skirmish-pack/rules/passengers.ini)在首个实体输入步骤声明 `Context=yes`，技能使用 `Dispatch=All`。客户端只把针对该目标得到同一技能的成员加入群体命令。各成员分别接近，车辆容量和可进入条件仍由仿真判定。没有声明 Dispatch 的单人技能保留单选流程。

## 侧栏按钮

- `[Panel:名称]` 定义面板。在 `[Button:名称]` 中用 `Panel` 将按钮加入面板。下例在建筑页签中添加盟军发电厂。
- `Ability` 必须指向规则中已定义的技能。添加按钮不会自动给工厂添加技能。请同时检查[生产设置](05-abilities-production-and-economy.md#生产单位)。

**在 [sidebar/panels.ini](../../crates/engine-client/scenarios/skirmish-pack/sidebar/panels.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/sidebar/panels.ini -->
```ini
[Panel:Panel_Construction]
LabelKey=Tip:Tab1      ; 本地化表没有对应条目时使用 Label
Context=House          ; House 或 Entity
RequireItems=yes       ; 无可显示项目时隐藏面板
Label=Build
TacticalTab=Structure  ; 对应的战术页签
```

**在 [sidebar/production.ini](../../crates/engine-client/scenarios/skirmish-pack/sidebar/production.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/sidebar/production.ini -->
```ini
[Button:GAPOWR_Build]
Panel=Panel_Construction ; 面板名称
RuleButton=GAPOWR_Build
Ability=GAPOWR_Build   ; 技能名称
DisplayDelta=+200       ; 额定供电
Action=RequestAbility  ; 点击时请求使用技能
Cameo=POWRICON.shp     ; 按钮图像
Label=Allied Power     ; 按钮文字
SortOrder=1,1,Faction_Allies
SortName=Allied Power Plant
```

### 面板设置

- `[Sidebar]`：`Width`、`TabHeight`、`Columns`、`Gap`、`RowHeight`、`Font`（也可用 `VERA_UI_FONT` 环境变量覆盖）。
- `[PowerMeter]`：`SupplyCounter`、`DemandCounter`；`[Resource:名]`：`Counter`、`Label`/`LabelKey`。
- `[Panel:名]`：`Context=House|Entity`、`TacticalTab=Structure|Defense|Infantry|Unit`。画布的具名网格和 `SwitchPanel(名)` 引用这里的名称；面板分组由客户端维护，规则中的 `[UiButton:名]` 仍提供排序和显隐/启用条件。
- 带 `TacticalTab` 的 House 生产面板可选 `RequireItems=yes`。没有可见项目、关联订单或待放蓝图时，该页签禁用。配置画布按钮的 `DisabledFrame` 可为此状态指定贴图帧。
- `[Button:名]`：`Panel`、`RuleButton`、`Ability`、`Action=RequestAbility|PreviewBlueprint|Unavailable`、`TacticalAction=Deploy|ClickSelf|PickSelf`、`Cameo`、`TimerStatus`、`Label`/`LabelKey`。左键排队/恢复，**`Shift+左键`** 批量排队（最多 5 次），**右键**暂停进行中订单、**再右键**取消退款。
- `Deploy` 处理选中对象的上下文操作。`PickSelf` 先进入点选模式，点击的己方实体就是施法者。需要 `Context=Entity`、`Action=RequestAbility` 和无需再点选目标的主动技能。热键和画布都引用同一个按钮名，限 1–32 个 ASCII 字母、数字、下划线或连字符。指针和点击共用技能准入，实际命令仍由仿真复验。可操作对象全部失效时退出模式。
- 实战包用 [侧栏按钮](../../crates/engine-client/scenarios/skirmish-pack/sidebar.ini) 绑定技能。例如 `CommandAction(Tool.Structure_Repair)` 与 [热键](../../crates/engine-client/scenarios/skirmish-pack/hotkeys.ini) `Tool.Structure_Repair=K` 选择同一工具。自定义布局或热键引用了不存在的工具时拒绝加载。

### 生产按钮说明

生产按钮的 `Cameo` 可用 SHP（`cameo.pal` 的 60×48 图标）或 PCX。备用图用 `AltCameo` 与可公开观察的 `AltCameoStatus` 成对声明。经典布局的 `DisabledOverlay` 用 `Mode=Native` 按原尺寸裁剪，时钟跳过第 0 帧。

侧栏按钮可用 `Note` 写一条用途或缺项说明，也可用 `NoteKey` 引用本地化字符串。两者同时提供时用 `Note` 作翻译缺失时的回退。说明不会改变订单准入。

对于尚无可用技能的条目，可在侧栏指定 `Action=Unavailable` 并填写 `Note` 或 `NoteKey`，不声明 `Ability`。使用对应 `RuleButton` 的 `VisibleCondition` 限制显示时机。可见时图标变灰，悬停提供说明。该条目不会发出命令，也无需注册空技能。

生产图标不可用时，画布按工厂准入结果显示原因。语言表可覆盖 `UI:PRODUCTLIMIT`、`UI:QUEUEFULL`、`UI:SERVICEFULL`、`UI:INSUFFICIENTFUNDS`、`UI:PREREQUISITE` 和 `UI:BUTTONUNAVAILABLE`。已完工的蓝图优先提供落位操作。

### 生产提示与额定收支

[侧栏设置](../../crates/engine-client/scenarios/skirmish-pack/sidebar/panels.ini)与[盟军生产按钮](../../crates/engine-client/scenarios/skirmish-pack/sidebar/production.ini)共同决定提示内容。以下节选已通过遭遇战包编译和运行测试。

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/sidebar/panels.ini -->
```ini
[Sidebar]
Width=252
TabHeight=28
Columns=2
Gap=4
RowHeight=40
ExtendedTips=yes
PriceCounter=Economy_Credits
DeltaLabel=Power
TimeLabel=Time
MissingCameo=XXICON.SHP
SortByName=yes
SortOrigin.Faction_Allies=0,1,2,3,4
SortOrigin.Faction_Soviet=5,6,7,8
SortOrigin.Faction_Yuri=9
```

- `ExtendedTips=yes` 时，费用只列出侧栏声明过的资源。将 `PriceCounter` 指向其中一项可让它随名称显示。弹药和充能不会被错标成现金。
- 在生产按钮写 `DisplayDelta=+200` 表示额定净增 200，负数表示消耗。它要求 `DeltaLabel` 和产物，省略该数值就不显示。供电情况和停电仍以玩家计数器为准。
- `TimeLabel` 显示技能的基础工时，按每秒 15 帧换算并向上取整。支援按钮根据实际重置计时器显示剩余和总充能时间。
- 悬停框跟随指针，长文字换行，宽度限制、背景模糊和透明度见[战术反馈样式](06-battlefield-visuals.md#分格血条与战术反馈)。缺少前置或额度时仍可查看原因。

`uiext.ini` 的 `[ToolTips]` 和 `extenginerules.ini` 的 `ToolTip.Background.*` 是本包取值依据。扩展语义参照 Phobos `docs/User-Interface.md` 的提示说明。`extended_tips_resolve_queue_duration_and_match_all_rated_deltas` 逐项核对包内 44 个额定值。

### 生产图标顺序与缺图回退

- 普通栏沿用规则的 `SortWeight`。同权重时，开启 `SortByName=yes` 才进一步比较本国组优先级、类别、等级、`PriceCounter` 对应的当前报价、未翻译名称、显示名称和规则按钮 ID。独立支援栏使用自己的固定槽序。
- `SortOrder=类别,等级[,来源组]` 的类别取 0–65535，等级取 −32768–32767，均按升序。包内用 0、1、2、3 表示支援、普通、空中、水面。支援以充能分钟数作等级。可用 `SortOrigin.组名` 列出国家编号，每个编号只能属于一个组。未声明来源的条目不享受本国组优先级。
- 英文名称与按钮 `Label` 相同就省略 `SortName`。两者都省略时用 `LabelKey` 的键名。切换语言包不会改变不同英文名称的先后顺序。
- 动态价格供新订单参考，使用与开工相同的倍率和舍入。只有开始工作才锁价，已开工订单继续按各自账单结算。
- `MissingCameo` 指向相对路径的 SHP 或 PCX。升级图缺失时先用普通图。已声明的普通图缺失时共用这一张缺图标记，仍报告原图缺失。缺图标记也不可用时显示文字。
- 依据 `src/sidebar.cpp` 的 `SortsBefore`、`src/techtype.cpp`、`src/suprtype.cpp`，以及标准包 `extenginerules.ini` 的 `SortCameoByName` 和 `MissingCameo`。参见 Phobos `docs/User-Interface.md` 的 Cameo Sorting。零售素材测试确认 `XXICON.SHP` 解码为 60×48，并覆盖缺图与正常图同时存在。

### 独立支援栏

在[画布](../../crates/engine-client/scenarios/skirmish-pack/ui/menus.ini)里把一个浮动 `SlotGrid` 放进战术区，让它引用具名玩家面板。[支援栏原稿](../../crates/engine-client/scenarios/skirmish-pack/ui/support.ini)复用防御面板的规则按钮、技能和 Cameo。它不改变右侧生产栏的列数。以下为已通过局内投影和离屏绘制测试的原稿节选。

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/ui/support.ini -->
```ini
[UiWidget:Widget_SupportRail]
Type=SlotGrid
Panel=Panel_Defense
Floating=yes
W=Fill
H=Fill
Origin=6,0
CellSize=60,48
PitchX=72
PitchY=50
Columns=1
MaxSlots=13
DisabledOverlay=Image_SlotMask
Rail.Rows=3
Rail.Sides.Group_Allied=0,1,2,3,4
Rail.Sides.Group_Soviet=5,6,7,8
Rail.Sides.Group_Yuri=9
Rail.Skin.Group_Allied=Image_Rail01On,Image_Rail01Off,Image_Rail01Top,Image_Rail01Center,Image_Rail01Bottom,HUD_AlliedImageClock
Rail.Skin.Group_Soviet=HUD_SovietImageRailOn,HUD_SovietImageRailOff,HUD_SovietImageRailTop,HUD_SovietImageRailCenter,HUD_SovietImageRailBottom,HUD_SovietImageClock
Rail.Skin.Group_Yuri=HUD_YuriImageRailOn,HUD_YuriImageRailOff,HUD_YuriImageRailTop,HUD_YuriImageRailCenter,HUD_YuriImageRailBottom,HUD_YuriImageClock
Rail.Button.ForceShield_Button=3,2
Rail.Button.ParaDropSpecial_Button=2,1
Rail.Button.ParaDropSoviet_Button=2,1
Rail.Button.ParaDropYuri_Button=2,1
Rail.Button.LightningStorm_Button=3,1,Group_Allied,Group_Allied
```

- 使用 `Columns=1`、`Origin=水平偏移,0` 并留足间距。首列上限是 `Rail.Rows`（1–256），高度不足时适应可见区。默认 `Rail.Pyramid=yes`，后列逐列少一个，最少一行。设为 `no` 则使用等高列。折叠按钮的 `Rail.ToggleSize` 默认 24×18。
- `Rail.Button.规则按钮名` 依次填写重要度、重置序号、限定国家组和优先国家组。最后两项可省，限定位置也可填 `*`。序号从 1 起，填 `-` 表示不绑定倒计时。例如力场护盾的第一个重置用于恢复电力，第二个才是再充能。
- `Rail.Sides.组名` 列出国家号。只显示本方有权观察、满足限定且重要度不低于 `Rail.MinSignificance`（默认 1）的项目。排序先取优先组，再按重要度降序，同级沿用面板顺序。取消授权后失效的旧槽位不能继续发令。
- `Rail.Skin.组名` 依次引用展开、收起、顶、中、底、时钟六项图片。标准包 `uiext.ini` 的首列上限为 3，左偏移为 6，列间距为 12，纵向步距为 50。11 种许可中，机场伞兵按阵营分成三个规则按钮，故原稿共 13 项。
- 每张图可配 `FallbackColor`。离屏实测所用档案缺少 `swside*.pcx`，显示配置的底色与原有技能图标。原版 `src/super.cpp` 提供充能行为参考，独立栏布局和排序取自标准扩展及 Phobos `docs/User-Interface.md`。实测覆盖 3+2 排布、切页、折叠、授权转移和后列点击。公开给其他玩家的计时须[单独声明](06-battlefield-visuals.md#全局光照关联标记与计时)。

### 字符串本地化（`--strings` / `--csf`）

- `--strings <INI>` 读取 UTF-8 `[Strings]` 表；`--csf <PATH>` 读取 RA2/YR 二进制 `.csf` 表；侧栏 `LabelKey` 优先查本地化串，缺失回退 `Label`。

## 阵营布局

- 在 `[UiLayouts]` 中用 `Faction.布局名` 列出共用此布局的国家编号。每个编号只能属于一个组。下例给五个盟军国家和四个苏军国家各用一套界面，尤里通过 `UiVariant` 复用布局并替换素材。
- 需要给某个子阵营使用独立布局时，填写 `Side<N>`，将 `<N>` 替换为国家编号。例如 `Side5=Special` 会让编号 5 优先使用 `[UiLayout:Special]`。
- 先检查单独指定的布局，再检查所属组。两者均未指定时使用 `Default`。

**在 [ui/themes.ini](../../crates/engine-client/scenarios/skirmish-pack/ui/themes.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/ui/themes.ini -->
```ini
[UiLayouts]
Default=HUD_Allied
Faction.HUD_Allied=0,1,2,3,4
Faction.HUD_Soviet=5,6,7,8
Faction.HUD_Yuri=9
Flag.0=Image_Flag0
Flag.1=Image_Flag1
Flag.2=Image_Flag2
Flag.3=Image_Flag3
Flag.4=Image_Flag4
Flag.5=Image_Flag5
Flag.6=Image_Flag6
Flag.7=Image_Flag7
Flag.8=Image_Flag8
Flag.9=Image_Flag9
ScaleMode=Fit
WorldHeight=720
WindowMode=Windowed
WindowSize=Auto
UiScale=Auto
FontScale=Auto
PointerScale=Auto
VxlFXAA=no
FastForwardViewPercent=20
BackgroundRecording=yes
ActionLines=yes
Tooltips=yes

Font.Body=System
Font.Shortcut=System
Font.Funds=GAME.FNT,System
Font.Countdown=GAME.FNT,System

LocalChat=yes
BeaconLimit=3
ReplaceOldestBeacon=yes
BeaconImage=Image_LocalMarker
RadarBeaconImage=Image_RadarMarker

VictoryImage=Image_Victory
DefeatImage=Image_Defeat
VictoryLabel=胜利
DefeatLabel=战败
EndDelayTicks=90
```

### 分辨率、字体和阵营配色

- 在 `[UiLayouts]` 设置 `WorldHeight` 作为战场参照高度。默认值 720 让同宽高比下的 1080p 和 2160p 保持相同的战场范围。超宽屏向两侧延伸。滚轮缩放只改变战场相机。
- `WindowMode=Windowed` 允许用 `WindowSize=宽,高` 或 `Auto`。无边框模式 `Borderless` 跟随桌面。局内确认新显示模式后保存，未确认时倒计时结束自动恢复。
- `UiScale`、`FontScale`、`PointerScale` 可分别选择 `Auto` 或填写 50 到 200 的整数百分比。正文与快捷键默认用高清系统字体，资金和倒计时优先使用原版 `GAME.FNT`。各 `Font.*` 字段可分别写相对字体资源和后备列表，按书写顺序匹配。
- `Font.Group` 单独指定战场编组角标的字体。默认使用 `GAME.FNT`，缺字时回退到内置点阵。要改用高清数字，可在 `[UiLayouts]` 写 `Font.Group=System`。角标与血条一起随战场缩放，`FontScale` 不改变角标大小。高清字形按边框内部尺寸缩放居中，视口边缘裁切时保留原位。
- `BackgroundRecording=yes` 默认从开局保留内存录像，可按 F9 导出。玩家在显示设置中切换“后台录像（下局生效）”，保存到个人 `display.ini` 的 `[Display]`，对玩家和观战共用。选择 `no` 后下局不再记录，无法用 F9 补录。命令行显式指定 `--record 文件` 或 `--no-record` 只覆盖本次启动。
- `FastForwardViewPercent` 只对本地无限制档生效，取 1 至 100。标准包设为 20，客户端据上一次组装耗时调整下一次组装画面的间隔，目标是在此项工作上花费约 20% 的时间。间隔最多延后一个界面刷新周期。省略时取 100，逐步组装。合帧时短暂的中间姿态可能不可见，逐步事件、命令和录像保留。固定速度始终逐步组装。
- `VxlFXAA=yes` 只处理屏幕上可见的体素模型边缘。阴影、SHP、美术字、浮标和 HUD 保持原样。标准包与缺省设置均关闭，可在显示页开启。个人设置优先。
- `[UiLayout:布局名]` 的 `DialogPanel`、`DialogButton` 引用原图。按钮普通、按下、移入分别使用第 0、1、2 帧。`DialogAccent` 和 `DialogHighlight` 用 0 至 255 的 RGBA 四元组控制按钮与滑条、标题与选中提示。盟军用蓝色，苏军用红色，尤里用紫色。外交表的玩家色块沿用房间的玩家颜色。
- `[UiImage:图片名]` 的 `Accent` 只调整图像中有色的部分，第四项控制换色比例。可选的 `AccentFrom` 为 RGB 三元组，按色相筛选来源，须与 `Accent` 同用。透明轮廓和中性金属不会被染色。

同一几何布局换一套档案时使用 `[UiVariant:新前缀]`，`Source` 指向显式声明的布局。以该布局名开头的节点、图片和内部引用一同改用新前缀，共享战场、设置浮层、规则符号和按钮文字保持原样。`Archive` 仅替换原有档案列表，`Image.图片后缀`、`Palette.图片后缀` 只覆写对应图片。变体不得递归，重名和不存在的覆写目标在编译时拒绝。展开结果受同一容量限制。实战包在 `Faction.HUD_Yuri=9` 上使用这一写法，参见[三套布局的离屏验证](../../crates/engine-client/src/window/visuals/skirmish_tests/render/canvas_capture.rs)。

变体可以分别覆盖 `DialogAccent`、`DialogHighlight`。`AccentImages` 用逗号列出要随 `DialogAccent` 换色的图片后缀，可用 `AccentFrom` 统一限定源色相。`Accent.图片后缀` 和 `AccentFrom.图片后缀` 各自优先于批量设置。`FallbackColor.图片后缀` 只在缺图时生效。

[遭遇战主题](../../crates/engine-client/scenarios/skirmish-pack/ui/themes.ini)让尤里沿用苏军侧栏的金属框架，将选定图片的红色部分改为紫色，雷达仍使用尤里专属素材。`ProgressImageRef` 与页签图片一起跟随变体，缺少进度图时三方分别使用浅蓝、浅红和浅紫细条。参见[主题和页签测试](../../crates/engine-client/tests/presentations/skirmish_pack_canvas.rs)。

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
[UiWidget:HUD_AlliedWidgetRadar]
Type=Minimap
Mask=HUD_AlliedImageRadarOffline ; 离线遮罩名称
TransitionTicks=32       ; 逻辑帧，默认 0
OnlineFrame=32           ; 在线帧号
ContentInsets=16,1,12,1  ; 左、上、右、下，单位为逻辑像素
X=0
Y=48
W=168
H=110
```

### 资金、电力和页签闪烁

电力表可用 `OfflineCounter` 引用房间内各玩家自己的公开计数器。正值期间侧栏和画布显示有效供电为零，需求保持原值。停电结束后读取当前供电，显示层不改发电账本。

- 在显示计数器的 `CounterText` 上用 `CreditTicker=yes` 开启资金跳字。分段电力柱按墙钟逐格移动，`TransitionTicks` 仅用于小地图开合。交易仍按玩家实际余额结算。
- `PulseTicks` 指定闪烁时每隔多少帧改变一次显示。下例的原生分段电力表每 16 ms 追一格，闪动间隔 48 ms，共 10 步。未选中的生产页签也可以用它提示有可放置的建筑。两项都默认关闭。

**在 [ui/sidebar.ini](../../crates/engine-client/scenarios/skirmish-pack/ui/sidebar.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/ui/sidebar.ini -->
```ini
[UiWidget:HUD_AlliedWidgetPowerBar]
Type=CounterBar
PulseTicks=3        ; 分段柱以 16 ms 为间隔单位
FlashFrame=4
FlashSteps=10
Optional=yes
Supply=Power_Supply ; 供电计数器
Demand=Power_Demand ; 用电计数器
OfflineCounter=Match_GridOutage ; 停电期间按零供电显示
Orientation=Vertical
```

### 矿车读数、电力差和生产页签

[资金栏原稿](../../crates/engine-client/scenarios/skirmish-pack/ui/radar.ini)在同一块底板放置三个独立的 `CounterText`。默认包的两个附加读数通过了三阵营定向运行测试。

| 读数 | 在 `CounterText` 中设置 | 显示和判色 |
|---|---|---|
| 采集 | `Value=RouteActivity(CMIN,HARV,SMIN,YAREFN)`，`Format=矿{value}/{other}` | 已投入工作数 / 总数。`Ratio=AtMost,99%,50%` 在 99% 及以下变黄，50% 及以下变红。 |
| 电力 | `Value=Counter(Power_Demand)`，`Compare=Power_Supply`，`Format=电{other-value}` | 显示供电减用电。用电 / 供电按 `Ratio=Above,75%,100%` 判断，超过 75% 变黄，超过 100% 变红。 |

- `RouteActivity` 接受 1–16 个不同的公开标签。只计本方在场实体，按身份去重，待放蓝图排除。矿场和它的从属矿工合计为一处。空闲搜矿和空车召回不算工作。该值自带第二项，不能再写 `Compare`。
- `Ratio` 搭配 `WarningColor`、`CriticalColor`。分母为零时可单设 `ZeroColor`。停电可用 `OfflineCounter`、`OfflineText`、`OfflineColor` 覆盖。颜色为 RGBA 四个整数。`FitWidth=yes` 在窄区域缩放文字。
- 选择 `Preference=RouteActivity` 或 `Preference=PowerBalance` 后，CnCNet 入口会尊重用户关闭 `ShowHarvesterCounter` 或 `ShowPowerDelta` 的偏好。只影响本方展示。
- 为生产页签按钮填写 `ProgressImageRef` 指向包内 `UiImage`。离开该页签后仍显示正在工作的工位进度，未开工的排队项不参与。标准包 `uiext.ini` 开启了这一项。本机安装未提供 `tab00pp.shp` 至 `tab03pp.shp`，画布用页签内的细条和 `FallbackColor` 反馈进度。

[盟军布局](../../crates/engine-client/scenarios/skirmish-pack/ui/sidebar.ini)与[苏军布局](../../crates/engine-client/scenarios/skirmish-pack/ui/sidebar.ini)分别引用页签图片，尤里用布局变体。读数阈值和可选页签图取自 `uiext.ini` 的 `[Sidebar]` 及 Phobos `docs/User-Interface.md`。点击页签不改变生产进度。

### 控件

按钮的 `Action=RequestAbility(技能名)` 读取规则里的施法主体。玩家技能无需选中单位。普通实体技能从当前选区找第一个能执行的己方成员。配置了 [多选派发](05-abilities-production-and-economy.md#一次下令给多个执行者) 的技能，点击时保留本次选区。需要目标时，先在本地选点，确认后才发一条派发命令。取消选点不会产生预付、冷却或订单。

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

<a id="m7-局内设置和用户覆盖"></a>

### 局内设置和用户覆盖

[单机命令栏](../../crates/engine-client/scenarios/skirmish-pack/ui/command-bar.ini)依次放置编队 1–3、空格、警戒、部署、攻击移动、停止、空格、规划、空格、选择同类和欢呼。规划使用 `Action=Unavailable` 并附禁用说明。对战布局在末尾加 `MultiplayerOnly=yes` 的信标按钮。排布依据标准 `uimd.ini` 的 `[AdvancedCommandBar]` 和 `[MultiplayerAdvancedCommandBar]`，对应 `src/tab.cpp`。小尺寸布局按可见区域裁剪，不把空白位置当成可点击按钮。暂停界面用浮动 `Widget_SettingsOverlay` 和 `Anchor=Center` 居中。

**本地输入与信标。** [局内设置原稿](../../crates/engine-client/scenarios/skirmish-pack/ui/themes.ini)在 `[UiLayouts]` 开启 `LocalChat=yes`，设 `BeaconLimit=3` 和 `ReplaceOldestBeacon=yes`。用 `BeaconImage` 与 `RadarBeaconImage` 指向主图和雷达图。只在本地实时对局且本方仍在场时，按 `J` 进入标记模式，选中信标后按 Enter 注记、Delete 删除。没有选中标记时 Enter 输入本地消息，反斜杠键直接输入消息。Enter 确认，Esc 放弃。最多 127 个 UTF-16 码元，消息区保留最近 4 条，每条显示 10 秒。观察席和回放不接收这类输入，消息和信标不会发给其他玩家。零售素材验证覆盖 `pbeacon.shp` 20 帧和 `rdrbeacn.shp` 8 帧。

在 Esc 的“游戏控制”中进入按键编辑，或用默认快捷键 Ctrl+K。单击动作进入录入，或用上下键选动作。可以按组合键、单击鼠标或滚动滚轮。冲突时显示原绑定，先解除冲突再保存。浏览时 Delete 清除所选绑定，Backspace 将整个草稿恢复到包内默认值。Enter 保存到应用配置目录下的 `VERA-Atomic/hotkeys.ini`。Esc 先取消正在进行的录入，再退出编辑。包内配置和原版 INI 保持原样。

- **显示**　窗口模式可以选分辨率，无边框全屏跟随桌面。新模式需在倒计时内确认，超时回到上次显示设置。
- **局内选项**　打开 Esc 菜单时本地对局暂停，返回战场后继续。读取、保存、删除存档三个位置保留到 M12。F9 用于导出复现场景。
- **外交**　默认按 Tab 或单击外交按钮，滚动查看名单和实时关系。Tab 或 Esc 关闭。无公开昵称时按玩家槽号显示。暂不支持手动改盟和击杀统计。
- **胜负**　整局结果确定后替换在场弹窗，显示胜负图并自动结束。无需单击确认。

分段电力柱和页签动画见[资金、电力和页签闪烁](#资金电力和页签闪烁)。嵌套菜单见[实战布局](../../crates/engine-client/scenarios/skirmish-pack/ui-layout.ini)。

### 鼠标操作

- **经典鼠标**。左键选中、左拖框选。选中后左键点地移动、点敌军攻击、点可采资源采集、再点能部署的自身部署。选中工厂后左键点地设置集结点。Shift 点单位切换选中。战场右键先退出当前工具，无工具时取消选择，右拖只平移。雷达打开后，左键下令，无可下令选择时定位镜头，右键定位镜头。
- **连续操作**。框选后立即点地即可移动。轻微拖动起框后，若框内无可观察对象，未按 Shift 且松手处允许下令，会保留选区并执行一次。按住右键向目标方向拖动，保持偏移即可持续滚屏，回到按下点或松手即停。指针单独停在屏幕边缘时镜头不动。

### 同类选择和部署

[输入分组](../../crates/engine-client/scenarios/skirmish-pack/sidebar/commands.ini)写在侧栏的 `[Selection]`。以下为已编译和运行验证的节选，组名只用于界面分类。

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/sidebar/commands.ini -->
```ini
[Selection]
PreferredProducer=Factory_ChosenProducer,TXT_PRIMARY,主厂
GroupAs.Family_AlliedBase=AMCV,GACNST
GroupAs.Family_SovietBase=SMCV,NACNST
GroupAs.Family_YuriBase=PCV,YACNST
GroupAs.Family_SlaveMiner=SMIN,YAREFN
Stances.Form_Rifle=E1,E1_FormDeployed
Stances.Form_Guardian=GGI,GGI_FormDeployed
Stances.Form_Field=DESO,DESO_FormDeployed
Stances.Form_Gunship=SCHP,SCHP_FormDeployed
Modes.FV=Transport_SeatRifle,Transport_SeatRepair,Transport_SeatGuardian,Transport_SeatFlak,Transport_SeatSeal,Transport_SeatSniper,Transport_SeatShock,Transport_SeatBlast,Transport_SeatRay,Transport_SeatCharge,Transport_SeatJab,Transport_SeatVirus,Transport_SeatCow,Transport_SeatWave,Transport_SeatPsi,Transport_SeatChrono
LowBoxPriority=HORNET,ASW,SLAV,HARV,CMIN,SMIN
LowDeployPriority=AMCV,SMCV,PCV,SMIN
Select.TemporaryControl=Binding.Temporary,MSG:SelectCaptured,MSG:NothingSelected
```

- `TacticalAction=ClickSelf` 将再次左击已选对象绑定到无额外目标的技能。它优先于 `Deploy` 的自身点击，部署快捷键仍使用 `Deploy`。实战包选择主厂后，再点这座主厂不会取消指定。切换时请选另一座同类工厂，再左击自身。
- `PreferredProducer=条件,文字键,备用文字` 用同一公开条件决定主厂文字和生产者的优先级。只有通过当前产品准入的本方工厂才会被优先采用。按 `ChooseFactory.Group` 区分步兵、陆上载具、舰船、飞机和建筑。指定结果保存在本方和工厂的计数器中。选择其他单位、切页后仍然有效。停用时由可用工厂接替，复电后新订单恢复优先。易主和重建时清除指定。参见[实战包配置](../../crates/engine-client/scenarios/skirmish-pack/rules/production/factory-selection.ini)、[预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/factory-selection.ini)和[点击、集结点与回放测试](../../crates/engine-client/src/window/sidebar/tests/production_visibility/primary.rs)。
- `GroupAs.组名` 把多个模板视为一类。`Stances.组名` 按移动和部署顺序写两个模板，也自动视为同类。一个模板不能重复入组。两种形态同时选中并执行部署时，优先处理移动形态，避免同时展开与收起。
- `Modes.模板名` 按顺序检查公开条件，首次成立的一项用于细分同类。例如实战包以乘员状态区分多功能步兵车。按 `T` 先选屏内同类，多种选中对象均可作为起点。再次选取时可扩至全图。
- `LowBoxPriority` 只在本次拖框含普通单位时滤掉低优先级对象，单独框选矿车仍可选中。`LowDeployPriority` 在混合部署时略过基地车与移动矿场，单选仍可操作。
- CnCNet 的用户偏好 `PrioritySelectionFiltering` 和 `TypeSelectUseIFVMode` 可分别关闭框选优先级和条件细分。标准包行为对应 `extenginerules.ini` 的 `TypeSelectUseIFVMode`、`GroupAs` 和 `LowDeployPriority`。识别结果只参与本次输入，仿真仍逐个检查操作资格。

#### 按条件选中屏内对象

`Select.名称=筛选[,有结果消息键,无结果消息键]` 一次只查看屏内可见、由本方控制的对象。可用 `Binding.Temporary`、`Binding.Permanent` 或 `Condition.公开条件名`。两个消息键必须同时给出或一起省略。最多定义 16 个筛选，名称遵循工具名约束。命中时替换选区，空结果保留原选区。观察席、隐藏对象、待放蓝图及控制关系已失效的旧帧均不能产生新选择。

实战包依标准包 `SelectCapturedKeyEnabled=true` 开启临时受控对象选择，对应 Phobos `docs/User-Interface.md` 的 Select Captured Units。按键设置中可绑定 `Select.TemporaryControl`，底栏也能用 `CommandAction(Select.TemporaryControl)`。两处引用同一个筛选。专项测试使用真实心控与控制者移除验证选择结果。

### 热键

使用 `--hotkeys` 指定热键文件，在 `[Hotkeys]` 中填写下表对应的键名。需要改变鼠标图案时，请参阅[战术光标](06-battlefield-visuals.md#战术光标军衔载荷与集结点)。

| 功能 | 默认按键 | `[Hotkeys]` 覆盖键名 |
| :--- | :--- | :--- |
| 停止 / 就地警戒 / 散开 | `S` / `G` / `X` | `Stop` / `Guard` / `Scatter` |
| 部署 / 巡逻草稿 | `D` / `Z` | `Deploy` / `Route` |
| 实战包维修 / 变卖 / 切换单栋供电 | `K` / `L` / `B` | `Tool.Structure_Repair` / `Tool.Structure_Sell` / `Tool.Structure_TogglePower` |
| [空闲单位欢呼](06-battlefield-visuals.md#combat-feedback) | `C` | `Cheer` |
| 四大侧栏页签 | `Q` / `W` / `E` / `R` | `Structure` / `Defense` / `Infantry` / `Unit` |
| 选屏内/全图同类 / 回基地 / 跳事件 | `T` / `H` / `Space` | `SelectType` / `Home` / `Event` |
| 前后选择 | `M` / `N` | `NextUnit` / `PreviousUnit` |
| 战斗单位 / 军衔 / 血量筛选 | `P` / `Y` / `U` | `Combat` / `Rank` / `Health` |
| 跟随 / 攻击移动 | `V` / `A` | `Follow` / `AttackMove` |
| 放置信标 | `J` | `Beacon` |
| 选择屏内临时受控对象 | 实战包默认未绑定 | `Select.TemporaryControl` |
| 折叠支援栏 / 使用前十个可见位置 | 实战包默认未绑定 | `ToggleRail` / `Rail1` 至 `Rail10` |
| 查看玩家和关系 | `Tab` | `Diplomacy` |
| 调用 / 保存视角书签 | `F1` 至 `F4` / `Ctrl+F1` 至 `Ctrl+F4` | `View1` 至 `View4` / `SetView1` 至 `SetView4` |
| 降速 / 加速（最高为无限制） / 暂停或继续 | `F6` / `F7` / `Pause` | `Slower` / `Faster` / `TogglePause` |
| 音效静音 / EVA 静音 | 默认未绑定 | `ToggleFxMute` / `ToggleEvaMute` |
| 确认巡逻，否则注记信标或输入消息 | `Enter` / `NumpadEnter` | `Confirm` / `ConfirmSecondary` |
| 直接输入消息 / 注记所选信标 / 删除所选信标 | `Backslash` / `Backspace` / `Delete` | `Chat` / `BeaconNote` / `DeleteBeacon` |
| 帮助 / 检查器 / 路径叠层 | `Alt+F1` / `Alt+F3` / `Shift+F4` | 固定 |
| 拖线 / 方阵编队 / 锁定队形 | **`F` 拖左键（+`Shift` 方阵）** / **`O`** | `FormationLine` / `FormationLock` |
| 强攻 / 强移 / 攻移 / 指定警戒区 | `Ctrl` / `Alt` / `Ctrl+Shift` / `Ctrl+Alt` + 下令键 | `ForceAttack` / `ForceMove` / `AttackMoveTarget` / `GuardTarget` |
| 编组 1–0 | `Ctrl+数字` 保存、`数字` 选中、`Shift+数字` 追加、`Alt+数字` 或双按居中 | `AssignGroup1` / `Group1` / `AddGroup1` / `CenterGroup1`，第十组以 `0` 结尾 |
| 选择和下令 / 取消 / 持续滚屏 | 左键 / 右键单击 / 右键拖动 | `SelectOrder` / `Cancel` / `Scroll` |
| 放大 / 缩小 / 平移 | 滚轮上 / 下 / 四方向键 | `ZoomIn` / `ZoomOut` / `PanLeft`、`PanRight`、`PanUp`、`PanDown` |
| 打开键位编辑 | Ctrl+K | `EditKeys` |

书签独立保存当前画面战术区域的中心，调用时保持当前倍率。可只改写入键，或将 `View1=Unbound` 与 `Stop=F1` 放在同一节，把 F1 交给停止命令。加减速和暂停只影响本地时钟。菜单打开时阻止战场指令，仍可用已绑定的键盘快捷键调速、切换静音或打开改键页。

Esc、诊断与系统快捷键保留。Alt+F1 打开帮助，Alt+F3 打开检查器，Shift+F4 切换路径叠层，F5 重载，F9 导出现场包。Alt+Tab、Alt+F4、Alt+Space 和 Ctrl+Alt+Delete 不能绑定。进入聊天或按键编辑后，确认、取消、删除文字和浏览列表由当前界面处理，战场上的改绑不会改变退出方式。

`Space` 从最近事件向前轮巡，空闲 1,600 ms 后重置。`P` 优先选择屏内战斗单位，再按扩展到全图。`Y`、`U` 在初次选区内轮换已有类别，无选区时取屏内对象。`Shift` 可追加，已死亡或换代的单位不再入选。

支持字母、`Space`、`Tab`、`Digit0` 至 `Digit9`、`Num0` 至 `Num9`、`MouseLeft`、`MouseRight`、`MouseMiddle`、`MouseBack`、`MouseForward`、`WheelUp`、`WheelDown` 等。可配合 `Ctrl`、`Alt`、`Shift`，用 `+` 连接。`Unbound` 清空绑定。拖动滚屏可与单击取消共用按键。选择拖框、滚屏、同类选择和拖线编队需有按下与松开事件，不能绑定滚轮。弹窗、聊天和侧栏各自处理输入。热键文件上限 65,536 字节。

`[Camera]` 下的 `SmoothZoom` 默认打开，关闭后立即缩放。`ZoomSpeed`、`ScrollSpeed` 分别为缩放和滚屏速度，均为 10 至 400 的整数百分比，默认 100。包内原稿见[遭遇战热键](../../crates/engine-client/scenarios/skirmish-pack/hotkeys.ini)。键位编辑时上下键换动作，PageUp、PageDown 翻页，Delete 清空，Backspace 恢复包内默认，Enter 保存到个人目录，Esc 放弃。读取个人文件时按动作名匹配，未声明的工具不会加入当前包。

## 测试地面和友军伤害

选中带攻击能力的单位，按住 `Ctrl` 左键单击空地或可见友军。指针优先拾取可见实体，其次拾取指向的可见表面。指向同组选中的一个单位时仅由其他射手开火。松开修饰键后保留已下达的指令，按 `S` 停止。`Ctrl+Shift` 为攻移，`Ctrl+Alt` 为警戒。工程师不按修饰键，直接点击受损己方建筑或可占领目标。

[← 音效与 EVA](07-audio-and-eva.md) · [说明书目录](README.md) · [预设与实例 →](09-presets-and-examples.md)
