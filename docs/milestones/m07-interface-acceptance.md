# M7 · 局内 HUD、操作与声音验收记录

[路线图](../roadmap.md#m7-client) · [显示配置](../manual/06-battlefield-visuals.md#m7-feedback) · [声音](../manual/07-audio-and-eva.md) · [操作](../manual/08-interface-and-controls.md) · [建筑核对](../reference/skirmish-parameters.md)

基线 `576a25a7`。四栋建筑改变包和规则指纹，原黄金场景未重录。本页记录 M7 的本机自动化结果。现行配置见页首手册。

[雷达事件](#radar) · [后续接入](#followup) · [回归证据](#checks) · [两组离屏对照](#gpu-comparison)

## M7 的参考与边界

历史对照采用 VERA `2b49b6823`（下表相对路径）、YR 1.001 词典与规则、美术、声音、键位 INI 和 Ares 3.0p1 说明。

| 玩家看到或听到的结果 | 对照路径 | 实现与验收边界 |
| --- | --- | --- |
| 选中、悬停、受损 | `src/app/presentation/ui_overlays.rs`、`src/render/selection_overlay.rs` | 移动底板 1 / 0，分格 16、17、18。建筑 1、2、4，空格 0。含阈值，存活至少一格。模板控制偏移和括号。 |
| 雷达和事件轮巡 | `src/sim/radar.rs`、`src/render/radar/events.rs`、`tracker.rs`、`terrain.rs` | 公开位置按阵营和观察权限筛选。同类事件按距离和时限抑制，显示时长独立。离线清脉冲。 |
| 语音与战机 | `src/audio/vox.rs`、`voice_queue.rs`、`arbiter.rs`、`sfx.rs`、`src/app/match_audio.rs` | 混音采样回执释放 EVA，间隔半秒。盟苏 037、054、064 对应矿车、基地遇袭和损失。飞行素材分 3 / 3 / 1，电台两端各七个候选。连续可见位移触发循环，未区分坠落与触地。 |
| 字体、侧栏、观察席 | `src/render/bit_font.rs`、`sidebar_cameo_atlas.rs`、`sidebar_chrome.rs`、`sidebar_chrome_observer.rs`、`src/app/presentation/sidebar_build.rs`、`src/app/sidebar_projection.rs` | 受检 FNT、PCX，现代色板，缺字回退。时钟从 stage + 1 取帧。独立夹具读取观察席底板、旗帜并显示 02:05，不开放观察席启动。 |
| 数值动画和提示 | `src/ui/sidebar/power_bar_anim.rs`、`gadget_flash.rs`、`src/ui/tooltips.rs` | 资金步长取差额绝对值的八分之一，限制 1–143。分段柱 16 ms 一格。普通提示等待 1 秒，显示 10 秒。生产图标即时。 |
| 指令与菜单 | `src/ui/sidebar/command_bar.rs`、`src/app/input/hotkeys.rs`、`selection_navigation.rs`、`cursor.rs`、`ares_cursor.rs`、`diplomacy.rs`、`src/ui/pause_menu.rs` | 六槽，规划禁用。P 从视口扩至全图。Y、U 以选区或视口为起点，连按轮换非空类别。键位与包隔离。暂停、录制和胜负共用提示位置，未提供交互回放。 |
| 范围与金额 | `src/app/presentation/ui_overlays.rs`、`src/rules/effect_asset_catalog.rs`、Ares 的 DisplayCredits 说明 | 只显示本方可观察且可归因的圈与金额。卸货、油井启用绿入红出，按配置半径和地表投影。 |

<a id="radar"></a>

## 17 类雷达事件去向

| 对照事件 | M7 实际处理 |
| --- | --- |
| Combat、BaseUnderAttack、HarvesterUnderAttack | 本方开火或受击，按通用组件识别基地和采集者。雷达绘制缩圈、旋转与受击闪动，基地与采集者有独立播报。 |
| UnitReady、UnitLost | 出厂和销毁进入消息及语音。实战主题不再额外绘制通用雷达圈。出售按各自的移除过滤器处理。 |
| ConstructionComplete | 生产完成与建筑实际落位分开，待放蓝图不提供战场坐标。 |
| Noncombat、Dropzone、ImpactSilent | 未独立分类。普通命令反馈与命中特效不生成对应告警。 |
| EnemyObjectSensed、UnitRepaired、SpyInfiltration、BuildingCaptured、StructureAbandoned | 未独立接入。需分别取得有效探测、维修完成、渗透或归属变化，单次看到目标或生命增长不足以判定。 |
| BridgeRepaired | 当时尚无桥修复事务。[M9 桥梁验收](m09-map-and-naval-acceptance.md#m9-3)另验桥面恢复。 |
| BeaconPlaced、AllyUnderAttack | 依赖共享命令和视野授权，见[M13 联机计划](../roadmap.md#m13)。 |

脉冲样式与抑制窗口共用。雷达取已公开建筑足迹，自定义轮廓与实际占地不同的组合未验。

<a id="followup"></a>

### 后续接入

[M8 点选工具](m08-combat-acceptance.md#m8-e23-tools)、[三方界面和声音](m08-combat-acceptance.md#m8-e23)及 [M10 探测与遮蔽](m10-04-11-combat-and-production-audit.md#evidence)分别记录后续覆盖。维修、桥修复或渗透流程通过，不能证明相应雷达、文字和声音已按观察权限触发。

<a id="checks"></a>

## 回归证据

本地 CI 2,702 项、GPU 含中文字体 55 项、零售 39 项通过。Release 客户端和无头程序构建成功。图层收拢后复跑 CI，`skirmish_pack_` 专项 37 项与上述结果有重叠。

- 规则包分别从明文、挂载预设和运行包进入 `yr_core_skirmish_three_independent_inputs_match_frame_by_frame`。剥离绑定由 `skirmish_pack_runtime_rules_retain_presentation_bindings` 覆盖。
- [实战包夹具](../../crates/engine-client/src/app/skirmish/pack/skirmish_pack_tests/feedback.rs)覆盖落位、供电、实时视野、预置设施和雷达。混仓 14 份普通矿与 6 份宝石实际入账 650，采集开关两次运行 150 帧逐帧同哈希。油井占领奖励与周期收入分开，临近上限只报实收 7。
- [提示夹具](../../crates/engine-client/src/window/visuals/tactical_tests/feedback.rs)覆盖合并、负数、75 帧过期、迷雾清理、移动单位瞄准与建筑选中和预览。图层阴影不重复计作金额。按键与播报用本地输入、可控音频采样验证，未代替真人试听。
- [菜单夹具](../../crates/engine-client/src/window/visuals/skirmish_tests/render/menu.rs)用六组零售素材与盟苏画布验证设置、按钮、滑块及 Esc 返回。[统一战区的素材预算](m10-ability-acceptance.md#统一战区素材预算与本地门禁)另验。
- 无头 `movement-lifecycle`、`combat` 分别复验 500 帧，末帧 `32265c7d0eba294e`、`a63fdb791edbee4e`。这两个值仅用于 M7 对照。后续基准见 [M10 回放差分](m10-04-11-combat-and-production-audit.md#verification)。

<a id="gpu-comparison"></a>

## 同机离屏对照

集成显卡、Vulkan、1920×1080，本地测试构建独跑 `gpu_twenty_thousand_visible_entities_gpu_profile`。20,000 个合成精灵无丢弃。每项 60 个样本，计 CPU 提交至 GPU 完成，排除场景构造与读回。

| 场景 | 基线 P95 ms | M7 P95 ms | M7 绘制批次 |
| --- | ---: | ---: | --- |
| 不透明 | 17.489 | 16.766 | 主体 1 |
| 九成不透明 | 26.109 | 26.402 | 主体 1、透明 1 |
| 载荷 Pip | 36.839 | 37.127 | 主体 1、贴图 2 |
| 17 格满血条 | 未设此项 | 21.231 | 主体 1、贴图 1 |

17 格血条逐格提交 340,000 个四边形，P95 为 88.047 ms。横排预合成后降至 20,000 个，缓存上限 262,144 像素，斜排或超限仍逐格提交。载荷夹具另验 100,000 格合成两批。未测全选文字叠加世界特效。

### M7 后续本地性能复测

以 `3fe6903b` 为新基线，同设备、分辨率和测试构建，前后各独跑三轮，每轮每场景 60 帧，取三次 P95 的中位数。仅供本轮比较。

| 20,000 实体 | 改前 ms | 改后 ms | 降幅 |
| --- | ---: | ---: | ---: |
| 不透明 | 17.633 | 9.730 | 44.8% |
| 九成不透明 | 28.212 | 19.561 | 30.7% |
| 载荷 Pip | 43.301 | 17.136 | 60.4% |
| 17 格满血条 | 26.638 | 11.624 | 56.4% |

复用精灵排序存储，按原序号裁决同深度，连续相同材质复用查询，HUD 按绘制区间取材质。四场景前后 PPM 的 SHA-256 均相同，批次数不变，零丢弃。

多帧对照在单项测试内共用设备和队列，性能基准独立申请设备。矿石遮挡和拾取另验两种车体、两种资源各 12 档密度。

## 预设等价与未验范围

`YRDamagedBody`、`YRBuildUp`、`YRPoweredActivity` 分别收拢 21 个受损层、20 个建造与变卖层、14 个供电活动层。55 层展开前后逐键比对，字段和值均相同。

M7 未验离线生成包、远端规模和真人体验。十组编号、资金跳音、密集告警、倍率、鼠标模式、菜单焦点、盟苏和韩国语音及四栋设施见[集中复测](../roadmap.md#playtest-batch)。[辅助显示与可访问性](../roadmap.md#m16)另列。
