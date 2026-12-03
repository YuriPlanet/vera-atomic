# 音效与 EVA 调度

窗口用 `--audio AUDIO.ini` 加载按表现事件触发的音效。在沙盒用 F5 重新校验配置。调度使用仿真帧号，输出启动帧和逻辑资源名，供表现宿主消费。相同事件按帧交付或合并交付时，启动顺序和帧号一致。[Anytown 音频配置原稿](../crates/engine-client/scenarios/anytown/audio.ini)

窗口收取表现事件和本地输入反馈后，将调度准入的声音交给软件混音器，再由 CPAL 向系统默认设备输出。Windows 使用 WASAPI，Linux 使用 ALSA。设备不可用或资源缺失时保持静默，`--mute` 可主动关闭输出。无窗口目标无需链接音频设备库。Debian/Ubuntu 编译窗口目标需装 `libasound2-dev`。实际设备播放仍需在目标机器上验收。[CPAL 平台说明](https://docs.rs/crate/cpal/0.17.3/source/README.md)

`[Audio]` 的 `Limit` 限制同时播放的普通音效总数，默认 32，最多 256。`EVAQueue` 限制等待播报条数，默认 16，最多 64。设为 0 时只允许空闲通道接受即时播报。

每个 `[Sound:名称]` 需要 `Asset` 逻辑资源名与正整数帧数 `Duration`，也可用 `Sounds=$one $two,three.wav` 替代 `Asset` 配置多条素材，最多 64 条。素材可以用空格或逗号分隔，前导 `$` 可省略。`Control=random`（默认）每次选择一条，`Control=all` 按列表顺序连续播放。选择由客户端事件标识决定，不影响仿真。普通音效自身的 `Limit` 默认 1。`Cooldown` 表示同音效两次启动之间的最小帧差，默认 0。`Priority` 从低到高为 `Lowest`、`Low`、`Normal`、`High`、`Critical`，默认 `Normal`。同帧优先按优先级分配普通音效名额，再按表现事件顺序分配。`Dedup=yes` 合并同一帧的同名普通音效。

`Channel=EVA` 使用独占播报通道，同时只播放一条。新播报加入有界队列，按优先级、触发帧和帧内事件序号排序。队满时保留排序靠前的播报。已开始的播报持续至配置时长。EVA 的 `Dedup=yes` 合并正在播放或正在排队的同名播报，冷却同时检查入队帧和实际启动帧。

调度的 `Duration` 是仿真帧数，实际音频按设备时间播放，配置时应覆盖所选音频的完整时长；`Control=all` 应覆盖所有片段时长之和。若后续 EVA 到达时真实播放尚未结束，混音器丢弃该次播放以保证语音不重叠。逻辑调度计数不代表设备已发声。

`[Cue:事件:对象]` 的 `Sound` 引用音效名称。`Weapon` 用武器槽名，`ProjectileLaunch`、`ProjectileArrival`、`EntityDestroyed`、`DamageApplied`、`UnitProduced` 和 `BlueprintPlaced` 用模板名。名称相对于本局已编译规则解析。普通音效与 EVA 共用这些逻辑事件。

`[Event:Select:模板名]`、`[Event:Move:模板名]` 和 `[Event:Attack:模板名]` 可映射单位反馈，未找到模板映射时回退到不带模板的同名事件。通用事件还包括 `Building`、`Ready`、`Funds`、`LowPower` 和 `BaseUnderAttack`，均用 `Sound` 指定音效。`[Audio] PowerCounter` 可指定电力计数器；可选的 `PowerDemandCounter` 指定需求计数器，省略时需求为零。计数器名称须在规则中声明，具体触发由窗口宿主决定。

`Asset` 可指向音频配置所在目录下的相对 WAV 路径，也可使用资产源中的 WAV 或 RA2/YR 的 IDX/BAG 条目名。路径不得包含上级目录、盘符或反斜线；优先查配置目录，再查资产源。支持 8/16 位 PCM 和块式 IMA ADPCM、单声道或立体声；未知格式和超过限制的文件不会播放。播放器只保留有界的解码缓存和有限条混音声音，EVA 仍在一个语音通道中播放。仓库不包含游戏音频。

静态回归直接编译 Anytown 原稿。运行时回归检查音效并发、冷却、优先级、等待队列、合并交付与软件混音。本地正版素材的无头探针读取配置中的 29 个声音，包括 BAG 语音和音频 MIX 中的独立 EVA WAV。[配置与交付测试](../crates/engine-client/src/ini/audio.rs) · [调度测试](../crates/engine-client/src/presentation/audio.rs) · [零售探针](../crates/engine-client/src/bin/support/window_audio.rs)
