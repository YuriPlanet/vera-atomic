# 音效与 EVA

[说明书](README.md) · [按键名查找](README.md#索引) · [项目文档](../README.md)

在 `audio.ini` 中添加声音，再指定播放它的事件。可用 `--audio` 加载其他文件。要调整局内音量控件，请参阅[界面与操控](08-interface-and-controls.md#控件)。

## 播放声音

### 音效与触发事件

- `[Sound:名称]` 定义声音。`Asset` 指定单个素材，`Sounds` 可以指定多个候选素材。`Channel` 选择效果音 `Effect`（默认）、播报 `EVA` 或背景音乐 `Music`。
- 在 `[Cue:Weapon:技能名]` 中指定 `Sound`，即可在武器实际发射时播放。选择单位和下达命令的语音使用 `[Event:事件:单位名]`。

- `[Event:ControlLost:模板名]` 和 `[Event:ControlRestored:模板名]` 按同一玩家连续观察到的己方实体控制权变化播放。首次看见、重新揭雾、切换观察方、易主和代际复用均不补播。尝试选择暂时不能下令的己方对象可绑定 `SelectDisabled`。参见[遥控坦克](../../crates/engine-client/scenarios/skirmish-pack/audio/units.ini)。
- [工厂播报](../../crates/engine-client/scenarios/skirmish-pack/audio/eva.ini)用 `[Event:Notice:Factory_ProducerChosen]` 响应实际指定主厂，用 `[Event:RallyPoint]` 响应已接受的集结点命令。后者要求至少有一种生产技能的 `EjectEffect` 使用 `Eff_MoveTo(Child,RallyPoint)`。建造场和矿石精炼厂不会误报。

**在 [audio/voices.ini](../../crates/engine-client/scenarios/skirmish-pack/audio/voices.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/audio/voices.ini -->
```ini
[Sound:ConscriptAttack]
Sounds=iconatta iconattb iconattc iconattd iconatte iconatte iconattc  ; 素材列表
Control=random  ; 随机选取或全部播放
Duration=15     ; 正整数，逻辑帧
Limit=4         ; 同时播放的数量上限
```

**在 [audio/orders.ini](../../crates/engine-client/scenarios/skirmish-pack/audio/orders.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/audio/orders.ini -->
```ini
[Cue:Weapon:M1Carbine]
Sound=ConscriptAttack  ; 声音名称
```

### 播放设置

**在 [audio/settings.ini](../../crates/engine-client/scenarios/skirmish-pack/audio/settings.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/audio/settings.ini -->
```ini
[Audio]
SampleCacheMiB=96               ; 效果音和 EVA 共用的解码缓存
MoveHoldFrames=3                ; 短暂停车后延续原移动音
AlertUseAttack=yes              ; 未指定受击应答时可使用该单位的攻击语音
IgnoreDestroyedBy=Structure_Sell,Engineer_Capture,Engineer_Repair,Engineer_RestoreBridge,Ability_Infiltrate,Recycling_Enter
IgnoreUnitLossTag=Flight_AuxiliaryAircraft
TrainingTag=Disguise_InfantryForm
PowerOffNotice=Power_Disconnected
PowerOnNotice=Power_Connected
Limit=32                        ; 普通音效上限，默认 32
EVAQueue=4                      ; 待播放的 EVA 数量上限，默认 16
PowerCounter=Power_Supply       ; 供电计数器
PowerDemandCounter=Power_Demand ; 用电计数器
PowerOfflineCounter=Match_GridOutage ; 可选的断电计数器
PowerAlertCondition=Technology_YardTechnology
SpatialRange=10                 ; 视口外的衰减距离，默认 10
PanLimit=85                     ; 远侧声道最大衰减百分比，默认 85
```

- 素材可写成相对音频配置文件的 `.wav` 路径，或 `.mix`、`audio.bag` 与 `audio.idx` 提供的逻辑名。支持单声道或立体声的 8/16 位 PCM 和块式 IMA ADPCM。索引和数据必须来自同一目录或同一档案层。上层只有索引时，继续向下查找完整音频库，不能跨层拼接。详见[只读挂载](06-battlefield-visuals.md#mix)。
- `IgnoreDestroyedBy` 接受逗号分隔的技能名。跳过这些技能直接移除实体时的销毁音和损失播报，变卖提示音仍可独立触发。省略时不排除任何技能。`IgnoreUnitLossTag` 只排除带该标签的模板的损失播报。实战包用它排除舰载子机。
- `[Audio]` 的 `Limit` 限制普通音效并发数，最多 256。`EVAQueue` 最多 64，设为 0 时仅在空闲时播报。`PowerCounter` 和 `PowerDemandCounter` 关联缺电事件。可选的 House 计数器 `PowerOfflineCounter` 为正时，按有效供电为零计算，和电力柱的 `OfflineCounter` 使用相同口径。
- 每个 `[Sound:名]` 必须填 `Duration`，范围为 1–65,535 逻辑帧。普通音效和无设备调度用它估算占用时间。局内 EVA 等待混音完成，播放列表按实际采样长度换曲。
- `Sounds` 最多 64 项，`Control=random` 随机选取，`all` 选取整组。循环与电台模式见[声源设置](#声源连续声音与播报)。单个声音可另设 `Limit`（默认 1）、`Cooldown`（默认 0 帧）、`Priority=Lowest|Low|Normal|High|Critical` 和 `Dedup=yes|no`。

### 事件绑定

| 节名格式 | 右侧名称指向 | 支持的事件 |
| --- | --- | --- |
| `[Cue:事件:技能]` | 技能 | `Charge`、`Assist`、`Weapon` |
| `[Cue:事件:模板]` | 实体模板 | `ProjectileLaunch`、`ProjectileArrival`、`EntityDestroyed`、`DamageApplied`、`UnitProduced`、`BlueprintPlaced`、`Transformed`、`Emitted` |
| `[Event:事件:模板]` | 实体模板 | `Select`、`Move`、`Attack`、`Gather`、`Deliver` 可省略模板作为回退。`Cloak`、`Decloak` 还要填 `Tag` |
| `[Event:Order:技能:模板]` | 技能及可选的应答者模板 | 本方下令应答。省略末尾的 `:模板` 可供多个施法者共用 |
| `[Event:Activated:技能]` | 技能 | 本方请求首次产生实际效果 |
| `[Event:Broadcast:技能]` | 允许主动请求且 `PublicActivation=yes` 的技能 | 首次有效提交，接收方不必是发令方。不发送目标和施法者 |
| `[Event:Discovered:模板]` | 有正视野且 `Vision.Public=yes` 的实体 | 敌方公开设施成功落位时播报，己方及盟友不触发该语音 |
| `[Event:ConditionEntered:条件]`、`[Event:ConditionExited:条件]` | 本方可求值且公开绑定的条件 | 进入与退出分别响应，进入时可用 `RepeatTicks` 按逻辑帧重复。省略时仅在条件变化时触发 |
| `[Event:CounterPositive:计数器]` | 玩家计数器 | 本方数值从 0 变为正数 |
| `[Event:OwnershipGained:模板]` | 实体模板 | 已知的同一实体转归本方 |
| `[Event:Notice:标签]` 或 `[Event:Notice:标签:模板]` | 已公开的通知标签和可选锚点模板 | 按本帧 `Eff_Notify` 指定的接收方播放一次，支持 `Channel=EVA` 或 `Effect`，禁止循环 |
| `[Event:事件:模板]` | 载具模板 | `PassengerEntered`、`PassengerExited`、`PassengerReleased` 分别表示载员增加、减少和空中释放 |
| `[AnimationSound:动画]` | 动画 | `Start`、`Stop` 指向声音 |

`Emitted` 引用[表现效果](04-combat-and-events.md#效果列表)使用的模板，见[雷暴与传送样例](../../crates/engine-client/scenarios/skirmish-pack/audio/units.ini)。使用剥离名称的规则包时，声音配置引用的规则符号须保留 `@PublicBinding=yes`。

- 蓄能和协作分别绑定 `[Cue:Charge:技能名]`、`[Cue:Assist:技能名]`。开始蓄能、发起支援和实际提交是三个独立时点。协作两端都须可见，打断不补播发射音。欢呼用 `[Event:Cheer]`，本方一次信号仅播放一次。见[示例](../../crates/engine-client/scenarios/skirmish-pack/audio.ini)。
- `[AnimationSound:动画名]` 在动画首次出现和结束时用 `Start`、`Stop` 触发已有的 `[Sound:名]`。两个字段可以只配置其一。碎片落地片段仅派发 `Start`，同一逻辑帧重绘不会重播。

### 下令、动作与生效

| 想听到的声音 | 使用哪种绑定 | 触发条件 |
| --- | --- | --- |
| 攻击或部署应答 | `Event:Order`，使用单次 `Effect` | 武器按本方接收的命令选定，接近目标或冷却中也能应答。技能首步需玩家指定目标时，确认目标后才应答。只打开目标选择或遭拒绝不应答 |
| 发射或展开机械声 | `Cue:Weapon` 或 `Cue:Transformed` | 武器实际发射，或实体成功变成**新模板**。后者须连续观察到前后形态，使用新位置。展开和收起分别绑定 |
| 生产完成 | `Cue:UnitProduced` 或 `Event:Ready` | 创建音使用获准显示的实际产物位置。本方生产播报可按产物模板覆写。两种声音独立配置 |
| 采矿和返厂 | `Event:Gather` 或 `Event:Deliver` | 本方下达采集命令，目标与实际交货宿主位置相符时选返厂语音。缺省使用 `Move`。攻击移动也使用 `Move` |
| 进出载具 | `Event:PassengerEntered` 或 `Event:PassengerExited` | 连续观察中，本方载具的实际载员数量增减。按变化方向播放一次，不从外观或敌方载荷推断 |
| 伞降 | `Event:PassengerReleased` | 一个成员实际离开且载机与成员都已获准识别。绑定载机模板，声音从释放位置发出 |
| 技能生效或充能就绪 | `Event:Activated` 或 `Event:CounterPositive` | 前者取本方请求的首次有效提交，后者观察玩家计数从零上升。两个事件均用 `Channel=EVA`，只建立初始基线时不播报 |

技能应答先找与施法模板匹配的 `Order`，再找不带模板的同技能绑定。攻击命令没有匹配的技能语音时使用 `Attack`。例如狂兽人攻击载具和步兵使用不同应答，重装大兵的部署应答与实际展开音可以同时存在。多选时只取一次单位应答。

<a id="ownership"></a>
### 区分工程师应答与占领成功

工程师接到目标时，按**工程师模板**选择语音。敌建筑占领、己方建筑维修和修桥共用这套分派。下面是三名工程师接到同一占领技能时的包内原稿。

**在 [audio/services.ini](../../crates/engine-client/scenarios/skirmish-pack/audio/services.ini) 中** · 实战包编译和应答测试

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/audio/services.ini -->
```ini
[Event:Order:Engineer_Capture:ENGINEER]
Sound=EngAllAttackCommand

[Event:Order:Engineer_Capture:SENGINEER]
Sound=EngSovAttackCommand

[Event:Order:Engineer_Capture:YENGINEER]
Sound=EngYuriCapture
```

[工程师占领](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini)在实际接管建筑时向进攻方发送 `Economy_SiteAcquired`，向原所有者发送 `Economy_SiteLost`。两方各自按本方 `Side` 选择声音。只下达命令、接近时取消、攻击仅破坏建筑、心灵控制及重新进入视野都不会触发这组占领通知。战术提示和声音分别消费同一条通知，静音后仍可显示提示。

**在 [audio/eva.ini](../../crates/engine-client/scenarios/skirmish-pack/audio/eva.ini) 中** · 秘密实验室实际占领回归

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/audio/eva.ini -->
```ini
[Event:Notice:Economy_SiteAcquired:CASLAB]
Sound=Sound_EVASecretLabCaptured
Side.0..4=Sound_EVASecretLabCaptured
Side.5..8=Sound_SovietEVASecretLabCaptured
Side.9=Sound_YuriEVASecretLabCaptured
```

实战包还为维修站、民用机场、油井、科技发电厂、机械工厂和两种医院绑定占领播报。两种医院复用同一组声音。[情报播报](../../crates/engine-client/scenarios/skirmish-pack/audio/intelligence.ini)区分科技建筑失守、电厂停电、资金被盗、雷达破坏和科技窃取。仅需监听可见实体转归本方时，可使用 `OwnershipGained`。该事件要求连续两帧识别同一实体，无法区分接管原因。

## 阵营播报

### 生产、维修和供电

[生产播报](../../crates/engine-client/scenarios/skirmish-pack/audio/operations.ini)只响应本方命令的实际结果。同帧多条命令按提交顺序取第一条符合条件的提示。

| 事件 | 触发时机 |
| --- | --- |
| `Training`、`Building` | 新订单占据队首或解除暂停。产物模板带 `TrainingTag` 指定的标签时使用 `Training`，其余使用 `Building`。向繁忙队列追加不播报 |
| `OnHold`、`Canceled` | 队首实际暂停或取消，取消队尾不播报 |
| `UnableToComply` | 申请生产蓝图时因队列已满被拒绝 |

维修站首次扣款或补款后复工时，站主收到 `Structure_ServiceStarted`，修满时收到 `Structure_ServicePaidInFull`。维修中断且余额为零时的 `Structure_ServiceOutOfFunds` 只发给付费玩家。工程师实际修好桥梁才触发 `Economy_BridgeRestored`。这些通知使用 `Event:Notice` 绑定。

`PowerOffNotice` 和 `PowerOnNotice` 分别指定手动断电、接通的通知标签。切换当帧由对应通知播报，避免再播自动缺电提示。初次读取电力状态只建立基线。

### 缺电提示

`PowerAlertCondition` 可指定本方可观察的公开条件。省略时只比较供电和用电。遭遇战包要求本方拥有建造场。缺电时尚无建造场，首座建造场出现后补报一次，持续缺电期间拆建不重复提示。供电恢复后才允许再次提示。

缺电语音按当前观察方的国家编号选择。0–4 使用盟军，5–8 使用苏军，9 使用[尤里播报](../../crates/engine-client/scenarios/skirmish-pack/audio/services.ini)，其余编号回退到 `Sound`。

**在 [audio/eva.ini](../../crates/engine-client/scenarios/skirmish-pack/audio/eva.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/audio/eva.ini -->
```ini
[Sound:Sound_EVALowPower]
Asset=ceva053                ; 素材名
Channel=EVA                  ; 播报通道
Duration=12                  ; 逻辑帧
Dedup=yes
Priority=Critical

[Sound:Sound_SovietEVALowPower]
Asset=csof053                ; 素材名
Channel=EVA                  ; 播报通道
Duration=13                  ; 逻辑帧
Dedup=yes
Priority=Critical

[Event:LowPower]
Sound=Sound_EVALowPower      ; 默认声音
Side.0..4=Sound_EVALowPower
Side.5..8=Sound_SovietEVALowPower ; 编号范围包含两端
Side.9=Sound_YuriEVALowPower
```

- 在 `[Event:Building]`、`[Event:Ready]`、`[Event:Ready:<模板>]`、`Funds`、`LowPower`、`BaseUnderAttack` 等提示节内保留 `Sound`，可用 `Side.5..8` 或 `Side.1,3,7..9` 作为键指定另一个声音。两端均含，编号为非负 32 位整数，同节内不得重叠。默认值和覆写必须都是 EVA。先选择模板节，缺少模板节才查全局节，再按观察方的 Side 匹配，未命中使用该节的 `Sound`。

- `HarvesterUnderAttack`、`BaseUnderAttack` 和 `UnitLost` 复用按 Side 路由。实际混音完成后留 500 ms 间隔，关键播报可打断低优先级播报。单位应答以代际句柄去重，不同请求只留最新待播。
- [实战告警](../../crates/engine-client/scenarios/skirmish-pack/audio/alerts.ini)将本方基地声 `BaseAlarm`、本方语音和 `AlliedBaseUnderAttack` 分开。`Technology_FundsAdvisory` 在已有生产设施且余额小于 100 时触发，持续满足时每 1800 帧再提醒。`Specialist_SatelliteCoverage` 的两个边沿分别播上线和下线。公开设施的落位告警与发动播报独立，心灵控制器的启动未配置替代语音。
- `[Event:TagEntered:标签]` 监听己方标签从无到有，每包最多 64 个标签。`Effect` 在获得标签的实体处播放，`EVA` 用于本方播报。首次观察、重新进入视野或换主时只建立基线。`[Event:RemovedBy:技能]` 响应获准的实际移除，优先于 `UnitLost`。可在同一包中分别配置维修、晋升和变卖。
- `[Event:Victory]` 和 `[Event:Defeat]` 只响应本方结局切换。`[Event:Detected]` 需要在线雷达和当前观察包中实际被探测到的敌方隐形实体，可指定模板。这些播报均要求 `Channel=EVA`，可用 `Side.*` 覆写。
- `[Event:CombatAlert:模板]` 绑定场外遇袭的单次 `Effect` 或 `EVA`。标准包只向本方报告战术视口外的真实敌对命中，按战术提示间隔抑制重复，友军误伤不触发。基地、采集者各走自己的播报。`[Audio] AlertUseAttack=yes` 允许缺少该模板受击应答时使用同模板的攻击语音，默认关闭。不会传出未公开的攻击者身份。
- `CreditUp` 和 `CreditDown` 随显示余额增减播放，首次初始化不响。实际成交金额另见[战术反馈](06-battlefield-visuals.md#m7-feedback)。

## 声源、连续声音与播报

[实战音频](../../crates/engine-client/scenarios/skirmish-pack/audio.ini)中的 `Sound_FlightEngine`、`Sound_BeaconHum` 和战机语音分别演示飞行、环境和电台。按事件与模板绑定 `MoveLoop`、`Ambient`、`TurretLoop` 或 `SustainLoop`。声音使用 `Control=loop` 时，`Attack` 与 `Decay` 表示开头、结尾各占多少候选素材，中间须至少保留一项。电台 `Control=radio` 以相同方式划分前缀、应答、后缀。

- `[Event:MoveStart:模板]` 在连续可见且可插值的水平移动开始时播放一次。`[Event:MoveLoop:模板]` 跟随连续位移，包括飞行高度变化。`[Event:Ambient:模板]` 无需移动。`[Event:TurretLoop:模板]` 只在连续观察到炮塔独立朝向发生变化时循环播放，停转时收尾。`[Event:SustainLoop:模板]` 在该模板维持持续技能且观察方能识别两端时循环播放，断开后收尾。四种循环均要求 `Channel=Effect`、`Control=loop`，同一对象的不同循环独立启停。参见[巨炮转动声](../../crates/engine-client/scenarios/skirmish-pack/audio/units.ini)。
- `[Audio] MoveHoldFrames` 控制短暂停顿后是否重新起音，范围 0–65,535 逻辑帧，默认 0。实战包设为 3，连续三个静止帧内重新移动不重复起音。失去观察权限时立即撤销声源，宽限不延后失效。
- 带位置的效果音用 `Source=Screen` 按视口边缘衰减，`Local` 从中心衰减，`Global` 不随镜头变化。单条 `Range` 为 0–512，0 沿用全局范围。`MinVolume`、`PanLimit` 为 0–100 的百分值，作用半径外不播放。
- `[Audio]` 的 `SpatialRange` 取 1–1024，默认 10，单位为投影瓦片宽度。默认 `Source=Screen` 的效果音在战术视口内不做距离衰减。超出后以水平越界距离和两倍垂直越界距离的较大值线性衰减，增益低于 5% 即裁切。声像按水平偏移除以视口全宽计算，远侧声道最多降低 `PanLimit`（百分数 0–99，默认 85）。移动镜头会更新在播音效。EVA、音乐与无坐标提示始终保持原声像。

- `Visibility=Visible` 为带位置的 Effect 默认值。设为 `Explored` 可在已探索的临时雾内继续播放获准的声音，如 `Sound_BeaconHum`。未探索区域始终静音，选择与下令应答不随镜头衰减。该选项不能获取视野外的新对象或事件。切换观察方时清空旧声源。

## 背景音乐

### 播放列表

开局只播一首时，在 `[Audio]` 里填 `StartupMusic=声音名`。需要顺序播放或循环时，改用 `[MusicPlaylist]`。两个入口互斥。

**在 [audio/playlist.ini](../../crates/engine-client/scenarios/skirmish-pack/audio/playlist.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/audio/playlist.ini -->
```ini
[MusicPlaylist]
Tracks=Sound_Music,Sound_Drok,Sound_BrainFre,Sound_HM2 ; 声音名称列表
Loop=yes                        ; 布尔值，默认 yes

[Sound:Sound_Drok]
Asset=drok.wav                  ; 音乐文件
Channel=Music                   ; 音乐通道
Duration=1                      ; 播放列表按实际音频长度换曲
```

- `[MusicPlaylist]` 用 `Tracks` 按顺序列出 1–256 个声音名，逗号分隔。每项必须声明为 `Channel=Music` 且只有一个素材。`Loop=yes` 为默认值，设为 `no` 则末曲播完停止。声音名未定义时编译报错。启动时跳过缺失、解码失败或超出缓存预算的素材并输出诊断，全部不可用时保持静音。音乐解码缓存为 96 MiB，效果音与 EVA 共用 `[Audio] SampleCacheMiB` 声明的独立解码预算（1–128 MiB，默认 32，实战包 96）。最多登记 1024 个声音定义，播放列表、并发声道上限各自独立。同一音乐素材重复引用只解码一次。

## 音量和声像

- CnCNet 的 `SoundVolume`、`VoiceVolume`、`ScoreVolume` 分别初始化 FX、EVA、Music。设置浮层的三个滑块独立调节当前播放音量，范围 0–100%。本地暂停保留曲目和采样位置，继续时接着播放。`--mute` 启动时所有通道静音，主动拖动音乐滑块可开启音乐。没有可用输出设备时可继续游戏。

可直接编译的配置见 [遭遇战音频原稿](../../crates/engine-client/scenarios/skirmish-pack/audio.ini) 与 [设置浮层](../../crates/engine-client/scenarios/skirmish-pack/ui-layout.ini)。这两份配置由包测试读取。

[← 单位外观与战场效果](06-battlefield-visuals.md) · [说明书目录](README.md) · [界面与操控 →](08-interface-and-controls.md)
