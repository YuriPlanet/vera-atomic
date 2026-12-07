# VERA Atomic 路线图

应用外壳按 `engine-client/src/app/` 与 `src/window/` 分层：`app` 负责共享场景、回放、零售素材和 CnCNet 装配，`window` 只在同时启用 `app` 与 `window` 时编译。`vera-headless` 提供 `run`、`record`、`verify`、`bench`、`spawn` 五个动词，可仅启用 `app` 运行。当前格式为 **Rules V34 / State Hash V46 / Replay V45**。

当前局内测试使用 [yr-sandbox 手测入口](manual-testing.md)；历史场景验收记录只说明对应旧版本，不能证明当前窗口或性能结果。

更新于 2026 年 12 月 7 日，记录至已合入的 `Locomotor V2`、M4c 阶段与泛对象和资源的独立验收，以及后续 **M4c-3 → M5 → M6 → V2** 规划。阶段编号沿用《原子化 INI 驱动 RTS 引擎》规格书，打勾表示已通过条目所列范围的验证。[文档总索引](README.md) · [总规格](atomic-engine-spec.md)

M0 已交付统一规则编译、原语接口规范及只读资产层。M1 已通过真实地图导入、地面移动、最小客户端、满 1,000 个实体的窗口追加巡逻及逐帧回放验收。M2 前置底座已通过仿真数据布局、表现缓存、模块职责及双平台规模验收。[架构图纸](architecture.md) · [工作区验证](../README.md#工作区与验证)

## 历史回放与阶段证据

M0 至 M4b 与 Locomotor V2 的历史基线为 Rules V25 / State Hash V34 / Replay V32。[PR #58](https://github.com/YuriPlanet/vera-atomic/pull/58) 的两项 500 帧黄金回放检查了第 200 帧输入差分。M4c-1 及 #63 使用 Rules V26 / State Hash V35 / Replay V33。#64、#66、#67 的格式和实测范围分别见下方阶段记录、[自由空间规模验证](https://github.com/YuriPlanet/vera-atomic/actions/runs/47273683904)及[地面移动规模验证](https://github.com/YuriPlanet/vera-atomic/actions/runs/47278703387)。

历史 V31 无头录像的 500 帧末帧分别为 `c91b5e9bb00069c1` 和 `811d3a9ebc7dfeb8`。V32 本机独立进程复验的 `movement-lifecycle` 与 `combat` 各 500 帧，末帧分别为 `0cc69f6a2c4cab46` 和 `55a1230c99a72aba`。[多栖综合 INI](../crates/engine-net/tests/amphibious_composite.rs)另完成 600 帧回读。Classic 与 Anytown 的历史对局录像分别复验 1,194 帧和 856 帧，范围见[历史对局](skirmish-ai.md#无头验收)。这些记录不代表当前源码的窗口、音频或规模性能。

## 当前基线与阶段总览

- **格式基线**：已验收历史基线为 **Rules V25** · **State Hash V34** · **Replay V32**；M4c-1 本机及 #63 已合并基线为 **Rules V26** · **State Hash V35** · **Replay V33**；#64 为 **Rules V26 / State Hash V36 / Replay V34**；#66 为 **Rules V26 / State Hash V37 / Replay V35**；地面移动专题为 **Rules V27 / State Hash V38 / Replay V36**。上一批 **Rules V30 / State Hash V41 / Replay V40** 的范围见[对象验收记录](#泛对象与资源验收)。已合并寻路批次为 **Rules V31 / State Hash V43 / Replay V42**；子格专题的历史基线为 **Rules V32 / State Hash V44 / Replay V43**，本机定向及双平台规模结果如下，常规 CI 结果见 [PR #83 检查记录](https://github.com/YuriPlanet/vera-atomic/pull/83/checks)。本批验收为无头，窗口手感待实测。
- **寻路与子格**：已合并的寻路支持纯 INI 拥堵代价和地面坡速、静态地形投影、动态结构封门、8×8 局部组件及有界粗走廊回退。当前子格批次按实体或静态移动器声明 1、3、5 个位置，只允许同 House 同布局共享；显式 1×1 footprint 可共享，多格和蓝图占整格。本机无头回归包括非中心开阔直线、途经占槽回退 A*、对角真实落格、同形及交叠多格变形，窗口手感待验。[参数与限制](rule-compiler.md#地形材料与移动)
- **子格专题无头验收**：子格集成 20/20、路径对照 27/27、移动 54/54、让格 9/9、仿真库 258/258；双 House 实际回填与沙盒快照 XY 各一项通过，未开窗口。两份 500 帧黄金 `movement-lifecycle` / `combat` 末帧为 `7ef2e9e5df819264` / `3bf6907b5cef8b53`；移除更新变量后重验，并分别检查第 200 帧输入差分。600 帧两栖综合摘要 `c4ec62f0462e42c5`；双 AI 末帧 `843a349213472d8d`，House 1 在帧 1748 获胜。这些本机结果不代表窗口验收。
- **双平台规模**：[运行 47499597769](https://github.com/YuriPlanet/vera-atomic/actions/runs/47499597769)使用源码 `7a72d31`，九组各 500 帧在 Windows 与 Linux 逐帧一致。第九档 `subcell` 为 32 House、20,000 活体、4,000 个初始五槽满格，验证 64 个实际移动和 32 次精确回填，末帧 `905073c2b7739e05`。该无头运行不覆盖窗口和 GPU。
- **本机寻路对照**：以 `vera-mod-base` 的共同可观察行为作为设计手感参考。窄走廊中的慢友军实际前移一格，后车经参考同侧外道到达；角点、中途共格和其他轨迹差异没有被归为完全一致，详见[逐案记录](../crates/engine-sim/tests/fixtures/pathfinding_parity/README.md)。此前 Rules V31 / State Hash V42 / Replay V41 的移动与生命周期、综合战斗录像独立回读各 500 帧，末帧分别为 `d4181c4455463ca3`、`6dd67028a8ffc01b`；这些历史结果不代表本批双平台 CI 或规模性能已验证。
- **仿真测试聚合**：基于 `5521ec6` 的整理工作树将 115 个集成测试入口归为 8 个领域。锁定依赖的本机测试中，258 项仿真单元测试与 734 项集成测试通过，1 项 20,000 实体规模测试按原条件忽略。735 项集成测试与原基线逐名核对，规模工作流的精确选择器保留该项。该结果不证明重基后的完整工作区、双平台 CI、黄金录像或运行性能，后续以对应执行记录为准。
- **测试构建单次对照**：2026 年 12 月 7 日在 Windows 使用 Rust/Cargo 1.99.0，以 `cargo test -p engine-sim --tests --no-run --locked --timings -j 4` 分别构建独立且初始为空的目标目录。基线 `e07b981` 的 115 个集成目标耗时 61.224 秒，分组版本 `9985e7d` 的 8 个集成目标耗时 31.585 秒，两次均成功。计时包括共同依赖编译、测试目标编译和链接及 Cargo 开销，不执行测试。先测基线再测分组，未清除操作系统文件缓存和依赖下载缓存，仅各采样一次，未做交替顺序或重复测量，不能据此断言稳定加速幅度或拆分编译与链接时间。
- **仿真源码整理**：`engine-sim/src/` 按七个领域收拢，未新增 crate。236 个 Rust 源文件中最大为 599 行，拆分后的 `world/topology.rs` 为 433 行，`motion/movement/motion.rs` 为 487 行。[领域职责](architecture.md#仿真源码组织) Windows 定向验证通过 `cargo check -p engine-sim --all-targets --locked` 和严格 `engine-sim` Clippy。`cargo test -p engine-sim --lib --locked` 的 258 项测试通过，测试函数名与原基线一致。依赖门禁、格式检查以及源码禁用项、版权和行数检查通过。本次整理的完整工作区门禁、黄金录像逐帧复验和双平台 CI 以本批 PR 的门禁记录为准，不据此推断窗口或规模性能。
- **产品边界锁定**：外部启动器为 CnCNet 客户端，本仓库**只负责局内引擎**（不开发局外大厅、联机房间或主菜单壳 UI）。
- **零售场景装配**：围墙、树木和矿柱映射到实体，矿田使用可回收的结构化瓦片资源；选定原生油井经通用归属变更事件和纯 INI 周期状态配置收益。录像保存结构化初始场景；对象无头规模和零售素材抽样已验证，用户窗口体验待测。[对象验收记录](#泛对象与资源验收)
- **泛对象化起步**：`AutoNameTag` 在规则编译期控制默认同名标签；标签 ID 与规则编码布局保持不变。[配置、静态与运行回归](rule-compiler.md)
- **自由空间运动底座**以单一运动体存储和两阶段步进处理冲量、受控飞行和弹体，共享碰撞预算；[PR #66](https://github.com/YuriPlanet/vera-atomic/pull/66) 六组 32 玩家、20,000 实体各 500 帧规模回放及满世界变形在 Windows/Linux 逐帧一致。[规模验证](https://github.com/YuriPlanet/vera-atomic/actions/runs/47273683904) · [飞行与碰撞](projectile-flight.md)
- **地面移动手感**：[PR #67](https://github.com/YuriPlanet/vera-atomic/pull/67) 的可配置转弯、余量、绕障、友军让格、编队和静态连通域已通过[双平台 CI](https://github.com/YuriPlanet/vera-atomic/actions/runs/47278701085)；[双平台规模回放](https://github.com/YuriPlanet/vera-atomic/actions/runs/47278703387) 验证 32 玩家、20,000 存活实体各配置 500 帧并比较双平台哈希。实际混战渲染性能及窗口手感待测。[纯 INI 场景](../crates/engine-sim/tests/movement/pathfinding_feel.rs)
- **客户端编队与表现**：客户端已实现 `F` 拖线编队（`Shift` 方阵）、`O` 锁阵、普通移动保持队形，以及移动/攻击/编队地面波纹与最短弧朝向插值。客户端可执行程序无头测试 152 项通过、10 项忽略；两份既有 V36 录像各 500 帧逐帧一致，末帧分别为 `17498787253ec4bd`、`e85ab3eb93688aeb`，第 200 帧输入扰动产生分歧。格式保持 Rules V27 / State Hash V38 / Replay V36。窗口手感与 GPU 性能待实测。

| 阶段 | 状态 | 核心定位与验证门禁 |
| :--- | :--- | :--- |
| **M0 – M3** | ✅ 已闭环 | 8-Crate 与门禁、6 套黄金 INI、`EntityStore`/ECA/伤害/状态、统一容器挂点、双模队列与数据链 |
| **M4a – M4b** | ✅ 代码闭环 | 硬件深度 SHP/VXL/TMP、F3/F5 热重载、15 TPS+插值、`cpal` 音频、双 AI 无头与零售 Anytown 闭环（窗口手动实测待补） |
| **Locomotor V2** | ✅ 已交付 | `PR #56–#58`：`LandType`、8 向/拉直、`VectorMotion`、三维冲量与活体抛射、空军、撞墙与碾压 |
| **M4c（当前阶段）** | M4c-1 完成规模回放，#61–#63 已合并，操作账本与位姿专题已验收；[无头混战测量](#技能生命周期混战测量)已记录 | **泛技能化大一统**、动态限时 UI、[纯 INI 画布](ui-layout.md)配置/几何/交互及用户窗口体验 |
| **M5** | 📋 已规划 | 寻路原生手感对齐（INI 可配）+ `SurfaceId` 桥梁与 `Clearance` 净空图、32 玩家迷雾、实证并行、快照重连与 CnCNet L2 联机 |
| **M6** | 📋 已规划 | RA2/Ares/Phobos 迁移脚本、去符号 `.vrules`、`.vpak`/`.fingerprints`、Schema 稳定后 LSP/构筑器导出、轻量混装管理器 |
| **V2** | 📋 长期演进 | 自由角点高度网格（铲除预制斜坡）、立体多层桥梁寻路、战役触发器迁移与可选隔离极客扩展口 |

### 寻路专题无头规模对照

对照运行使用 PR1 的实际运行时代码及仅改变规模夹具的[基线源码 `5369950`](https://github.com/YuriPlanet/vera-atomic/commit/5369950fc)，开放各区域的通道，以便真实检验地面通过。与候选使用相同夹具；[Windows 和 Linux 的八组配置对照运行](https://github.com/YuriPlanet/vera-atomic/actions/runs/47490711045)均通过。以下为开启阶段观测的混战样本，每平台各 500 帧，32 House、20,000 活实体；两平台末帧哈希均为 `00eb742792f38c74`，地面移动 3,699 个、空中移动 3,200 个，各 House 穿门 22–38 个。

| 平台 | Ground 阶段每帧均值 | Ground 阶段 P95 |
| :--- | ---: | ---: |
| Linux | 31.150221 ms | 72.280662 ms |
| Windows | 31.510364 ms | 72.613200 ms |

[PR2 候选 `c8156563` 的同夹具运行](https://github.com/YuriPlanet/vera-atomic/actions/runs/47490999093)在 Windows 和 Linux 的八组配置及跨平台比较均通过；混战观测开启和关闭两模式、两平台各 500 帧逐帧哈希一致，末帧为 `241909dc38cdf514`。混战样本中地面移动 3,696 个、空中移动 3,200 个，各 House 穿门 24–38 个。累计处理 16,000 个路径请求；A* 堆弹出 12,139,929 次，对照为 5,479,874 次；路径代价检查 270,301,157 次，对照为 370,110,833 次。

| 平台，观测开启 | Ground 每帧均值 | Ground P95 | 整帧步进均值 | 整帧步进 P95 |
| :--- | ---: | ---: | ---: | ---: |
| Linux | 11.658052 ms | 28.572907 ms | 17.239056 ms | 34.052847 ms |
| Windows | 12.897448 ms | 30.576300 ms | 18.665101 ms | 36.230100 ms |

[PR2 最终双平台规模运行](https://github.com/YuriPlanet/vera-atomic/actions/runs/47493814834)的同夹具 Ground 每帧均值 / P95：Linux 为 **8.949 / 22.036 ms**，Windows 为 **10.711 / 24.911 ms**；上表保留早期候选数据。PR1 同夹具基线分别为 Linux **31.150 / 72.281 ms** 和 Windows **31.510 / 72.613 ms**。

[PR3 双平台规模运行](https://github.com/YuriPlanet/vera-atomic/actions/runs/47499597769)测量源码 `7a72d31` 的同夹具混战：地面移动 3,696 个、空中移动 3,200 个，各 House 穿门 24–38 个，末帧 `2728569be3fbb27c`。Ground 每帧均值 / P95：Linux **14.242 / 34.480 ms**，Windows **9.508 / 22.504 ms**；数值属于该次运行及源码，并非对其他提交或环境的测量。

这是同一规模夹具各平台的无头对照，不包含客户端画面或 GPU，也不能代表窗口操作体验或其他地图的收益。此前[封闭通道的诊断运行](https://github.com/YuriPlanet/vera-atomic/actions/runs/47490157660)在两端均未满足穿门检查；它用于发现夹具封路，不能作为优化前后性能数据。[规模场景和观测口径](../crates/engine-client/src/app/suites/scale/mixed_combat.rs) · [运行脚本](../.github/scripts/run-m2-scale.ps1)

### 泛对象与资源验收

[PR #73](https://github.com/YuriPlanet/vera-atomic/pull/73) 的 `AutoNameTag` 静态与运行回归覆盖分层默认、预设及显式配置；七份既有 V28 规则编码逐字节不变，两份 500 帧黄金末帧分别为 `c0917607a60d722a`、`5f91c2a5d4679157`。[PR #74](https://github.com/YuriPlanet/vera-atomic/pull/74) 接入可信初始场景和墙树；[PR #75](https://github.com/YuriPlanet/vera-atomic/pull/75) 的纯 INI 运行回归覆盖非排他工具箱接触、单次销毁领奖及冲突；[PR #76](https://github.com/YuriPlanet/vera-atomic/pull/76) 覆盖矿柱、矿格及油井；[PR #77](https://github.com/YuriPlanet/vera-atomic/pull/77) 简化工作区与常规 PR 门禁。这些静态编译及无头行为测试与下述规模场景各有范围。

本机门禁包括依赖、格式、严格 Clippy 和锁定依赖的测试，共 1,596 项通过、33 项忽略。本批重跑两项黄金单测及第 200 帧输入差分，均通过。以下独立进程回放及零售 Anytown 实测继承自 #76，源码为 [`bdd2f63e2174d62483d8fc5d8644a35539713027`](https://github.com/YuriPlanet/vera-atomic/commit/bdd2f63e2174d62483d8fc5d8644a35539713027)：V40 移动与生命周期、综合战斗黄金场景各独立回读 500 帧，末帧分别为 `dfcf81edbb470b68`、`b46ad205b6bb1e2e`。实际安装的零售 Anytown 地图和素材经无头装配与拾取抽样：映射 607 个场景实体（95 段墙、504 棵树、8 个矿柱），500 帧结束存活 611 个，地图哈希 `60e0d5689e68b355`，独立进程回读末帧 `1baa069cd5087e8b`。该地图没有自然油井；原生油井导入、捕获与收益由合成地图和无头回归验证。用户窗口操作及 GPU 性能仍待实测。

对象规模使用合成 512×512 地图、16 片 64×64 矿斑，初始 65,536 个矿格；每帧资源预算 4,096，首批到期工作延迟 15 帧清空。场景检查矿格满额拒绝、采空释放配额、改格播种，以及新矿格从创建帧加周期后再生。每个平台均运行 500 帧，每帧有 32 个 House，总计 20,000 个活实体：初始含 8,192 段墙、6,144 棵树、2,048 个箱子、1,024 个矿柱、512 座油井和 2,080 个移动单位。场景检查 1,920 次接触记分、1,920 次箱子同格可信换代、320 次墙体换代及油井移交后到期结算；工具箱单次销毁领奖由 #75 的纯 INI 回归单独覆盖。

[双平台对象规模运行及日志](https://github.com/YuriPlanet/vera-atomic/actions/runs/47469571865) 使用源码 `98d912cc66d58bf9eb89e724474a9dd82ea59fa0`、Release、Rust 1.100.1、x64 和 4 逻辑核；Windows 版本为 10.0.26100，Linux 为 Ubuntu 26.04.1 LTS。两平台 500 条状态哈希逐帧一致，首帧 `e930a4ac7c48e5a3`、末帧 `a0b3682557b27a43`，序列 SHA-256 为 `299bea4649ed95a3bdc7ce2bc28388bd63521f08b819112310b83f1db3a86915`。V40 录像独立回读通过，双平台文件逐字节相同，SHA-256 为 `808780cdb86d5fdf6f17a85e15b523d97293af496ae6d889831d681dc5c82c25`。

| 平台 | 含录像步进 P50 | 含录像步进 P95 | 独立回读 | 进程峰值工作集 |
| :--- | ---: | ---: | ---: | ---: |
| Linux | 9.333 ms | 9.938 ms | 2.398 s | 78,458,880 B |
| Windows | 11.366 ms | 13.934 ms | 2.855 s | 78,954,496 B |

步进计时包含 `SessionHost` 录像步骤和逻辑哈希，不含探针、录像回读和渲染；峰值工作集是整个 CLI 的采样值。这是各平台一次无头运行，不能推断窗口体验、GPU 性能或 M5 验收。运行方式使用[现有规模脚本](../.github/scripts/run-m2-scale.ps1)的 `-Suite objects`；场景原稿见[纯 INI](../crates/engine-client/src/app/suites/scale/scale_objects.ini)。

### 技能生命周期混战测量

此前技能专题零语义收口使用 **Rules V28 / State Hash V39 / Replay V37**。[PR #71](https://github.com/YuriPlanet/vera-atomic/pull/71) 已合并，作为本批对照的提交为 `a4288d29229a762b2f676702a5e79381097b6623`。两份各 500 帧的黄金场景用于逐帧哈希对照；六组历史规模场景分别覆盖常态移动、突发寻路、状态、生产积压、技能到期和友军让格。它们与下面的混战剖析是不同的验收项目。

混战入口为 `vera-headless bench m2-scale mixed-combat-off HASH_OUTPUT` 与 `vera-headless bench m2-scale mixed-combat-on HASH_OUTPUT`。两者使用同一场景与输入，混合瞬时和充能武器、队列生产与研发、主动施法、地面与自由空间移动；`on` 启用只读阶段观测。运行已比较两种模式及双平台的逐帧状态哈希，并记录源码、规则、地图、构建和机器信息。[场景与统计实现](../crates/engine-client/src/app/suites/scale/mixed_combat.rs) · [纯 INI 场景](../crates/engine-client/src/app/suites/scale/scale_mixed.ini)

步进与只读表现快照分别计时，报告均值和 P95；阶段计时不重叠，阶段内部触发的事件归触发它的父阶段。观测记录候选和工作预算、生产与技能到期处理数量、等待帧数及积压，并记录进程峰值工作集。`on` 的步进和阶段耗时包含采样开销；测量范围是无头仿真与单观察方只读快照。

本批远端运行使用 Release、Rust 1.100.1，源码提交 `29ebacdcfb3af308493977b31cd75a5d6a339df8`；Linux 为 Ubuntu 26.04.1、4 vCPU AMD EPYC 9V74，Windows 为 4 vCPU AMD EPYC 7763。[本次工作流及原始日志](https://github.com/YuriPlanet/vera-atomic/actions/runs/47311521579) · [#71 规模基线](https://github.com/YuriPlanet/vera-atomic/actions/runs/47307388431)（测试源码 `910aaf3`，合入主线 `a4288d2`）。以下为各模式在各平台的一次 GitHub runner 采样；估算观测开销需要多次可比采样。

六组历史规模在两平台各 500 帧，共 6,000 个帧样本，全部与 #71 对照逐帧一致；满世界变形哈希为 `e197cfd33613ad70`。混战两平台、观测开关两模式共四组各 500 帧的哈希全部逐帧一致，末帧 `07f77f8b48ddb528`，地图 `06c1bd23c8bc6f25`、规则 `2ebbfe57c44e54e2`。每帧 32 个 House、20,000 个存活实体，各 House 625 个；单观察方只读快照每帧均含 20,000 个实体。两份 500 帧黄金基准未刷新：移动末帧 `c0917607a60d722a`，战斗末帧 `5f91c2a5d4679157`，保留第 200 帧输入差分检查。格式保持 Rules V28 / State Hash V39 / Replay V37。

| 平台 | 阶段观测 | 仿真步进均值 ms | 步进 P95 ms | 快照均值 ms | 快照 P95 ms | 峰值工作集 MiB |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: |
| Linux | off | 35.619023 | 120.472517 | 1.076199 | 1.165335 | 31.80 |
| Linux | on | 35.492534 | 118.527335 | 1.054612 | 1.129323 | 31.94 |
| Windows | off | 45.111711 | 152.621600 | 2.178247 | 2.596400 | 33.22 |
| Windows | on | 46.317112 | 153.696300 | 2.336407 | 3.163100 | 33.28 |

观测开启时各阶段的每帧均值和 P95 如下，单位为 ms。阶段 P95 与整帧 P95 分别从各自样本计算。

| 阶段 | Linux 均值 | Linux P95 | Windows 均值 | Windows P95 |
| :--- | ---: | ---: | ---: | ---: |
| 命令 | 0.010423 | 0.009634 | 0.012589 | 0.010300 |
| 根事件 | 0.000332 | 0.000551 | 0.000916 | 0.001600 |
| 地面 | 30.920353 | 113.878951 | 40.044940 | 147.914000 |
| 向量实体 | 1.192457 | 1.452325 | 1.557087 | 2.185900 |
| 格事件 | 0.000292 | 0.000541 | 0.000413 | 0.000700 |
| 向量弹体 | 0.003459 | 0.003656 | 0.007814 | 0.013200 |
| 经济 | 0.002154 | 0.003355 | 0.003300 | 0.004000 |
| 武器校验 | 0.068900 | 0.105295 | 0.076332 | 0.108700 |
| 生产 | 0.001330 | 0.001662 | 0.002086 | 0.001700 |
| 技能 | 0.151834 | 0.312791 | 0.230959 | 0.478200 |
| 武器 | 3.108441 | 3.303725 | 4.340197 | 6.302500 |
| ECA / 状态 | 0.029900 | 0.055061 | 0.036480 | 0.063900 |
| 自动生产 | 0.000472 | 0.000751 | 0.000754 | 0.001000 |

场景实际完成瞬时射击 26,276 次、充能射击 26,034 次、累计伤害 52,310，地面和空中移动实体分别为 4,160 和 3,200；出厂、研发和主动技能各完成 32 次，总费用 480。生产订单在场景第 1 帧入队、第 2 帧暂停、第 100 帧恢复，最后于第 104 帧完成。观测模式累计武器候选访问 23,096,009 次、消耗 32,794,215 工作单位；生产就绪尝试 64 次、生产充能到期处理 160 次，技能就绪尝试 26,098 次、技能充能到期处理 26,066 次。生产待处理与技能排程峰值分别为 64 和 250，移动积压峰值为 4,128。已处理的生产就绪、生产充能和技能就绪任务的最大调度迟延均为 0 帧；生产与技能就绪堆在阶段结束时已到期未处理条目均为空（`None`）。完整订单等待从入队到出厂，包含手动暂停时间。

地面阶段在本次采样中占据主要步进时间。两平台两种模式的整帧 P95 均超过 15 TPS 对应的约 66.67 ms 帧时；用户窗口、GPU 和同屏渲染另待测量，M5 性能、多核和联机门禁仍待验收。

## M0 规则编译与资产底座

- [x] 建立八个 crate，CI 检查依赖白名单、单文件 1,000 行、仿真禁用类型与设施、格式和 Clippy。[工作区门禁](../.github/scripts/check-workspace.ps1)
- [x] 单份与多层 INI 共用加载器和强类型 `Rules`。内置预设、用户预设及兼容键映射使用 INI 定义。规则数值编码与源位置符号表分离，静态断链和组合环可以定位到文件、节和行。[规则编译器说明](rule-compiler.md)
- [x] 六套规格场景均通过静态编译并生成无字符串的数值表。主武器、护盾和生产奖励预设与手写原子规则通过等价校验。[六套黄金用例](../crates/engine-schema/tests/rule_compiler.rs)
- [x] 移植 MIX、SHP、VXL、HVA、TMP、PAL、CSF 只读解码。加密 MIX 和部分 CSF、VXL、HVA、PAL 用本机游戏数据抽样验证，SHP 与 TMP 通过合成用例。[资产来源与验证范围](../crates/engine-assets/NOTICE.md)
- [x] 冻结十原语的字段、状态所有权和读写约定，明确真实地图、移动和表现快照的 M1 交接面。[原语接口规范](primitive-contracts.md)
- [x] 通过 `ArchiveSource` 从目录和 `.mix` 读取资源，验证大小写、资源缺失、读取上限和损坏条目。`.vpak` 后端在 M6 接入。[合成测试](../crates/engine-assets/tests/archive_source.rs)
- [x] 工作区统一声明 `GPL-3.0-only`，保留解码器上游来源与许可。依赖门禁允许 `engine-map` 和 `engine-client` 在实际接入时单向依赖 `engine-assets`。[当前资产边界](architecture.md#当前-cargo-依赖) · [许可证](../LICENSE)

## M1 真实地图、移动与表现快照

- [x] 实现代际实体句柄、SoA 热数据、分页标签位集、稀疏计数器和按实体清理的反向索引。运行时支持实体与阵营级标签和计数器。[仿真存储](../crates/engine-sim/src/core/storage.rs)
- [x] 实现 Q32.32 检查算术、固定帧命令提交、内存离线回放和逐帧 `state_hash`。合成场景已有 Windows 与 Linux 共用的 1,000 帧回放基准。[定点数](../crates/engine-math/src/lib.rs) · [回放回归](../crates/engine-net/tests/replay.rs)
- [x] 接入 Ally、Side、Global 标签和 Ally、Global 计数器，验证联盟变更、类型化作用域以及无来源的全局事件。仿真入口执行 32 玩家槽和 20,000 活实体上限。[作用域与容量回归](../crates/engine-sim/tests/movement/movement.rs)
- [x] 导入真实 `.map` 的地形高度与 GroundTrack 静态阻挡，建立 8×8 分块和四邻通行边。本机原版 Anytown 的最大连通分量可容纳 1,000 个实体。[地图来源与验证](../crates/engine-map/NOTICE.md)
- [x] 实现 GroundTrack 地面移动器、编队落点、动态占用和可排队、可循环的指令链。框选交互随客户端交付。[移动回归](../crates/engine-sim/tests/movement/movement.rs)
- [x] 用 `RenderFramePacket` 连接仿真和 `wgpu` 客户端。窗口支持地形绘制、框选、移动和追加巡逻，独立无界面入口复用同一场景驱动。真实窗口手动验收单独记录。
- [x] 用真实 Anytown 执行 1,000 实体脚本场景并在新进程校验 1,000 帧。脚本运行有 864 个实体到达、472 个完成巡逻循环。Windows 和 Linux CI 共用合成地形的 1,000 帧基准，保留 M0 回归和输入变化的首个分歧帧检查。
- [x] 单 crate 增量验证低于 5 秒。Windows x64、16 逻辑核、Rust 1.99.0，预热后逐次触碰同一仿真文件并执行 `cargo test -p engine-sim --locked`，三次中位数为 1.532 秒。
- [x] 在原版 Anytown 上使用窗口客户端框选 1,000 个实体，第 1 帧提交移动，第 154 帧向同一组 1,000 个不同实体追加三个巡逻点。窗口结束时有 544 个实体到达、19 个完成巡逻回环。独立无界面进程逐帧校验录像前 1,000 帧，第 1,000 帧哈希为 `a4cbbc44cce16cd0`。原始录像因退出时多录一个无指令帧而共有 1,001 帧，完整录像也已通过逐帧校验。

## M2 事件、目标筛选与战斗

收口使用规则 V14、状态哈希 V21 和录像 V19。保留 500 帧战斗与第 200 帧输入差分门禁。双平台规模场景分别覆盖常态移动与生命周期、突发寻路及有界状态验证，混战和同屏渲染留给 M5。[战斗回放](tile-effects.md#500-帧战斗录像) · [规模工作流](../.github/workflows/m2-scale.yml)

- [x] 拆分事件写入与共用实体出生登记，V17 四份原场景回放逐帧一致。[PR #31](https://github.com/YuriPlanet/vera-atomic/pull/31)
- [x] 动态状态在完整事件桶后处理，验证每帧最多 65,536 次工作。独立治疗与攻击者侧伤害钩子支持按实际损失吸血。V18 的超额状态场景在 Windows 与 Linux 各运行 500 帧，逐帧一致。[PR #32](https://github.com/YuriPlanet/vera-atomic/pull/32) · [V18 状态规模](https://github.com/YuriPlanet/vera-atomic/actions/runs/46787704079) · [状态契约](status.md)
- [x] 圆形为新溅射默认，显式方形保留既有距离衰减。地面页按占用位访问并释放空页，直线、追踪与 `Raise` 巡航按欧氏速度推进，发射武器可仅用目标筛选器。V19 的常态、突发和状态规模场景各 500 帧跨平台一致。[PR #33](https://github.com/YuriPlanet/vera-atomic/pull/33) · [弹道与溅射契约](projectile-flight.md) · [V19 规模验收](https://github.com/YuriPlanet/vera-atomic/actions/runs/46788598057)

| 历史验收 | 范围与证据 |
| --- | --- |
| V16 战斗回放 | Windows 和 Linux CI 均以独立进程录制、验收原 500 帧场景，末帧 `7247b2d3d979a05d`。[CI](https://github.com/YuriPlanet/vera-atomic/actions/runs/46694153684) |
| V17 战斗回放 | 同一 500 帧场景末帧 `add58332fdad51b6`。第 200 帧输入差分首次在第 200 帧出现。新增战斗行为由定向纯 INI 回归断言。[CI](https://github.com/YuriPlanet/vera-atomic/actions/runs/46696391221) · [战斗验收](tile-effects.md#500-帧战斗录像) · [状态回归](status.md) |
| V17 规模回放 | 32 玩家、20,000 个活实体，常态及突发移动各 500 帧，Windows 和 Linux 逐帧一致。末帧分别为 `6d8571a236a07076`、`dbdaa2b0cbeee44d`，覆盖移动、寻路与实体生命周期。[规模工作流](https://github.com/YuriPlanet/vera-atomic/actions/runs/46696388028) |

前置整改按 [AGENTS.md](../AGENTS.md) 执行并独立验收：

- [x] 静态地图和动态占用按有界格域直接索引。验证地图指纹、负坐标、稀疏空洞、移动预留及销毁释放。
- [x] M2 时 A* 已复用直接索引工作区，寻路按帧和句柄排队，每帧最多处理 32 个请求，编队局部扩展每个目标最多检查 65,536 格。后续寻路专题将粗图、细搜索等纳入请求工作预算，并加入独立路径批次；运动占位仍按稳定顺序仲裁。[移动实现](../crates/engine-sim/src/motion/movement.rs)
- [x] 代码提交 `1c0a6cb` 在 Windows 与 Linux 各通过两种 500 帧规模场景，每帧 32 个阵营、20,000 个活实体，两平台哈希逐帧一致。常态场景完成 320 次实体替换，突发场景处理 16,000 个寻路请求。[规模验收](https://github.com/YuriPlanet/vera-atomic/actions/runs/46596213297)
- [x] 在 V9 战斗回放代码提交 `44711bc` 复跑同两种 Release 移动规模场景。Windows 与 Linux 的 500 帧逐帧一致，常态末帧为 `ee1a8d80ac6939b7`，突发末帧为 `ed90069dd859cc1e`。[V9 规模工作流](https://github.com/YuriPlanet/vera-atomic/actions/runs/46632356563)
- [x] 场景和快照装配移到可执行入口，`engine-net` 保留通用回放。调用方提供有序 `ArchiveSource`，默认 CI 验证不含窗口和 GPU 依赖的无界面入口，并新增 M2 500 帧回放。
- [x] 地形索引、拾取分块和静态顶点随地图创建，静态缓冲在窗口初始化时上传。相机与动态几何保留独立更新路径，测试覆盖原有遮挡、拾取与框选。
- [x] 在 Anytown 窗口验证缩放、拖动和框选。录像第 1 帧移动，第 143 帧向同一组 1,000 个实体追加三个巡逻点。地形构建、上传各一次，独立无界面进程校验全部 500 帧，末帧哈希为 `ab273dca8e8161e4`。
- [x] `EntityStore` 统一实体生命周期和反向索引。移动队列与路径按实际接单分配，作用域标签使用稀疏位集，仿真门禁禁止 `BTreeSet`。外部 `EntityId` 独立分配，回放从 V3 起维护单一命令编码。原始 Anytown V1 与 V2 录像可用历史提交 `93b0f5d` 及相同地图和规则校验。
- [x] 生成与计数变更按事件和实体模板分桶。计数变化绑定被修改的作用域。每桶基于同一事件前态求值，校验通过后批量提交并广度优先处理派生事件。深度上限为 16，每根与每帧派生预算分别为 256 和 4,096。超限记录诊断并舍弃整桶写集，下一帧重置帧预算。[事件回归](../crates/engine-sim/tests/topology_and_objects/simulation.rs)
- [x] 到期帧调度运行一次性信号、带条件的重排，以及实体和全局周期。验收同帧刷新、同一目标的同批前态、销毁与代际复用，以及计时器状态哈希。[计时器回归](../crates/engine-sim/tests/status_and_events/events.rs)
- [x] 运行具名条件并限制展开步数。到期计时器支持 `Reset`、`Cancel`、`AddDuration` 和 `TriggeredTimes`。复验同桶合并、延期、取消和代际复用。回放升至 V4。[运行回归](../crates/engine-sim/tests/status_and_events/events.rs)
- [x] 在 500 帧战斗验收入口将事件诊断映射到 INI 源位置，并用超预算规则验证定位。校验受击先于到期恢复，第 200 帧改动首次在第 200 帧分歧。[战斗回放](tile-effects.md#500-帧战斗录像)
- [x] 自动武器按空间分块查候选，匹配阵营关系、标签、距离与具名条件。槽位按配置顺序选择，目标按距离和句柄裁决，射击与伤害共用 `Armor`/`Verses` 查表。已验收瞬时命中、冷却及索敌预算。[自动武器](automatic-weapons.md)
- [x] 事件和自动武器复用具名 `Op` 叶效果与多级引用，保留原事件角色；纯 INI 用例覆盖同桶、伤害钩子、定时恢复和引用工作预算。[具名效果叶检视](adr-named-effect-leaves.md)
- [x] 事件支持同帧 `Sequence` 串联提交。阶段派生的事件和伤害结算完成后，再以新前态执行下一阶段。纯 INI 验收覆盖事件改名、预算熔断和代际失效。[串联效果契约](effect-sequences.md)
- [x] 自动武器、溅射和精确地格共用空间索引。默认索敌读取生命分桶，地面查询读取提交后的实际位置。[空间查询契约](adr-search-filter-cooldown.md)
- [x] 实体持有绝对世界高度 `z`、`Layer` 和预留的 `surface_id=0`。地面按实际所在格对齐，五种飞行轨迹按发射与瞄准高程推进。空间索引读取实体姿态，客户端按同一高度绘制和选择。[弹道契约](projectile-flight.md) · [表现数据契约](primitive-contracts.md)
- [x] 录像 V13 的 500 帧战斗回放在 Windows 与 Linux 录制并校验，第 200 帧输入差分通过。两平台另各跑 32 玩家、20,000 活实体的常态和突发移动场景，各 500 帧哈希逐帧一致。规模场景覆盖移动、寻路和实体生命周期。[世界高度 PR](https://github.com/YuriPlanet/vera-atomic/pull/24) · [V13 规模工作流](https://github.com/YuriPlanet/vera-atomic/actions/runs/46650841231)
- [x] 隔离同帧 `Sequence` 的事件根，保留普通命中的帧阶段和入队顺序。即时直击与溅射共享命中预算，耗尽时整次取消且保留冷却状态。仿真与表现共用每级 13/32 格的高度标尺。本片交付时使用规则编码 V9、状态哈希 V16、录像 V14。[事件根回归](effect-sequences.md) · [武器预算](automatic-weapons.md) · [PR #27](https://github.com/YuriPlanet/vera-atomic/pull/27)
- [x] 纯 INI 合成用例覆盖固定时间弧线、限转追踪、垂直下降与先升后巡航、散布复现、到达和生命周期清理、有限半径范围伤害及事件和查询预算；黄金用例 1 通过运行时选炮、发射与命中测试。[飞行契约](projectile-flight.md)
- [x] 实现基础伤害管线，从火力倍率、`Armor`/`Verses` 和受伤倍率进入拦截、致死拦截、生命结算、受击后事件和死亡事件。用黄金例 3 验证护盾溢出与同帧受击优先，验证 `PreventDeath` 和死亡后槽位复用。[伤害回归](../crates/engine-sim/tests/combat/damage.rs)
- [x] 用分块索引和通用 `SearchArea` 实现 2D/3D、排序、层与表面筛选。事件区域支持同桶 `Set` 和嵌套搜索。纯 INI 验收带标签弹体拦截、普通诱饵隔离及空中溅射。[区域契约与验收](adr-search-filter-cooldown.md)
- [x] 接入护甲前同步改写、有界定点 `ValueExpr` 与 `CasterHouse` 快照。纯 INI 验收护盾自身护甲、单次上限、穿透和溢出、吸血和反伤，以及投射物和到期信号在施法者死亡及槽位复用后的阵营归属。[伤害契约](damage-primitives.md)
- [x] 实现按来源存储、叠加与撤销数值修饰器。战斗和移动已读取火力、受伤、移速、攻速和射程倍率，回归覆盖运行结果与状态哈希。
- [x] 通过 INI 地格信号运行伤害区、医疗区和检查点。验证地格刷新、持续期、占用者换入换出、免疫标签和作用域来源，统一进入 500 帧战斗录像。[地格信号](tile-effects.md)
- [x] 接入稀疏 `Status`，组合数值修饰、周期效果、同步伤害响应及禁用和移除条件。同一实体的同时到期脉冲基于共同前态提交。纯 INI 验收同帧先受击再恢复、己方弹体隔离、反伤者获得击杀归属，以及 `Interceptor.Range` 与 `PointDefense` 的等价展开和运行结果。[状态契约与回归](status.md)
- [x] 接入 CnCNet L1 本地 Scout 场景。以官方 CnCNet YR 9.4.2 和 Steam 版原版资产启动 Anytown。窗口人工确认，独立无界面进程复查同一份启动文件和地图。[L1 实测](cncnet-l1.md#官方客户端实测)

## M3 技能、容器挂点、生产与数据链

- [x] 完成 M3 开工前审查整改。规则支持内联数值和具名伤害来源，有序同步阶段组合护盾并在失败时回滚本钩子，自动武器接入共享效果执行器。回放基准收敛到移动生命周期与综合战斗。规则 V15、状态 V22、录像 V20。[伤害](damage-primitives.md) · [自动武器](automatic-weapons.md) · [回放](../README.md#合成回放规模压测与基线维护)
- [x] 接入有地图的主动技能充能、冷却、取消、多段选点与三种付费模式。黄金 04 验收跨帧捕获和重定位。无头合成战斗验收技能追踪、关闭时零记录分配与逐帧哈希一致。[主动技能契约](abilities.md)
- [x] 交付稀疏容器和在图挂点，验收运兵装卸与独立受击的旋转部件。驻军、甲板、寄生和其他复杂组合按各玩法推进。[容器与挂点](topology.md)
- [x] 交付保留生命比例的同格新代际变形，以及 `TransferOwner`、`RecordOwner`、`RestoreOwner` 归属组合。经验、计数器、挂载态和其他控制原语留待后续切片。[变形与归属](topology.md)
- [x] 交付单厂 FIFO 生产队列、成功入队扣费、堵塞等待、真实出厂事件与销毁退款。规则 V16、状态 V23、录像 V21。[运行契约与回归](production.md)
- [x] 扩展 `QueueManager` 支持双模生产配置（`Scope=Entity` 每厂独立产线为默认，`Scope=House` 阵营共享队列配主厂失效回退，均支持 `SingleThread` / `MultiThread_Parallel` 与 `Concurrency`）与 `ModifierStack` 速率倍乘（`BuildSpeed` / `RechargeSpeed`，支持归零暂停与变更时惰性重算进度）。
- [x] 验收陆地多格建筑蓝图确认、出厂集结与父子数据链失联的 `Keep` 和 `Detach`。海陆混合占地、`Bib`、最近边缘测距、碾压与 `Transfer` 列入后续切片；当时 `Transfer` 可解析但运行期未支持，M4c-1 已通过本机回归。[黄金 05](production.md#工厂数据链与集结)
- [x] 友军局部主动让格。M3 当时按固定四邻格顺序寻找空位。当前地面移动专题扩展为八邻域：有行进方向时优先侧向，无方向入口保留原四邻优先顺序，再检查斜向；让格仍遵守地形、占位和斜角通行限制。保留敌军卡位、移动预留和离散停格；单格产品的工厂出口复用此逻辑。[纯 INI 回归](../crates/engine-sim/tests/movement/local_yield.rs) · [规模场景](../crates/engine-client/src/app/suites/scale/yielding.rs)
- [x] 黄金 06 按 House 累计实际出厂并完成奖励排产，覆盖余量、工厂等待、退款补发和阵营隔离。黄金 02 验收固定路线、原子采矿转移及本 House 卸货。规则 V17、状态 V24、录像 V22。[生产与经济回归](production.md)
- [x] 黄金 02、04、05、06 原稿进入运行时回归。规则 V19、状态 V26、录像 V24。
- [x] M3 审查整改统一调度与取消，支持区域目标组、事件入队、出厂效果链与动态数据链，修正变形锚点和蓝图显示。规则 V20、状态 V27、录像 V25。[技能](abilities.md) · [生产](production.md) · [拓扑](topology.md)
- [x] 冻结 M3 基线。House 队列在零工厂时可查询和取消，实体生产离图停表，透明度由客户端从规则求值，运行时拒载带具体字段或操作。规则 V20、状态 V28、录像 V26。生产分期扣费、单实体多队列与自动排产合并随后续切片推进；当时 `SourceLost::Transfer` 可解析但运行期尚未支持，M4c-1 已通过本机回归。[生产契约](production.md) · [拒载回归](../crates/engine-sim/tests/topology_and_objects/runtime_support.rs)

## M4a 最小可玩垂直切片

- [x] 校准统一客户端投影。零售 TMP 样本尺寸为 60×30 像素，高程按半格高 15 像素投影。渲染、裁剪与拾取覆盖固定坐标回归。[投影实现](../crates/engine-client/src/lib.rs)
- [x] 固定跨线程表现契约。实体状态包含生命与配置槽读数，瞬态开火和到达保留帧内顺序，传送序号标记插值断点。`UiBindingPacket` 按观察 House 提供资源、两种队列、技能和按钮状态。相同 V26 战斗录像在观测开启时逐帧通过。[表现边界](primitive-contracts.md#10-数据驱动-ui-与视觉)
- [x] 从零售地图导入 `TerrainVisuals` 并使用 TMP/PAL 图集绘制。Anytown 离屏实测验证真实坡面接缝、拾取像素与 GI 样本锚点。[零售回归](../crates/engine-client/src/app/retail/tests.rs)
- [x] 在 Anytown 原生窗口验收缩放、平移和拾取。框选并指挥 128 个实体抵达，地形构建、上传各一次。V26 录像由独立无界面进程逐帧核对 240 帧，末帧哈希为 `efae3b87e5a38df2`。
- [x] 接通静态地形和 SHP/VXL 实体的硬件深度，验证子图像素、真实实体、透明蓝图、计量条、开火偏移和命中效果。Anytown 零售同屏与硬件读回覆盖遮挡、拾取和 1.5 倍缩放的接缝，V20/V28/V26 黄金基准保持一致。[真实素材回归](../crates/engine-client/src/window/visuals/retail_tests.rs)
- [x] 声明式侧栏消费 `UiBindingPacket`，显示资源、生命、计量、`Scope=House` 共享队列和 `Scope=Entity` 独立生产线。按钮按当前观察条件显示并通过既有命令入队或选点。蓝图红绿预览复用仿真占位判定。[纯 INI 示例](../README.md#声明式侧栏示例)
- [x] 完成目标格的原子建造确认、核心 RTS 操控和数据化胜负。规则 V21、状态 V29、录像 V27。[操控与纯 INI 原稿](rts-controls.md)
- [x] 用 Anytown 零售地图、两个阵营和纯 INI 验收部署、蓝图前置、采矿、生产、战斗及胜负。状态 V30、录像 V28 覆盖地格强攻语义修正，规则编码保持 V21。[启动、回放与性能采样](anytown-skirmish.md)
- [x] Anytown 用零售建筑格数验证局部相交拒绝与格中心落位。地基、门和常驻动画读取独立 SHP，真实载具验证车体、炮塔及炮管合成，以及平面朝向的 VPL 法线色阶。[视觉配置和验收](anytown-skirmish.md)
- [ ] 由仓库作者以 Modder 身份试写自定义单位或超武，收集实际配置与调试卡点，确定 M4b 因果检查面板和热重载的首批需求。[当前手测入口](manual-testing.md)

## M4b 完整遭遇战、生态工具与扩展表现

- [x] 接入 F3 因果检查和 F5 沙盒热重载。事件桶、伤害改写、状态与诊断通过只读追踪显示，格式基线保持 Rules V21、State Hash V30、Replay V28。[沙盒使用说明](manual-testing.md)
- [ ] IDE 补全、LSP 与外部可视化工具词典及模块导出留待 Schema 稳定后跟进。
- [x] 步兵 `Sequence`/`InfDeath`、炮塔跟踪、炮管后坐、粒子和地面残痕接入既有表现提示。客户端按逻辑帧调度音效及 EVA，支持 `.csf` 与 UTF-8 INI 覆盖。沙盒热重载保留当前帧及录制。此批保持 Rules V21、State Hash V30、Replay V28。[零售场景与视觉配置](anytown-skirmish.md) · [音频调度](presentation-audio.md)
- [x] 遭遇战底座交付分期生产、按期瓦片资源、可破坏占格实体、高地修正、连射、状态自然过期与确定性概率。规则支持相对文件包含和矩形占地。规则 V22、状态 V31、录像 V29，刷新两份 500 帧基准。[配置契约与纯 INI 验收](skirmish-foundation.md)
- [x] 应用层遭遇战 AI 按 INI 规划布局、生产、采矿、编组和主动技能，使用与玩家一致的权限与命令入口。`AIBasePlanningSide`、`TaskForce`/`TeamType`、`AIScript` 和 `AITrigger` 已记录转写映射。[指挥官契约](skirmish-ai.md)
- [x] 窗口使用 15 TPS 标准逻辑步长、可切换速度及亚帧插值。上下文光标、同类选择、事件导航、就绪放置、批量入队和小地图通过客户端无头回归。音频已接解码、混音及可选设备输出。实际刷新率、耳感与鼠标手感由用户窗口复验。格式保持 Rules V22、State Hash V31、Replay V29。[操控说明](rts-controls.md) · [音频](presentation-audio.md)
- [x] 玩家和 AI 共用有界采集循环，地面散开和受击还击保留占位及玩家订单。生产支持手动停表和取消，隐形和反隐复用标签、状态及观察者关系。多格溅射按最近占格、自动索敌跳过明确弹头的免疫目标。规则 V23、状态 V32、录像 V30。窗口实测留待用户。[战术回归和 INI](tactical-autonomy.md)
- [x] 经典预设采用具名弹头、显式 `BurstDelay`、治疗与解控、隐形及还击。矿石和宝石按不同汇率折入同一账户。电厂受损和同类工厂数量会改变在建工时。击杀进度按受害单位价值进入升星状态。战役触发器沿 M6/V2 推进。[无头证据与 INI](skirmish-ai.md#无头验收)
- [x] 48×28 格纯 INI 双 AI 在第 1,022 逻辑帧结算胜负。两份独立会话和录像回读在 1,021 条输入帧内一致。验收读取实际出厂、超武、资源及状态变化。Rules V23、State Hash V32、Replay V30 及两份黄金基准沿用。[完整对局](skirmish-ai.md#无头验收)
- [x] 零售 Anytown 可选装配真实矿石库存、动态墙树、SHP 库存分档、SHP 阴影、炮塔预瞄、Cameo 和中文。无头整局在 622 条输入帧内获胜并逐帧复验，九个零售图标通过解码和离屏取景。[零售入口与证据](skirmish-ai.md#anytown-零售地图)
- [ ] 在用户窗口实测零售整局的鼠标、键位、语音与 EVA、视觉叠层、侧栏和战斗手感，收集进入 M5 前的反馈。
- [x] Extended 交付基于状态的 `Paintball` 染色、渐淡点光斑和有界 `VoxelAnim` 碎片。纯 INI 回归覆盖两档随机工具箱奖励、可燃树木和余烬伤害。[扩展效果](extended-effects.md)

## Locomotor V2 前置专题

- [x] [PR #56](https://github.com/YuriPlanet/vera-atomic/pull/56) 完成架构瘦身、分页稀疏瓦片存储统一和修饰器缓存。Rules V23、State Hash V32、Replay V30 保持不变；六个规模场景在 Windows 和 Linux 的 500 帧哈希与原基线逐帧一致。[跨平台规模验收](https://github.com/YuriPlanet/vera-atomic/actions/runs/47046768271)
- [x] [PR #57](https://github.com/YuriPlanet/vera-atomic/pull/57) 实现地形材料和资源生长限制、八向地面寻路、向量运动、状态移动器覆盖和三维冲量，格式为 Rules V24、State Hash V33、Replay V31。本机无头完成两份 500 帧黄金及输入差分、Classic 1,194 帧与零售 Anytown 856 帧独立进程回放；原始 Anytown 矿格再生及禁止扩散已用本机素材验证。Windows 和 Linux 常规 CI 通过，六组规模场景各 500 帧跨平台一致；这不代表窗口手感、20,000 实体混战或同屏渲染性能。[常规 CI](https://github.com/YuriPlanet/vera-atomic/actions/runs/47055353326) · [规模一致性](https://github.com/YuriPlanet/vera-atomic/actions/runs/47055352163) · [规则配置](rule-compiler.md#地形材料与移动)
- [x] [PR #58](https://github.com/YuriPlanet/vera-atomic/pull/58) 的本机静态及无头验收覆盖悬停和固定翼、通用实体路线、瞬移、方向几何、地表扫掠碰撞、碾压与冲量；600 帧综合 INI 录像逐帧回读一致。Rules V25、State Hash V34、Replay V32；两份 500 帧黄金验证第 200 帧输入差分，Classic 与实际 Anytown 各经独立进程录制和复验。双平台结果以该 PR 的 CI 为准；当时未测窗口手感、混战与同屏性能，后续[无头混战测量](#技能生命周期混战测量)已记录。[综合用例](../crates/engine-net/tests/amphibious_composite.rs) · [飞行与碰撞](projectile-flight.md) · [无头对局](skirmish-ai.md#无头验收)

## M4c 泛技能化大一统与局内体验打磨

### M4c-1 泛技能化大一统（Unified Ability Pipeline）

本机依次通过依赖门禁、格式、严格 Clippy 和锁定依赖的工作区测试；定向统一能力 33/33、数据链 7/7 通过。两份 500 帧黄金回放、第 200 帧输入差分和独立进程录制/校验通过。M4c-1 双平台规模回放通过：[规模一致性](https://github.com/YuriPlanet/vera-atomic/actions/runs/47084848684)。当时尚未进行 20,000 实体混战剖析；后续[无头混战测量](#技能生命周期混战测量)已记录，用户窗口和图形设备实测仍待完成。

- [x] 本机回归主动与队列共享效果步进、`StartCondition`、费用、暂停取消和多段选点；武器支持条件及可选费用，各入口仍遵守自身支持范围。[统一能力用例](../crates/engine-sim/tests/abilities/unified_abilities.rs) · [武器费用用例](../crates/engine-sim/tests/abilities/unified_abilities/m4c_weapon_cost.rs)
- [x] 本机回归无产物研发、队列与直接能力产物、`Ballistic` 选点、效果和出厂事务；订单选点期间保留队列占位与费用所有权。[研发原稿](../crates/engine-sim/tests/fixtures/unified_research.ini) · [组合产物原稿](../crates/engine-sim/tests/fixtures/unified_product.ini) · [能力契约](abilities.md) · [生产契约](production.md)
- [x] 本机回归带显式 `TransferFilter` 的数据链转接和目标优先级权重排序。该基线格式为 Rules V26 / State Hash V35 / Replay V33。[数据链用例](../crates/engine-sim/tests/production/data_link_transfer.rs) · [排序用例](../crates/engine-sim/tests/abilities/unified_abilities/priority_status_observation.rs)

### M4c-2 局内体验与动态 UI 收口

泛技能化合同明确生产是技能的真子集：生产特化队列分配和产物放置、出厂，共享技能的可用性和操作账本；队列也可执行仅含效果的研发。[技能](abilities.md) · [生产](production.md)

本切片（#61）已合并，实现局内矢量 HUD、效果器和状态驱动的限时按钮及 `ON HOLD` 状态、Classic AI 的具名 House 条件，以及客户端计时、暂停和 Esc 热键覆层。沿用 Rules V26 / State Hash V35 / Replay V33 基线及两份 500 帧黄金原稿。[侧栏 INI](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/classic-ai/sidebar.ini) · [状态规则](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/classic-ai/rules/extra.ini) · [Classic 用例](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/tests/classic_m4c.rs)

真实 Anytown 同机位 GPU 离屏读回确认 470/470 个存活资源格属于原始矿格。离屏检查不能代替用户窗口操作和设备音量实测；录像与锁步的暂停和调速限制须按各入口分别验证，不能由局部逻辑用例推断联机窗口行为。

- [ ] 完成 #61 的用户窗口操作、手感和设备音量验收。
- [x] #62 合并[纯 INI 通用 HUD 画布](ui-layout.md)，提供可组合布局、资源、几何和交互路径。
- [x] [#63](https://github.com/YuriPlanet/vera-atomic/pull/63) 合并画布布局依赖、素材诊断、像素及命中、输入和资源读数修补；沿用 Rules V26 / State Hash V35 / Replay V33。
- [x] #64 统一操作账本及位置来源：代码格式为 Rules V26 / State Hash V36 / Replay V34；四项本地门禁通过，工作区测试 1,323 通过，同槽代际的 `operation_ledger` 回归 6/6 已通过。Classic 本机对局复跑两次观测一致，胜方为 1，失败与胜利分别发生在第 1504、1505 帧，经济、战斗、指令里程碑和 AI 工作量与 V35 基线一致，V36 摘要已更新。两份各 500 帧黄金回放正常模式本机通过 2/2，输入差分首次发生在第 200 帧。Windows/Linux 六组各 500 帧规模回放通过，两平台工作计数与 V35 基线一致；实机手感另待验。[#64 验收](https://github.com/YuriPlanet/vera-atomic/pull/64) · [规模回放](https://github.com/YuriPlanet/vera-atomic/actions/runs/47256074947)
- [ ] 区域进出监听（`OnEnterArea`）尚未编码，择后评估并按实际语义变更确定版本。

### M4c-3 规模剖析与收口

- [ ] 在 2 万实体混战场景采集火焰图定热点；量化实体标签堆分配，若模板默认标签逐实体复制成为热点则改为从模板共享默认标签并用紧凑存储表达实体级增删，复核 `EffectiveModifiers` 与向量热路径开销后复验槽位复用和状态哈希。

## M5 多核、锁步联机与规模验收

### M5-1 规模基线

- [x] 建立 20,000 实体的稀疏状态回归，覆盖实际挂载数据的存储与哈希一致性。[规模回归](../crates/engine-sim/src/core/tests.rs)

### M5-2 寻路原生手感对齐、`SurfaceId` 桥梁表面与 `Clearance` 净空图

> 分三批验收。M5-2A 使用 **Rules V33 / State Hash V45 / Replay V44**，M5-2B 使用 **Rules V34 / State Hash V46 / Replay V45**，M5-2C 使用 **Rules V35 / State Hash V46 / Replay V46**。

- [x] **A. 核心寻路数值与行为对齐（默认贴近原生 `gamemd` 手感，全部开放 `[Pathfinding]` 纯 INI 配置）**：
  - 统一基底步长与附加代价量纲（避免基底放大后附加代价相对缩水）：按基底步长倍数对齐 `idle_ally`（8×）、新增 `enemy_occupied_cost`（20×）、`crushable_cost`（60×），并保持拥堵分档 `1 / 4 / 1000` 与 10 跳前瞻；
  - 开放正交/对角步长权重配置（默认按原生低对角惩罚起步并在 `yr-sandbox` 实测对照实际 √2 移动距离下的锯齿与斜切手感，允许 Mod 作者自由切回真实几何比例）；
  - 启用目标格计费（可配，默认开启），补齐目标不可进入时的邻格收尾策略（`BlockedGoal=Adjacent|Fail`，默认 `Adjacent`）、不可达目标策略（`UnreachableGoal=Stop|Project`，默认 `Stop`，允许切回现代直觉 `Project`）、角点通行检查策略（`CornerMode=Loose|TerrainOnly|Strict`，默认 `Loose`）及可配置重寻路冷却（`PathDelay`）；
  - 后处理升级为 90° 折角消除 + 严格空闲格检验的直段重写；`yr-sandbox` 步兵预设改配 `SubCellSlots=Three` 对齐原版 3 个功能子格（引擎保留 `One`/`Three`/`Five` 自由配置）；
  - 验收方式：按专题批次集中升版，以 `state_hash` 逐帧一致性、`yr-sandbox` 手感对照与定向纯 INI 回归为主（同步重定受行为变化影响的既有 `pathfinding_parity` 基线）。
  - A 的合并提交为 `9ac2cab`。本机 CI、GPU 与零售素材档通过。两份 500 帧黄金录像独立回读一致，移动生命周期和综合战斗末帧为 `19da8c73cf4307dc`、`2011f50a4630f897`，第 200 帧输入差分通过。真人窗口手感待实测。 [PR #89](https://github.com/YuriPlanet/vera-atomic/pull/89) · [沙盒复现与轨迹](manual-testing.md) · [双平台 CI](https://github.com/YuriPlanet/vera-atomic/actions/runs/47743956601)
  - 32 玩家、20,000 实体的九组 500 帧规模回放在 Windows 与 Linux 逐帧一致。混战 `mixed-combat-on` 的 Ground 均值 / P95 以毫秒计，Linux 由 `7.932 / 19.114` 降到 `3.473 / 8.542`，Windows 由 `9.622 / 21.875` 降到 `6.300 / 15.270`。各 House 穿门数由 `24–38` 增至 `88–114`。 [同配置基线](https://github.com/YuriPlanet/vera-atomic/actions/runs/47736180543) · [A 批验收](https://github.com/YuriPlanet/vera-atomic/actions/runs/47743811163)
- [x] **B. 通用 `SurfaceId` 桥梁表面、隧道与 `Clearance` 净空图**：
  - 实现通用稀疏 `SurfaceId(u16)` 表面图（`surface_id == 0` 保留扁平快速路径），在搜索状态与 closed 表中引入表面/层维度（覆盖单层高/低桥梁记录、端点与分区解析、占格、跨表面寻路、隧道额外邻接与入向约束，以及断桥触发既有 8×8 局部连通修补而非全图重建）；
  - 接入既有格网 A* 的 `1 B/格` 静态 `Clearance` 净空图（支持巨舰走宽航道与海陆混合占地，不引入连续物理软排斥）。
  - 本机两份黄金录像各 500 帧独立录制与回读一致，移动生命周期末帧为 `c54e55dd277b4da1`，综合战斗末帧为 `59d120e862f23042`，第 200 帧输入差分通过。无头用例覆盖重叠表面、断桥重连、单向隧道、分层编队和窄航道净空。真人窗口手感待实测。 [沙盒与复现步骤](manual-testing.md) · [规则配置](rule-compiler.md#地形材料与移动)
  - B 已合入 `d9b2641`。本机 CI、GPU、零售素材及远端两平台 CI 均通过。九组 32 玩家、20,000 实体规模回放各 500 帧跨平台一致，混战末帧为 `0c4fa367e8d5bebb`。混战 Ground 均值 / P95 为 Linux `3.632 / 9.290 ms`、Windows `3.696 / 9.162 ms`。Linux 同型号的 A 数据为 `3.473 / 8.542 ms`，路径请求、A* 扩展与代价检查计数一致。Windows A、B 运行器的处理器型号不同。 [PR #90](https://github.com/YuriPlanet/vera-atomic/pull/90) · [双平台 CI](https://github.com/YuriPlanet/vera-atomic/actions/runs/47757705136) · [规模回放](https://github.com/YuriPlanet/vera-atomic/actions/runs/47757461776)
- [x] **C. 可选增量项（纯 INI / 泛对象原语驱动，默认关闭或零硬编码）**：
  - 4×4 粗粒度威胁图 + 单位/队伍级 `ThreatAvoidanceCoefficient`（默认 `0` 关闭，开启后参与走廊代价与直段平滑拒绝，服务 AI `AvoidThreats` 并支持无损 A/B 对照）；
  - 基于泛对象标签、阵营关系与观察可见性的通用动态通行代价规则表（以通用原语表达隐形敌军高代价、同盟闸门开门放行、可破围墙代价与特殊单位出界许可，不在 `engine-sim` 寻路器内写死兵种/建筑类别硬分支）；
  - 走廊搜索失败时的临时摘链重试（不跨搜索累积黑名单），以及并行安全版局部前车轨迹加权（仅使用 worker 私有临时表，严禁修改全局地图格标志位）。
  - C 缺省配置的移动生命周期与综合战斗 500 帧黄金末帧分别为 `c54e55dd277b4da1`、`59d120e862f23042`，第 200 帧输入差分通过。纯 INI 用例验证同目标 AI 小队避开高威胁区、实际阻挡边的走廊内重试、动态通行门控与外域权限。前车加权回归在单线程和多线程配置下逐帧一致。真人窗口手感待实测。 [沙盒复现](manual-testing.md) · [AI 场景](skirmish-ai.md) · [参数](rule-compiler.md#可选寻路权重与通行原语)
  - `9302cbe` 的双平台规模采样覆盖 32 玩家、20,000 实体和九组各 500 帧。C 选项关闭时，两平台的所有原始 `state_hash` 与 B 逐帧相同，混战末帧为 `0c4fa367e8d5bebb`。混战 Ground 均值 / P95 为 Linux `6.420 / 16.094 ms`、Windows `4.385 / 10.327 ms`。Windows A、B、C 测量需同时参考处理器型号；本组 Linux 的 B、C 运行器型号不同。 [C 规模采样](https://github.com/YuriPlanet/vera-atomic/actions/runs/47766161236) · [B 对照](https://github.com/YuriPlanet/vera-atomic/actions/runs/47757461776)
- [x] **明确不复刻的历史怪癖与保留优势边界**：
  - 不复刻欧氏过估启发式、`1.009` 浮点松弛魔数、`10,000` 固定扩展上限/`depth > 1`/固定 5 次重试、24 步截断方向码队列、越界斜线性化区号及放建筑全图 BFS 重建；完整保留既有直线 probe、8×8 局部修补、每搜索代价缓存、4 worker 只读并行 + 槽序提交与编队二部图等 2 万实体底座优势。

### M5-3 32 玩家战争迷雾与雷达权限

- [ ] 实现每格 32 位玩家迷雾与黑幕位图，按观察方视野过滤快照；小地图接入可选雷达建筑与电力启用条件，迷雾下的建筑残影记忆留在客户端表现层，绝不进入仿真状态。

### M5-4 实证只读并行化与空间细节评估

- [ ] 保留 YR 格网寻路手感（不做流场替代寻路），仅将火焰图实证高耗的只读阶段（只读寻路、只读 `SearchArea` 索敌意向、表现快照打包）并行化，各阶段产出局部结果再按确定顺序仲裁提交。
- [x] 步兵同格多子位（`SubCellSlots=One|Three|Five`）已由 [PR #83](https://github.com/YuriPlanet/vera-atomic/pull/83) 交付并通过 20,000 实体双平台规模验收（默认 `One`，原版对齐配 `Three`）。

### M5-5 规范态快照、CnCNet L2 锁步联机与 2 万实体终验收

- [ ] 实现锁步命令流、规则摘要握手（`rules_fingerprint`）、规范态确定性快照序列化（存档/读档、录像快进、断线重连且与连续运行 `state_hash` 一致）、断线检测和 CnCNet L2。UDP 与 Tunnel 适配由 `engine-net` 负责，仅连接使用本引擎的两端。
- [ ] 在 32 玩家槽、20,000 个同时存活实体的混合场景测量仿真与渲染。1 线程、8 线程与跨平台 1,200 帧哈希须一致，同引擎双端须通过 CnCNet Tunnel 完成联机验证。目标为仿真帧平均耗时小于 15 ms、客户端渲染小于 4 ms。验收记录硬件与运行配置。

## M6 模组生态、迁移工具与分发

- [ ] 提供原版 RA2/YR、Ares、Phobos 的 INI 迁移转换脚本（覆盖无前导零小数、大小写不敏感与无前缀节名），输出尚未覆盖的规则差异报告。
- [ ] 实现去符号 `.vrules` 导出与加载，以及 `.vpak` 打包与 `ArchiveSource` 后端（包头署名、`SHA-256` 校验、可选 Ed25519 签名、外部启动器模组面板规范展示与离线 `.fingerprints` 内容比对；不承诺防逆向 DRM，永久禁止 `.dll`/Wasm 解密插件）。
- [ ] 在 Schema 稳定后跟进 IDE 补全 / LSP 与外部可视化构筑工具（如模板打包工程）的词典及模块导出契约，并交付轻量 Mod 混装管理器（自动重命名、引用补正，不以混装零冲突为目标）。

## V2 长期演进

- [ ] 在 V2 实现自由角点高度网格（彻底铲除预制斜坡）、立体多层桥梁地图与寻路、原版战役 `TEvent`/`TAction` 触发器迁移，以及可选的隔离极客扩展口（保持纯 INI 终端零编程生态主线）。
