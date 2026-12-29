# 单位外观与战场效果

[说明书](README.md) · [按键名查找](README.md#索引) · [项目文档](../README.md)

在 `visuals.ini` 中设置单位和地形的外观。直接启动遭遇战包后按 `F5` 即可查看修改。声音、侧栏和键位分别见[音效与 EVA](07-audio-and-eva.md)和[界面与操控](08-interface-and-controls.md)。

按任务查找 [步兵动作](#步兵动作) · [炮塔与开火点](#载具和炮塔) · [建筑状态](#建筑主体地基与状态槽) · [出厂过渡](#工厂出口和交货) · [独立特效](#动画与特效) · [地图与迷雾](#地图外观) · [光标与徽章](#战术光标军衔载荷与集结点) · [战术反馈](#tactical-feedback)

<a id="mix"></a>

## 声明只读 MIX 素材

将 `assets.ini` 放在包根目录，与 `visuals.ini`、`audio.ini` 同级。未提供清单时仍可用包内 `assets/` 散装文件和安装素材。以下声明允许缺少扩展档案的安装继续启动。

**在 [assets.ini](../../crates/engine-client/scenarios/skirmish-pack/assets.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/assets.ini -->
```ini
[Mix:Archive_ExpansionArt]
Root=Install
File=expandmd02.mix
Required=no
```

| 位置 | 约定 |
| --- | --- |
| `[Mix:标识]` | 按出现顺序查找。标识允许 1–64 个 ASCII 字母、数字、下划线和连字符，忽略大小写后必须唯一。同一来源不能重复登记 |
| `Root` | `Pack` 为默认值，指包的 `assets/` 目录。`Install` 指已选择的游戏素材根。两个根的同名文件可分别声明 |
| `File` | 相对路径，使用正斜杠。例如 `mods/art.mix/icons.mix` 表示进入一个内层档案。最多四层 MIX。禁止绝对路径、回退目录、链接逃逸和通配符 |
| `Required` | 默认 `yes`。必需项打开失败会报告声明位置。可选项写 `no`，失败产生警告并继续。多个声明共享的外层档案只保留一份 |

一般查询按**包内散装 → 清单中从上到下 → 安装来源**取首个命中。控件已有的 `Archive=` 仍可限定候选，如 `Archive=@Archive_ExpansionArt,langmd.mix`。以 `@` 开头的名称引用清单标识。仅从指定列表中选择。音频的 `audio.idx` 和 `audio.bag` 必须在同一来源成对出现，单独的 WAV 可独立覆盖。

清单大小上限 64 KiB，最多声明 32 项。附加档案合计受 1 GiB 常驻字节与 524,288 条索引预算约束。每次请求仍校验调用者给定的大小上限。更换来源或按 `F5` 重载后重新构造候选，失败保留当前画面和音频。无需为了换图修改 `skirmish.ini`。地图转换、规则包、无头复验不从表现清单读取规则或地图数据。

[合成与零售档案测试](../../crates/engine-client/src/app/retail/mount_tests.rs) · [音频配对](../../crates/engine-client/src/session/audio_bank.rs) · [地图依赖验证](../milestones/m10-skirmish-acceptance.md#asset-checks)

## 视觉预设

- `[Visual:单位名称]` 指定主体。`[Layer:单位名称:部件名]` 定义炮塔、地基、天线等附加图像。`[Sequence:名称]` 指定各动作使用的帧。
- 视觉、音频、生产侧栏和界面布局均支持相对路径 `[#include]` 清单。目录与修改流程见[遭遇战包说明](../../crates/engine-client/scenarios/skirmish-pack/README.md)。
- 伤害动画可用 `Trigger=DamageApplied`、`Subject=*` 和指定的 `Warhead` 匹配任意可见受害者。该写法按每个受害者触发，不能同时使用占地连爆。
- 使用 YR-Core 时，在视觉入口中包含 [`yr-core/visuals.ini`](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini)。使用共享碎片资源时，同时包含 [`yr-core/visuals/fragments.ini`](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals/fragments.ini)。若使用 `--visuals` 指定其他入口，路径仍相对于该入口。入口及所含文件合计不能超过 1 MiB。实战包的海军视觉在 [舰船文件](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/fleet.ini)，共享水面航迹 `WAKE1` 定义在 [武器效果](../../crates/engine-client/scenarios/skirmish-pack/visuals/effects/weapons.ini)。

**在 [visuals.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/visuals.ini -->
```ini
[#include]
yr_core_visuals=yr-core/visuals.ini
yr_core_fragments=yr-core/visuals/fragments.ini
```

- `[VisualPreset:名称]` 的 `Host` 可为 `Visual`、`Layer`、`Sequence`、`HealthBar`、`Pips`、`Cursor`、`Emitter`、`BeamVisual`、`Animation` 或 `VisualEffects`。在对应的节中写 `@Preset=预设名`。同一节只允许使用一次，本节填写的值优先。预设之间不能嵌套。
- 视觉预设不使用参数括号。导出 `.vrules` 时，请另外分发 [视觉库](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini) 及其入口文件。
- 单一外观和混合外观场景均使用一份 **256 MiB** 的 SHP 索引像素与 VPL 表字节解码预算，不随分区数累加。源文件总预算分别为 128 MiB 和 192 MiB，按读取到的不同文件名累计，命中同名缓存不再次计费。相同的 SHP 逐字节核对后共享整张图集。不同文件里内容完全相同的帧也可共享索引数据，偏移、雷达色、调色板和绘制参数各自保留。单个文件、帧数和图像尺寸仍有各自的限制。

| 需要的外观 | 预设 | 需要自行指定的内容 |
| --- | --- | --- |
| 步兵 | `YRInfantryStyle` | SHP、锚点。默认使用 `Motion_YRStandard` 动作 |
| 载具 | `YRVehicleStyle` | VXL、HVA 和独立部件 |
| 水面舰船 | `YRHullStyle` | VXL、HVA。默认 `Wake=WAKE1` 每 8 帧；视觉入口须定义 `WAKE1`，可覆盖 `Wake.Behind` 与 `Wake.Interval`。沉没裁剪由具体 `Visual` 的 `SinkFrames` 开启（`DEST` 为 18），未开启的不裁剪。 |
| 战机 | `YRAircraftStyle` | VXL、HVA 和专属绑定。预设只负责显示 |
| 建筑 | `YRBuildingStyle` | 主体图像，默认按[占地北角](#building-anchor)对齐 |
| 建筑动画 | `YRBuildingLayerStyle` | 活动图像、帧数、播放条件和阴影 |
| 建筑状态 | `YRDamagedBodyStyle`、`YRBuildUpStyle`、`YRPoweredActivityStyle` | 受损层只填图像。展开层填写图像、帧数、节拍和触发条件。通电活动层填写图像、片段和显隐条件。 |
| 展开和收起 | `YRDeployStyle`、`YRUndeployStyle` | 对应形态、图像和锚点 |

<a id="building-anchor"></a>

### 建筑图像与占地

`YRBuildingStyle` 用 `CenterAnchor=yes` 和 `Anchor=0,15` 把 SHP 画布中心对齐到占地起始格的北角。画布宽、高分别除以二向下取整，然后加上锚点偏移。正 Y 把图像往上移。切换战区、改变图像尺寸或更换帧内裁切区域时，通常无需重填坐标。

- SHP 图层省略 `Anchor` 和 `CenterAnchor` 时沿用主体的坐标方式和偏移，并按**该层自己的画布**计算中心。[机场旗帜](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/radar.ini)和[超时空传送仪开合层](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/superweapons.ini)都用这种写法。
- 层单独写 `Anchor` 时按画布左上角计算，例如维修图标。若要设置相对中心的独立偏移，同时写 `CenterAnchor=yes`。主体使用上述建筑预设时，改用绝对坐标须写 `CenterAnchor=no` 和所需的 `Anchor`。
- [船厂](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/shipyards.ini)主体、受损主体和建造层用 `ImageDiscovery=Literal` 覆盖预设的战区换字母规则。活动层仍可按战区选图。
- `Footprint` 决定实际占地。只需移动图像时改视觉配置，保留出厂口、维修坪和船坞滑道的通行规则。

### 同组宿主和体素动画

同一组 `Visual`、`Layer`、`LayerSet`、`Emitter` 或 `VisualEffects` 可在宿主位置用逗号列举模板，例如 [空指部图层](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/radar.ini) 的 `[Layer:GAAIRC,AMRADR:Bib]`。重复宿主会报错。各模板保留独立句柄和播放状态。体素本体与投影按同一姿态与 HVA 帧采样。

## 单位外观

### 步兵动作

- 对标准步兵，`YRWalkStyle` 中的行走动作从第 8 帧开始，每个方向占 6 帧，每帧显示 3 个逻辑帧。一个方向的完整步行周期为 18 个逻辑帧。
- 要单独更改某个动作，用 `Sequence` 指向新的动作表，在该表中覆盖相应的键。下例中的工程师与标准步兵共用行走帧，另外设置卧倒、起身和卧姿开火的起帧。

**在 [yr-core/visuals/units.ini](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals/units.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals/units.ini -->
```ini
[Sequence:Motion_YREngineer]
@Preset=YRWalkStyle         ; 序列预设
Action.Cheer.Start=245
Action.Cheer.Frames=8
Action.Cheer.Stride=0
Action.Down.Start=212       ; 卧倒，零基起帧
Action.Up.Start=228         ; 起身，零基起帧
Action.FireProne.Start=164  ; 卧姿开火，零基起帧
```

**在 [visuals/units/infantry.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/infantry.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/visuals/units/infantry.ini -->
```ini
[Visual:ENGINEER]
ProneTag=Rank_Prone
@Preset=YRInfantryStyle
Image=engineer.shp            ; SHP 文件
Anchor=38,40                  ; 锚点，X,Y 像素
Sequence=Motion_YREngineer    ; 动作表名称
DeathWarhead.HE=Motion_InfDeathDie2 ; 对应弹头使用的死亡序列
```

- `[Sequence:名称]` 支持 `Action.<动作>.Start`、`Frames`、`Stride` 和 `Ticks`，用于步兵的 42 种命名动作。`FacingCount` 可选 `8` 或 `32`，`FacingMap` 可显式给出 32 个方向对应的帧组。`Stride` 可小于 `Frames`，相邻方向可以重叠。`Stride=0` 使所有方向共用帧组。
- 地面步兵按当前占用表面的水域类型选择游泳、涉水待机、涉水攻击和涉水死亡的动作。新动作缺省时保留适用的手写动作回退。`ActionTag.<动作>` 在主视觉上绑定现有实体标签，用于作者定义的其他动作切换。 [支持的动作名](../../crates/engine-client/src/visuals/config/infantry.rs)

- `IdleInterval` 需要 `Idle1`，可另加 `Idle2`。主视觉 `ProneTag` 绑定公开的姿态标签，要求序列具备 `Prone`、`Down`、`Crawl`、`Up` 和 `FireProne`，不能与 `ActionTag.*` 同用。再次看见已卧倒的对象直接显示当前姿态。
- 步兵脚下的实际表面为水或海滩时，静止用 `Tread`，移动用 `Swim`，主武器用 `WetAttack`，闲置用 `WetIdle1` 和 `WetIdle2`。桥下有水、脚下是桥面时仍走陆地动作。海豹和谭雅的踩水和水上闲置每 3 逻辑帧换图，游泳和射击每帧换图。采矿时的 `Shovel` 和带货行走的 `Carry` 优先于闲置和欢呼。
- 飞行步兵在序列节用 `AirDeath.Speed` 指定每逻辑帧下落的 lepton 数，取 1–65535，须同时定义 `Action.AirDeathStart`、`Action.AirDeathFalling`、`Action.AirDeathFinish`。起始段结束后仍在空中才播放下落段，提前着地直接进入收尾。落点按死亡时获准看到的承接面计算，不跟踪随后发生的断桥。参考[火箭飞行兵序列](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/allied.ini)，高度 500、速度 25 时第 20 帧触地，起始动画的最后 4 帧不会播放。独立爆点无需替换身体。
- `Motion_YRDeployed` 指定部署完成后的动作。展开和收起的过渡动画使用 `When.Replaces` 匹配变形前的模板。替换层可只声明 Action.Deploy 或 Action.Undeploy，按变形时钟播放一次。部署态用 Action.Deployed 待机、Action.DeployedFire 射击。静止射手按开火事件的实际目标方向显示，保持到移动、重新开火或离开视野。

**在 [visuals/units/infantry.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/infantry.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/visuals/units/infantry.ini -->
```ini
[Layer:E1_FormDeployed:Layer_Transition]
@Preset=YRDeployStyle
Image=gi.shp
Anchor=39,33
When.Replaces=E1           ; 变形前的单位名称

[Layer:E1:Layer_Transition]
@Preset=YRUndeployStyle
Image=gi.shp
Anchor=39,33
When.Replaces=E1_FormDeployed ; 变形前的单位名称
```

- [预设与方向测试](../../crates/engine-client/src/visuals/tests/discovery.rs) 覆盖四类原稿编译、序列变体和八向逐拍取帧。战机另有实战包 ORCA 与 BEAG 的绑定检查。

### 载具和炮塔

- `TurretOffset3D` 在车身的模型坐标中移动炮塔图层。炮管另有图层时，请同时检查它的偏移。
- `FirePivot` 指定转轴沿车身前向的偏移。`FireFLH.<技能名>` 指定相对于瞄准方向的前、左、高偏移。这两项使用 lepton，1 格为 256 lepton。 `FireOrigin` 在转动前平移世界坐标原点，`FirePixelOffset.<技能名>` 把屏幕像素偏移投回世界平面，`FireFacing.<技能名>=Aim` 使用已观察的瞄准方向。
- `FireMirrorBurst=yes` 按本轮已经提交的连射序号交替左右枪口，第一发使用 `FireFLH` 的原始左偏移，每轮重新计数。至少需要一项连射武器具有非零左偏移。驻军从实际射孔发射，观察方看不到的射孔不能从美术配置推断。
- 步兵的 `ChargeAction` 列出已挂载的蓄力技能，逗号分隔且不能重复。按声明顺序选取首个正在蓄力的技能，提交时按动作进度续播。工时可以与片段一样长，末阶出手仍显示末帧。条件跳过蓄力时从第 0 帧开火。规则包用 `StationaryAttack.Stage` 调用 [YRStationaryAttack](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/combat.ini)，同一件武器站立时蓄力，卧倒时直接出手。
- `SecondaryAction` 绑定使用 `Action.SecondaryFire` 的技能名列表，同一列表内不能重复。卧倒时有 `Action.SecondaryProne` 则优先用该片段，水中也可选副动作。升空后优先使用 `Action.FireFly`、`Action.Fly`、`Action.Hover`，已部署则用 `Action.DeployedFire`。实际绑定见[步兵序列](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/allied.ini)。
- `ActionNotice.<动作名>=标签名` 在已识别主体收到 `Eff_Notify` 时播放一次对应序列。每个标签限绑一个已声明的主体动作。部署替换层尚在播放时，动作等到主体再次出现才起播。失去观察权、主体切换或被其他常驻替换层遮住时清除。参见[辐射工兵原稿](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/soviet.ini)，`ActionNotice.DeployedFire=Radiation_RadEruptionWeapon` 只在[辐射场实际投放](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/radiation.ini)后生效。

### 入局前素材检查

默认遭遇战包在 [EffectFallbacks](../../crates/engine-client/scenarios/skirmish-pack/visuals/effects/emitters.ini) 内关闭五项通用回退。`BodyMarkers=no` 要求规则主体具备美术定义或显式的不可见声明。地图专用可选主体在所选战区实际放置时升为必需。`WeaponFlash`、`ArrivalFlash`、`DamageFlash`、`DeathFlash` 各控制一种无专属表现的通用闪光，均为布尔值。五项在自定义包省略时均默认为开启。启动和热重载共用校验。缺件、坏件和越界片段会给出来源与引用位置，失败的重载保留当前有效场景。

### 炮塔偏移
- 下例中 HTK 的炮塔向车尾偏移 13 个模型单位。调整美术时，请分别核对转轴和图层所用的单位。

**在 [visuals/units/vehicles.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/vehicles.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/visuals/units/vehicles.ini -->
```ini
[Visual:HTK]
@Preset=YRVehicleStyle
Image=htk.vxl  ; 主体模型
HVA=htk.hva    ; 变换数据
FirePivot=-80  ; 沿车身前向，单位为 lepton
FireFLH.HTK_Primary=65,0,220
FireFLH.HTK_PrimaryElite=65,0,220
FireFLH.FlakTrackAAGun=65,0,220
FireFLH.FlakTrackAAGunE=65,0,220
```

**在 [visuals/units/vehicles.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/vehicles.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/visuals/units/vehicles.ini -->
```ini
[Layer:HTK:Layer_Turret]
Kind=VXL
Image=htktur.vxl
HVA=htktur.hva
VPL=voxels.vpl
Palette=unit{ext}.pal
Facing=Turret           ; 跟随炮塔方向
Shadow=yes
Idle.Facings=32
Remap=House
Pickable=yes
VoxelSlerp=yes
TurretOffset3D=-13,0,0  ; 模型坐标中的 X,Y,Z
```

### 条件挂点与离架反馈

`When.Condition` 只向获准的观察方求值。多功能步兵车用同一炮塔槽的基础图层与三个优先图层表达四种选择。无权读取乘员时保留基础图层。`When.LaunchExhausted` 引用公开弹体模板，用其保留队列的可用名额选择空载本体。动画绑定可订阅实际离架的 `ProjectileLaunched`，受击绑定可用 `LethalOnly` 限制为致死伤害。取消待发不能产生离架喷焰。

`FloatHeight`、`FloatAmplitude` 为视觉基准偏移与振幅（leptons），`FloatPeriod` 为周期帧数。运动器已经提供 `RideHeight` 时只写振幅与周期，避免再次抬高主体。可用 `FloatCondition` 关联公开条件。装饰起伏不改变占格、命中或阴影接收面。见[车辆挂点](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/vehicles.ini)与[海军配置](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/fleet.ini)。

- `When.RearmStage=Comet|SuperComet,3,4` 表示观察到两件武器中的一件开火后，在四段冷却的第 3 段显示该层。技能名用 `|` 分隔，须各不相同且有搜索区和正冷却时间。总段数取 2–255，段号从 0 起。按实际剩余冷却比例乘段数后向下取整，上限为最后一段。失去观察资格或冷却结束后回到无条件图层。它不改变射击间隔。
- [光棱坦克](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/allied.ini)的四个炮塔共用 [YRTurretStyle](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals/units.ini) 的槽。100 帧冷却中，开火后第 0–25、26–50、51–75 帧分别显示 3、2、1 号，76 帧起显示默认炮塔。分离式炮管另用独立层，整合式炮管不再挂同名旧件。

### 素材发现

- 在 `[VisualAssets]` 用 `SelectedProfile=名称 | Auto` 选择 `[AssetProfile:名称]`（`Auto` 按[地图区域的素材预设](02-entities-and-world.md#mixed-tiles)选择），可选 `FallbackProfile` 指定回退档案；`[AssetProfile:名称]` 按需声明 `Extension`、`Second` 和 `FallbackSecond`。SHP 视觉可用 `ImageDiscovery=Extension`、`Letters` 或 `Both` 依次尝试特化名、已配置的备用第二字符及原始 `Image`，第一个存在的素材负责加载和报错。无预设提供此键时，省略 `ImageDiscovery` 直接使用 `Image`。`ImageDiscovery=Literal` 始终按原文件名加载。
- 默认包把必需的 VXL 炮塔和炮管逐件写成图层，缺少 VXL 或配套 HVA 时在开局前报错。给 Mod 使用的自动发现适用于可选件。声明必需图层后应移除对同一件的自动发现。
- VXL 主体声明 `Image`，可用 `VoxelParts=yes` 发现同主干名的 `TUR` 炮塔及 `BARL` 炮管。用 `Alternate.Tag` 绑定现有实体标签，选择 `WO` 替代体素。启用任一发现选项时，可省略与主体同名的 `HVA`。各部件使用成对的 VXL/HVA，自动炮塔和炮管使用独立的单帧布局。

### 建筑主体、地基与状态槽

- 若要在受损时切换动画，请使用 `When.HealthAbove` 和 `When.HealthAtMost`。下例中苏军雷达在生命值高于 50% 时使用第 0–45 帧，降至 50% 或以下时使用第 46–91 帧。两段均每 4 个逻辑帧换图。`YRPoweredActivityStyle` 统一启用拾取及影帧，并在 `Power_Supply` 低于 `Power_Demand` 时暂停。
- `Shadow=yes` 必须在需要阴影的图层上启用。主体和活动层分别读取各自的影帧。

**在 [visuals/structures/radar.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/radar.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/radar.ini -->
```ini
[Layer:NARADR:Layer_Activity]
@Preset=YRPoweredActivityStyle
Image=ngradr_a.shp
DepthBias=52                    ; 附着层局部深度
YSortAdjust=6                   ; 绘制顺序比主体原点靠后 6 行
Idle.Frames=46                  ; 当前血量档的总帧数
Idle.Ticks=4                    ; 固定帧间隔
When.HealthAbove=50             ; 生命值百分比，不含端点

[Layer:NARADR:Layer_ActivityDamaged]
@Preset=YRPoweredActivityStyle
Image=ngradr_a.shp
DepthBias=52                    ; 附着层局部深度
YSortAdjust=6                   ; 绘制顺序比主体原点靠后 6 行
Idle.Start=46                   ; 零基起帧
Idle.Frames=46                  ; 当前血量档的总帧数
Idle.Ticks=4                    ; 固定帧间隔
When.HealthAtMost=50            ; 生命值百分比，含端点
```

- `DepthMode=Building` 的 SHP 主体默认限制在前半区，单帧素材使用唯一一帧。为只有正文帧的自制 SHP 可显式设置 `BodyHalf=no`。地基沿 X 方向宽度超过七格时跳过 `BUILDNGZ.SHA` 遮罩。`FrameSync=Body` 从主体读取帧，适用于单朝向或即时转向的主体。素材缺少对应彩色帧时省略该层和阴影。
- `[Layer:模板:部件]` 可为同一 `Slot` 声明候选，用 `Priority` 选择可见候选。每模板最多 64 层，计入自动生成部件。用 `When.HealthAtMost` 和 `When.HealthAbove` 在黄血阈值两侧切换屋顶门与地面门的图像或帧。状态条件可组合 `When.Tag`、`When.NotTag`、`When.WaterType`（`Clear`、`Road`、`Rough`、`Water`、`Beach`、`Rock`、`Cliff`、`Ice`、`Paving` 或 `Land` 表示任意非水面）、健康百分比和所属阵营的计数器比较；水陆换图可分别声明 `Water` 与 `Land` 两层，离水自动恢复。
- `Role=ReplaceBody` 用入选层替换主体，可配 `Playback=Once` 做建造和部署，用 `ReverseOnAbility` 表达销毁后变卖逆播。`Pause.Tag` 或 `Pause.OwnerCounter` 与 `Pause.OwnerBelow` / `Pause.OwnerAtLeast` 可保持当前动画帧，条件结束后继续播放。门、地基、火焰与驻军表现各用作者声明的素材和状态。
- `Playback=OnceThenHide` 正放后隐藏，`Playback=ReverseThenHide` 倒放后隐藏。每层选择一个起播条件。`When.Replaces` 匹配已提交的变形和原模板，`When.Event=BlueprintPlaced` 匹配落位实体，`When.Event=ProductPlaced` 匹配生产这份蓝图的可见宿主，`When.Event=UnitProduced` 匹配实际交付单位的工厂。`When.Event=Notice(标签名)` 只匹配观察者已收到的 `Eff_Notify` 锚点、模板和标签。见[研磨厂开门与收门](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/yuri.ini)。
- 一次事件令符合触发条件的各血量片段同时起算。可见片段随血量切换并延续原有进度。可在同一个 `Slot` 用更高 `Priority` 临时替代闲置层，再次触发会重新起播。替换主体时暂隐其他附层。见[遭遇战绑定](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini)。

- 图层可用 `Idle.TicksByRate=3,4,4,4,5,7` 指定 10、12、15、20、30、60 TPS 时每张图持续的逻辑帧数。无限制使用 60 TPS 一项。每项取 1 到 65535。省略时按 `Idle.Ticks` 播放。仅用于独立的待机动画。切换速度档时，图层和独立动画从当前画面和帧内进度继续播放。已落地的碎片也沿用落地片段的进度。
- `When.Sustain=能力名` 仅在实体正在维持指定技能且观察方能识别连接两端时显示该图层。能力须有 `Sustain.Area`。参见[幽浮吸取光环](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/yuri.ini)。
- `When.Charging=能力名` 配合 `Playback=Once` 与固定帧间隔，读取可见对象的直接技能工作量。只接受正 `ChargeTime`、无队列的技能，暂停、切换受损片段和重新入镜沿用实际进度。开始、完成蓄能、打断三个表现事件分别为 `ChargeStarted`、`ChargeReady`、`ChargeInterrupted`，只公开来源及可见位置。实际发射仍看 `WeaponFired`。声音用 `[Cue:Charge:能力名]` 绑定一次起播，打断时不产生发射音。实战配置见 [YRPowerUpStyle](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals/structures.ini)，[联动回归](../../crates/engine-client/src/window/visuals/building_event_tests/charge.rs)覆盖切换和中断。

### 工厂出口和交货

- [受控出厂](05-abilities-production-and-economy.md#exit-track)以仿真位置绘制。创建后至开始开门前隐藏产物。开门后与宿主共用深度层，按实际高度和位置绘制，解绑后恢复自身深度层。
- 普通出口可在主视觉设 `FactoryExit=192,320,6`，从相对工厂锚点 (0.75,1.25) 格处用 6 帧过渡到实体位置。前两项以 1/256 格计，范围 −8192 到 8192，第三项范围 1 到 255。受控通道不配置这个过渡。
- `FactoryExitDepthBias` 为出门单位初始深度修正（−128 到 128 像素，缺省 0），随过渡剩余帧数线性归零。只影响本次出门的实体及拾取，阴影仍在地面。上述设置均不改变生产耗时、占格、集结或移动。
- `When.Unloading=yes` 在可见的出厂过渡期间显示附属层，取 `no` 时反选。需要技能使用 `Track` 或主视觉声明 `FactoryExit`。配合 `Role=ReplaceBody` 使用可切换开门主体。可加 `When.ExitTag=标签名` 或 `When.NotExitTag=标签名`，两者互斥且要求 `When.Unloading=yes`。按产物模板的公开标签选择出口。地面门和顶棚层共用同一次放行，视野中断即丢弃缓存。

工厂门层可复用 [YRBayFloorStyle、YRBayDoorStyle 和 YRBayDamagedStyle](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals/structures.ini)，再用产物标签区分出口。放行等待与交接由[生产技能](05-abilities-production-and-economy.md#product-handoff)声明。

<a id="layer-public-timer"></a>

- `When.PublicTimer=绑定名,剩余帧数,阶段` 读取所属玩家的 [公开计时](../../crates/engine-client/scenarios/skirmish-pack/rules/superweapons.ini)。第一个参数必须是 `Source=PublicTimer(...)` 的 `UiBinding`。阈值从 0 到重置时长减一，单位是仿真帧。0 表示等到充满。按同一玩家的公开汇总值判断，不能读取某座建筑的内部事件或私有倒计时。
- 例如 [核弹发射井](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/superweapons.ini)的 `When.PublicTimer=Nuke_Clock,900,Begin` 在剩余帧数从大于 900 变到小于等于 900 时触发。保持在范围内时 `Active` 有效，回到范围外触发 `End`。`Begin` 和 `End` 用 `Playback=OnceThenHide` 或倒放的 `Playback=ReverseThenHide`，`Active` 用 `Playback=Loop`。起止帧按同一个区间取值，倒放只改变次序。
- 分离的装饰层与常态层共用 `Slot`，按 `Priority` 选出一层。若开合图已包含整个建筑，使用 `Role=ReplaceBody` 直接参与主体优先级选择，不能再指定 `Slot`。核弹井用 `YRPoweredBodyStyle` 轮换主体，未触发时显示关闭图。独立的 `YRBuildingBackplateStyle` 保留塔身，施工时与其他附层一起隐藏。开盖仅表示倒计时进入指定区间。
- 首次观察直接显示对应常态，缺少授权的玩家身份或计时行时不触发过渡。切换观察者、回退或失去建筑视野会结束已观察的过渡。停电停帧由原有 `Pause.*` 设置决定。此开关不改变技能就绪判定，不能与服务、交付、变形或事件起播共用一个图层。

- [维修臂](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/depots.ini)和[船厂](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/shipyards.ini)用 `When.ServiceClient=Structure_ServiceStarted,Begin` 观察实际停靠者的工作标签。阶段 `Begin`、`End` 配 `Playback=OnceThenHide`，`Active` 配 `Playback=Loop`。同槽的展开、收回优先于工作循环，空闲层优先级最低。若一次付款就修满并离站，只有收到对应站点通知的观察方能看到这次起动。标签不公开或访客身份不明时不推断工作状态。
- `When.Producing=yes` 只在本建筑的工位生产时显示。`When.Delivery=Approaching` 匹配可见的回程矿车，`Docked` 匹配已经完成倒车的矿车。
- 在矿车的主视觉节写 `DockMotion=-256,0,10`，车身在 10 逻辑帧内沿地图 X 轴负向倒退一格。朝向取自仿真。配合 [RouteCycle](05-abilities-production-and-economy.md) 的 `ReverseApproach=Offset(-1,0)`，车头先朝外对正。前两项按每格 256 单位计算。离站后逐步撤销偏移。此设置不改变占格和到账帧。

- 矿车图层用 `When.Servicing=yes` 配合 `Role=ReplaceBody` 显示卸矿车型。只在普通行驶时保留的图层可写 `When.Servicing=no`。给 `RouteCycle.UnloadTicks` 留出倒车和卸货两段时间，避免动画中断。

- **实战包验证**。给已落位且拥有 `Structure_TogglePower` 的设施下达断电和恢复命令，检查所属方标记是否随之出现和消失。断电操作与供电服务分别配置。参阅[标记绑定](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/services.ini)和[功能回归](../../crates/engine-client/src/app/skirmish/pack/skirmish_pack_tests/)。

### 可见车位与射口

[坦克碉堡的完整声明](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/yuri-defenses.ini)与[对应状态](../../crates/engine-client/scenarios/skirmish-pack/rules/garrisons.ini)由零售离屏场景直接读取。单人容器的主体可以用 `VisibleSeat` 声明相对宿主的 X、Y、Z 偏移（每格 256）和局部深度偏移（像素）。示例的 `128,128,64,64` 将车放在 2×2 平台中心。座位和宿主共用拾取目标。车位只显示公开的固定部件。只写 `Slot` 和 `Priority` 的层仍能参与同槽选择，条件层不会借用宿主状态或读取乘客私有信息。

- `VisibleSeat.Facing` 为停稳时的车身朝向，0–65535 一周，8192 为屏幕向下。省略沿用进驻朝向。独立炮塔仍使用实际瞄准方向。
- `VisibleSeat.EntryStatus` 引用宿主的有限时长公开状态。入位时钟来自这个状态。前后各四分之一时间用于转向，中段从入堡前的世界坐标驶向座位。省略时直接展示停稳姿态。
- `VisibleSeat.ExitTicks` 取 1–65535，按已观察到的相邻帧从座位驶向实际退出位置。观察者切换、时间回退或失去可见性后不补播。省略时直接绘制离场后的实体。
- 多个步兵射口用 `FirePorts` 提供按竖线分隔的屏幕坐标对，数量与容量一致。窗口只消费已提交的射击事件。

### 可用的视觉设置

| 节 / 字段 | 说明 |
| :--- | :--- |
| `[House:0..31]` | `Colors` 提供 16 个十六进制 RGB 色阶，用于单位重映射与小地图阵营代表色。省略时使用内置 32 色表。遭遇战[玩家色原稿](../../crates/engine-client/scenarios/skirmish-pack/visuals/world/environment.ini)的 0–13 号按标准包 `uiext.ini` 的 14 个 `ColorScheme` 排列。色阶参考 `src/scheme.cpp`、`src/hsv.cpp`，已验证启动颜色序号重映射。 |
| `[Visual:模板]` | 用 `Kind=SHP` 或 `VXL` 选择素材类型。`Image` 指定图像，`Palette` 指定色板。文件名可以含 `{ext}` 或 `{theater}`，例如 `unit{ext}.pal`。VXL 需要对应的 `HVA`，可选 `VPL` 光照表。 |
| `[OptionalVisual:模板]` | 规则中缺少该模板时跳过此节。`Optional=yes` 则允许缺少相应素材。 |
| `Anchor`、`Remap`、`Alpha` | `Anchor=x,y` 指定图像锚点。`Remap` 可选 `House` 或 `None`。`Alpha` 接受 0 至 1 或 0% 至 100%。 |
| `DepthMode`、`Shadow` | `Vertical`、`Flat`、`Ground` 或 `Building`。建筑附着层另可用 `Mounted`。`Shadow=yes` 读取 SHP 后半段阴影。 |
| `DepthBias` | 局部测试深度，单位为像素，正值靠近镜头。建筑 `ReplaceBody` 默认继承主体，可单独填写绝对值，例如工厂开门期间。 |
| `DepthWrite`、`YSortAdjust` | 默认写深度的静态主图及其普通附着层可选 `DepthWrite=no`，保留遮挡测试但不写入深度。此时可用 `YSortAdjust` 单独调整绘制及拾取顺序，单位为投影行，范围 −8192 至 8192，默认 0，较大者后画。它不移动图像，也不改变遮挡测试。 |
| `DepthMode=Mounted` | 要求 `Building` 主体及 `DepthWrite=no`。从附着图像底行向上每三行增加一个深度单位。SHP 和 VXL 附着件以主体深度图为下限，拾取和 GPU 共用同一表面。建筑主体及贴面层的配对 SHP 阴影先画在地面上。参见 [YR-Core 预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini) 的 `YRBuildingLayerStyle` 和 `YRBuildingTurretStyle`。 |
| `FrontArc=28,12` | 仅供 `Mounted` VXL 使用。按 32 向划分，起点包含、终点不含，允许跨零，端点须不同。此例在 28–31 和 0–11 方向排在同排序值的普通部件前景，其余方向排在后景，不修改像素深度。 |
| `ZShapePointMove` | `Building` 主体的 `BUILDNGZ.SHA` 采样偏移，按像素填写 X、Y，各轴范围 −8192 至 8192，默认 `0,0`。只影响遮挡和拾取，不移动图像。建筑深度图层沿用主体值，只有 `Role=ReplaceBody` 可单独覆写。受损主体默认继承，`YRBuildUpStyle` 和 `YRDeployStructureStyle` 用 `0,0` 复位，逆播沿用同一图层。 |
| `Pickable`、`PickThrough` | 主体默认 `Pickable=yes`、`PickThrough=no`。 |
| `PendingBlueprint` | 默认 `Show`。`Hide` 隐藏待放实体，放置时在光标处显示 50% 透明、不可选中的预览。黑幕不会盖黑预览，非法位置显示红色。 |
| `SinkFrames` | 仅主 Visual。大于 0 时实体在水面销毁后在客户端按代际记录首帧水线，在指定帧数内下移船体并裁掉水线以下像素；不进入仿真状态。 |
| `Wake` | 仅主 Visual。引用 `[Animation:名称]`，在水面连续移动时按逻辑帧生成航迹。可用 `PaletteRamp.*`、`Unlit` 调整独立动画，不能使用阵营重映射。 |
| `Wake.Interval` / `Wake.Entry` | 生成间隔（逻辑帧）和可选入水动画名，均依赖 `Wake`。按连续可见的同一代实体判断入水，重绘不重复触发。 |
| `Wake.Behind` | 沿实际运动的反方向偏移 0–2048 leptons，默认 0。仅影响移动航迹，偏移点离开水面时不发射。 |
| `[Layer:模板:部件]` | `Facing` 取 `Body` 或 `Turret`，`Order` 取 `Behind` 或 `Above`。可单独指定 `Pickable` 和 `Blueprint=Show` 或 `Hide`，后者默认隐藏。 |
| `DepthOffset` | 相对于主体 `DepthBias` 的偏移，范围为 −256 至 256。同一层不能同时设置 `DepthBias`。 |
| `Recoil.Distance`、`Recoil.CompressTicks`、`Recoil.HoldTicks`、`Recoil.Ticks` | `Distance` 为 1 至 256 lepton，默认 24。压缩与停留分别为 0 至 256 帧，默认 0。复位为 1 至 256 帧，默认 3。按附层分别配置，让炮管后坐时炮塔保持原位。 |
| `Connectivity.*` | 仅限单格接地主 SHP 视觉的围墙自动拼段：`Connectivity.Group`（组名，必填后两键才可用）、`Connectivity.DamageStages`（默认 `1`）、`Connectivity.Start`（默认 `0`）。 |
| `[Sequence:名]` | 步兵/SHP 帧布局 `Idle.*`、`Move.*`、`Fire.*`、`InfDeath.*`。配置 `Start`、`Facings`、`Stride`、`Frames`、`Ticks`。主视觉可用 `DeathWarhead.弹头名=序列名` 按致死弹头切换死亡动画。 |
| 亚帧、抖动与隐形 | `BodyTurnPerTick`（VXL 默认 `4096`，设 `0` 即时转向）、`CloakFade`（引用渐隐/显形标签与帧数） |
| 地面 VXL 接触面 | 主视觉 `GroundSampleRadius` 为 0 到半格，默认 0 取中心切面。`YRVehicleStyle` 以 0.25 格半径在两轴上量取高度差，只沿同表面且两端等高的公共边延伸，碰到悬崖或缺格就在边缘停止。此半径是表现选项，不改变坡面通行或占格 |
| 空中 VXL 转弯 | `FlightTiltSpeed` 使用 1/64 格每帧，水平速度严格超过门槛才应用 `FlightPitch`（−90 到 90 度）和 `FlightRoll`（0 到 90 度，按航向变化取符号）。两者至少一个非零，限主视觉，与按三维速度定向的 `VoxelVelocity` 互斥。无连续采样、停机或着陆时回正。可配 `VoxelSlerp` 插值 |
| 地面 VXL 微动效 | `HullRockScale`、`HullRockDamping` 为 `0..=1`。两项缺省为 `0`。接受外部冲击的车体另配正数 `HullWeight`（0.001–10000），不填则不接收。`Facing=Turret` 的部件读取实体 `Aim` 轴的实际朝向。转速、对准容差、保持与回正由规则声明。 |
| 可见冲击 | 主体的 `Impact.Trigger` 选取有坐标的事件，常用 `ProjectileArrived`。可单配摇摆或震屏。用 `Impact.Radians` 给出正角度（最多 2 弧度），`Impact.Cells` 为同表面方格半径 0–8，`Impact.Falloff` 为每格线性衰减比例，`Impact.CenterOffset` 为命中方向的偏移格数 0–1。除以车重后，低于 `Impact.Minimum` 的冲击忽略，超过 `Impact.Limit` 的截断。方向只取连续可见的位置，最后与起停和后坐合成。|
| 震屏 | `Impact.ShakeX`、`Impact.ShakeY` 各为 0–32 像素的单值或范围，至少一轴非零。持续 `Impact.Ticks` 和周期 `Impact.Period` 各为 1–120 个展示帧，默认 6 和 2。`Impact.Decay` 是剩余时长比例的幂，0.125–8，默认 1。仅战术视口内的可见事件移动世界画面。[纯 INI 验收](../../crates/engine-client/src/window/visuals/impact_tests.rs)覆盖方向、重量、表面隔离、去重和双轴幅度。 |
| 开火与粒子提示 | `FireFLH.<Ability>=F,L,H`、`FallbackFlash=no`（主视觉可关闭未绑定动画时的默认闪光，缺省开启，保留独立光束与粒子）、`FireBeam.<Ability>=yes`（3 帧光束）、`Particle.Trigger/Count/Ticks/Speed/Color`（`Trigger` 支持 `WeaponFired`、`ProjectileLaunched`、`ProjectileArrived`、`DamageApplied`、`EntityDestroyed`、`Emitted`、`UnitProduced`、`BlueprintPlaced`——注意 `audio.ini` 的 `[Cue:*]` 对应写法为 `ProjectileLaunch` / `ProjectileArrival`；数量 1..16、寿命 1..600、速度 1..256） |
| `[Meter:UiSlot名]` | 将 `[UiSlot:名]` 的世界空间血条/计量条颜色覆盖为 `Color=Blue \| Red \| Green \| Yellow \| White` |
| `[ResourceVisual:资源]` | 瓦片矿石视觉：`Image` 或 `Images`、可选 `SlopeImages`、`Palette`、`Anchor`、`Start`、`Frames`、`DepthMode=Flat \| Ground \| Vertical \| Upright`、`DepthBias`（默认 `12`）、`Shadow=yes \| no` |
| `[VisualEffects:名]` | 状态染色 `Tint.Tag`/`Tint.Color`/`Tint.Strength`；渐淡战斗光 `Light.Trigger`/`Radius`（leptons，256=1 格）/`Ticks`/`Color`/`Intensity`（百分比，0–200，默认 25），与地形和实体共享光照网格；抛物碎片用 `Debris.Trigger`、`Debris.Count`，再选 `Debris.Set` 或 `Debris.Visual` 与 `Debris.Motion` |

> [!NOTE]
> 一个模板最多使用 64 个附加层。`Alpha`、`FireFLH`、`FireBeam`、`PendingBlueprint`、`InfDeath`、`Particle` 和 `Smudge` 不能写在图层中。

### 闪光与轨迹

- 在 `[Visual:名称]` 里指定 `Flash.Trigger`、`Flash.Color`、`Flash.Ticks` 和 `Flash.Strength`，可在事件所在位置显示渐弱的闪光。颜色使用十六进制 RGB，时长为 1 至 120 帧，强度为 1 至 100%。
- `Flash.PulseColor` 可额外产生一次亮光。例如设为 `FFFFFF` 时，首帧会闪白。设 `Flash.PulseAt=2` 可改在第三帧闪亮。
  - `Flash.PulseAt` 默认 0，`Flash.PulseTicks` 默认 1。两者之和不能超过 `Flash.Ticks`。
  - `Flash.PulseStrength` 为亮光强度，默认 100%。
- 用 `Trail.Color`、`Trail.Ticks`（1 至 120 帧）、`Trail.Width`（1 至 16）、`Trail.Spacing`（1 至 1024 lepton）设置渐淡的运动轨迹。需要至少两个连续样本才能连线。以线段较新端点的逻辑帧为起点，当帧就衰减一次，透明度按 8 位刻度计算。取 16 帧时第一段从 239/255 开始，每拍减少 16/255。实体消失后余迹按原时钟清空，暂停或重复绘制不再扣减。 `Trail.DepthBias` 在深度测试前施加 −256 至 256 的局部偏置。实战包的 `YRDragonStyle` 使用 32 点、1 像素宽的渐淡线尾。
- `Light.Trigger` 可配 `Light.Size`（1 至 63）和 `Light.Curve`（1 至 16 个 0 至 64 的逗号分隔样本，至少一个非零），用逐帧变化的椭圆遮罩照亮接触点。与持续点光的半径、强度和寿命参数分开使用。`WeaponFired` 才能写 `Light.Origin=Aim`。光束定义可直接配遮罩，曲线须在束的寿命内结束。
- 两种效果默认关闭，且只在观察者的视野内显示。

## 动画与特效

### 独立 SHP 动画与持续发射器

- `[Animation:名称]` 声明 `Image`、`Palette`、帧布局和每图驻留帧数。固定节拍用 `TicksPerFrame`，按游戏速度换算用 `TicksByRate`，两者互斥。后者依次对应 10、12、15、20、30、60 TPS，须填六个 1 至 600 的整数。省略两项时每图 1 帧。`Opacity` 表示源图不透明度，取 `25`、`50`、`75` 或 `100`。`OpacityAt` 最多列出 16 个 `片段内图像索引:不透明度`，用逗号分隔。索引从 1 起严格递增，每段切换为指定的 0 至 100% 绝对值。`Mode=Flat` 沿地表逐屏幕行计算深度，适合水花等地面动画，保留地形和实体遮挡，`Mode=Tiled` 用 `Tiles` 决定竖向重复段数。`ZAdjust` 调整深度，`YSortAdjust` 调整绘制顺序。
- `[AnimationBinding:名称]` 用 `Trigger`、`Subject` 和 `AnimList` 把片段绑定至已提交的表现提示。`WeaponFired` 使用 Ability 名，可设置 `Follow=yes` 跟随开火者。`Selection=Facing` 要求八个从屏幕正北顺时针排列的片段，按当次瞄准方向选择，并用同一方向旋转未提供实际发射点的火光偏移；`ProjectileArrived` 使用弹体模板，`DamageApplied`、`EntityDestroyed`、`Attached` 使用实体模板。`Attached` 始终跟随所属实体。仅 `EntityDestroyed` 提供可选 `Warhead` 过滤。摧毁时可用 `Footprint=yes` 与 `DelayStep` 按建筑占格延时播放。
- 客户端会合并同帧中完整句柄、位置与顺序均匹配的内置命中闪光。偏离目标锚点的碰撞、没有目标的溅射和关联含糊的多次命中会各自保留表现提示。自定义 SHP 和粒子、音效、光照沿用独立绑定。用 `(87,57)` 的犀牛坦克对空地强攻，可观察命中爆炸。参阅[实战表现入口](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini)。
- `[Emitter:模板:名称]` 配置持续的 `Mode=Point` 或 `Mode=Aim` 发射。用 `Tag` 或 `HealthBelow` 控制开启，用 `Period`、`Count`、`Lifetime` 定义出生节奏和寿命。`Period` 和 `Lifetime` 的单位是逻辑帧，`Offset` 的单位是 leptons，`Velocity` 的单位是每帧 leptons。`OffsetFacing` 决定起点的参考方向，瞄准模式可用 `Speed` 和 `Along` 控制沿目标线的速度及千分比发射区间。目标离场后停止对应持续发射，已出现的粒子按各自寿命消失。
- 需要包含血量边界时用 `HealthAtLeast` 和 `HealthAtMost`。`VariantGroup` 让同一宿主上具有相同条件的一组发射器稳定择一，`Chance` 和 `Limit` 分别控制产生概率和存活上限。
- 单次发射使用 `OnBeam` 绑定宿主已挂载的光束名，或用 `OnDeathWarhead` 匹配已观察到的致死弹头。两者均不使用周期和宿主状态门限。后者只接受点发射，可用 `Delay` 延后 0 至 600 帧。绑定的规则符号应公开。
- `Animation` 引用有自身调色板和帧率的动画，`RepeatAnimation=yes` 令片段在粒子寿命内重复。`Lifetime` 至 `LifetimeMax` 均为 1 至 3600 帧。可选 `TailAnimation` 在循环到期后从首图开始，`TailTicks` 指定最短和最长时长，片段到尾即清理。点发射可设 `SurfaceHeight` 沿地面保持固定高度，此时不再叠加垂直运动或反弹。`Drift` 的三个正整数依次是单轴最大漂移步长、步进间隔、每步改变方向的概率分母。[YRCloudStyle 的零售用例](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini)只产生表现，不写入伤害。
- 无贴图时可用 `ColorList`、`ColorRate` 和 `Size` 控制彩点。`SpawnRadius`、`SpawnLift`、`Scatter`、`Wind` 控制出生散布与运动。`Gravity`、`Deceleration` 按百分之一 lepton 每帧平方计，`Drag` 以千分比计。`Bounces` 和 `Restitution` 控制反弹次数与速度保留百分比。`ChildAnimation` 配 `ChildInterval` 生成间歇子片，`ImpactAnimation` 用于触地。派生片段不能再次产生粒子。
- 瞄准线可按 `Spacing` 等距发射，用 `SpiralRadius`、`Twist`、`RadialSpeed`、`RadialScatter`、`DirectionScatter`、`Spread` 调整绕轴半径、扭转和离散。参考 [实战包上的轨迹与火流夹具](../../crates/engine-client/src/window/visuals/skirmish_tests/render/pack_world/impacts.rs)。
- 受击动画绑定可用 `CrossBelow` 选择越过的血量百分比，配合 `Chance`、`Footprint`、`ScatterRadius`、`Follow` 选择火点和维修停止条件。常驻半血火点继续由建筑图层控制。弹痕使用 `Smudge.Ticks=0` 时保留至同格替换或容量淘汰。
- **自动化验证**。[事件刺激](../../crates/engine-client/scenarios/skirmish-pack/testing/feedback.ini)和[表现覆盖层](../../crates/engine-client/scenarios/skirmish-pack/testing/feedback.visuals.ini)分别给 `MTNK` 施加战损、给 `HTNK` 添加沿瞄准线发射的粒子。见[发射器测试](../../crates/engine-client/src/window/visuals/emitters_tests.rs)。

<a id="shp-lifecycle"></a>

### SHP 生命周期与绑定

以下原稿由客户端测试直接编译，节拍以逻辑帧计。

- [共享动画与附层](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini) 中，`LoopStart` 含起帧，`LoopEnd` 不含终帧，缺省覆盖整段。`LoopCount` 是总遍数（1–256）。前导和收尾各播一次。`Playback=Reverse` 反向选取帧。主 SHP 的 `DeathWarhead.<弹头>=Animation(<片段>)` 把对应死亡交给独立动画池，跳过原序列和同次销毁的其他动画绑定。单独的 `AnimationBinding` 只按弹头筛选时可与原序列叠加。引用弹头和技能须公开给剥离绑定包。
- [八向奔跑夹具](../../crates/engine-client/src/window/visuals/animation_pool/tests/burn.ini) 的 `RunFrames` 表示每方向帧数，`RunTicks` 为每帧驻留时长，`RunSpeed` 是每逻辑帧 leptons，`RunDuration` 后停在末位置，从 `TailStart` 起播放收尾。奔跑与循环重复、逆播互斥。
- `[LayerSet:模板:组名]` 的 `Presets` 是逗号分隔的 Layer 预设。每个预设须声明自己的图像锚点。`Points` 用竖线分隔各组 x,y 屏幕像素偏移，向右、向下为正。按句柄选初始图，后续点轮换并错开相位。用 `When.HealthAtMost` 和 `When.HealthAbove` 划分闭上界与开下界。同一模板最多 64 个图层，展开的候选也计入。
- `When.Audience=Owner|Allies|All` 限制可见对象的附层，分别表示本方、含盟友和所有人，默认 `All`。全局观察视图可见。`PairOffset=组名,x,y` 仅在同组另一个附层也通过条件与可见性检查时生效，按投影像素偏移，每轴 −1024 至 1024。`Idle.CycleByRate` 按 10、12、15、20、30、60 TPS 填六个至少为 2 的完整循环时长，首尾均能取到。与每图驻留的 `Idle.TicksByRate` 互斥。
- SHP 主体和附层可用 `Unlit=yes` 保留标记颜色，不受地图光照和状态调色影响，仍遵守深度、可见性和透明度。`PaletteRamp.i=RRGGBB` 覆写单个色号，`PaletteRamp.i..j=RRGGBB,RRGGBB` 在闭区间内逐通道线性插值。区间满足 1 ≤ i < j ≤ 255，不能交叠，0 永远透明。使用 `Remap=House` 时保留 16–31。实战包的 `YRPowerIconStyle` 只调整自身色阶，不改共享色板。
- `ReverseOnAbility` 在使用固定节拍的 SHP 主体替换层上指定退出技能。直接销毁命中时，按最后可见姿态反向播放这一层，保留阵营色和影帧。单位已从仿真移除，片段不可拾取，不会延迟退款。
- `ReverseOnAbility` 只选退出画面。`visuals.ini` 的 `[DeathEffects]`、`[TacticalFeedback]` 和 `audio.ini` 的 `[Audio]` 可分别设置 `IgnoreDestroyedBy`，填逗号分隔的技能名，依次控制普通战损特效、战术损失提示和销毁音效。省略时接收所有销毁事件。没有来源技能的战损始终通过。名称未知、重复或留空均报错。实战包三处都排除变卖、占领、工程修复、通道修复和渗透所用技能。删掉逆播层也不会误报战损。

**碎片运动与素材**

- [运动与金属碎片原稿](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals/fragments.ini) 中，`[FragmentMotion:名称]` 是独立的运动参数组。`Spread=Axes` 分别抽取 X、Y 整数初速，范围为 `[-Horizontal, Horizontal)`，零表示无水平速度。`Spread=Radial` 以 `Horizontal` 为速率取随机方向。`Vertical` 为有序的最小、最大初速，按轴分布时须为整数。初速单位为 leptons/帧。`Lift` 为离地偏移，`Gravity` 为每帧下落加速度，每拍先更新速度再推进。以上数值在 0–600 内，`Ticks` 为飞行寿命上限，1–600 帧。
- SHP 在 `Debris.Set` 引用 `[FragmentSet:名称]`，组名无需注册规则实体。每行以动画名为键，值依次为运动组、每图最短与最长驻留帧数、落地动画（`-` 表示渐隐），可再附尾烟动画与正间隔。`Debris.AnimList` 可从组中选择子集。
- VXL 用 `Debris.Voxel` 引用独立的 `[FragmentVoxel:名称]`，指定 `Image`、`HVA`、`Palette`，可配 `VPL`、`Anchor` 和 `DepthBias`。若已有 `Remap=None` 的体素模板，可改用 `Debris.Visual`，两者互斥。`Debris.Motion` 引用同一类运动组。可选 `Debris.Trail` 填动画名和间隔，`Debris.Landing` 指定落地动画，与 `Debris.SettleTicks` 和 `Debris.SettleVisual` 互斥。
- 两种素材共用 256 个碎片名额。`Debris.MinCount` 含下界，`Debris.Count` 为排他上界，两者相同或省略下界时为固定数量。离地期间按逻辑帧号整除间隔在移动后的位置发出独立尾烟。落地片段首次触地时派发一次 `AnimationSound.Start`，重复绘制不会重播。落地片段使用动画透明度与节拍，所有速档的落地时长均不得超过 600 帧。

- 主动技能通过 `Eff_Notify(Observed,Self,标签)` 通知获准观察方时，可以在 `[AnimationBinding:名称]` 用 `Trigger=Notice`、`Subject=标签` 和 `AnimList` 播放独立动画。默认锚定事件发生点，`Origin=Port(技能名)` 读取该主体的 `FireFLH.技能名`。仅当当帧主体身份已识别、模板匹配且指定发射点存在时起播。同一主体和标签在同一帧只启动一次。片段留在原位，不跟随主体。参见[心灵脉冲](../../crates/engine-client/scenarios/skirmish-pack/visuals/weapons/yuri.ini)与[实际施放规则](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/control.ini)。
- 瞬时攻击的 `Trigger=WeaponFired` 缺省使用发射点。`Origin=Aim` 读取同一事件的瞄准点，和 `Follow=yes`、`Selection=Facing` 互斥。枪口和命中分别写两条绑定。飞行弹体仍在 `ProjectileArrived` 播命中动画。
- [烟尾夹具](../../crates/engine-client/src/window/visuals/animation_pool/tests/smoke.ini) 的 `Trigger=FlightTrail` 配合模板 `Subject`、`AnimList`、`Interval`（1–600）和 `Offset`（三轴 leptons）。在连续可见的移动帧，按全局帧号整除间隔从前一位置发射。以句柄错开起点，按帧号整除 `Interval` 得到的发射序号轮换候选图，即使间隔与候选数有公因数也能轮换。丢失观察时停止生成，已生成片段独立到期。观察方改变时清空。
- [分段尾迹预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals/units.ini)可把 `Phase` 从缺省的 `Movement` 改为 `Mounted` 或 `Released`，后两项要求有待发关联的弹体。实战以 `YRMountPlumeStyle` 在架时每 24 帧产生起飞片段，`YRStagedTrailStyle` 在离架后每 3 帧产生尾迹。`ProjectileArrived` 可用 `ContactLand` 列出允许地类，按实际接触面筛选，不能通过弹体最后所在的空中层判断水花。见[落地分流](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals/fragments.ini)。
- `Trigger=TagEntered` 的 `Subject` 为公开标签，只在连续观察到同一实体从无到有时播放。首次看见、换观察者和复用槽位都不补发。可选 `FlashTicks`（0–3,600 帧）控制闪烁，`Follow=yes` 让片段跟随实体。仅需闪烁时可给出正的 `FlashTicks` 并省略 `AnimList`，此时不能设置 `Follow=yes`，不会占用动画槽。建筑按当前光强增减 0.5，其他主体切换到 0.5 或 2。`Play_ChargeWarning` 使用 13 帧，`Play_AwardElite` 同时播放片段。见[军衔片段](../../crates/engine-client/scenarios/skirmish-pack/visuals/hud/tactical.ini)。
- `Trigger=Attached` 可用 `Subject=*` 和 `When.Status` 选择带有效状态的实体。`Anchors` 可组合 `Center` 与 `OccupiedPorts`。是否有权看到已占端口仍按观察包判定，`PortDepthOffset` 只作用于端口图层。见[冻结附着原稿](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/allied.ini)。

### 体素姿态和发射者色盘

- 主体 VXL 使用 `VoxelVelocity=yes` 按相邻观测位置的速度向量求水平角和俯仰。`VoxelSlerp=yes` 在启用亚帧插值时插值四元数姿态。`TurretOffset3D`、`BarrelPivot` 和 `ScalePivot` 使用模型坐标，`BarrelPitch` 的单位为一周的 1/65536，`VoxelScale` 按百分比填写。用 `./scripts/play.ps1 -SubframeInterpolation` 启动三方场景，移动 `HTNK` 观察转向。参阅[车辆视觉定义](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/vehicles.ini)。
- `FirersPalette=yes` 为 VXL 弹体读取已观察到的发射者色盘及阵营颜色。发射者资料缺失时使用弹体自己的配置。

### 状态染色、亮度与闪烁

- `[StateTint:模板:名称]` 可匹配 `When.Tag`、`When.Status` 和所属阵营的计数器比较。`When.OwnerCounter` 可搭配 `When.OwnerBelow` 检查小于，或搭配 `When.OwnerAtLeast` 检查大于等于。配置多项条件时需要同时满足。每模板最多 16 组状态。匹配状态时可用 `Brightness.Start`、`Brightness.Loop` 和 `Brightness.End` 按状态的逻辑帧插值，见[铁幕配置](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/superweapons.ini)。
- `PauseAnimations=yes` 要求 `When.Status`，不可搭配间歇 `Pulse`。在连续可见期间冻结主体及附层播放时钟和朝向。重复续期不会重置亮度曲线，最后解除时从暂停阶段恢复。`PauseOpacity` 范围为 0–1，默认 1，主体或单独图层可覆盖。独立附着动画继续按各自的时钟播放。参见[超时空冻结](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/allied.ini)。
- `BrightnessOffset` 对匹配对象加亮或压暗，范围 −2 至 2，默认 0。要给另一端标记目标，使用[空袭标定原稿](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/soviet.ini)中的 `LinkedEffect.技能`。后缀指定发射点，是否绘制由有效的 `DataLink` 决定。普通和精英共用同一关联和发射点时，只绑定一次，否则两条光束会叠绘。`BeamVisual` 的 `TargetMask` 对可见目标的颜色通道按位取或，`TargetBrightness.Loop` 为循环亮度曲线。可先配置 `TargetBrightness.Start`，此时须同时提供循环曲线。线色、目标遮罩和目标亮度各自配置。最后一条关联解除或任一端失去观察权，停止对应标记。
- `Color` 接受六位十六进制 RGB，`Brightness` 接受 `0..2`。同时生效的样式分别累乘 RGB 和亮度，再把亮度作用到地图和对象光照上。两项默认值分别为白色和 `1`。
- 可成对设置 `Pulse.Period` 与 `Pulse.On`，用逻辑帧定义周期及每周期启用帧数。周期最多 600 帧，启用帧数至少为 1 并小于周期。按当前逻辑帧对周期取余决定开关，多个脉冲可以与持续状态同时生效。
- [调色测试](../../crates/engine-client/src/window/visuals/state_tints_tests.rs)在同一辆车上叠加保护、加速和低电样式，跨越各自的脉冲与状态到期边界，检查亮度、透明度和拾取。参阅[表现覆盖层](../../crates/engine-client/scenarios/skirmish-pack/testing/feedback.visuals.ini)。

### 体素光照与残骸

- VXL 视觉可设 `VoxelLighting=Flat`、`Diffuse` 或 `BlinnPhong`。`Flat` 是默认的平面朝向光照。`Diffuse` 按当前姿态计算漫反射并取 17 级光照页。`BlinnPhong` 还计算高光。后二者要求设置 `VPL`，结果按素材的实际光照页数夹限。
- `Debris.Tumble=yes` 让碎片飞行时滚转，`Debris.Scale` 以 `1..400` 的百分比缩放碎片，默认 `100`。`Debris.SettleTicks` 指定落地后继续绘制的逻辑帧数，大于零时可用 `Debris.SettleVisual` 指定落地时的 VXL。[表现覆盖层](../../crates/engine-client/scenarios/skirmish-pack/testing/feedback.visuals.ini)中的 `Test_Armor` 使用三块缩小的 VXL 碎片，落地后停留 90 帧。

### 程序光束与地表染色

`[BeamVisual:名称]` 声明 `Kind=Electric|Laser|Radiation|Refraction`。在主视觉 `[Visual:模板]` 用 `FireEffect.<Ability>=名称` 绑定已装配技能。光束沿 `FireFLH` 与开火事件目标投影，同一技能只接受一种光束绑定。`Ticks` 为 1–600 个逻辑帧，`FollowSource=yes` 可跟随可见发射端，`StartDelay` 和 `Fade` 控制启动与淡出。普通激光和辐射束的 `Width` 为 1–16 个原始投影像素，`Segments` 为 1–32 段，`Amplitude` 为 0–512。激光使用投影像素，辐射束使用世界坐标的 lepton。

- `Electric` 用 `Strands` 设置 1–8 股，缺省 3 股。`Color` 和 `CoreColor` 分别控制外股和光芯。 `SpacingLeptons`、`Displacement` 和 `Coupling` 控制折线细分、侧移和股间联动，替代 `Segments` 与 `Amplitude`。`AlternateWhen` 与 `AlternateColor` 配对选择条件色。
- `Laser` 用 `InnerColor` 和 `OuterColor` 设置双芯与外晕。可用 `OuterSpread` 设置外晕每通道的亮色波动范围。分段折点按表现事件确定，光束随寿命收窄和淡出。 `HouseColor` 可使用来源阵营色，`SupportedWidth` 可指定受支援时的宽度。
- `Refraction` 对已获准展示的背景作屏幕偏移。宽度 1 至 128、振幅 1 至 48，用 `Cycles`、`Tint` 和 `Tapered` 控制波数、着色与收尖。遮挡和未探索区域不允许跨边界采样。
- `Radiation` 的 `CoreColor` 缺省跟随 `Color`。两端固定，振幅在 `Ticks` 期间逐步增大。`WavelengthLeptons` 取 16–4096，默认 180。`Cycles` 指定最少波数，取 1–32，默认 2。`SpacingLeptons` 取 8–1024，默认 10，和固定 `Segments` 二选一。每束最多取 512 段。可选 `GroundRadius`（1–8 格）、`GroundTicks`（1–3600 帧）、`GroundColor` 与 `GroundOpacity`（1–100%）在目标附近逐格染色，颜色按距离和寿命衰减，受坡面和观察者迷雾遮罩约束。省略半径时只有波束。 [遭遇战包配置原稿](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/soviet.ini)
- `Selection=Facing` 按屏幕正北起顺时针选用八张方向动画。

### 协作表现

在来源主视觉用 `AssistEffect.能力名` 绑定 `[BeamVisual:名称]`。`TargetMuzzle` 可引用接收者公开技能的发射点，默认端点使用接收者位置，`TargetHeight` 可再抬高 0–4096 个 1/256 格单位。来源使用同能力的 `FireFLH`，音频用 `[Cue:Assist:能力名]`。协作事件 `Assisted` 要求两端均可见，普通开火事件不代替该事件。与接收者同步蓄能的来源用 `When.Charging` 读取同一时钟。[运行配置](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini)与[协作原语](04-combat-and-events.md#协作与来源占用)。

### 地格场显色与变形音效

在 `[FieldVisual:场名]` 绑定公开的 CellField。Color 为六位 RGB，默认白色。Tint 和 Light 均为 0–100，默认 0，独立调节染色与亮度，按可见格当前强度与上限之比缩放。已探索但当前不可见的格不接收实时场信息。解除部署后显示仍跟随场强，归零时清除光源。该层不改变仿真。遭遇战包使用绿色、Tint 42、Light 10。Radiation 光束的 Amplitude 按世界高度 leptons 投影。

`Eff_EmitAt` 成功生成非弹体对象时，表现层可用 `Emitted` 触发效果，音频用 `[Cue:Emitted:模板]`。事件只含生成物、模板和落点，当前观察方必须同时看见匹配的实体和地格。`Source=Global` 只取消距离衰减，不绕过观察权限。直接生成、生产出厂、过期句柄及弹体发射不会产生这个事件。实战绑定见[落雷](../../crates/engine-client/scenarios/skirmish-pack/audio/units.ini)和[心灵控制器](../../crates/engine-client/scenarios/skirmish-pack/audio/units.ini)。

音频 `[Cue:Transformed:目标模板]` 在变形成功后按新模板选音。实战的 DESO_FormDeployed 使用该入口播放部署声。

## 地图外观

### 地表动画与痕迹

- 零售场景 `[Retail]` 的 `DensityLevels=12` 将有数据的资源格按密度字节加一并限幅。缺失时使用包内初始量。资源视觉的 `Images` 用逗号列出平地图片，`SlopeImages` 按坡型 1–4 顺序等分为四组，其他坡型沿用平地组。组内按坐标乘积取模选图，图内按余量选择帧。
- 在 `[AssetProfile:名称]` 用 `ResourcePalette` 指定本战区的资源色板，在 `[ResourceVisual:资源]` 写 `Palette={resourcePalette}` 引用它。`DepthMode=Ground` 将资源贴地绘制，不向深度缓冲写入，移动单位从上方经过时仍可见。
- `[TerrainAnimation]` 的 `WaterCycleStart` 和 `WaterCycleEnd` 是包含端点的 `0..=255` 色板索引，`WaterCycleTicks` 是正整数，每一步以标称 15 Hz 的客户端时钟计数。省略这三个键时不轮转。只有带 Water TMP 索引的瓦片参与轮转，保持同一地形绘制批次。
- 同节的 `Shore.PeriodMs`（周期 1–65535 毫秒）、`Shore.Reach`（水侧宽度 1–255 个投影横向像素）和 `Shore.Gain`（峰值增亮 1–100%）成组提供，可与水色轮转分开启用。遭遇战包选用 `2000 / 10 / 28`。停用岸波时一起删去三个 `Shore.*` 键。两种效果都不用时省略整节。
- 岸波是 Atomic 的可选表现。生成图集时，从本图过半数开阔水瓦片上出现的色位估计混合岸格的水侧。没有参考水面、没有有效的水陆交界或没有索引时保持静止。自制图若水陆共用同一色位，建议先离屏复核。
- `[SmudgeVisual:名称]` 的 `Images` 按从浅到深列出 1 至 16 个 SHP 文件，每个文件使用第 0 帧。用 `Palette` 指定色板，`Anchor=x,y` 指定画布锚点，文件名可用 `{ext}` / `{theater}`。在 `[Visual:模板]` 用 `Smudge.Art=名称` 共享图库，用 `Smudge.Trigger` 与 `Smudge.Ticks` 指定事件与寿命，`Smudge.Width`、`Smudge.Height` 各取 `1..=8` 格；无可用图库时的纯色回退痕迹还可用 `Smudge.Radius`（`1..=125` leptons，默认 `36`）与 `Smudge.Color`（RGB 十六进制，默认 `282018`）。相同图库的同格后续事件推进阶段，最后一阶段封顶。未绑定或缺少所需素材时沿用纯色痕迹。
- 独立 `[Animation:名称]` 用 `Smudge.Art` 与 `Smudge.AtFrame` 组合，在第一次到达指定图时落下一处贴图。图号从片段第 0 图开始，必须小于 `Frames`。反播、循环和速度切换按实际片段进度计算，每个实例最多一次。方向跑动或方向分组片段不使用此入口。引用的图库在开局前检查，缺件阻止进入。
- 动画痕迹沿用 `Smudge.Width`、`Smudge.Height` 和 `Smudge.Ticks`。默认 1×1 格、60 帧，寿命 0 表示保留。可填 `Smudge.MaxHeight`（1 至 65535 leptons，达到该离地高度即不生成）和 `Smudge.Land`（逗号分隔的地表名，默认排除水面、道路和铺面）。申请时整个范围必须可见、平坦、无阻挡和已有痕迹，避开地图覆盖物、当前资源和可观察建筑占地。换观察方或时间回退时清除地表痕迹。
- 遭遇战包实际编译原稿开启 `240..=246` 色位循环，并绑定 AP、HE、FlakTWH 弹体到达及建筑、载具销毁的 SHP 痕迹。局部贴地深度和迷雾仍按地图格处理。 [遭遇战包配置原稿](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini)

### 地图覆盖物

[地图实体画面](../../crates/engine-client/scenarios/skirmish-pack/visuals/world/ecology.ini)可用 `CenterAnchor=yes` 将 SHP 的 `Anchor` 设为相对画布中心的偏移，适合不同预设中画布尺寸不同的树木。正 Y 使图像向上移动。主体和配对阴影使用相同基点。`Remap=Viewer` 按当前观察方选用队色，无观察方颜色时保留原色。`Remap=House` 按实体所有者选色。两者都保留色板 16–31，不能再用 `PaletteRamp` 覆写。预置墙与建造墙采用相同的 `Connectivity.Group`，按北、东、南、西分配 1、2、4、8 四个位，每个损伤段占 16 帧。

`[MapOverlayVisual:名称]` 将已有地图覆盖物的名称绑定到表现资产：`Image`、`Palette`、`Anchor`、`Start`、`Frames`、`DepthMode`、`DepthBias` 沿用资源素材定义。`Shadow=yes` 同时提交对应影帧。`DepthOnly=yes` 仅按有效像素写深度和遮挡拾取，保留地形原色。洞顶可通过 `ImageDiscovery=Extension` 按所在区域的素材预设寻找素材。静态覆盖物以地图数据字节选择零基帧，超出声明范围的帧不绘制。已由资源账本或实体负责的记录不重复绘制。无绑定或可选素材缺失时不绘制该覆盖物。表现不会修改占格或实体状态。[遭遇战包配置原稿](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini)

<a id="deck-visual"></a>

### 桥面裂纹、断口和桥头

[地图的桥节与控制屋](03-movement-and-pathfinding.md#桥梁和隧道)决定通行。用 `[DeckVisual:名称]` 将已有的桥面图绑定到这些桥节。完整例子见[遭遇战包的桥面配置](../../crates/engine-client/scenarios/skirmish-pack/visuals/world/ecology.ini)，纯 INI 用例见[桥面编译测试](../../crates/engine-client/src/visuals/config/deck/tests.rs)。

每一幅图写成 `覆盖物名:数据字节`。例如 `BRIDGE1:6` 取 `MapOverlayVisual:BRIDGE1` 的 `Start + 6` 帧。数据字节从 0 起，必须小于 `Frames`。同名同帧只能绑定一次，名字忽略 ASCII 大小写。桥面要求 `WriteDepth=yes` 且 `DepthOnly=no`。用到一组桥面时要能加载该组的全部状态图。

| 字段 | 写法与含义 |
| --- | --- |
| `Axis` | 必填。沿桥长取 `X` 或 `Y`。方向均从当前桥节看向相邻节，先坐标减一，再坐标加一。 |
| `Intact` | 必填。1 至 4 幅完好图，以逗号分隔。首幅为基础图。 |
| `Transitions`、`Cracked`、`Ends` | 必填。依次为两幅朝向裂纹的过渡图、一幅裂面、两幅朝向缺口的残端。断开的桥节自身不再提交桥面、投影或拾取深度。 |
| `Heads` | 可选。依次为负端桥头完好、负端桥头破损、正端桥头完好、正端桥头破损。固定桥头与桥身残端分开选图。 |
| `Pattern` | 可选。16 个从零起的 `Intact` 下标，按行组成 4×4 的平铺表。由中心格 X 选列、Y 选行。只替换基础图的前景，保留其原影。地图显式指定的其他完好帧保留对应投影。 |
| `DefaultData` | 可选。额外接受首幅图同名的一个地图数据字节，按基础图显示。例如纵向高桥将 0 映射到 9。 |
| `LaneData` | 可选。列出中心数据字节以外的车道数据，如 `0,2`。各状态须用互不重复的图名和统一的中心数据字节。每条车道按原字节切换同一组图，不能与 `DefaultData` 并用。 |
| `LaneAnchor` | 仅与 `LaneData` 同用。缺省 `Cell` 按各车道所在格定位。整幅桥面存放在一条车道时用 `Center`。整节按中心格选素材预设和调色板，并以中心格定位。换图时取帧的车道可以变，桥轴保持不动。 |
| `DamageCounter`、`DamageAt` | 成对选填。中心格上已识别实体的实体计数器达到阈值时显示裂面。阈值必须高于初值且不超过上限。 |
| `ShadowOffset` | 可选。影帧的横纵像素偏移，默认 `0,0`，每轴限 −256 至 256。保持桥面、受影格和迷雾锚点不变。 |

仅同一表面、同一轴向的相邻桥节互相影响。断口优先于裂纹。若自定义规则保留两处缺口间的一节可行桥面，仍画裂面。进入动态雾后维持最后看见的状态，再次可见时更新。换观察方或回退帧号会清空记忆。桥下独立岩石仍按底层地图显示。

### 地图光照与对象阴影

- Atomic `visuals.ini` 的 `[Lighting]` 用 `Ambient`、`Ground`、`Level` 决定各格亮度，用 `Red`、`Green`、`Blue` 调整颜色。两路值在材质着色时合成。数值范围为 `-2..=2`，`Ambient` 和三个颜色通道默认 `1`，`Ground` 和 `Level` 默认 `0`。该节存在时完整覆盖地图光照；省略时使用既有零售地图导入的 `[Lighting]` 表现参数，地图也缺少该节时保持中性白光。地图参数夹限在 `-2..=2`；地图节存在但键缺失时，`Ambient` 与 RGB 默认 `1`，`Ground` 默认 `.05`，`Level` 默认 `.008`。局部光源和对象附加亮度仍可单独配置。这些参数不进入仿真或录像哈希。
- `visuals.ini` 中的 `[Illumination:模板]` 可用 `ExtraLight` 调整对象自身亮度，范围为 `-2000..2000`，单位为千分之一。`AirLevelScale`（0–2，默认 0）按离地高度缩放每级的 `Level` 增量。`IntensityOnly=yes` 让该实体保留图像色相，只接受亮度变化，适合按动画色盘绘制的闪电。缺省 `no` 仍接收环境和局部光源的 RGB 染色。这个开关不改变发光范围、所属色或迷雾权限。`LightVisibility` 指定 `0..8192` leptons 的光源半径。`LightIntensity`、`LightRedTint`、`LightGreenTint`、`LightBlueTint` 的范围均为 `-2..2`，贡献随距离衰减。[表现覆盖层](../../crates/engine-client/scenarios/skirmish-pack/testing/feedback.visuals.ini)中的 `HTNK` 同时配置环境光源和自身增亮。
- `Shadow=yes` 读取 SHP 的后半帧，或从 VXL 的 当前 HVA 动画帧投影。`ShadowIndex` 选择体素分节，`ShadowOffset=x,y` 以像素平移 VXL 阴影，各轴支持 `-256..=256`，默认 `0,0`。`NoShadow=yes` 关闭对象阴影。步兵可用 `ShadowImage=INFSHDW.SHP` 和 `ShadowFrame=1` 指定升空时使用的独立遮罩。地面 SHP 设置 `Shadow=yes` 后优先绘制有效配对阴影，并在配对帧为空时使用显式配置的独立遮罩。弹体影以地面为锚点，仅在其余高为正时显示。
- Atomic `visuals.ini` 使用 `[TerrainShadow:名称]` 声明地形投影。`TileIndex` 匹配当前地图已导入的瓦片索引 `0..=65534`，同一索引只配置一次。`Image` 是 `.shp` 遮罩素材名，`Frame` 是零基帧号，`Offset=x,y` 是从投影格到受影格的格偏移，每轴允许 `-8192..=8192`。四个字段均为必填。配置错误带源文件行号。资源覆层可在 `[ResourceVisual:资源]` 用 `Shadow=yes` 读取与成长阶段对应的 SHP 后半帧。 [地形阴影合成测试原稿](../../crates/engine-client/tests/fixtures/terrain-shadow.ini)

### 移动精灵与地形遮挡

动态 VXL 自动使用设备支持的绘制路径，沿用现有姿态、部件、光照和阴影配置，无需新增键。相同模型、HVA 片段、姿态和投影条件可跨阵营色复用阴影。姿态或承影面变化时重新投影。精确拾取、坡面支撑及 GPU 无法处理的图像由 CPU 按需计算。详见[动态绘制验证](../milestones/m08-combat-acceptance.md#m8-vxl-gpu)。

- VXL 内部仍用体素深度光栅化。世界深度默认用 `DepthMode=Vertical` 的底部扫描线，每向上三行递减一个深度单位。同一移动实体的主件和附着件以主件真实底边为共同参考。SHP 的 `DepthMode=Vertical` 使用同一规则。`DepthBias` 在 VXL 和 SHP 上均可设置。
- 地形、建筑和静态覆盖物写入硬件深度。具移动定义的精灵只测深度，按实体世界 Y 和同实体的层序绘制，附件继承主体的深度写入行为。CPU 拾取沿用相同顺序与深度。
- 地面移动型主视觉可用 `SlopeDepthBias`、`CliffDepthBias`（`-256..=256`，默认 `1`）和 `CliffDepthHeight`（`1..=32767`，默认 `4`）微调坡面与崖脚的测试深度（`[Layer:*]` 未单独覆写时继承主视觉）。崖脚检测沿东南方向检查第一、第二格的高度差。
- `[Visual:*]` 主体或 `[Animation:*]` 可用 `DisplayLayer` 指定固定层。由后向前为 `Underground`（可见地下过渡）、`Surface`（水面鱼雷等）、`Ground`（建筑与地面单位）、`Air`（空中弹体与独立动画）、`Top`（高空与云层）。前两层参与地形深度测试，禁止写深度。显示层不改变可见权限，也不会让隧道中已隐藏的单位现身。附着图层跟随主体，不单独换层。地面效果和折射在上层精灵之前合成，屏幕标记与 HUD 最后绘制。
- 固定层与 `AirBands` 互斥。未指定固定层的独立动画默认进入 `Air`，跟随宿主或 `Mode=Flat` 的动画默认进入 `Ground`。非平贴动画使用 `DepthMode=Upright`，从图像底行向上每三行增加一个深度单位。锚点改变画面位置，`DepthBias` 调节层内深度，二者均不能代替换层。只作装饰的主体可用 `Pickable=no` 和 `PickThrough=yes` 使指令穿过图像。
- 移动主体用 `AirBands=208,500` 配置进入空中层和高空层的离地高度，单位为 leptons。要求 `0 ≤ 空中 ≤ 高空 ≤ 65535`，离地高度为正且达到阈值（含）才换层。`0,0` 表示离地即进高空层。不配置时沿用当前地面深度。附件与主图同步换层，影子仍投在接收面。绘制和拾取均在层内比较深度。
- `[ResourceVisual:*]` 的 `DepthBias` 缺省为 `12`；遭遇战包对 `TileResource_OreField` 与 `TileResource_GemField` 显式设为 `1`，补偿 TMP 与贴图的采样行误差。素材包作者可按各自图片的锚点和深度选择其值。

### 战争迷雾、建筑残影与雷达

规则 INI 的 `[FogOfWar]` 决定视野模式、盟友共享和雷达权限。`visuals.ini` 同名节负责绘制。动态雾下，离开视野的已探索地格保留地形轮廓。经典黑幕下，已探索且没有受遮蔽的地格保持亮度，普通敌军仍可见。调整边缘或颜色不会增加观察权限。详见[视野与雷达规则](02-entities-and-world.md#战争迷雾和雷达条件)。

[环境设置](../../crates/engine-client/scenarios/skirmish-pack/visuals/world/environment.ini) 的`[LightDetail]` 和 `[FogOfWar]`分别控制地形光照与遮罩边缘。实战包默认开启两项。省略时分别关闭，任一开关均不改变探明范围、敌军可见性、点选或雷达权限。坡面的光照按投影后的地格坐标插值，地表图像本身保持清晰。移动光源只刷新影响区域及相邻插值所需的格子。

**在 [visuals/world/environment.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/world/environment.ini) 中** · 静态原稿与离屏回归

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/visuals/world/environment.ini -->
```ini
[LightDetail]
SmoothTerrain=yes
Level=2
CombatMinimum=1
FlashMinimum=1
WarheadParticles=yes
```

**在 [visuals/world/environment.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/world/environment.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/visuals/world/environment.ini -->
```ini
[FogOfWar]
SmoothEdges=yes        ; 从有权限的一侧向边界渐暗
ShroudImage=shroud.shp  ; 未探索区域的边缘图像
FogImage=fog.shp        ; 已探索区域的迷雾边缘图像
```

| `visuals.ini` 字段 | 默认值 | 用途 |
| :--- | :--- | :--- |
| `SmoothEdges` | `no` | 开启后在已授权的地表内侧渐暗。带素材的地形还按实际深度遮挡柔化高岸、水面等跨高度边缘。只过滤黑幕与雾的浓度，不混合地表颜色。关闭时沿用逐格边缘。 |
| `ShroudColor` | `000000` | 六位十六进制 RGB，黑幕内部和边缘的合成颜色 |
| `FogOpacity` | `0.5` | `0..1`，探索过的雾格的压暗强度 |
| `ShroudImage` | 省略 | 使用资产源中的二进制 SHP 覆盖程序化黑幕边缘，可填 `SHROUD.SHP` |
| `FogImage` | 省略 | 使用资产源中的二进制 SHP 覆盖程序化迷雾边缘，可填 `FOG.SHP` |
| `RadarOfflineColor` | `101820` | 六位十六进制 RGB，雷达离线小地图的休眠色 |

该节采用严格校验。两个素材字段接受二进制 `.shp` 名称，声明后须能从当前资产源解码。省略素材或素材缺少当前方向的帧时，使用程序化边缘。八邻域组合边缘按 47 帧布局选段。完全符合菱形轮廓的帧在上传时补齐上沿采样，带透明孔的帧保留原样。边缘按遮罩亮度在可见侧渐暗，临时雾内侧保持完整 `FogOpacity`。地面、建筑和移动精灵使用同一套逐像素权重。已授权的己方单位在未探索地格保持可见，落地阴影和残影不能画到黑幕上。

`[AlphaImage:模板]` 用 `Image` 指定无调色板 SHP。索引 127 保持原亮度，低于 127 压暗，高于 127 提亮。画布中心跟随实体，`OffsetX`、`OffsetY` 为有符号像素偏移。图像可有 1 至 256 帧，帧数须为二的幂，按主体朝向加 `FacingOffset`（一圈 65536）选择。可用 `When.NotTag`、`When.OwnerCounter` 配对 `When.OwnerAtLeast` 或 `When.OwnerBelow` 限制显示。未观察到的来源、待放蓝图和隐形对象不能发光。设置 `Optional=yes` 时缺图跳过，损坏图仍报错。零售 `TSTLAMP` 引用的 `ALPHATST.SHP` 未随游戏发行，参见[合成方向遮罩与缺图验收](../../crates/engine-client/src/window/visuals/light_stamps/tests.rs)。

投影也用同一节。遮罩来源二选一，`Image` 读实际 SHP，`SpotSize=1..89` 生成光斑。`Facing` 可取 `Body` 或 `Turret`。`ProjectDistance` 指定沿朝向投射的距离（0–8192 leptons）。距离为正时可用 `Sweep` 指定总弧度、每逻辑帧角速度上限和角加速度。摆扫在两端减速反向，不能通过偏移把隐藏目标照出来。参见[摆扫、接收面与供电测试](../../crates/engine-client/src/window/visuals/light_stamps/tests.rs)。只有飞行时才需要运动片段的主体可配 `AirborneMotion=yes`，离地悬停延续 `Move` 片段，落地恢复待机。

`[WaterGlint]` 和 `[ResourceGlint:资源名,资源名]` 采用六位 RGB 的 `BaseColor` 与 `PeakColor`。用 `Rate=下限,上限` 指定每毫秒亮度步长（1–4096，4096 表示到达峰值），`WaitMs` 控制最大等待时间，`Noise` 控制峰值各通道的最大随机减量。暂停冻结显示时钟。资源节可另设 `InitialAnimation` 引用动画，`Chance` 为开局抽样分母，`Delay` 为重播间隔的最小、最大逻辑帧数。参见[实战配置](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini)和[零售离屏用例](../../crates/engine-client/src/window/visuals/skirmish_tests/render/pack_world/surfaces.rs)。

对 `DepthMode=Building` 的敌方建筑，客户端按提交顺序冻结最后可见的地基、主体、门、附着层和对应影帧，保留姿态、阵营色与受损样貌。撤出视野后，已探索雾格继续显示静态残影。同一格复见时，以当前观察结果替换或清除。残影没有实时血条与点选目标。切换观察方、重载视觉配置或开始新对局后，客户端按当前可见画面重新建立记录。雾中的资源地格可继续显示最后观察到的图像阶段。

当前观察方最多保留 8,192 条建筑记录、64 MiB 的主体及阴影像素与深度数据，以及 65,536 条资源格记录。容量用尽时优先保留已记下的记录。

雷达离线时，小地图显示可配的休眠遮罩并停止地图交互。雷达在线时，未探索地格为黑色，雾格为暗地形和已观察到的建筑标记，实时可见格显示当前单位点。事件脉冲遵守观察方当前视野。

使用[实战包视野场景](../../crates/engine-client/scenarios/skirmish-pack/testing/visibility.scene.ini)验证探索与重新覆盖。测试对默认规则附加[视野技能](../../crates/engine-client/scenarios/skirmish-pack/testing/visibility.ini)和[按钮](../../crates/engine-client/scenarios/skirmish-pack/testing/visibility.sidebar.ini)。移动 `AMCV` 接近敌方建造场并撤回，检查实时画面和残影。`Ability_Survey` 揭开 45 个逻辑帧，`Ability_RestoreShroud` 重新覆盖。雷达使用实战包中已落位的 `NAPSIS_OnMap` 和实际电力条件。

```powershell
cargo test --locked -p engine-client --lib app::skirmish::pack::visibility_tests
```

[画面回归](../../crates/engine-client/src/window/visuals/visibility_capture.rs)需要正版素材，见[测试流程](../reference/testing-and-replays.md#test-flow)。

<a id="电力显示"></a>

## 生产按钮说明

[电力显示](08-interface-and-controls.md#资金电力和页签闪烁)由界面控件读取公开供需和停电计数器。按钮可用性、图标、本地化与禁用原因见[侧栏按钮](08-interface-and-controls.md#生产按钮说明)。

## 战术光标、军衔、载荷与集结点

两个预设包的 `visuals.ini` 都包含光标和集结线。完整可编译示例见 [skirmish-pack](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini)，其中还接入了军衔和矿车载荷。所有样式都由客户端读取。

**在 [visuals/hud/cursors.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/hud/cursors.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/visuals/hud/cursors.ini -->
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
| `[Badge:名称]` | `When.Tag` 指定公开标签，`Image`、`Palette`、`Frame` 指定图像。最多 32 个不同标签，多个命中徽章同时绘制，须各自留出偏移。`Offset=x,y` 默认以血条上沿中心为原点，填写 `HealthBar.BadgeAnchor` 后以单位中心加该偏移为原点，定位图像中心。 |
| 周期徽标 | 用 `When.Status` 读取实际状态周期，`Stages` 把整段时长等分，`Frames` 和 `Ticks` 配置每阶段内的图像数量与帧间隔。建筑可用 `Anchor=FootprintCenter`。见[伊文计时徽标](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/soviet.ini)。 |
| `[HealthDigits]` | 使用独立图像与色盘，`Green`、`Yellow` 和 `Red` 各指定数字起帧和分隔符帧。`Offset`、`Spacing` 和 `EdgeSpacing` 控制起点和数字步长。实战包需玩家启用数字血量，且仅在本方选中或悬停时显示。已有扩展 MIX 可直接使用。需要单独补图时，将 [Phobos 补充仓库的 digits.shp](https://github.com/Phobos-developers/PhobosSupplementaries/tree/develop/DigitalDisplayFont) 放入包内 `assets/`。缺图退回分格血条，见[真实配置](../../crates/engine-client/scenarios/skirmish-pack/visuals/hud/tactical.ini)。 |
| `[Pips:模板]` | `Image`、`Palette` 同上，`Offset` 从实体投影中心量到首格中心。`Slots` 为 1–64，默认 5。`Columns` 为每行上限，默认一行。`Spacing=x,y` 指定正数列距和行距。`EmptyFrame` 默认 0，填 `None` 时跳过空格。`FullFrames` 按模板采集循环的计数器顺序逐一列出满格帧号，也可用 `Counter` 指定单个已挂载的实体计数器。按各自上下限四舍五入，后列通道优先填充，合计不超过格数。默认只展示本方选中单位。`ShowOnHover=yes` 允许悬停，`IncludeAllies=yes` 包含可见盟友，敌方载荷始终隐藏。 |
| `[RallyLine]` | `Color=House` 或十六进制 RGB，另有 `FallbackColor` 和 `OutlineColor`。`DashLength`、`GapLength`、`LineWidth`、`OutlineWidth`、`FlagHeight`、`FlagWidth`、`PoleWidth` 使用投影像素，`PhaseStep` 控制每逻辑帧的相位步长。只有选中的本方工厂显示，起终点须可见。优先读取已设置的集结点，缺省时使用明确执行出厂集结的队列共有的 `RallyOffset`。 |

状态名支持 `Default`、`Select`、`Move`、`NoMove`、`Attack`、`ForceAttack`、`AttackMove`、`Guard`、`Deploy`、`NoDeploy`、`Enter`、`Capture`、`Repair`、`NoRepair`、`Sell`、`NoSell`、`Gather`、`Rally` 和主动滚屏的 `Coast`。滚屏触发键由 `hotkeys.ini` 的 `Scroll` 设置。`Abilities` 和 `DeniedAbilities` 分别声明可执行图案和点选工具不可执行时的图案，两者都用逗号分隔技能名。每个技能每种结果只允许一个绑定。`[Cursor:Ability.标识]` 为自定义片段，至少绑定一项技能。工程师修复用独立片段，和工具栏的修理按钮分开。图案本身不会创建命令。用名字引用的规则符号需设 `@PublicBinding=yes`。

可按需声明 `FogMove`、`MiniMove`、`MiniGuard`、`MiniEnter`、`MiniBlocked` 和 `Beacon`。`AttackFar` 依据当前合法武器对目标的射程预检，预览不提交命令。`[Cursor:状态]` 中 `MiniStart` 可指向同一资源的雷达片段，`MiniFrames` 为 1–256，默认 1。实战包另有 `CoastESW`、`CoastSW`、`CoastNSW`、`CoastNW`、`CoastNEW`、`CoastNE`、`CoastNES`、`CoastES` 等可滚动方向、`MiniDefault`、`MiniAttack` 等。放置图用 `PlaceImage` 和 `PlacePalette`。无权观察的目标不能借指针识别。见[光标绑定表](../../crates/engine-client/scenarios/skirmish-pack/visuals/hud/cursors.ini)。

### 放置预览

[战术反馈原稿](../../crates/engine-client/scenarios/skirmish-pack/visuals/hud/tactical.ini)由真实零售素材和离屏测试验证。下列字段放在同一个 `[TacticalFeedback]` 节中。

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/visuals/hud/tactical.ini -->
```ini
PlaceImage=place.shp
PlacePalette=palette.pal
PreviewFrame=LastBuild
PreviewOpacity=25
PlaceOpacity=25
PlaceWithPreviewOpacity=25
```

- `PreviewFrame` 缺省为 `Idle`。`LastBuild` 取覆盖主体、只播一次后隐藏的建造动画最高优先层的最后一帧。未配置该层时仍显示静止主体。
- 不透明度取 0–100。`PreviewOpacity` 缺省 50，0 关闭建筑虚影。`PlaceOpacity` 缺省 100，控制不画虚影时的格图。`PlaceWithPreviewOpacity` 仅在实际画出虚影时生效，缺省继承格图值。关闭用户偏好 `ShowPlacementPreview` 后仍能看到合法性格图。
- `PlaceImage` 和 `PlacePalette` 成对提供。格图第 0 帧表示可放，第 2 帧表示不可放。虚影不可拾取，落位仍由技能预检和提交判断。标准包 `extenginerules.ini` 填 75% 透明度，对应上例 25% 不透明度，格图的非透明像素最大 alpha 为 64。

布置语义取自 Phobos `docs/User-Interface.md`。实测用已落位的盟军实验室帧副本切为待放投影，核对虚影和真实建造末帧像素一致，原对局保持不变。

### 载客与弹药

`[Pips:模板]` 通过 `PassengerFrame` 选择载客显示，按需用 `PassengerFrame.乘客模板` 覆写帧号。槽数直接取 `Container.Capacity`。规则容器允许的容量为 1–256，载客 Pip 只支持 1–64。按容器顺序排布，按乘客实际占用容量填格，附着物不计入。此模式不再填写 `Slots`、`Counter` 或 `FullFrames`。可见性与计数器 Pip 共用。可直接查看[含入舱操作的 INI 回归](../../crates/engine-client/src/window/visuals/tactical_tests/feedback.rs)。

[单发弹药](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/aircraft.ini)采用计数器模式。`ORCA` 与 `BEAG` 通过 [YRAmmoRowStyle](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals/indicators.ini) 配置 `Counter=Flight_Payload`、`Slots=1`、`FullFrames=13` 和 `EmptyFrame=None`，补弹后恢复显示。矿车继续用采集路线的两种货物计数器。

[素材与画面验证](../milestones/m06-skirmish-acceptance.md)

<a id="tactical-feedback"></a>

### 指令、编队、名称与战术消息

在[战术反馈配置](../../crates/engine-client/scenarios/skirmish-pack/visuals/hud/tactical.ini)中查找 `[TacticalFeedback]`。不声明该节时，客户端不绘制这一组反馈。移动追加属于已有命令的输入方式，独立于是否显示连线。

| 字段 | 写法与效果 |
| --- | --- |
| `TargetLineTicks` | 逻辑帧数 0–900，默认 25，0 关闭。重新选中、调用编队或提交有效指令时显示当前目标。Shift 点空地追加移动，普通移动替换队列。经典布局左键下令、右键取消。改绑后按选择与下令动作执行。Shift 点单位仍按原有选择逻辑处理。 |
| `MoveColor`、`AttackColor` | 十六进制 RGB。默认绿线指向移动目标，红线指向攻击目标或攻击移动点。显示尚未执行完的命令点，不描绘寻路搜索结果。 |
| `GroupNumbers`、`GroupColor` | 默认 `yes` 和 `#FFE164`。选中或悬停时在本方实体血条左上方显示 1–9 和 0。多组按编组表顺序取首项。 |
| `Name.模板` | 填写单行名称，或用竖线分隔本地化键与后备名称。显式名称优先，依次查字符串覆盖表、CSF、后备名称。未写该键的产物复用侧栏中第一个关联生产按钮的本地化标签。两者都没有时跳过名称与相应消息。精简规则包须公开显式引用的模板。 |
| `HoverDelayMs`、`HoverDurationMs` | 各 0–60000 毫秒，默认等待 1000 毫秒、显示 10000 毫秒，时长 0 关闭。鼠标移出、目标更换、进入迷雾、隐藏或待放状态时立即失效。 |
| `MessageLines`、`MessageDurationMs` | 左上角保留 1–14 行，默认 6 行。每条保留 1–60000 毫秒，默认 8640 毫秒。超量淘汰最早消息，每行最多 111 个字符，按战术视口裁切。 |
| `Message.Ready`、`Message.Placed`、`Message.Lost`、`Message.Rejected` | 分别配置本方出厂、落位、损失的文字前缀和下令被拒时的完整提示。省略的事件不提示。前三项还要求能解析实体名称并在相应观察帧可见。静音时仍显示。 |

<a id="m7-feedback"></a>

### 分格血条与战术反馈

<a id="building-brackets"></a>

复用 [YR-Core 指示器预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals/indicators.ini)的 `YRMobileBarStyle` 或 `YRStructureBarStyle`。在 `[HealthBar:名称]` 中以 `Templates` 指定适用对象，`Slots` 指定总格数，`Spacing` 支持斜排。`Offset` 定首格，`BoardOffset` 定选中时的边框。`ShiftY` 统一移动血条、边框与编队标签，负数上移。`GroupOffset` 覆写编队号字形原点。血量向下取整，存活时至少一格。默认预设在 50% 及以下变黄、25% 及以下变红。

建筑预设使用 `BracketLevels=Collider`。同一个 `[HealthBar:名称]` 可以列出不同高度的建筑。每个模板按自己的占地和 `Collider.Height` 计算立体选框。高度须在 1 至 64 个地形高度层之间，每层 15 个逻辑像素，不足一像素的部分四舍五入。使用 `YRBuildingRoof` 时只需写 `BuildingRoof.Levels`。缺少合法高度会报告模板名。填写整数 `BracketLevels=1` 至 `64` 可独立指定选框高度，不改变碰撞体。

`Slots=Edge` 按左上边长度与斜向间距计算格数。此时 `Offset` 相对沿屋顶左端逆推一排后的起点，`GroupOffset` 相对最末格。血条、编队、军衔和载荷共用世界缩放。

以下字段属于[战术反馈配置](../../crates/engine-client/scenarios/skirmish-pack/visuals/hud/tactical.ini)中的 `[TacticalFeedback]`。模板、计数器、技能及区域须公开绑定。

| 字段 | 用途 |
| --- | --- |
| `Range.模板` | 半径、样式、触发列表以逗号分隔。正格数、`Area:名称` 或 `Ability:名称` 提供半径。样式为 `Sweep` 或 `Pulse`，触发可组合 `Select`、`Place`、`Aim`。放置预览同时标出直径范围内最近的己方同模板对象，按整格距离取并列项。隐藏、停用和待放对象不参加比较。 |
| `Amount.模板` | 计数器与来源用逗号分隔。选择 `Route`（路线交付）或 `Pulse`（周期收益）。`AmountInterval` 默认汇总 18 逻辑帧，`AmountTicks` 默认显示 75 个展示帧。`AmountCredit`、`AmountDebit` 分别着色。 |
| `RadarVisible`、`RadarSuppress`、`RadarDistance` | 分别指定显示帧数、同类告警抑制帧数和距离。`RadarRotationMilli` 和 `RadarColor` 控制旋转、颜色。 |
| `BaseAlertSuppress`、`CollectorAlerts` | 前者是基地同类告警间隔（0–3600 帧，默认沿用 `RadarSuppress`）。后者填写逗号分隔的采集者模板，和基地告警分别计时。 |
| `RadarDetectionColor`、`RadarDetectionDistance`、`RadarSiteColor` | 分别配置实际探测脉冲的颜色、去重距离（0–256 格）和公开设施颜色。实战青色用于已授权的反隐接触，黄色用于公开设施。 |
| `Message.Notice.标签`、`Message.Notice.标签.模板` | 根据已授权的 `Eff_Notify` 显示通知，匹配模板的文本优先。可使用 `字符串键\|后备文字`。 |
| `LocateNotice.标签` | 填写抑制半径和持续逻辑帧数，以逗号分开，各为 `0..65535`。同类通知在范围和时间内仅记录一次定位，任一为 0 时不抑制。玩家可用事件定位键回到该点，缺省为空格键。单独配置此项不产生雷达脉冲。 |
| `LocateEvent`、`RadarEvent` | 按已获授权的生成事件模板记录位置。仅需 Space 轮巡用前者，需要雷达脉冲用后者。实战核爆用 `LocateEvent=Superweapon_NukeBall`。 |
| `IntentLine` | 依次为线段、间隙（各 1–128 像素）、移动步长和亮度周期（各 1–60000 毫秒）。接收端有信号时才画，不公开目标句柄和完整路线。 |
| `ImpactWarning` | SHP、色盘、起帧、帧数（1–256）、每帧逻辑时长（1–36000），以逗号分隔。实战使用独立 `psiwarn.shp` 和 `anim.pal`，循环 0–14 帧。失去授权立即隐藏。 |
| `LineWidth`、`EndpointSize`、`ClickDurationMs`、`ClickStart`、`ClickEnd` | 指令线宽、端点尺寸和点击波纹的时长与起止半径。时长为零关闭波纹。 |
| `GroupX`、`GroupY`、`TipX`、`TipY`、`TipScale` | 编队号与提示位置，字号用百分比。`GroupColor` 控制编队字形和边框，`GroupFill` 定底色。`TipFill`、`TipBorder`、`TipText` 定义提示颜色。 |
| `TipOpacity`、`TipBlurHundredths`、`TipMaxWidth` | 提示底色不透明度 0–100，默认 100。模糊宽度以百分之一像素为单位，范围 0–200，默认 0。仅对半透明框后的画面生效。文字宽度为 0–4096 像素，0 表示可用视口宽度，长文字折行。 |

<a id="combat-feedback"></a>

<a id="欢呼与门层"></a>

### 欢呼动作

在 `[TacticalFeedback]` 用 `Cheer=Slot_Salute,300` 指定公开的 `[UiSlot:Slot_Salute]` 和同一玩家的最短逻辑帧间隔。由 [Cheer 热键](08-interface-and-controls.md#热键)或 `CommandAction(Cheer)` 发出可回放的界面信号。动作取步兵序列的 `Action.Cheer`。按 `CheerTicksByRate=2,2,3,3,4,5` 在开始时选择六档的每图帧数，缺省使用序列节拍。声音由 `[Event:Cheer]` 单独绑定。

同一玩家每帧只接收首个有效界面信号。仅在发令时可见且空闲的所属对象响应。移动、交战、易主或失去视野后不接续旧动作。信号不携带实体清单，不替换当前任务。见[实战声明](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini)和[中断与重放回归](../../crates/engine-client/src/window/visuals/animation/gestures/tests.rs)。

## 全局光照、关联标记与计时

[实战光照原稿](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/superweapons.ini)按 `[Lighting:优先级]` 声明活动配置，数值越大越优先。`When.GlobalTag` 与 `When.GlobalCounter` 二选一，后者要求全局计数大于零。每个配置独立解析，未填分量使用普通光照缺省值。最高优先级失效后立即采用下一项，全部失效时恢复 `[Lighting]` 或地图原色。重复优先级、越界、错误作用域和缺失符号都拒绝加载。逻辑只发布公共状态，视觉变化不触发伤害。

[战术反馈原稿](../../crates/engine-client/scenarios/skirmish-pack/visuals/hud/tactical.ini)用 `LinkTicks` 和 `LinkColor` 配置关系线。关系线要求两个端点均在观察包内。`When.Binding=Temporary` 和 `When.Binding=Permanent` 区分在场关联与永久标记。`OwnerLinkFrame` 与 `ExcessFrame` 在[容量格原稿](../../crates/engine-client/scenarios/skirmish-pack/visuals/hud/health.ini)中分别表示有效名额和额外关联。

`LinkRemap` 可采用阵营色，`LinkHeight`、`LinkLift`、`LinkSegments` 和 `LinkFlow` 控制终点高度、弧高、分段数和流动。`LinkFLH` 可在实体视觉上声明一个或多个局部挂点，参见[控制线原稿](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/yuri.ini)。`RangeVisibility` 约束范围提示的观察对象，`RangeDisabledTag` 在标签存在时关闭提示。`SelectionFlashTicks` 只设置选中反馈时长，不能改变选中和指令权限。

### 公开计时

在[规则](../../crates/engine-client/scenarios/skirmish-pack/rules/superweapons.ini)公开剩余时间，无需公开设施坐标。以下为已通过明文、挂载预设包、直接加载运行包测试的节选。

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/rules/superweapons.ini -->
```ini
[UiBinding:Nuke_Clock]
@PublicBinding=yes
Source=PublicTimer(NukeSpecial,1,NAMISL_Charge,NAMISL)
```

在[表现原稿](../../crates/engine-client/scenarios/skirmish-pack/visuals/hud/tactical.ini)按绑定名指定显示文字。此处为通过离屏验证的节选。

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/visuals/hud/tactical.ini -->
```ini
[TacticalFeedback]
ClockFormat=Percent
Clock.Nuke_Clock=Nuclear Missile
```

1. `PublicTimer` 按顺序引用技能、正整数重置序号和库存计数器。序号从 1 开始，取该技能已有的重置时长和对应自定义信号。库存必须属于技能费用，下限为 0，上限为正。计时绑定不写 `VisualSlot`。
2. 目标是技能自身时，第四项必填实体标签。符合标签的实体还须实际挂载该技能、事件和库存。派给玩家时省略第四项，使用玩家库存和全局信号。两种形式都不另外建立时钟。
3. 每个绑定每个在场玩家最多一条。运行中的时钟优先于暂停者，同状态取离就绪最近的一条。未放蓝图、已移除来源和被动玩家不计。公开读数不携带句柄或位置，和[本方支援栏](08-interface-and-controls.md#独立支援栏)的授权、显隐分开。
4. `Clock.绑定名` 最多 16 项。`ClockFormat=Time` 默认显示剩余分秒或 READY。`Percent` 显示向下取整的已完成百分比，最后一帧前不出现 100%。暂停附双竖线。标准包 `extenginerules.ini` 的 `SuperWeaponTimer.Percentage=true` 适用于六项公开战略技能。

原版公示参考 `src/super.cpp` 和 `src/tactical.cpp`。本包允许同类设施各自充能。[三路用例](../../crates/engine-client/tests/yr_core_equivalence/support/clocks.rs)覆盖双设施切电、取消较早就绪者、销毁、代际复用和被动玩家。离屏场景另核对五个本方支援图标只产生两条公开计时。

[← 技能、生产与经济](05-abilities-production-and-economy.md) · [说明书目录](README.md) · [音效与 EVA →](07-audio-and-eva.md)
