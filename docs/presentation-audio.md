# 音效与 EVA 调度

窗口用 `--audio AUDIO.ini` 加载按表现事件触发的音效。在沙盒用 F5 重新校验配置。调度使用仿真帧号，输出启动帧和逻辑资源名，供表现宿主消费。相同事件按帧交付或合并交付时，启动顺序和帧号一致。[Anytown 音频配置原稿](../crates/engine-client/scenarios/anytown/audio.ini)

窗口在收取视觉事件后再生成音频触发，音频调度使用独立容量。当前宿主消费设备无关的调度结果，退出时打印启动和丢弃计数。

`[Audio]` 的 `Limit` 限制同时播放的普通音效总数，默认 32，最多 256。`EVAQueue` 限制等待播报条数，默认 16，最多 64。设为 0 时只允许空闲通道接受即时播报。

每个 `[Sound:名称]` 需要 `Asset` 逻辑资源名与正整数帧数 `Duration`。普通音效自身的 `Limit` 默认 1。`Cooldown` 表示同音效两次启动之间的最小帧差，默认 0。`Priority` 从低到高为 `Lowest`、`Low`、`Normal`、`High`、`Critical`，默认 `Normal`。同帧优先按优先级分配普通音效名额，再按表现事件顺序分配。`Dedup=yes` 合并同一帧的同名普通音效。

`Channel=EVA` 使用独占播报通道，同时只播放一条。新播报加入有界队列，按优先级、触发帧和帧内事件序号排序。队满时保留排序靠前的播报。已开始的播报持续至配置时长。EVA 的 `Dedup=yes` 合并正在播放或正在排队的同名播报，冷却同时检查入队帧和实际启动帧。

`[Cue:事件:对象]` 的 `Sound` 引用音效名称。`Weapon` 用武器槽名，`ProjectileLaunch`、`ProjectileArrival`、`EntityDestroyed`、`DamageApplied`、`UnitProduced` 和 `BlueprintPlaced` 用模板名。名称相对于本局已编译规则解析。普通音效与 EVA 共用这些逻辑事件。

静态回归直接编译 Anytown 原稿。运行时回归通过同一表现事件交付管道，检查音效并发、冷却边界、优先级、等待队列和合并交付。[配置与交付测试](../crates/engine-client/src/ini/audio.rs) · [调度测试](../crates/engine-client/src/presentation/audio.rs)
