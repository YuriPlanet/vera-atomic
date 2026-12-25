# 音效与 EVA

[说明书](README.md) · [按键名查找](README.md#索引) · [项目文档](../README.md)

在 `audio.ini` 中添加声音，再指定播放它的事件。可用 `--audio` 加载其他文件。要调整局内音量控件，请参阅[界面与操控](interface.md#控件)。

## 播放声音

### 音效与触发事件

- `[Sound:名称]` 定义声音。`Asset` 指定单个素材，`Sounds` 可以指定多个候选素材。`Duration` 指定声音占用播放通道的时间。
- 在 `[Cue:Weapon:技能名]` 中指定 `Sound`，即可在技能触发时播放。选择单位和下达命令的语音使用 `[Event:事件:单位名]`。

**在 [audio/library.ini](../../crates/engine-client/scenarios/skirmish-pack/audio/library.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/audio/library.ini -->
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
[Cue:Weapon:E2Primary]
Sound=ConscriptAttack  ; 声音名称
```

### 播放设置

**在 [audio/library.ini](../../crates/engine-client/scenarios/skirmish-pack/audio/library.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/audio/library.ini -->
```ini
[Audio]
SampleCacheMiB=72              ; 实战包解码缓存，支持 1 至 128 MiB
IgnoreDestroyedBy=SellBuilding
Limit=32                        ; 普通音效上限，默认 32
EVAQueue=4                      ; 待播放的 EVA 数量上限，默认 16
PowerCounter=PowerSupply        ; 供电计数器
PowerDemandCounter=PowerDemand  ; 用电计数器
SpatialRange=10                 ; 视口外的衰减距离，默认 10
PanLimit=85                     ; 远侧声道最大衰减百分比，默认 85
```

- **素材来源**：支持配置所在目录相对路径 `.wav`，或已加载资产源（`.mix` / `audio.bag`+`audio.idx`）逻辑名；解码支持 8/16 位 PCM 与块式 IMA ADPCM（单声道/立体声）。
- `IgnoreDestroyedBy` 接受逗号分隔的技能名。只跳过这些技能直接移除实体时的销毁音效，变卖提示音仍可独立触发。省略时不排除任何技能。
- **`[Audio]`**：`Limit`（普通并发上限，默认 32、最大 256）、`EVAQueue`（排队上限，默认 16、最大 64，0 仅空闲即播）、`PowerCounter` / `PowerDemandCounter`（关联 `LowPower` 事件）、`StartupMusic=<Sound名>`（开局播放单曲一次，与 `[MusicPlaylist]` 互斥）。
- **`[Sound:名]`**：`Asset` 或多条 `Sounds`（最多 64），`Duration`（必填正整数逻辑帧，用于普通音效和 EVA 的调度，播放列表按实际采样长度换曲），`Control=random|all`，`Limit`（默认 1）、`Cooldown`（帧，默认 0）、`Priority=Lowest|Low|Normal|High|Critical`、`Dedup=yes|no`、`Channel=Effect|EVA|Music`（默认 `Effect`）。
- **事件映射**：`[Cue:<事件>:<对象>]`（`Weapon` 填 Ability 名，`ProjectileLaunch`/`ProjectileArrival`/`EntityDestroyed`/`DamageApplied`/`UnitProduced`/`BlueprintPlaced` 填实体模板名）；`[Event:Select|Move|Attack:<模板名>]`（支持不带模板名全局回退）、`[Event:Cloak|Decloak:<模板名>]`（必填 `Tag=<标签名>` 触发隐形/显形语音），以及 `Building`、`Ready[:<模板名>]`、`Funds`、`LowPower`、`BaseUnderAttack`。
- 蓄能和协作分别绑定 `[Cue:Charge:技能名]`、`[Cue:Assist:技能名]`。开始蓄能、发起支援和实际提交是三个独立时点。协作两端都须可见，打断不补播发射音。欢呼用 `[Event:Cheer]`，本方一次信号仅播放一次。见[示例](../../crates/engine-client/scenarios/skirmish-pack/audio.ini)。
- `[Event:MoveStart:<模板名>]` 的 `Sound` 指向一个 Effect 音效。在连续观察中，对象从静止开始水平位移时播放一次，持续移动期间保持静默，下次起步可以再次播放。`[Event:Move:<模板名>]` 仍用于接收移动命令的语音。
- `[AnimationSound:动画名]` 在动画首次出现和结束时用 `Start`、`Stop` 触发已有的 `[Sound:名]`。两个字段可以只配置其一，声音沿用场景的并发和调度规则。碎片落地片段仅派发 `Start`，同一逻辑帧重绘不会重播。

## 阵营播报

### 缺电提示

- 普通音效、EVA 和背景音乐分别使用 `Effect`、`EVA` 和 `Music` 通道。
- 下例在玩家电力不足时播放提示。国家编号 5 至 8 使用苏军语音，其余使用默认语音。

**在 [audio/eva.ini](../../crates/engine-client/scenarios/skirmish-pack/audio/eva.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/audio/eva.ini -->
```ini
[Sound:EVALowPower]
Asset=ceva053                ; 素材名
Channel=EVA                  ; 播报通道
Duration=60                  ; 逻辑帧
Dedup=yes
Cooldown=120                 ; 再次播放前的等待帧数
Priority=Critical

[Sound:SovietEVALowPower]
Asset=csof053                ; 素材名
Channel=EVA                  ; 播报通道
Duration=60                  ; 逻辑帧
Dedup=yes
Cooldown=120                 ; 再次播放前的等待帧数
Priority=Critical

[Event:LowPower]
Sound=EVALowPower            ; 默认声音
Side.0..4=EVALowPower
Side.5..8=SovietEVALowPower  ; 编号范围包含两端
```

- 在 `[Event:Building]`、`[Event:Ready]`、`[Event:Ready:<模板>]`、`Funds`、`LowPower`、`BaseUnderAttack` 等提示节内保留 `Sound`，可用 `Side.5..8` 或 `Side.1,3,7..9` 作为键指定另一个声音。两端均含，编号为非负 32 位整数，同节内不得重叠。默认值和覆写必须都是 EVA。先选择模板节，缺少模板节才查全局节，再按观察方的 Side 匹配，未命中使用该节的 `Sound`。

## 背景音乐

### 声源、连续声音与播报

[实战音频](../../crates/engine-client/scenarios/skirmish-pack/audio.ini)中的 `FlightEngine`、`BeaconHum` 和战机语音分别演示飞行、环境和电台。按事件与模板绑定 `MoveLoop` 或 `Ambient`。声音使用 `Control=loop` 时，`Attack` 与 `Decay` 表示开头、结尾各占多少候选素材，中间须至少保留一项。电台 `Control=radio` 以相同方式划分前缀、应答、后缀。

- 带位置的效果音用 `Source=Screen` 按视口边缘衰减，`Local` 从中心衰减，`Global` 不随镜头变化。单条 `Range` 为 0–512，0 沿用全局范围。`MinVolume`、`PanLimit` 为 0–100 的百分值，作用半径外不播放。
- `Visibility=Visible` 为带位置的 Effect 默认值。设为 `Explored` 可在已探索的临时雾内继续播放获准的声音，如 `BeaconHum`。未探索区域始终静音，选择与下令应答不随镜头衰减。该选项不能获取视野外的新对象或事件。切换观察方时清空旧声源。
- `HarvesterUnderAttack`、`BaseUnderAttack` 和 `UnitLost` 复用按 Side 路由。实际混音完成后留 500 ms 间隔，关键播报可打断低优先级播报。单位应答以代际句柄去重，不同请求只留最新待播。
- `[Event:TagEntered:标签]` 监听己方标签从无到有，每包最多 64 个标签。首次观察、重新进入视野或换主时只建立基线。`[Event:RemovedBy:技能]` 响应获准的实际移除，优先于 `UnitLost`。可在同一包中分别配置维修、晋升和变卖。
- `[Event:Victory]` 和 `[Event:Defeat]` 只响应本方结局切换。`[Event:Detected]` 需要在线雷达和当前观察包中实际被探测到的敌方隐形实体，可指定模板。这些播报均要求 `Channel=EVA`，可用 `Side.*` 覆写。
- `CreditUp` 和 `CreditDown` 随显示余额增减播放，首次初始化不响。实际成交金额另见[战术反馈](06-visuals-audio-ui.md#m7-feedback)。

### 播放列表

- 在 `[MusicPlaylist]` 中按播放顺序填写曲目。要在最后一首播放完毕后停止音乐，设置 `Loop=no`。

**在 [audio/library.ini](../../crates/engine-client/scenarios/skirmish-pack/audio/library.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/audio/library.ini -->
```ini
[MusicPlaylist]
Tracks=Music,Drok,BrainFre,HM2  ; 声音名称列表
Loop=yes                        ; 布尔值，默认 yes

[Sound:Drok]
Asset=drok.wav                  ; 音乐文件
Channel=Music                   ; 音乐通道
Duration=1                      ; 播放列表按实际音频长度换曲
```

- `[MusicPlaylist]` 用 `Tracks` 按顺序列出 1–256 个声音名，逗号分隔。每项必须声明为 `Channel=Music` 且只有一个素材。`Loop=yes` 为默认值，设为 `no` 则末曲播完停止。声音名未定义时编译报错。启动时跳过缺失、解码失败或超出缓存预算的素材并输出诊断，全部不可用时保持静音。音乐解码缓存为 96 MiB，效果音与 EVA 共用 `[Audio] SampleCacheMiB` 声明的独立解码预算（1–128 MiB，默认 32，三阵营包 72）。最多登记 1024 个声音定义，播放列表、并发声道上限各自独立。同一音乐素材重复引用只解码一次。

### 音量和声像

- CnCNet 的 `SoundVolume`、`VoiceVolume`、`ScoreVolume` 分别初始化 FX、EVA、Music。设置浮层的三个滑块独立调节当前播放音量，范围 0–100%。本地暂停保留曲目和采样位置，继续时接着播放。`--mute` 启动时所有通道静音，主动拖动音乐滑块可开启音乐。没有可用输出设备时可继续游戏。
- `[Audio]` 的 `SpatialRange` 取 1–1024，默认 10，单位为投影瓦片宽度。带位置的 `Effect` 在战术视口内不做距离衰减。超出后以水平越界距离和两倍垂直越界距离的较大值线性衰减，增益低于 5% 即裁切。声像按水平偏移除以视口全宽计算，远侧声道最多降低 `PanLimit`（百分数 0–99，默认 85）。移动镜头会更新在播音效。EVA、音乐与无坐标提示始终保持原声像。

可直接编译的配置见 [遭遇战音频原稿](../../crates/engine-client/scenarios/skirmish-pack/audio.ini) 与 [设置浮层](../../crates/engine-client/scenarios/skirmish-pack/ui-layout.ini)。这两份配置由包测试读取。

[← 单位外观与战场效果](06-visuals-audio-ui.md) · [说明书目录](README.md) · [界面与操控 →](interface.md)
