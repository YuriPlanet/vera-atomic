# 单位外观与战场效果

[说明书](README.md) · [按键名查找](README.md#索引) · [项目文档](../README.md)

在 `visuals.ini` 中设置单位和地形的外观。在沙盒中按 `F5` 即可查看修改。声音、侧栏和键位分别见[音效与 EVA](audio.md)和[界面与操控](interface.md)。

## 视觉预设

- `[Visual:单位名称]` 指定主体。`[Layer:单位名称:部件名]` 定义炮塔、地基、天线等附加图像。`[Sequence:名称]` 指定各动作使用的帧。
- 使用 YR-Core 时，在视觉入口中包含 `yr-core/visuals.ini`。若使用 `--visuals` 指定其他入口，路径仍相对于该入口。入口及所含文件合计不能超过 1 MiB。

**在 [visuals.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/visuals.ini -->
```ini
[#include]
Visuals=yr-core/visuals.ini  ; 相对于当前文件的视觉库路径
```

- `[VisualPreset:名称]` 的 `Host` 可为 `Visual`、`Layer` 或 `Sequence`。在对应的节中写 `@Preset=预设名`。同一节只允许使用一次，本节填写的值优先。预设之间不能嵌套。
- 视觉预设不使用参数括号。导出 `.vrules` 时，请另外分发 [视觉库](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini) 及其入口文件。
- SHP 与 VPL 共用 160 MiB 解码预算。单个文件、帧数和图像尺寸仍有各自的限制。

| 需要的外观 | 预设 | 需要自行指定的内容 |
| --- | --- | --- |
| 步兵 | `YRInfantry` | SHP、锚点。默认使用 `YRStandard` 动作 |
| 载具 | `YRVehicle` | VXL、HVA 和独立部件 |
| 战机 | `YRAircraft` | VXL、HVA 和专属绑定。预设只负责显示 |
| 建筑 | `YRBuilding` | 主体图像和锚点 |
| 建筑动画 | `YRBuildingLayer` | 活动图像、帧数、播放条件和阴影 |
| 展开和收起 | `YRDeploy`、`YRUndeploy` | 对应形态、图像和锚点 |

## 单位外观

### 步兵动作

- 对标准步兵，`YRWalk` 中的行走动作从第 8 帧开始，每个方向占 6 帧，每帧显示 3 个逻辑帧。一个方向的完整步行周期为 18 个逻辑帧。
- 要单独更改某个动作，用 `Sequence` 指向新的动作表，在该表中覆盖相应的键。下例中的工程师与标准步兵共用行走帧，另外设置卧倒、起身和卧姿开火的起帧。

**在 [visuals.ini](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini -->
```ini
[Sequence:YREngineer]
@Preset=YRWalk              ; 序列预设
Action.Down.Start=212       ; 卧倒，零基起帧
Action.Up.Start=228         ; 起身，零基起帧
Action.FireProne.Start=164  ; 卧姿开火，零基起帧
```

**在 [visuals.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/visuals.ini -->
```ini
[Visual:ENGINEER]
@Preset=YRInfantry
Image=engineer.shp            ; SHP 文件
Anchor=38,40                  ; 锚点，X,Y 像素
Sequence=YREngineer           ; 动作表名称
DeathWarhead.HE=InfDeathDie2  ; 对应弹头使用的死亡序列
```

- `[Sequence:名称]` 支持 `Action.<动作>.Start`、`Frames`、`Stride` 和 `Ticks`，用于步兵的 42 种命名动作。`FacingCount` 可选 `8` 或 `32`，`FacingMap` 可显式给出 32 个方向对应的帧组。`Stride` 可小于 `Frames`，相邻方向可以重叠。`Stride=0` 使所有方向共用帧组。
- 地面步兵按当前占用表面的水域类型选择游泳、涉水待机、涉水攻击和涉水死亡的动作。新动作缺省时保留适用的手写动作回退。`ActionTag.<动作>` 在主视觉上绑定现有实体标签，用于作者定义的其他动作切换。 [支持的动作名](../../crates/engine-client/src/visuals/config/infantry.rs)

- `IdleInterval` 需要 `Idle1`，可另加 `Idle2`。`ProneTicks` 需要 `Prone`、`Down`、`Crawl`、`Up` 和 `FireProne`。
- `YRDeployed` 指定部署完成后的动作。展开和收起的过渡动画使用 `When.Replaces` 匹配变形前的模板。替换层可只声明 Action.Deploy 或 Action.Undeploy，按变形时钟播放一次。部署态用 Action.Deployed 待机、Action.DeployedFire 射击。静止射手按开火事件的实际目标方向显示，保持到移动、重新开火或离开视野。

**在 [visuals.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/visuals.ini -->
```ini
[Layer:GI_Deployed:Transition]
@Preset=YRDeploy
Image=gi.shp
Anchor=39,33
When.Replaces=GI           ; 变形前的单位名称

[Layer:GI:Transition]
@Preset=YRUndeploy
Image=gi.shp
Anchor=39,33
When.Replaces=GI_Deployed  ; 变形前的单位名称
```

- [预设与方向测试](../../crates/engine-client/src/visuals/tests/discovery.rs) 覆盖四类原稿编译、序列变体和八向逐拍取帧。战机使用独立测试宿主，未配置对战生产。

### 载具和炮塔

- `TurretOffset3D` 在车身的模型坐标中移动炮塔图层。炮管另有图层时，请同时检查它的偏移。
- `FirePivot` 指定转轴沿车身前向的偏移。`FireFLH.<技能名>` 指定相对于瞄准方向的前、左、高偏移。这两项使用 lepton，1 格为 256 lepton。
- 下例中 HTK 的炮塔向车尾偏移 13 个模型单位。调整美术时，请分别核对转轴和图层所用的单位。

**在 [visuals.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/visuals.ini -->
```ini
[Visual:HTK]
@Preset=YRVehicle
Image=htk.vxl  ; 主体模型
HVA=htk.hva    ; 变换数据
FirePivot=-80  ; 沿车身前向，单位为 lepton
FireFLH.HTKPrimary=65,0,220
FireFLH.HTKSecondary=65,0,220
```

**在 [visuals.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/visuals.ini -->
```ini
[Layer:HTK:Turret]
Kind=VXL
Image=htktur.vxl
HVA=htktur.hva
VPL=voxels.vpl
Palette=unit{ext}.pal
Facing=Turret           ; 跟随炮塔方向
Idle.Facings=32
Remap=House
Pickable=yes
VoxelSlerp=yes
TurretOffset3D=-13,0,0  ; 模型坐标中的 X,Y,Z
```

### 素材发现

- 在 `[VisualAssets]` 用 `SelectedProfile=名称 | Auto` 选择 `[AssetProfile:名称]`（或由客户端按地图战区自动选择），可选 `FallbackProfile` 指定回退档案；`[AssetProfile:名称]` 按需声明 `Extension`、`Second` 和 `FallbackSecond`。SHP 视觉可用 `ImageDiscovery=Extension`、`Letters` 或 `Both` 依次尝试特化名、已配置的备用第二字符及原始 `Image`，第一个存在的素材负责加载和报错。省略 `ImageDiscovery` 时直接使用 `Image`。
- VXL 主体声明 `Image`，可用 `VoxelParts=yes` 发现同主干名的 `TUR` 炮塔及 `BARL` 炮管。用 `Alternate.Tag` 绑定现有实体标签，选择 `WO` 替代体素。启用任一发现选项时，可省略与主体同名的 `HVA`。各部件使用成对的 VXL/HVA，自动炮塔和炮管使用独立的单帧布局。

### 建筑主体、地基与状态槽

- 若要在受损时切换动画，请使用 `When.HealthAbove` 和 `When.HealthAtMost`。下例中苏军雷达在生命值高于 50% 时使用第 0–44 帧，降至 50% 或以下时使用第 46–90 帧。供电不足时动画暂停。
- `Shadow=yes` 必须在需要阴影的图层上启用。主体和活动层分别读取各自的影帧。

**在 [visuals.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/visuals.ini -->
```ini
[Layer:NARADR:Activity]
@Preset=YRBuildingLayer
Image=ngradr_a.shp
DepthOffset=1
Idle.Frames=45                  ; 帧数
Idle.Ticks=4                    ; 缺省帧间隔
Idle.TicksByRate=3,4,4,4,5,7    ; 从 10 到 60 TPS 各档的帧间隔
Pickable=yes
Pause.OwnerCounter=PowerSupply  ; 供电计数器
Pause.OwnerBelow=PowerDemand    ; 低于此计数器时暂停
Shadow=yes                      ; 读取阴影帧
When.HealthAbove=50             ; 生命值百分比，不含端点

[Layer:NARADR:ActivityDamaged]
@Preset=YRBuildingLayer
Image=ngradr_a.shp
DepthOffset=1
Idle.Start=46                   ; 零基起帧
Idle.Frames=45                  ; 帧数
Idle.Ticks=4                    ; 缺省帧间隔
Idle.TicksByRate=3,4,4,4,5,7    ; 从 10 到 60 TPS 各档的帧间隔
Pickable=yes
Pause.OwnerCounter=PowerSupply  ; 供电计数器
Pause.OwnerBelow=PowerDemand    ; 低于此计数器时暂停
Shadow=yes                      ; 读取阴影帧
When.HealthAtMost=50            ; 生命值百分比，含端点
```

- 主视觉的 `FactoryExit=768,256,39` 指定显示起点相对工厂锚点偏移 (3,1) 格，用 39 逻辑帧衔接到单位当前位置。前两项以 1/256 格计，范围 −8192 到 8192，第三项范围 1 到 255。YR-Core 的 `Factory.DoorX/Y` 和 `Factory.RallyX/Y` 分别决定实际首选出生格与集结格。
- 仅配置了 `FactoryExit` 的主视觉可加 `FactoryDoorTicks=39`（1 到 65535）。己方正在生产的队列进入最后 39 帧时显示开门层，出厂过渡结束后再保留 39 帧。没有可见队列时从出生事件开始。缺省仅在出厂过渡期间显示。暂停、缺钱时无有效期限，不提前开门。
- `FactoryExitDepthBias` 为出门单位初始深度修正（−128 到 128 像素，缺省 0），随过渡剩余帧数线性归零。只影响本次出门的实体及拾取，阴影仍在地面。上述设置均不改变生产耗时、占格、集结或移动。
- `When.Unloading=yes` 在可见的出厂过渡期间显示附属层，取 `no` 时反选。需要主视觉声明 `FactoryExit`。配合 `Role=ReplaceBody` 使用可切换开门主体。
- 图层可用 `Idle.TicksByRate=3,4,4,4,5,7` 指定 10、12、15、20、30、60 TPS 时每张图持续的逻辑帧数。每项取 1 到 65535。省略时按 `Idle.Ticks` 播放。仅用于独立的待机动画。
- `When.Producing=yes` 只在本建筑的工位生产时显示。`When.Delivery=Approaching` 匹配可见的回程矿车，`Docked` 匹配已经完成倒车的矿车。
- 在矿车的主视觉节写 `DockMotion=-256,0,10`，车身在 10 逻辑帧内沿地图 X 轴负向倒退一格，车头朝外。前两项按每格 256 单位计算。离站后逐步撤销偏移。此设置不改变占格和到账帧。
- 矿车图层用 `When.Servicing=yes` 配合 `Role=ReplaceBody` 显示卸矿车型。只在普通行驶时保留的图层可写 `When.Servicing=no`。给 `RouteCycle.UnloadTicks` 留出倒车和卸货两段时间，避免动画中断。

- `DepthMode=Building` 的 SHP 主体默认限制在前半区，单帧素材使用唯一一帧。为只有正文帧的自制 SHP 可显式设置 `BodyHalf=no`。地基沿 X 方向宽度超过七格时跳过 `BUILDNGZ.SHA` 遮罩。`FrameSync=Body` 从主体读取帧，适用于单朝向或即时转向的主体。素材缺少对应彩色帧时省略该层和阴影。
- `[Layer:模板:部件]` 可为同一 `Slot` 声明候选，用 `Priority` 选择可见候选。每模板最多 64 层，计入自动生成部件。用 `When.HealthAtMost` 和 `When.HealthAbove` 在黄血阈值两侧切换屋顶门与地面门的图像或帧。状态条件可组合 `When.Tag`、`When.NotTag`、健康百分比和所属阵营的计数器比较。
- `Role=ReplaceBody` 用入选层替换主体，可配 `Playback=Once` 做建造和部署，或用 `Playback=Reverse` 表达变卖。`Pause.Tag` 或 `Pause.OwnerCounter` 与 `Pause.OwnerBelow` / `Pause.OwnerAtLeast` 可保持当前动画帧，条件结束后继续播放。门、地基、火焰与驻军表现各用作者声明的素材和状态。
- `Playback=OnceThenHide` 选择 `When.Replaces=<模板名>` 或 `When.Event=BlueprintPlaced` 作为起播条件。前者需收到观察者有权获知的已提交变形事件，并按旧模板和新句柄匹配，可用于带格偏移的展开。后者用成功落地的实体句柄匹配。播放期间暂隐常驻附件，播完回到常态主体。切换观察方或建筑重新进入视野时显示常态主体。 [遭遇战包施工配置原稿](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini)
- **沙盒手测**。在 `yr-sandbox` 选中建造车并按 `D` 部署，再在沙盒侧栏点击 `Toggle Low Power`。建造场上方应显示小标记，再点一次应消失。示例读取所属阵营的供需计数器。屋顶门、地面门、地基帧同步和替换动画另用合成素材验收。 [沙盒视觉原稿](../../crates/engine-client/scenarios/yr-sandbox/visuals.ini)

### 可用的视觉设置

| 节 / 字段 | 说明 |
| :--- | :--- |
| `[House:0..31]` | `Colors`：16 个十六进制 RGB 色阶，用于单位重映射与小地图阵营代表色（省略使用内置 32 色表） |
| `[Visual:模板]` | 用 `Kind=SHP` 或 `VXL` 选择素材类型。`Image` 指定图像，`Palette` 指定色板。文件名可以含 `{ext}` 或 `{theater}`，例如 `unit{ext}.pal`。VXL 需要对应的 `HVA`，可选 `VPL` 光照表。 |
| `[OptionalVisual:模板]` | 规则中缺少该模板时跳过此节。`Optional=yes` 则允许缺少相应素材。 |
| `Anchor`、`Remap`、`Alpha` | `Anchor=x,y` 指定图像锚点。`Remap` 可选 `House` 或 `None`。`Alpha` 接受 0 至 1 或 0% 至 100%。 |
| `DepthMode`、`Shadow` | `Vertical`、`Flat`、`Ground` 或 `Building`。建筑可用 `BUILDNGZ.SHA` 和 `ZShapePointMove`。`Shadow=yes` 读取 SHP 后半段阴影。 |
| `Pickable`、`PickThrough` | 主体默认 `Pickable=yes`、`PickThrough=no`。 |
| `PendingBlueprint` | 默认 `Show`。`Hide` 隐藏待放实体，放置时在光标处显示 50% 透明、不可选中的预览。黑幕不会盖黑预览，非法位置显示红色。 |
| `[Layer:模板:部件]` | `Facing` 取 `Body` 或 `Turret`，`Order` 取 `Behind` 或 `Above`。可单独指定 `Pickable` 和 `Blueprint=Show` 或 `Hide`，后者默认隐藏。 |
| `DepthOffset` | 相对于主体 `DepthBias` 的偏移，范围为 −256 至 256。同一层不能同时设置 `DepthBias`。 |
| `Recoil.Distance`、`Recoil.Ticks` | 范围均为 1 至 256，默认分别为 24 和 3。 |
| `Connectivity.*` | 仅限单格接地主 SHP 视觉的围墙自动拼段：`Connectivity.Group`（组名，必填后两键才可用）、`Connectivity.DamageStages`（默认 `1`）、`Connectivity.Start`（默认 `0`）。 |
| `[Sequence:名]` | 步兵/SHP 帧布局 `Idle.*`、`Move.*`、`Fire.*`、`InfDeath.*`。配置 `Start`、`Facings`、`Stride`、`Frames`、`Ticks`。主视觉可用 `DeathWarhead.弹头名=序列名` 按致死弹头切换死亡动画。 |
| 亚帧、抖动与隐形 | `BodyTurnPerTick`（VXL 默认 `4096`，设 `0` 即时转向）、`ImpactShake=0..=4`（默认 `0`，重型命中微震像素）、`CloakFade`（引用渐隐/显形标签与帧数） |
| 地面 VXL 微动效 | `HullRockScale`、`HullRockDamping` 为 `0..=1`。`TurretReturnDelayFrames` 为逻辑帧数（`u16`），`TurretReturnRate` 为每帧朝向量（`0..=32768`，一圈为 65536）。四项缺省为 `0`，摇晃强度与炮塔归位速度分别决定是否开启。 |
| 开火与粒子提示 | `FireFLH.<Ability>=F,L,H`、`FireBeam.<Ability>=yes`（3 帧光束）、`Particle.Trigger/Count/Ticks/Speed/Color`（`Trigger` 支持 `WeaponFired`、`ProjectileLaunched`、`ProjectileArrived`、`DamageApplied`、`EntityDestroyed`、`UnitProduced`、`BlueprintPlaced`——注意 `audio.ini` 的 `[Cue:*]` 对应写法为 `ProjectileLaunch` / `ProjectileArrival`；数量 1..16、寿命 1..600、速度 1..256） |
| `[Meter:UiSlot名]` | 将 `[UiSlot:名]` 的世界空间血条/计量条颜色覆盖为 `Color=Blue \| Red \| Green \| Yellow \| White` |
| `[ResourceVisual:资源]` | 瓦片矿石视觉：`Image` 或 `Images`、可选 `SlopeImages`、`Palette`、`Anchor`、`Start`、`Frames`、`DepthMode=Flat \| Ground \| Vertical`、`DepthBias`（默认 `12`）、`Shadow=yes \| no` |
| `[VisualEffects:名]` | 状态染色 `Tint.Tag`/`Tint.Color`/`Tint.Strength`；渐淡战斗光 `Light.Trigger`/`Radius`（leptons，256=1 格）/`Ticks`/`Color`/`Intensity`（百分比，0–200，默认 25），与地形和实体共享光照网格；物理抛物碎片 `Debris.Trigger`/`Visual`（须为 `Remap=None` 的 VXL）/`Count`/`Ticks`/`Speed` |

> [!NOTE]
> 一个模板最多使用 64 个附加层。`Alpha`、`FireFLH`、`FireBeam`、`PendingBlueprint`、`InfDeath`、`Particle` 和 `Smudge` 不能写在图层中。

### 闪光与轨迹

- 在 `[Visual:名称]` 里指定 `Flash.Trigger`、`Flash.Color`、`Flash.Ticks` 和 `Flash.Strength`，可在事件所在位置显示渐弱的闪光。颜色使用十六进制 RGB，时长为 1 至 120 帧，强度为 1 至 100%。
- `Flash.PulseColor` 可额外产生一次亮光。例如设为 `FFFFFF` 时，首帧会闪白。设 `Flash.PulseAt=2` 可改在第三帧闪亮。
  - `Flash.PulseAt` 默认 0，`Flash.PulseTicks` 默认 1。两者之和不能超过 `Flash.Ticks`。
  - `Flash.PulseStrength` 为亮光强度，默认 100%。
- 用 `Trail.Color`、`Trail.Ticks`（1 至 120 帧）、`Trail.Width`（1 至 16）、`Trail.Spacing`（1 至 1024 lepton）设置渐淡的运动轨迹。
- 两种效果默认关闭，且只在观察者的视野内显示。

## 动画与特效

### 独立 SHP 动画与持续发射器

- `[Animation:名称]` 声明 `Image`、`Palette`、帧布局和 `TicksPerFrame`。`Opacity` 表示源图不透明度，取 `25`、`50`、`75` 或 `100`。`OpacityFade=Steps` 在帧进度超过 20%、40%、60% 时，将基准不透明度依次乘以 0.75、0.50、0.25。`Mode=Flat` 将图像平贴地面，`Mode=Tiled` 用 `Tiles` 决定竖向重复段数。`ZAdjust` 调整深度，`YSortAdjust` 调整绘制顺序。
- `[AnimationBinding:名称]` 用 `Trigger`、`Subject` 和 `AnimList` 把片段绑定至已提交的表现提示。`WeaponFired` 使用 Ability 名，可设置 `Follow=yes` 跟随开火者；`ProjectileArrived` 使用弹体模板，`DamageApplied`、`EntityDestroyed`、`Attached` 使用实体模板。`Attached` 始终跟随所属实体。仅 `EntityDestroyed` 提供可选 `Warhead` 过滤。摧毁时可用 `Footprint=yes` 与 `DelayStep` 按建筑占格延时播放。
- 客户端会合并同帧中完整句柄、位置与顺序均匹配的内置命中闪光。偏离目标锚点的碰撞、没有目标的溅射和关联含糊的多次命中会各自保留表现提示。自定义 SHP 和粒子、音效、光照沿用独立绑定。把沙盒初始重型坦克移到敌军的开火距离内，可以看到原生 `ProjectileArrived` 绑定的 SHP 爆炸。 [沙盒视觉原稿](../../crates/engine-client/scenarios/yr-sandbox/visuals.ini)
- `[Emitter:模板:名称]` 配置持续的 `Mode=Point` 或 `Mode=Aim` 发射。用 `Tag` 或 `HealthBelow` 控制开启，用 `Period`、`Count`、`Lifetime` 定义出生节奏和寿命。`Period` 和 `Lifetime` 的单位是逻辑帧，`Offset` 的单位是 leptons，`Velocity` 的单位是每帧 leptons。`OffsetFacing` 决定起点的参考方向，瞄准模式可用 `Speed` 和 `Along` 控制沿目标线的速度及千分比发射区间。目标离场后停止对应持续发射，已出现的粒子按各自寿命消失。
- **沙盒手测**。点击 `Sample Yellow HP`，观察示例坦克受伤后持续冒烟。将光束演示单位移动到装甲靶车附近，按住 `Ctrl` 指定强攻靶车，观察沿瞄准线持续出现的浅蓝粒子。 [沙盒视觉原稿](../../crates/engine-client/scenarios/yr-sandbox/visuals.ini)

### 体素姿态和发射者色盘

- 主体 VXL 使用 `VoxelVelocity=yes` 按相邻观测位置的速度向量求水平角和俯仰。`VoxelSlerp=yes` 在启用亚帧插值时插值四元数姿态。`TurretOffset3D`、`BarrelPivot` 和 `ScalePivot` 使用模型坐标，`BarrelPitch` 的单位为一周的 1/65536，`VoxelScale` 按百分比填写。用 `./scripts/play.ps1 -SubframeInterpolation` 启动沙盒，再给启用了 Slerp 的 HTNK 下达移动命令观察转向。 [沙盒视觉原稿](../../crates/engine-client/scenarios/yr-sandbox/visuals.ini)
- `FirersPalette=yes` 为 VXL 弹体读取已观察到的发射者色盘及阵营颜色。发射者资料缺失时使用弹体自己的配置。

### 状态染色、亮度与闪烁

- `[StateTint:模板:名称]` 可匹配 `When.Tag`、`When.Status` 和所属阵营的计数器比较。`When.OwnerCounter` 可搭配 `When.OwnerBelow` 检查小于，或搭配 `When.OwnerAtLeast` 检查大于等于。配置多项条件时需要同时满足。每模板最多 16 组状态。
- `Color` 接受六位十六进制 RGB，`Brightness` 接受 `0..2`。同时生效的样式分别累乘 RGB 和亮度，再把亮度作用到地图和对象光照上。两项默认值分别为白色和 `1`。
- 可成对设置 `Pulse.Period` 与 `Pulse.On`，用逻辑帧定义周期及每周期启用帧数。周期最多 600 帧，启用帧数至少为 1 并小于周期。按当前逻辑帧对周期取余决定开关，多个脉冲可以与持续状态同时生效。
- **沙盒手测**。用 `Sample Shield` 为示例坦克显示持续蓝色高亮，用 `Sample Speed` 叠加短周期暖色脉冲。`Toggle Low Power` 会启停同一坦克的低电降亮与红色脉冲。 [沙盒视觉原稿](../../crates/engine-client/scenarios/yr-sandbox/visuals.ini)

### 体素光照与残骸

- VXL 视觉可设 `VoxelLighting=Flat`、`Diffuse` 或 `BlinnPhong`。`Flat` 是默认的平面朝向光照。`Diffuse` 按当前姿态计算漫反射并取 17 级光照页。`BlinnPhong` 还计算高光。后二者要求设置 `VPL`，结果按素材的实际光照页数夹限。
- `Debris.Tumble=yes` 让碎片飞行时滚转，`Debris.Scale` 以 `1..400` 的百分比缩放碎片，默认 `100`。`Debris.SettleTicks` 指定落地后继续绘制的逻辑帧数，大于零时可用 `Debris.SettleVisual` 指定落地时的 VXL。炸毁沙盒装甲靶车可观察缩小的体素碎片落地后停留。 [沙盒视觉原稿](../../crates/engine-client/scenarios/yr-sandbox/visuals.ini)

### 程序光束与地表染色

`[BeamVisual:名称]` 声明 `Kind=Electric|Laser|Radiation`。在主视觉 `[Visual:模板]` 用 `FireEffect.<Ability>=名称` 绑定已装配技能。光束沿 `FireFLH` 与开火事件目标投影，同一技能只接受一种光束绑定。`Ticks` 为 1–600 个逻辑帧，`Width` 为 1–16 个原始投影像素，`Segments` 为 1–32 段，`Amplitude` 为 0–512 个投影像素。

- `Electric` 用 `Strands` 设置 1–8 股，缺省 3 股。`Color` 和 `CoreColor` 分别控制外股和光芯。
- `Laser` 用 `InnerColor` 和 `OuterColor` 设置双芯与外晕。可用 `OuterSpread` 设置外晕每通道的亮色波动范围。分段折点按表现事件确定，光束随寿命收窄和淡出。
- `Radiation` 用 `Color` 和 `CoreColor` 设置波束颜色。可选 `GroundRadius`（1–8 格）、`GroundTicks`（1–3600 帧）、`GroundColor` 与 `GroundOpacity`（1–100%）在目标附近逐格染色，颜色按距离和寿命衰减，受坡面和观察者迷雾遮罩约束。省略半径时只有波束。 [遭遇战包配置原稿](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini)
- `Selection=Facing` 按屏幕正北起顺时针选用八张方向动画。

## 地图外观

### 地表动画与痕迹

- 零售场景 `[Retail]` 的 `DensityLevels=12` 将有数据的资源格按密度字节加一并限幅。缺失时使用包内初始量。资源视觉的 `Images` 用逗号列出平地图片，`SlopeImages` 按坡型 1–4 顺序等分为四组，其他坡型沿用平地组。组内按坐标乘积取模选图，图内按余量选择帧。
- 在 `[AssetProfile:名称]` 用 `ResourcePalette` 指定本战区的资源色板，在 `[ResourceVisual:资源]` 写 `Palette={resourcePalette}` 引用它。`DepthMode=Ground` 将资源贴地绘制，不向深度缓冲写入，移动单位从上方经过时仍可见。
- `[TerrainAnimation]` 的 `WaterCycleStart` 和 `WaterCycleEnd` 是包含端点的 `0..=255` 色板索引，`WaterCycleTicks` 是正整数，每一步以标称 15 Hz 的客户端时钟计数。省略该节时水面静止。只有带 Water TMP 索引的瓦片参与轮转，保持同一地形绘制批次。
- `[SmudgeVisual:名称]` 的 `Images` 按从浅到深列出 1 至 16 个 SHP 文件，每个文件使用第 0 帧。用 `Palette` 指定色板，`Anchor=x,y` 指定画布锚点，文件名可用 `{ext}` / `{theater}`。在 `[Visual:模板]` 用 `Smudge.Art=名称` 共享图库，用 `Smudge.Trigger` 与 `Smudge.Ticks` 指定事件与寿命，`Smudge.Width`、`Smudge.Height` 各取 `1..=8` 格；无可用图库时的纯色回退痕迹还可用 `Smudge.Radius`（`1..=125` leptons，默认 `36`）与 `Smudge.Color`（RGB 十六进制，默认 `282018`）。相同图库的同格后续事件推进阶段，最后一阶段封顶。未绑定或缺少所需素材时沿用纯色痕迹。
- 遭遇战包实际编译原稿开启 `240..=246` 色位循环，并绑定 AP、HE、FlakTWH 弹体到达及建筑、载具销毁的 SHP 痕迹。局部贴地深度和迷雾仍按地图格处理。 [遭遇战包配置原稿](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini)

### 地图覆盖物

`[MapOverlayVisual:名称]` 将已有地图覆盖物的名称绑定到表现资产：`Image`、`Palette`、`Anchor`、`Start`、`Frames`、`DepthMode`、`DepthBias` 沿用资源素材定义。静态覆盖物以地图数据字节选择零基帧，超出声明范围的帧不绘制。已由资源账本或实体负责的记录不重复绘制。无绑定或可选素材缺失时不绘制该覆盖物。表现不会修改占格或实体状态。[遭遇战包配置原稿](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini)

### 地图光照与对象阴影

- Atomic `visuals.ini` 的 `[Lighting]` 用 `Ambient`、`Ground`、`Level` 决定各格亮度，用 `Red`、`Green`、`Blue` 调整颜色。两路值在材质着色时合成。数值范围为 `-2..=2`，`Ambient` 和三个颜色通道默认 `1`，`Ground` 和 `Level` 默认 `0`。该节存在时完整覆盖地图光照；省略时使用既有零售地图导入的 `[Lighting]` 表现参数，地图也缺少该节时保持中性白光。地图参数夹限在 `-2..=2`；地图节存在但键缺失时，`Ambient` 与 RGB 默认 `1`，`Ground` 默认 `.05`，`Level` 默认 `.008`。局部光源和对象附加亮度仍可单独配置。这些参数不进入仿真或录像哈希。
- `visuals.ini` 中的 `[Illumination:模板]` 可用 `ExtraLight` 调整对象自身亮度，范围为 `-2000..2000`，单位为千分之一。`AirborneSteps=yes` 让空中对象按每两级离地高度叠加一次 `Level`。`LightVisibility` 指定 `0..8192` leptons 的光源半径。`LightIntensity`、`LightRedTint`、`LightGreenTint`、`LightBlueTint` 的范围均为 `-2..2`，贡献随距离衰减。沙盒原稿包含可操作的灯光配置。 [yr-sandbox 的 `visuals.ini`](../../crates/engine-client/scenarios/yr-sandbox/visuals.ini)
- `Shadow=yes` 读取 SHP 的后半帧，或从 VXL 的 HVA 第 0 帧投影。`ShadowIndex` 选择体素分节，`ShadowOffset=x,y` 以像素平移 VXL 阴影，各轴支持 `-256..=256`，默认 `0,0`。`NoShadow=yes` 关闭对象阴影。步兵可用 `ShadowImage=INFSHDW.SHP` 和 `ShadowFrame=1` 指定升空时使用的独立遮罩。地面 SHP 设置 `Shadow=yes` 后优先绘制有效配对阴影，并在配对帧为空时使用显式配置的独立遮罩。弹体影以地面为锚点，仅在其余高为正时显示。
- Atomic `visuals.ini` 使用 `[TerrainShadow:名称]` 声明地形投影。`TileIndex` 匹配当前地图已导入的瓦片索引 `0..=65534`，同一索引只配置一次。`Image` 是 `.shp` 遮罩素材名，`Frame` 是零基帧号，`Offset=x,y` 是从投影格到受影格的格偏移，每轴允许 `-8192..=8192`。四个字段均为必填。配置错误带源文件行号。资源覆层可在 `[ResourceVisual:资源]` 用 `Shadow=yes` 读取与成长阶段对应的 SHP 后半帧。 [地形阴影合成测试原稿](../../crates/engine-client/tests/fixtures/terrain-shadow.ini)

### 移动精灵与地形遮挡

- VXL 内部仍用体素深度光栅化。世界深度默认用 `DepthMode=Vertical` 的底部扫描线，每向上三行递减一个深度单位。同一移动实体的主件和附着件以主件真实底边为共同参考。SHP 的 `DepthMode=Vertical` 使用同一规则。`DepthBias` 在 VXL 和 SHP 上均可设置。
- 地形、建筑和静态覆盖物写入硬件深度。具移动定义的精灵只测深度，按实体世界 Y 和同实体的层序绘制，附件继承主体的深度写入行为。CPU 拾取沿用相同顺序与深度。
- 地面移动型主视觉可用 `SlopeDepthBias`、`CliffDepthBias`（`-256..=256`，默认 `1`）和 `CliffDepthHeight`（`1..=32767`，默认 `4`）微调坡面与崖脚的测试深度（`[Layer:*]` 未单独覆写时继承主视觉）。崖脚检测沿东南方向检查第一、第二格的高度差。
- `[ResourceVisual:*]` 的 `DepthBias` 缺省为 `12`；遭遇战包对 `OreField` 与 `GemField` 显式设为 `1`，补偿 TMP 与贴图的采样行误差。素材包作者可按各自图片的锚点和深度选择其值。

### 战争迷雾、建筑残影与雷达

规则 INI 的 `[FogOfWar]` 控制启用、视野地形模式、盟友共享和房主雷达权限。`visuals.ini` 的同名节负责画面。启用迷雾后，视线内的地格呈正常亮度，探索过的雾格保持地形轮廓，未探索地格使用黑幕色。`Mode=ShroudOnly` 的战术地图保留已探索地格的亮度。更换表现样式时，规则始终按观察方格网判断敌方实时视野。 [视野与雷达规则](02-entities-and-world.md#战争迷雾和雷达条件)

**在 [visuals.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/visuals.ini -->
```ini
[FogOfWar]
ShroudImage=shroud.shp  ; 未探索区域的边缘图像
FogImage=fog.shp        ; 已探索区域的迷雾边缘图像
```

| `visuals.ini` 字段 | 默认值 | 用途 |
| :--- | :--- | :--- |
| `ShroudColor` | `000000` | 六位十六进制 RGB，黑幕内部和边缘的合成颜色 |
| `FogOpacity` | `0.5` | `0..1`，探索过的雾格的压暗强度 |
| `ShroudImage` | 省略 | 使用资产源中的二进制 SHP 覆盖程序化黑幕边缘，可填 `SHROUD.SHP` |
| `FogImage` | 省略 | 使用资产源中的二进制 SHP 覆盖程序化迷雾边缘，可填 `FOG.SHP` |
| `RadarOfflineColor` | `101820` | 六位十六进制 RGB，雷达离线小地图的休眠色 |

该节采用严格校验。两个素材字段接受二进制 `.shp` 名称，声明后须能从当前资产源解码。省略素材或素材缺少当前方向的帧时，使用程序化边缘。 八邻域组合边缘按 47 帧布局选段。完全符合菱形轮廓的帧在上传时补齐上沿采样，带透明孔的帧保留原样。

对 `DepthMode=Building` 的敌方 SHP 主体，客户端保存最后可见的素材帧、位置、朝向、阵营色和受损样貌。撤出视野后，已探索雾格继续显示静态残影。同一格复见时，以当前观察结果替换或清除。残影没有实时血条与点选目标。切换观察方、重载视觉配置或开始新对局后，客户端按当前可见画面重新建立记录。雾中的资源地格可继续显示最后观察到的图像阶段。

当前观察方最多保留 8,192 条建筑记录、64 MiB 的主体及阴影像素与深度数据，以及 65,536 条资源格记录。容量用尽时优先保留已记下的记录。

雷达离线时，小地图显示可配的休眠遮罩并停止地图交互。雷达在线时，未探索地格为黑色，雾格为暗地形和已观察到的建筑标记，实时可见格显示当前单位点。事件脉冲遵守观察方当前视野。

在仓库根目录启动沙盒的迷雾演示。请先把 `VERA_ASSET_ROOT` 设为本机正版 YR 素材目录。

```powershell
$demo = 'crates/engine-client/scenarios/yr-sandbox'
cargo run --locked -p engine-client --bin vera-client -- --scenario yr-sandbox `
  --assets "$env:VERA_ASSET_ROOT" --scene "$demo/fog-demo-scene.ini" `
  --rules "$demo/fog-demo-rules.ini" `
  --visuals "$demo/fog-demo-visuals.ini" --sidebar "$demo/fog-demo-sidebar.ini"
```

1. 选中 `(120,58)` 的轻型侦察车，移到 `(132,69)` 探索黑幕并看到 `(139,72)` 的敌方靶建筑。返回起点观察残影，再次接近时恢复建筑实时画面。
2. 在 `Fog demo` 面板用 `TOGGLE POWER` 模拟停电，用 `TOGGLE RADAR` 独立撤销雷达资格。再次点击对应开关恢复。点击 `REVEAL 3 SEC`，靶建筑在 45 逻辑帧内可见，到期后退入迷雾。用 `RE-COVER` 盖回黑幕。
3. 对照同一场景的无雾画面时，在演示规则将 `Enabled` 改成 `no`，按 `F5` 从起始状态重载。改回 `yes` 并重载可恢复迷雾。标准 `./scripts/play.ps1` 启动使用默认关雾规则。

[演示场景](../../crates/engine-client/scenarios/yr-sandbox/fog-demo-scene.ini) · [演示规则](../../crates/engine-client/scenarios/yr-sandbox/fog-demo-rules.ini) · [演示视觉](../../crates/engine-client/scenarios/yr-sandbox/fog-demo-visuals.ini)

## 战术光标、军衔、载荷与集结点

两个预设包的 `visuals.ini` 都包含光标和集结线。完整可编译示例见 [skirmish-pack](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini)，其中还接入了军衔和矿车载荷。所有样式都由客户端读取。

**在 [visuals.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/visuals.ini -->
```ini
[Cursor:Move]
Start=31               ; 零基起帧
Frames=10              ; 帧数
Ticks=4                ; 单位为 16 毫秒
Hotspot=Center,Center  ; 鼠标热点，X,Y
```

| 节 | 字段与行为 |
| --- | --- |
| `[CursorAssets]` | 共用 `Image` 和 `Palette`。单个光标也可成对指定这两个字段。 |
| `[Cursor:状态]` | `Start` 为零基帧号，`Frames` 为 1–256，`Ticks` 为每帧持续的 16 ms 单位数，后两项默认 1。切换状态从首帧开始。`Hotspot=x,y` 每轴可填非负像素、`Center` 或 `Far`（画布远边）。热点按窗口物理像素计算。未绑定、资源缺失、帧或热点无效时显示系统指针。 |
| `[Badge:名称]` | `When.Tag` 指定公开标签，`Image`、`Palette`、`Frame` 指定图像。最多 32 个不同标签，只绘制首个命中的徽章。`Offset=x,y` 以血条上沿中心为原点，定位图像中心。 |
| `[Pips:模板]` | `Image`、`Palette`、`Offset` 同上。`Slots` 为 1–64，默认 5。`Columns` 为每行上限，默认一行。`Spacing=x,y` 指定正数列距和行距。`EmptyFrame` 默认 0。`FullFrames` 按模板采集循环的计数器顺序逐一列出满格帧号，也可用 `Counter` 指定单个已挂载的实体计数器。按各自上下限四舍五入，后列通道优先填充，合计不超过格数。只展示本地选中单位的载荷。 |
| `[RallyLine]` | `Color=House` 或十六进制 RGB，另有 `FallbackColor` 和 `OutlineColor`。`DashLength`、`GapLength`、`LineWidth`、`OutlineWidth`、`FlagHeight`、`FlagWidth`、`PoleWidth` 使用投影像素，`PhaseStep` 控制每逻辑帧的相位步长。只有选中的本方工厂显示，起终点须可见。优先读取已设置的集结点，缺省时使用明确执行出厂集结的队列共有的 `RallyOffset`。 |

状态名支持 `Default`、`Select`、`Move`、`NoMove`、`Attack`、`ForceAttack`、`AttackMove`、`Guard`、`Deploy`、`NoDeploy`、`Enter`、`Capture`、`Repair`、`NoRepair`、`Sell`、`NoSell`、`Gather`、`Rally` 和 `ScrollN` 起顺时针八方向。滚屏使用 `hotkeys.ini` 的 `EdgeScroll`。可选 `Abilities` 以逗号分隔已公开的技能名，在已有施法选目标阶段切换图案。每个技能只能绑定一个光标。图案本身不会创建命令。用名字引用的规则符号需设 `@PublicBinding=yes`。

[素材与画面验证](../reference/skirmish-pack-visual-audit.md)

[← 技能、生产与经济](05-abilities-and-econ.md) · [说明书目录](README.md) · [音效与 EVA →](audio.md)
