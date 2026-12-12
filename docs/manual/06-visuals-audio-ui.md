# 06 · 视觉配置、音频 EVA、UI 画布与 RTS 操控

表现层、音频与局内操控配置和仿真解耦。仅修改下列客户端 INI 时，规则与录像校验保持一致。`yr-sandbox` 可以按 `F5` 在当前帧重载 Atomic 配置。原版 INI 与旧地图内联规则属于外部离线迁移输入。 [迁移路线图](../roadmap.md#offline-migration)

---

## 1. 视觉配置 `visuals.ini`（`--visuals`）

### 最小示例（SHP / VXL / 步兵 / 效果）

```ini
[House:0]
Colors=d1f2ff,afe9ff,8cdafe,6dcafa,4fbaf1,36a8e5,2496d5,1883c3,1271ae,0f6199,0d5184,0c4170,0a355c,082a4a,071f38,051528

[Visual:HTNK]
Kind=VXL
Image=htnk.vxl
HVA=htnk.hva
VPL=voxels.vpl
Palette=unitubn.pal
Anchor=0,0
Idle.Facings=32
FireFLH.Retail120mmFire=150,0,100
Remap=House

[Layer:HTNK:Turret]
Kind=VXL
Image=htnktur.vxl
HVA=htnktur.hva
VPL=voxels.vpl
Palette=unitubn.pal
Facing=Turret
Pickable=yes
Remap=House
```

### 主要节与字段

| 节 / 字段 | 说明 |
| :--- | :--- |
| `[House:0..31]` | `Colors`：16 个十六进制 RGB 色阶，用于单位重映射与小地图阵营代表色（省略使用内置 32 色表） |
| `[Visual:模板]` / `[OptionalVisual:模板]` | `Kind=VXL \| SHP`、`Image`、`Palette`（可用 `{ext}` / `{theater}` 占位符匹配战区，如 `unit{ext}.pal`）、`HVA`、`VPL`（VXL 必填 HVA，可选 VPL 法线表）、`Anchor=x,y`、`Remap=House \| None`、`Alpha`（`0..1` 或 `0%..100%`）、`Optional=yes`（`[OptionalVisual:*]` 允许规则中缺少对应模板时跳过；`Optional=yes` 允许缺少素材时跳过）、`Shadow=yes`（SHP 偶数帧后半段阴影）、`DepthMode=Vertical \| Flat \| Ground \| Building`（建筑结合 `BUILDNGZ.SHA` 与可选 `ZShapePointMove`）、`Pickable=yes \| no`（默认 `yes`）、`PickThrough=yes \| no`（默认 `no`）、`PendingBlueprint=Show \| Hide`（默认 `Show`；设为 `Hide` 时隐藏待放蓝图实体并仅在放置模式下由客户端在光标处渲染 0.5 透明度、不可选中、绕过黑幕涂黑的半透明预览；合法原色、占地非法红染） |
| `[Layer:模板:部件]` | 配置附加视觉层、`Facing=Body \| Turret`、`Order=Behind \| Above`、`Pickable=yes \| no`、`DepthOffset=±256`（相对主件 `DepthBias` 偏移，与直接指定 `DepthBias` 互斥）、`Blueprint=Show \| Hide`（默认 `Hide`）、`Recoil.Distance`（`1..=256`，默认 `24`）/`Recoil.Ticks`（`1..=256`，默认 `3`）。建筑动画可为同一槽配置多个状态候选（每模板最多 64 层，不接受 `Alpha`、`FireFLH`、`FireBeam`、`PendingBlueprint`、`InfDeath`、`Particle`、`Smudge`）。 |
| `Connectivity.*` | 仅限单格接地主 SHP 视觉的围墙自动拼段：`Connectivity.Group`（组名，必填后两键才可用）、`Connectivity.DamageStages`（默认 `1`）、`Connectivity.Start`（默认 `0`）。 |
| `[Sequence:名]` | 步兵/SHP 帧布局 `Idle.*`、`Move.*`、`Fire.*`、`InfDeath.*`。配置 `Start`、`Facings`、`Stride`、`Frames`、`Ticks`。主视觉可用 `DeathWarhead.弹头名=序列名` 按致死弹头切换死亡动画。 |
| 亚帧、抖动与隐形 | `BodyTurnPerTick`（VXL 默认 `4096`，设 `0` 即时转向）、`ImpactShake=0..=4`（默认 `0`，重型命中微震像素）、`CloakFade`（引用渐隐/显形标签与帧数） |
| 地面 VXL 微动效 | `HullRockScale`、`HullRockDamping` 为 `0..=1`。`TurretReturnDelayFrames` 为逻辑帧数（`u16`），`TurretReturnRate` 为每帧朝向量（`0..=32768`，一圈为 65536）。四项缺省为 `0`，摇晃强度与炮塔归位速度分别决定是否开启。 |
| 开火与粒子提示 | `FireFLH.<Ability>=F,L,H`、`FireBeam.<Ability>=yes`（3 帧光束）、`Particle.Trigger/Count/Ticks/Speed/Color`（`Trigger` 支持 `WeaponFired`、`ProjectileLaunched`、`ProjectileArrived`、`DamageApplied`、`EntityDestroyed`、`UnitProduced`、`BlueprintPlaced`——注意 `audio.ini` 的 `[Cue:*]` 对应写法为 `ProjectileLaunch` / `ProjectileArrival`；数量 1..16、寿命 1..600、速度 1..256） |
| `[Meter:UiSlot名]` | 将 `[UiSlot:名]` 的世界空间血条/计量条颜色覆盖为 `Color=Blue \| Red \| Green \| Yellow \| White` |
| `[ResourceVisual:资源]` | 瓦片矿石视觉：`Image`、`Palette`、`Anchor`、`Start`、`Frames`、`DepthMode=Flat \| Ground \| Vertical`、`DepthBias`（默认 `12`）、`Shadow=yes \| no` |
| `[VisualEffects:名]` | 状态染色 `Tint.Tag`/`Tint.Color`/`Tint.Strength`；渐淡战斗光 `Light.Trigger`/`Radius`（leptons，256=1 格）/`Ticks`/`Color`/`Intensity`（百分比，0–200，默认 25），与地形和实体共享光照网格；物理抛物碎片 `Debris.Trigger`/`Visual`（须为 `Remap=None` 的 VXL）/`Count`/`Ticks`/`Speed` |

`[Visual:名]` 可选 `Flash.Trigger`、`Flash.Color`（RGB 十六进制）、`Flash.Ticks`（1–120）和 `Flash.Strength`（1–100 百分比），在可见事件位置触发战术视野闪光，底色随时间衰减。可选 `Flash.PulseColor` 启用一次额外的高光脉冲：`Flash.PulseAt` 为起始帧（默认 0）、`Flash.PulseTicks` 为脉冲帧数（默认 1）、`Flash.PulseStrength` 为百分比（默认 100），起始帧与帧数之和不得超过 `Flash.Ticks`。例如暖色底光配 `Flash.PulseColor=FFFFFF` 会在首帧先闪白；蓝色底光配 `Flash.PulseAt=2` 可在第三帧闪亮。可选 `Trail.Color`、`Trail.Ticks`（1–120）、`Trail.Width`（1–16）和 `Trail.Spacing`（1–1024 leptons）为该实体的运动轨迹配置渐淡线条。两组键均缺省关闭；轨迹与战斗光受观察者视野约束。这些是客户端表现配置，不改变仿真。

### 程序光束与地表染色

`[BeamVisual:名称]` 声明 `Kind=Electric|Laser|Radiation`。在主视觉 `[Visual:模板]` 用 `FireEffect.<Ability>=名称` 绑定已装配技能。光束沿 `FireFLH` 与开火事件目标投影，同一技能只接受一种光束绑定。`Ticks` 为 1–600 个逻辑帧，`Width` 为 1–16 个原始投影像素，`Segments` 为 1–32 段，`Amplitude` 为 0–512 个投影像素。

- `Electric` 用 `Strands` 设置 1–8 股，缺省 3 股。`Color` 和 `CoreColor` 分别控制外股和光芯。
- `Laser` 用 `InnerColor` 和 `OuterColor` 设置双芯与外晕。可用 `OuterSpread` 设置外晕每通道的亮色波动范围。分段折点按表现事件确定，光束随寿命收窄和淡出。
- `Radiation` 用 `Color` 和 `CoreColor` 设置波束颜色。可选 `GroundRadius`（1–8 格）、`GroundTicks`（1–3600 帧）、`GroundColor` 与 `GroundOpacity`（1–100%）在目标附近逐格染色，颜色按距离和寿命衰减，受坡面和观察者迷雾遮罩约束。省略半径时只有波束。 [遭遇战包配置原稿](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini)

### 地表动画与痕迹

- `[TerrainAnimation]` 的 `WaterCycleStart` 和 `WaterCycleEnd` 是包含端点的 `0..=255` 色板索引，`WaterCycleTicks` 是正整数，每一步以标称 15 Hz 的客户端时钟计数。省略该节时水面静止。只有带 Water TMP 索引的瓦片参与轮转，保持同一地形绘制批次。
- `[SmudgeVisual:名称]` 的 `Images` 按从浅到深列出 1 至 16 个 SHP 文件，每个文件使用第 0 帧。用 `Palette` 指定色板，`Anchor=x,y` 指定画布锚点，文件名可用 `{ext}` / `{theater}`。在 `[Visual:模板]` 用 `Smudge.Art=名称` 共享图库，用 `Smudge.Trigger` 与 `Smudge.Ticks` 指定事件与寿命，`Smudge.Width`、`Smudge.Height` 各取 `1..=8` 格；无可用图库时的纯色回退痕迹还可用 `Smudge.Radius`（`1..=125` leptons，默认 `36`）与 `Smudge.Color`（RGB 十六进制，默认 `282018`）。相同图库的同格后续事件推进阶段，最后一阶段封顶。未绑定或缺少所需素材时沿用纯色痕迹。
- 遭遇战包实际编译原稿开启 `240..=246` 色位循环，并绑定 AP、HE、FlakTWH 弹体到达及建筑、载具销毁的 SHP 痕迹。局部贴地深度和迷雾仍按地图格处理。 [遭遇战包配置原稿](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini)

### 地图覆盖物

`[MapOverlayVisual:名称]` 将已有地图覆盖物的名称绑定到表现资产：`Image`、`Palette`、`Anchor`、`Start`、`Frames`、`DepthMode`、`DepthBias` 沿用资源素材定义。静态覆盖物以地图数据字节选择零基帧，超出声明范围的帧不绘制。已由资源账本或实体负责的记录不重复绘制。无绑定或可选素材缺失时不绘制该覆盖物。表现不会修改占格或实体状态。[遭遇战包配置原稿](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini)

表现对照了 `vera-mod-base` 的 `src/map/lighting.rs`、`src/render/overlay_atlas.rs`、`src/app/presentation/instances/overlays.rs`：普通灯光的默认值、按高度变化和 RGB 分离，普通覆盖物的逐格数据帧与世界深度。Atomic 使用自己的连续浮点表现计算；未声明复刻零售整数舍入、桥梁特殊绘制、矿石贴图选择或动态照明效果。静态测试覆盖地图指纹不变、帧选择及动态实体去重；可选 GPU 测试验证前景遮挡，可选零售测试验证 Alamo 的 CAFNCP 数据帧与素材可读取。
### 地图光照与对象阴影

- Atomic `visuals.ini` 的 `[Lighting]` 用 `Ambient`、`Ground`、`Level` 决定各格亮度，用 `Red`、`Green`、`Blue` 调整颜色。两路值在材质着色时合成。数值范围为 `-2..=2`，`Ambient` 和三个颜色通道默认 `1`，`Ground` 和 `Level` 默认 `0`。该节存在时完整覆盖地图光照；省略时使用既有零售地图导入的 `[Lighting]` 表现参数，地图也缺少该节时保持中性白光。地图参数夹限在 `-2..=2`；地图节存在但键缺失时，`Ambient` 与 RGB 默认 `1`，`Ground` 默认 `.05`，`Level` 默认 `.008`。局部光源和对象附加亮度仍可单独配置。这些参数不进入仿真或录像哈希。
- `visuals.ini` 中的 `[Illumination:模板]` 可用 `ExtraLight` 调整对象自身亮度，范围为 `-2000..2000`，单位为千分之一。`AirborneSteps=yes` 让空中对象按每两级离地高度叠加一次 `Level`。`LightVisibility` 指定 `0..8192` leptons 的光源半径。`LightIntensity`、`LightRedTint`、`LightGreenTint`、`LightBlueTint` 的范围均为 `-2..2`，贡献随距离衰减。沙盒原稿包含可操作的灯光配置。 [yr-sandbox 的 `visuals.ini`](../../crates/engine-client/scenarios/yr-sandbox/visuals.ini)
- `Shadow=yes` 读取 SHP 的后半帧，或从 VXL 的 HVA 第 0 帧投影。`ShadowIndex` 选择体素分节，`ShadowOffset=x,y` 以像素平移 VXL 阴影，各轴支持 `-256..=256`，默认 `0,0`。`NoShadow=yes` 关闭对象阴影。步兵可用 `ShadowImage=INFSHDW.SHP` 和 `ShadowFrame=1` 指定升空时使用的独立遮罩。地面 SHP 设置 `Shadow=yes` 后优先绘制有效配对阴影，并在配对帧为空时使用显式配置的独立遮罩。弹体影以地面为锚点，仅在其余高为正时显示。
- Atomic `visuals.ini` 使用 `[TerrainShadow:名称]` 声明地形投影。`TileIndex` 匹配当前地图已导入的瓦片索引 `0..=65534`，同一索引只配置一次。`Image` 是 `.shp` 遮罩素材名，`Frame` 是零基帧号，`Offset=x,y` 是从投影格到受影格的格偏移，每轴允许 `-8192..=8192`。四个字段均为必填。配置错误带源文件行号。资源覆层可在 `[ResourceVisual:资源]` 用 `Shadow=yes` 读取与成长阶段对应的 SHP 后半帧。 [地形阴影合成测试原稿](../../crates/engine-client/tests/fixtures/terrain-shadow.ini)

### 移动精灵与地形遮挡

- VXL 内部仍用体素深度光栅化。世界深度默认用 `DepthMode=Vertical` 的底部扫描线，每向上三行递减一个深度单位。同一移动实体的主件和附着件以主件真实底边为共同参考。SHP 的 `DepthMode=Vertical` 使用同一规则。`DepthBias` 在 VXL 和 SHP 上均可设置。
- 地形、建筑和静态覆盖物写入硬件深度。具移动定义的精灵只测深度，按实体世界 Y 和同实体的层序绘制，附件继承主体的深度写入行为。CPU 拾取沿用相同顺序与深度。
- 地面移动型主视觉可用 `SlopeDepthBias`、`CliffDepthBias`（`-256..=256`，默认 `1`）和 `CliffDepthHeight`（`1..=32767`，默认 `4`）微调坡面与崖脚的测试深度（`[Layer:*]` 未单独覆写时继承主视觉）。崖脚检测沿东南方向检查第一、第二格的高度差。
- `[ResourceVisual:*]` 的 `DepthBias` 缺省为 `12`；遭遇战包对 `OreField` 与 `GemField` 显式设为 `0`，避免矿石挡住同格移动单位。素材包作者可按各自图片的锚点和深度选择其值。

### 战争迷雾、建筑残影与雷达

规则 INI 的 `[FogOfWar]` 控制启用、视野地形模式、盟友共享和房主雷达权限。`visuals.ini` 的同名节负责画面。启用迷雾后，视线内的地格呈正常亮度，探索过的雾格保持地形轮廓，未探索地格使用黑幕色。`Mode=ShroudOnly` 的战术地图保留已探索地格的亮度。更换表现样式时，规则始终按观察方格网判断敌方实时视野。 [视野与雷达规则](02-entities-and-world.md#5-战争迷雾和雷达条件)

| `visuals.ini` 字段 | 默认值 | 用途 |
| :--- | :--- | :--- |
| `ShroudColor` | `000000` | 六位十六进制 RGB，黑幕内部和边缘的合成颜色 |
| `FogOpacity` | `0.5` | `0..1`，探索过的雾格的压暗强度 |
| `ShroudImage` | 省略 | 使用资产源中的二进制 SHP 覆盖程序化黑幕边缘，可填 `SHROUD.SHP` |
| `FogImage` | 省略 | 使用资产源中的二进制 SHP 覆盖程序化迷雾边缘，可填 `FOG.SHP` |
| `RadarOfflineColor` | `101820` | 六位十六进制 RGB，雷达离线小地图的休眠色 |

该节采用严格校验。两个素材字段接受二进制 `.shp` 名称，声明后须能从当前资产源解码。省略素材或素材缺少当前方向的帧时，使用程序化边缘。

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

### 素材发现与步兵动作

- 在 `[VisualAssets]` 用 `SelectedProfile=名称 | Auto` 选择 `[AssetProfile:名称]`（或由客户端按地图战区自动选择），可选 `FallbackProfile` 指定回退档案；`[AssetProfile:名称]` 按需声明 `Extension`、`Second` 和 `FallbackSecond`。SHP 视觉可用 `ImageDiscovery=Extension`、`Letters` 或 `Both` 依次尝试特化名、已配置的备用第二字符及原始 `Image`，第一个存在的素材负责加载和报错。省略 `ImageDiscovery` 时直接使用 `Image`。
- VXL 主体声明 `Image`，可用 `VoxelParts=yes` 发现同主干名的 `TUR` 炮塔及 `BARL` 炮管。用 `Alternate.Tag` 绑定现有实体标签，选择 `WO` 替代体素。启用任一发现选项时，可省略与主体同名的 `HVA`。各部件使用成对的 VXL/HVA，自动炮塔和炮管使用独立的单帧布局。
- `[Sequence:名称]` 支持 `Action.<动作>.Start`、`Frames`、`Stride` 和 `Ticks`，用于步兵的 42 种命名动作。`FacingCount` 可选 `8` 或 `32`，`FacingMap` 可显式给出 32 个方向对应的帧组。`Stride` 可小于 `Frames`，相邻方向可以重叠。`Stride=0` 使所有方向共用帧组。
- 地面步兵按当前占用表面的水域类型选择游泳、涉水待机、涉水攻击和涉水死亡的动作。新动作缺省时保留适用的手写动作回退。`ActionTag.<动作>` 在主视觉上绑定现有实体标签，用于作者定义的其他动作切换。 [支持的动作名](../../crates/engine-client/src/visuals/config/infantry.rs)

### 建筑主体、地基与状态槽

- `DepthMode=Building` 的 SHP 主体默认限制在前半区，单帧素材使用唯一一帧。为只有正文帧的自制 SHP 可显式设置 `BodyHalf=no`。地基沿 X 方向宽度超过七格时跳过 `BUILDNGZ.SHA` 遮罩。`FrameSync=Body` 从主体读取帧，适用于单朝向或即时转向的主体。素材缺少对应彩色帧时省略该层和阴影。
- `[Layer:模板:部件]` 可为同一 `Slot` 声明候选，用 `Priority` 选择可见候选。每模板最多 64 层，计入自动生成部件。用 `When.HealthAtMost` 和 `When.HealthAbove` 在黄血阈值两侧切换屋顶门与地面门的图像或帧。状态条件可组合 `When.Tag`、`When.NotTag`、健康百分比和所属阵营的计数器比较。
- `Role=ReplaceBody` 用入选层替换主体，可配 `Playback=Once` 做建造和部署，或用 `Playback=Reverse` 表达变卖。`Pause.Tag` 或 `Pause.OwnerCounter` 与 `Pause.OwnerBelow` / `Pause.OwnerAtLeast` 可保持当前动画帧，条件结束后继续播放。门、地基、火焰与驻军表现各用作者声明的素材和状态。
- `Playback=OnceThenHide` 选择 `When.Replaces=<模板名>` 或 `When.Event=BlueprintPlaced` 作为起播条件。前者需收到观察者有权获知的已提交变形事件，并按旧模板和新句柄匹配，可用于带格偏移的展开。后者用成功落地的实体句柄匹配。播放期间暂隐常驻附件，播完回到常态主体。切换观察方或建筑重新进入视野时显示常态主体。 [遭遇战包施工配置原稿](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini)
- **沙盒手测**。在 `yr-sandbox` 选中建造车并按 `D` 部署，再在沙盒侧栏点击 `Toggle Low Power`。建造场上方应显示小标记，再点一次应消失。示例读取所属阵营的供需计数器。屋顶门、地面门、地基帧同步和替换动画另用合成素材验收。 [沙盒视觉原稿](../../crates/engine-client/scenarios/yr-sandbox/visuals.ini)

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

---

### 战术光标、军衔、载荷与集结点

两个预设包的 `visuals.ini` 都包含光标和集结线。完整可编译示例见 [skirmish-pack](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini)，其中还接入了军衔和矿车载荷。所有样式都由客户端读取。

| 节 | 字段与行为 |
| --- | --- |
| `[CursorAssets]` | 共用 `Image` 和 `Palette`。单个光标也可成对指定这两个字段。 |
| `[Cursor:状态]` | `Start` 为零基帧号，`Frames` 为 1–256，`Ticks` 为每帧持续的 16 ms 单位数，后两项默认 1。切换状态从首帧开始。`Hotspot=x,y` 每轴可填非负像素、`Center` 或 `Far`（画布远边）。热点按窗口物理像素计算。未绑定、资源缺失、帧或热点无效时显示系统指针。 |
| `[Badge:名称]` | `When.Tag` 指定公开标签，`Image`、`Palette`、`Frame` 指定图像。最多 32 个不同标签，只绘制首个命中的徽章。`Offset=x,y` 以血条上沿中心为原点，定位图像中心。 |
| `[Pips:模板]` | `Image`、`Palette`、`Offset` 同上。`Slots` 为 1–64，默认 5。`Columns` 为每行上限，默认一行。`Spacing=x,y` 指定正数列距和行距。`EmptyFrame` 默认 0。`FullFrames` 按模板采集循环的计数器顺序逐一列出满格帧号，也可用 `Counter` 指定单个已挂载的实体计数器。按各自上下限四舍五入，后列通道优先填充，合计不超过格数。只展示本地选中单位的载荷。 |
| `[RallyLine]` | `Color=House` 或十六进制 RGB，另有 `FallbackColor` 和 `OutlineColor`。`DashLength`、`GapLength`、`LineWidth`、`OutlineWidth`、`FlagHeight`、`FlagWidth`、`PoleWidth` 使用投影像素，`PhaseStep` 控制每逻辑帧的相位步长。只有选中的本方工厂显示，起终点须可见。优先读取已设置的集结点，缺省时使用明确执行出厂集结的队列共有的 `RallyOffset`。 |

状态名支持 `Default`、`Select`、`Move`、`NoMove`、`Attack`、`ForceAttack`、`AttackMove`、`Guard`、`Deploy`、`NoDeploy`、`Enter`、`Capture`、`Repair`、`NoRepair`、`Sell`、`NoSell`、`Gather`、`Rally` 和 `ScrollN` 起顺时针八方向。滚屏使用 `hotkeys.ini` 的 `EdgeScroll`。可选 `Abilities` 以逗号分隔已公开的技能名，在已有施法选目标阶段切换图案。每个技能只能绑定一个光标。图案本身不会创建命令。用名字引用的规则符号需设 `@PublicBinding=yes`。

## 2. 音频与 EVA 调度 `audio.ini`（`--audio`）

```ini
[Audio]
Limit=16
EVAQueue=4
PowerCounter=PowerSupply
PowerDemandCounter=PowerDemand

[Sound:TankFire]
Sounds=$vgriatta $vgriattb $vgriattc
Control=random
Duration=8
Limit=3
Priority=High
Dedup=yes

[Cue:Weapon:TankShot]
Sound=TankFire
```

- **素材来源**：支持配置所在目录相对路径 `.wav`，或已加载资产源（`.mix` / `audio.bag`+`audio.idx`）逻辑名；解码支持 8/16 位 PCM 与块式 IMA ADPCM（单声道/立体声）。
- **`[Audio]`**：`Limit`（普通并发上限，默认 32、最大 256）、`EVAQueue`（排队上限，默认 16、最大 64，0 仅空闲即播）、`PowerCounter` / `PowerDemandCounter`（关联 `LowPower` 事件）、`StartupMusic=<Sound名>`（开局播放单曲一次，与 `[MusicPlaylist]` 互斥）。
- **`[Sound:名]`**：`Asset` 或多条 `Sounds`（最多 64），`Duration`（必填正整数逻辑帧，用于普通音效和 EVA 的调度，播放列表按实际采样长度换曲），`Control=random|all`，`Limit`（默认 1）、`Cooldown`（帧，默认 0）、`Priority=Lowest|Low|Normal|High|Critical`、`Dedup=yes|no`、`Channel=Effect|EVA|Music`（默认 `Effect`）。
- **事件映射**：`[Cue:<事件>:<对象>]`（`Weapon` 填 Ability 名，`ProjectileLaunch`/`ProjectileArrival`/`EntityDestroyed`/`DamageApplied`/`UnitProduced`/`BlueprintPlaced` 填实体模板名）；`[Event:Select|Move|Attack:<模板名>]`（支持不带模板名全局回退）、`[Event:Cloak|Decloak:<模板名>]`（必填 `Tag=<标签名>` 触发隐形/显形语音），以及 `Building`、`Ready[:<模板名>]`、`Funds`、`LowPower`、`BaseUnderAttack`。
- `[Event:MoveStart:<模板名>]` 的 `Sound` 指向一个 Effect 音效。在连续观察中，对象从静止开始水平位移时播放一次，持续移动期间保持静默，下次起步可以再次播放。`[Event:Move:<模板名>]` 仍用于接收移动命令的语音。
- `[AnimationSound:动画名]` 在动画首次出现和结束时用 `Start`、`Stop` 触发已有的 `[Sound:名]`。两个字段可以只配置其一，声音沿用场景的并发和调度规则。

### 播放列表、视口声像与阵营播报

可直接编译的配置见 [遭遇战音频原稿](../../crates/engine-client/scenarios/skirmish-pack/audio.ini) 与 [设置浮层](../../crates/engine-client/scenarios/skirmish-pack/ui-layout.ini)。这两份配置由包测试读取。

- `[MusicPlaylist]` 用 `Tracks` 按顺序列出 1–256 个声音名，逗号分隔。每项必须声明为 `Channel=Music` 且只有一个素材。`Loop=yes` 为默认值，设为 `no` 则末曲播完停止。声音名未定义时编译报错。启动时跳过缺失、解码失败或超出缓存预算的素材并输出诊断，全部不可用时保持静音。音乐解码缓存为 96 MiB，效果音与 EVA 共用独立的 32 MiB。同一音乐素材重复引用只解码一次。
- CnCNet 的 `SoundVolume`、`VoiceVolume`、`ScoreVolume` 分别初始化 FX、EVA、Music。设置浮层的三个滑块独立调节当前播放音量，范围 0–100%。本地暂停保留曲目和采样位置，继续时接着播放。`--mute` 启动时所有通道静音，主动拖动音乐滑块可开启音乐。没有可用输出设备时可继续游戏。
- `[Audio]` 的 `SpatialRange` 取 1–1024，默认 10，单位为投影瓦片宽度。带位置的 `Effect` 在战术视口内不做距离衰减。超出后以水平越界距离和两倍垂直越界距离的较大值线性衰减，增益低于 5% 即裁切。声像按水平偏移除以视口全宽计算，远侧声道最多降低 `PanLimit`（百分数 0–99，默认 85）。移动镜头会更新在播音效。EVA、音乐与无坐标提示始终保持原声像。
- 在 `[Event:Building]`、`[Event:Ready]`、`[Event:Ready:<模板>]`、`Funds`、`LowPower`、`BaseUnderAttack` 等提示节内保留 `Sound`，可用 `Side.5..8` 或 `Side.1,3,7..9` 作为键指定另一个声音。两端均含，编号为非负 32 位整数，同节内不得重叠。默认值和覆写必须都是 EVA。先选择模板节，缺少模板节才查全局节，再按观察方的 Side 匹配，未命中使用该节的 `Sound`。

### 字符串本地化（`--strings` / `--csf`）
- `--strings <INI>` 读取 UTF-8 `[Strings]` 表；`--csf <PATH>` 读取 RA2/YR 二进制 `.csf` 表；侧栏 `LabelKey` 优先查本地化串，缺失回退 `Label`。

---

局内武器表现对照：只读核对 `vera-mod-base: src/sim/combat/combat_weapon.rs` 的武器选择与 FLH 关联、`src/sim/combat/world_fire.rs` 调用 `src/sim/combat/fire_coord.rs` 生成发射坐标，以及 `src/app/presentation/fire_effects.rs` 消费武器波形。参考路径显示一次开火的弹体、炮口动画与声音使用相关开火位置；Atomic 的验收范围是按同一 Ability 绑定 FLH、光束、动画和声音，验证朝向、目标及多技能绑定隔离。

## 3. 纯 INI 局内画布 `ui-layout.ini` 与侧栏 `sidebar.ini`

窗口通过 `--ui-layout` 加载声明式画布（内置两套开箱预设：[现代矢量预设](../../crates/engine-client/src/window/hud/ui-modern-default.ini) 与 [YR 经典美术预设](../../crates/engine-client/src/window/hud/ui-yr-classic.ini)）：

- **布局入口 `[UiLayouts]`**：`Side<N>` 以非负 32 位整数索引选择本地玩家布局，未配置的索引用 `Default`。CnCNet 传入国家编号，示例包以 `Side5` 至 `Side8` 选择苏联布局。`ScaleMode=Fit|Integer|Fixed` 与 `FixedScale`（百分比）控制缩放。整数模式可配置 `IntegerMinViewport=宽,高`，较小窗口使用适配该尺寸的倍率，其他窗口保持整数缩放。
- **节点树**：`[UiLayout:名]`（`Roots`、`Width`、`Height`）组合 `[UiRegion]`、`[UiContainer]`、`[UiWidget]`；`Type=Tactical` 为战术地图视口。
- **几何与流式排版**：`X`、`Y`、`W`、`H`（可填 `Fill`）、`Dock`、`Anchor`、`Flow`、`FlowColumns`、`Gap`、`Padding`、`Clip`、`Floating`、`Z`、`AfterGrid` / `AfterGridReserve`。
- **交互控件与图像**：
  - `Type=SlotGrid` 绑定 `Panel=Active|名`，支持 `RowChrome`、`ClockOverlay`、`HoldBadge`、`VisibleWhen=Condition(名)`、`TimerStatus=状态名`、`Action=RequestAbility|SwitchPanel|ToggleOverlay|CommandAction|ScrollSlotGrid`（`Optional=yes` 允许在当前规则或侧栏未定义该名时静默禁用而非报错）。
  - `CounterText` 用 `Value=MatchTime|Counter(名)` 和包含 `{value}` 的 `Format`、`Align=Left|Center|Right`、`VAlign=Top|Center|Bottom`、`TextScale`。可选 `Compare=Counter(名)` 提供 `{other}`，两个计数器都可读且主值小于比较值时使用 `BelowColor`（RGBA）。
  - `CounterBar`（可选 `Orientation=Horizontal|Vertical`、`Segments`、`ScaleMax`、`Reserve`、`Supply`/`Demand` 或 `Counter`/`Max`、`EndAtGrid`、`TrackFrame`/`SupplyFrame`/`ReserveFrame`/`DemandFrame`/`ArtHeight`/`TileHeight`）、`PanelTabs`、`Minimap`、`Overlay`（支持 `Modal`、`Escape`、`InitiallyOpen`）、`Slider`（`Target=FxVolume|EvaVolume|ScoreVolume`、可选 `Label`、`Min`、`Max`、`Step`）、`SidebarReadout`（`FallbackMoney/Supply/Demand`；`HintsOnly=yes` 只显示放置、选目标和操作反馈）。
  - `Minimap` 支持 `DisabledWhen=Condition(名)`。禁用或离线时，`Mask` 在组件外框绘制。可选 `ContentInsets=左,上,右,下` 按逻辑像素缩进在线小地图的绘制和拖动范围，默认四边为 `0`。缩进耗尽内容区时，小地图没有可拖动区域。
  - `[UiImage:名]`：`Archive`、`Image`、`Palette`、`Frame`、`HoverFrame`、`PressedFrame`、`DisabledFrame`、`Mode=Image|TileX|TileXInset|TileY|NineSlice|SplitStretchX`（`Insets=左,上,右,下`）、`Tint=r,g,b,a`、`FallbackColor=r,g,b,a`、`LabelMode=Fallback`。

只读参考 `vera-mod-base: src/app/presentation/sidebar_render.rs`、`src/ui/sidebar/sidebar_view.rs`、`src/app/presentation/layout_parts.rs`、`src/app/presentation/sidebar_gadgets.rs`、`src/ui/sidebar/frame.rs` 和 `src/render/batch.rs`：侧栏坐标用于绘制与命中，实例 alpha 控制不透明度；页签、滚动、网格与交互由表现层组织。Atomic 自动回归检查分组、具名网格、页签切换、缺失名称诊断和重载后的选中面板。

离线雷达只读参考 `vera-mod-base: src/render/sidebar_chrome.rs`、`src/render/radar/anim.rs` 和 `src/app/presentation/render/build_instances.rs`：普通雷达离线使用阵营素材第 0 帧，在线使用第 32 帧。Atomic 的验收范围是切换时显示或移除离线图像，及无素材回退；不包含开关动画的逐帧还原。

### 侧栏 `sidebar.ini`（`--sidebar`）
- `[Sidebar]`：`Width`、`TabHeight`、`Columns`、`Gap`、`RowHeight`、`Font`（也可用 `VERA_UI_FONT` 环境变量覆盖）。
- `[PowerMeter]`：`SupplyCounter`、`DemandCounter`；`[Resource:名]`：`Counter`、`Label`/`LabelKey`。
- `[Panel:名]`：`Context=House|Entity`、`TacticalTab=Structure|Defense|Infantry|Unit`。画布的具名网格和 `SwitchPanel(名)` 引用这里的名称；面板分组由客户端维护，规则中的 `[UiButton:名]` 仍提供排序和显隐/启用条件。
- 带 `TacticalTab` 的 House 生产面板可选 `RequireItems=yes`。没有可见项目、关联订单或待放蓝图时，该页签禁用。配置画布按钮的 `DisabledFrame` 可为此状态指定贴图帧。
- `[Button:名]`：`Panel`、`RuleButton`、`Ability`、`Action=RequestAbility|PreviewBlueprint`、`TacticalAction=Deploy|Repair|Sell`、`Cameo`（读取 `cameo.pal` 60×48 图标）、`TimerStatus`、`Label`/`LabelKey`。左键排队/恢复，**`Shift+左键`** 批量排队（最多 5 次），**右键**暂停进行中订单、**再右键**取消退款。

---

## 4. 默认 RTS 操控与自定义热键 `--hotkeys`

- **经典鼠标**。左键选中、左拖框选。选中后左键点地移动、点敌军攻击、点可采资源采集、再点能部署的自身部署。选中工厂后左键点地设置集结点。Shift 点单位切换选中。战场右键先退出当前工具，无工具时取消选择，右拖只平移。雷达打开后，左键下令，无可下令选择时定位镜头，右键定位镜头。
- **可选右键下令**。显式指定 `--right-click-orders` 后，普通左键选择，双击同类选择，右键下达上下文命令。小地图普通左键定位，右键下令。两种布局都用左键确认显式目标和放置，滚轮缩放，方向键平移，Shift 加速。

| 功能 | 默认按键 | `[Hotkeys]` 覆盖键名 |
| :--- | :--- | :--- |
| 停止 / 就地警戒 / 散开 | `S` / `G` / `X` | `Stop` / `Guard` / `Scatter` |
| 部署 / 维修 / 变卖 / 巡逻草稿 | `D` / `K` / `L` / `Z` | `Deploy` / `Repair` / `Sell` / `Route` |
| 四大侧栏页签 | `Q` / `W` / `E` / `R` | `Structure` / `Defense` / `Infantry` / `Unit` |
| 选屏内/全图同类 / 回基地 / 跳事件 | `T` / `H` / `Space` | `SelectType` / `Home` / `Event` |
| 拖线 / 方阵编队 & 锁定队形 | **`F` 拖左键（+`Shift` 方阵）** / **`O`** | `FormationLine` / `FormationLock` |
| 强攻 / 强移 / 攻移 / 指定警戒区 | `Ctrl` / `Alt` / `Ctrl+Shift` / `Ctrl+Alt` + 下令键 | 固定修饰组合 |
| 编组 1–0 | `Ctrl+数字` 保存、`数字` 选中、`Shift+数字` 追加、`Alt+数字` 或双按居中 | 固定 |
| 贴边滚屏 | 默认关闭 | `EdgeScroll=yes` |

`[Hotkeys]` 中每个键值须为单个唯一 ASCII 字母或 `Space`（大小不超过 65,536 字节）。
