# 历史版本、回放哈希与规模验收归档

本文归档从[路线图](../roadmap.md)剥离的历史格式版本基线、早期规模运行数据与源码整理采样记录，保留完整审计线索。当前格式基线与活跃规划请始终以[路线图](../roadmap.md)为准。

---

## 一、历史格式版本与黄金回放记录

| 格式基线（Rules / State Hash / Replay） | 关联里程碑 / 专题 | `movement-lifecycle` 末帧（500 帧） | `combat` 末帧（500 帧） | 说明与验证范围 |
| :--- | :--- | :--- | :--- | :--- |
| V14 / V21 / V19 | M2 收口（PR #33） | — | `214baa6765d56674` | [CI 46696391221](https://github.com/YuriPlanet/vera-atomic/actions/runs/46696391221) · [PR #33](https://github.com/YuriPlanet/vera-atomic/pull/33) |
| V21 / V30 / V28 | M4a–M4b 零售与音频热重载 | — | — | F3 因果检查、F5 热重载、15 TPS + 插值、`cpal` 音频 |
| V22 / V31 / V29 | M4b 遭遇战底座 | — | — | 分期生产、瓦片资源、`[ElevationModel]`、矩形占地 |
| V23 / V32 / V30 | M4b 战术自治与 PR #56 | — | — | 双 AI 48×28 在第 1,022 帧结算胜负；[规模 47046768271](https://github.com/YuriPlanet/vera-atomic/actions/runs/47046768271) |
| V24 / V33 / V31 | PR #57（Locomotor V2） | — | — | Classic 1,194 帧、Anytown 856 帧；[CI 47055353326](https://github.com/YuriPlanet/vera-atomic/actions/runs/47055353326) · [规模 47055352163](https://github.com/YuriPlanet/vera-atomic/actions/runs/47055352163) |
| V25 / V34 / V32 | PR #58（M4b / Locomotor V2 收口） | — | — | 第 200 帧输入差分，600 帧多栖综合 INI 回读通过 |
| V26 / V35 / V33 | M4c-1（PR #61–#63） | — | — | 泛技能管道合流与 `UiCanvas` 画布；[规模 47084848684](https://github.com/YuriPlanet/vera-atomic/actions/runs/47084848684) |
| V26 / V36 / V34 | PR #64（操作账本与世界位姿） | — | — | Classic 对局胜方 1（第 1504/1505 帧）；[规模 47256074947](https://github.com/YuriPlanet/vera-atomic/actions/runs/47256074947) |
| V26 / V37 / V35 | PR #66（统一 `VectorBody`） | — | — | 6 组 2 万实体规模与满世界变形一致；[规模 47273683904](https://github.com/YuriPlanet/vera-atomic/actions/runs/47273683904) |
| V27 / V38 / V36 | PR #67–#68（地面手感与客户端编队） | `17498787253ec4bd` | `e85ab3eb93688aeb` | `F` 拖线/`O` 锁阵/波纹/最短弧插值；[规模 47278703387](https://github.com/YuriPlanet/vera-atomic/actions/runs/47278703387) |
| V28 / V39 / V37 | PR #71–#72（技能生命周期与混战剖析） | `c0917607a60d722a` | `5f91c2a5d4679157` | 混战剖析末帧 `07f77f8b48ddb528`；[运行 47311521579](https://github.com/YuriPlanet/vera-atomic/actions/runs/47311521579) |
| V30 / V41 / V40 | PR #73–#78（泛对象化收口） | `dfcf81edbb470b68` | `b46ad205b6bb1e2e` | 对象 512×512 规模 2 万实体末帧 `a0b3682557b27a43`；[运行 47469571865](https://github.com/YuriPlanet/vera-atomic/actions/runs/47469571865) |
| V31 / V42 / V41 | 寻路专题 PR #81 | `d4181c4455463ca3` | `6dd67028a8ffc01b` | — |
| V31 / V43 / V42 | 寻路增量修补与并行 PR #82 | `c91b5e9bb00069c1` | `811d3a9ebc7dfeb8` | Ground 从 31.15/72.28ms 降至 8.949/22.036ms（[运行 47493814834](https://github.com/YuriPlanet/vera-atomic/actions/runs/47493814834)） |
| V32 / V44 / V43 | 子格共享 + 仓整理（PR #83–#88） | `7ef2e9e5df819264` | `3bf6907b5cef8b53` | 9 档规模 `subcell` 末帧 `905073c2b7739e05`；[运行 47499597769](https://github.com/YuriPlanet/vera-atomic/actions/runs/47499597769) |
| V33 / V45 / V44 | M5-2A（PR #89） | `19da8c73cf4307dc` | `2011f50a4630f897` | Ground 降至 Linux 3.473/8.542ms，混战末帧 `358b323a5a8e3ab4` |
| V34 / V46 / V45 | M5-2B（PR #90） | `c54e55dd277b4da1` | `59d120e862f23042` | `SurfaceId` 桥梁与净空；9 档规模混战末帧 `0c4fa367e8d5bebb` |
| V36 / V47 / V47 | M5-3A（PR #97） | `6ba369ade5fe84d4` | `f815a4a20cc9a373` | 32 House 增量视野、观察方过滤与雷达权限。 [PR #97](https://github.com/YuriPlanet/vera-atomic/pull/97) |
| V37 / V48 / V48 | V1-1A（Schema 收缩） | `c7fb131ab41f6b10` | `0caa25d34d4ac1e7` | 收缩弹头溅射与历史 Schema 接口；混战 `95cc4d02a8692e59`、迷雾 `6a4ae670d6352334`（[47993175015](https://github.com/YuriPlanet/vera-atomic/actions/runs/47993175015)） |
| V38 / V49 / V49 | V1-1B（V1 Schema 稳定基线） | `2cc7b492cff080bb` | `c25b211870db0686` | 武器合流至 `Ability` 与跨节预设；混战 `872f9be1e52ef423`、迷雾 `c1ee326cc98ad139`（[48007432409](https://github.com/YuriPlanet/vera-atomic/actions/runs/48007432409)） |
| V39 / V50 / V50 | S3-0 / S3-T（寻路驾驶与 `-SPAWN`） | `d5f15ae277d67944` | `5478057131dd7636` | 混战 `dbeba71d3d672a2a`、迷雾 `dcbd10f02db45fd0`（[48036815990](https://github.com/YuriPlanet/vera-atomic/actions/runs/48036815990)） |
| V40 / V52 / V52 | S3-0b / S3-0c（弧线、减速与统一刻度） | `69beef661dc20981` | `062cde97173382af` | 混战 `4ca42107f0fd9d86`、迷雾 `c6cfd1f1ba7a297e`（[48056725974](https://github.com/YuriPlanet/vera-atomic/actions/runs/48056725974)） |
| V40 / V53 / V53 | S3-0d（地面载具位移与朝向） | `20423842fa511992` | `f9fbb745a182a432` | 混战 `534ee5880df66e9d`、迷雾 `41c3493acb1f9879`（[48063035052](https://github.com/YuriPlanet/vera-atomic/actions/runs/48063035052)） |
| V41 / V54 / V54 | S3-0e / S3-0f（寻路平滑收口与接触碾压） | `6168e97dc47f9265` | `b7255a96c1fe1f12` | `VAMAP` V2；混战 `1e66db45e4c2c028`、迷雾 `5c43a5a1016e5e8d`（[PR #110](https://github.com/YuriPlanet/vera-atomic/pull/110)） |
| V42 / V55 / V55 | 通用向量运动器收口 / S3-0g / S3-1a | `0439742eb0e25a5e` | `4212046075e80d52` | `.vrules` V2；混战 `248b23db65a6e79b`、迷雾 `ce88205ea41e161b`（[48273755418](https://github.com/YuriPlanet/vera-atomic/actions/runs/48273755418)）；含 PR #114/#115 |
| V43 / V56 / V56 | S3-1b / PR #117（蓝图预览） | `c8bc54df69e0bf9c` | `8acf42d86207ac8f` | 混战 `ceaef9667103b270`、迷雾 `d5dab4769a006c21` |

---

## 二、历史阶段规模测量记录

### 1. 技能生命周期 20,000 实体混战测量（Rules V28 / PR #71–#72）
使用 `vera-headless bench m2-scale mixed-combat-off|on HASH_OUTPUT` 在 32 House、每 House 625 个实体（共 20,000 活实体）运行 500 帧（[运行 47311521579](https://github.com/YuriPlanet/vera-atomic/actions/runs/47311521579)）：
- 开关观测与双平台逐帧一致，末帧 `07f77f8b48ddb528`；Linux 步进均值/P95 为 35.62 / 120.47 ms（峰值 31.80 MiB），Windows 为 45.11 / 152.62 ms（峰值 33.22 MiB），其中**地面移动阶段占主导**（Linux 均值 30.92 ms、Windows 40.04 ms）；该瓶颈随后在 **PR #82**（增量局部块修补 + 并行寻路）和 **PR #89**（M5-2A）中被压降至 **3.4–3.8 ms** 级别。

### 2. 泛对象化与 512×512 动态资源规模验收（Rules V30 / PR #76–#78）
在 512×512 地图（初始 65,536 矿格，每帧再生预算 4,096）与 20,000 活实体（8,192 墙、6,144 树、2,048 箱、1,024 矿柱、512 油井、2,080 单位）运行 500 帧（[运行 47469571865](https://github.com/YuriPlanet/vera-atomic/actions/runs/47469571865)）：
- 双平台 500 帧哈希一致（末帧 `a0b3682557b27a43`），步进含录像 P50/P95：Linux 9.333 / 9.938 ms、Windows 11.366 / 13.934 ms；峰值内存 ~78.5–79.0 MB。

### 3. M5-2 寻路阶段同夹具对照演化（32 玩家 × 20,000 实体 `mixed-combat-on`）

| 批次 | 提交 / 运行 | Linux Ground 均值 / P95 (ms) | Windows Ground 均值 / P95 (ms) | 说明 |
| :--- | :--- | ---: | ---: | :--- |
| 寻路基础（PR1） | [47490711045](https://github.com/YuriPlanet/vera-atomic/actions/runs/47490711045) | 31.150 / 72.281 | 31.510 / 72.613 | 无增量组件与并行寻路 |
| 增量块 + 并行（PR2） | [47493814834](https://github.com/YuriPlanet/vera-atomic/actions/runs/47493814834) | 8.949 / 22.036 | 10.711 / 24.911 | 8×8 局部修补 + 4 worker 只读并行 |
| 子格收口（PR3） | [47499597769](https://github.com/YuriPlanet/vera-atomic/actions/runs/47499597769) | 14.242 / 34.480 | 9.508 / 22.504 | 新增 `subcell` 第 9 档（4,000 五槽满格） |
| 寻路对齐前同配置基线 | [47736180543](https://github.com/YuriPlanet/vera-atomic/actions/runs/47736180543) | 7.932 / 19.114 | 9.622 / 21.875 | 每 House 穿门 24–38 |
| **M5-2A（PR #89）** | [47743811163](https://github.com/YuriPlanet/vera-atomic/actions/runs/47743811163) | **3.473 / 8.542** | **6.300 / 15.270** | 每 House 穿门 **88–114**（通行率大幅提升） |
| **M5-2B（PR #90）** | [47757461776](https://github.com/YuriPlanet/vera-atomic/actions/runs/47757461776) | **3.632 / 9.290** | **3.696 / 9.162** | 加入 `SurfaceId` 与 `NavClearance`，基面计数不变 |
| **M5-2C（PR #91）** | [47768857263](https://github.com/YuriPlanet/vera-atomic/actions/runs/47768857263) | **3.822 / 9.192** | **7.258 / 18.223** | 关闭 C 可选特性时原始哈希与 B **100% 一致**（注：Windows runner 型号不同） |

### 4. M5-3A 迷雾开启混战（32 House × 20,000 活实体）

`fog-1` 和 `fog-4` 各运行 500 帧。每组均有 32 个 House 移动了视野来源、32 个限时揭幕正常到期，迷雾工作预算未耗尽。4 线程组为 1,360 个并行寻路批次。四组逐帧哈希一致，末帧为 `af6be5f50e465b1d`。以下为 GitHub runner 的无头仿真步测量。 [规模测试](https://github.com/YuriPlanet/vera-atomic/actions/runs/47870624292)

| 系统 | 寻路线程 | 均值 (ms) | p95 (ms) |
| --- | ---: | ---: | ---: |
| Linux | 1 | 12.076 | 23.403 |
| Linux | 4 | 10.303 | 18.292 |
| Windows | 1 | 9.434 | 18.048 |
| Windows | 4 | 8.142 | 14.749 |

### 5. M5-4A 只读武器索敌

剖析提交 `e6ef63c` 使用原混战及迷雾规则、地图与调度。每组为 32 个 House、20,000 个活实体、500 帧。两种场景各跑 1、4、8 个寻路线程及观测开关，24 份逐帧记录与原基线吻合。两套 V47 黄金录像在双平台上各按 1、4、8 线程录制、验证，SHA-256 与 M5-3A 基线一致。 [优化前双平台矩阵](https://github.com/YuriPlanet/vera-atomic/actions/runs/47960028920)

以下为 4 寻路线程、详细观测档的均值 / p95（ms）。`GroundPaths` 包含请求准备、寻路及串行提交。武器候选阶段包含当前射手游标与诊断整理，随后的提交阶段包含排序、复核、提交及派生事件。状态周期与根事件阶段也分别计时，4 组的 p95 均在 0.001 ms 量级。

| 系统 | 场景 | 整步 | 地面寻路阶段 | 武器候选 | 武器提交 | 视野移动探针 |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Linux | 混战 | 10.037 / 18.922 | 5.089 / 13.688 | 2.955 / 3.148 | 0.171 / 0.265 | — |
| Linux | 迷雾 | 10.214 / 18.794 | 5.056 / 13.511 | 3.121 / 3.328 | 0.173 / 0.269 | 0.059 / 0.127 |
| Windows | 混战 | 13.014 / 23.613 | 6.621 / 16.942 | 3.963 / 4.224 | 0.282 / 0.455 | — |
| Windows | 迷雾 | 13.218 / 23.760 | 6.698 / 16.610 | 3.982 / 4.264 | 0.289 / 0.473 | 0.068 / 0.166 |

迷雾视野探针数据包含其调用开销，按每帧累计，并已包含在所属阶段中。到期回收从命令阶段单独计时。初始限时揭幕发生在测量窗口之前。测试机为各自 GitHub runner 的 4 个逻辑处理器。

同一优化后二进制内交替运行两个配置。每对保持寻路线程数，用串行索敌作为对照；下表为串行与并行索敌的均值 / p95（ms）。候选阶段取详细观测档，整步取关闭观测档。 [优化后双平台矩阵](https://github.com/YuriPlanet/vera-atomic/actions/runs/47962055175)

| 系统 | 场景 | 寻路线程 | 武器候选，串行 → 并行 | 整步，串行 → 并行 |
| --- | --- | ---: | ---: | ---: |
| Linux | 混战 | 4 | 2.994 / 3.193 → 2.581 / 2.999 | 9.952 / 18.507 → 9.549 / 17.615 |
| Linux | 混战 | 8 | 3.010 / 3.210 → 2.464 / 2.746 | 9.875 / 18.536 → 9.611 / 18.298 |
| Linux | 迷雾 | 4 | 3.139 / 3.348 → 2.677 / 3.148 | 10.106 / 18.520 → 9.524 / 17.908 |
| Linux | 迷雾 | 8 | 3.145 / 3.358 → 2.525 / 2.698 | 10.078 / 18.550 → 9.668 / 18.649 |
| Windows | 混战 | 4 | 3.100 / 3.298 → 2.628 / 3.289 | 10.346 / 18.429 → 9.979 / 18.498 |
| Windows | 混战 | 8 | 3.111 / 3.367 → 2.606 / 3.038 | 10.185 / 18.337 → 9.827 / 17.908 |
| Windows | 迷雾 | 4 | 3.248 / 3.504 → 3.204 / 4.665 | 10.806 / 19.221 → 10.276 / 18.724 |
| Windows | 迷雾 | 8 | 3.261 / 3.483 → 2.688 / 3.173 | 10.581 / 18.741 → 10.096 / 17.707 |

详细档记录 4、8 个工作器的最大派发批宽，两档每组分别派发 12,963 和 7,458 批。两种场景共 40 份规模哈希流，各 500 帧，全部与相应优化前基线一致，末帧为混战 `eccee8551e4f2b71`、迷雾 `af6be5f50e465b1d`。12 份 V47 录像逐字节匹配既有黄金文件。规模档覆盖显式线程配置，交互客户端采用现有默认配置。

---

## 三、仓库整理与构建对照记录（PR #84–#88）

- **单次空目录构建对照（Rust 1.99.0，2026-12-07）**：`cargo test -p engine-sim --tests --no-run --locked --timings -j 4`，115 个测试二进制基线耗时 61.224 s，聚合为 8 个领域测试二进制后耗时 31.585 s（仅单次采样，供参考）。
- **模块整理（PR #85–#88）**：消灭 `engine-client/src/bin/support/`、收拢 `engine-sim/src/` 为 7 域、消除遗留别名与近 800 行文件。
- **M1–M2 早期窗口与零售 Anytown 历史采样**：曾完成 1,000 实体框选巡逻（500/1,000 帧录像校验）及 Classic 1,194 帧、零售 Anytown 856 帧双 AI 无头对局复验；相关退役场景原稿保留于历史提交 `5521ec6` 及 [Anytown 历史档案](anytown-skirmish.md)。

---

## 四、S3-0 寻路与驾驶专题历史记录（PR #107–#111）

- **S3-0（V39 / V50 / V50）**：交付两段式地面寻路与定点数驾驶弧线，Windows/Linux 1/4/8 线程 500 帧 32 玩家 × 20,000 实体混战/迷雾末帧为 `dbeba71d3d672a2a` / `dcbd10f02db45fd0`，黄金 `movement-lifecycle` / `combat` 末帧为 `d5f15ae277d67944` / `5478057131dd7636`（[S3-0 产物](https://github.com/YuriPlanet/vera-atomic/actions/runs/48036815990) · [V1-2 对照](https://github.com/YuriPlanet/vera-atomic/actions/runs/48020931329)）。
- **S3-0b / S3-0c（V40 / V52 / V52）**：交付 `CellArc` `CornerArcRadius=0.38`、终点按 `Deceleration` 递减至 30% 下限及 `/100` 移动器编译期刻度换算，双平台混战/迷雾末帧为 `4ca42107f0fd9d86` / `c6cfd1f1ba7a297e`（[产物 48056725974](https://github.com/YuriPlanet/vera-atomic/actions/runs/48056725974)）。
- **S3-0d（V40 / V53 / V53）**：地面整格推进改以当前位置指向实际位移目标为准，双平台混战/迷雾末帧为 `534ee5880df66e9d` / `41c3493acb1f9879`（[产物 48063035052](https://github.com/YuriPlanet/vera-atomic/actions/runs/48063035052)）。
- **S3-0e / S3-0f（V41 / V54 / V54 / `VAMAP` V2）**：`WriteOnce` 与 `RouteAroundSearchBudget`、同表面弧线连续过渡、斜向共享子格与连锁让格、定点连续坡面采样，以及 `DrivePhase` 归并 + `skirmish-pack` 接触碾压接入；同速（0.78125 格/帧）混战节点展开由 ~4,154 万降至 ~512 万，双平台混战/迷雾末帧为 `1e66db45e4c2c028` / `5c43a5a1016e5e8d`（[PR #110](https://github.com/YuriPlanet/vera-atomic/pull/110)）。
- **通用向量运动器收口（V42 / V55 / V55 / `.vrules` V2）**：全模式速度刻度统一为 `/64`、`GroundContact` / `Lifetime` 显式编码与多层表面起落事务；双平台混战/迷雾末帧为 `248b23db65a6e79b` / `ce88205ea41e161b`（[产物 48273755418](https://github.com/YuriPlanet/vera-atomic/actions/runs/48273755418)）。

## M6-3 之前的验收读数

- **历史 V58 黄金与规模基线**。Windows 本地录制并校验两套 500 帧黄金录像，1、4、8 个 worker 的文件逐字节一致。`movement-lifecycle` 末帧为 `2df25d025e85d901`，`combat` 末帧为 `b86768806be14d5d`。本地 32 玩家、20,000 实体、500 帧单 worker 规模样本中，混战末帧为 `7070578f597abd78`，迷雾末帧为 `3fc1aab42320c98f`。V58 跨平台规模校验待运行。[五档测试指南](../reference/cncnet-and-testing.md)

## M6 阶段对照

以下是各专题完成时的验收证据。相同的格式标识下也可能有不同的规则内容。当前回放基准见[工作区清单](../../.github/baselines/scale-hashes.json)。

### M6-3 寻路与运动

**V59 本地回放**。Windows Release 的 `movement-lifecycle` 与 `combat` 各 500 帧，1、4、8 worker 录制文件分别逐字节一致，末帧为 `fd4e725ae6bec9cc` 与 `e818c97e360f4529`。M5-4 混战与迷雾单 worker 末帧分别为 `9bddae4ccd8c84d9` 和 `5d4b15b1c3057114`。双平台完整流按 [规模工作流](../../.github/workflows/m2-scale.yml) 校验。

**32 玩家、20,000 实体、500 帧混战**。同机 Release 使用 `mixed-combat-off`，按 ABC、BCA、CAB 各跑一轮。A 为 `a58853fa` 原始配置，B 使用同一代码和目标搜索策略，C 为迁移配置。该夹具原本启用余量结转，无宽弧配置。各版本内部三次哈希流完全相同。

| 组 | 取出候选 | 实际展开 | 格代价检查 | 平面预算耗尽 | 抵达率 | 末段停滞 | 步进 P95 中位数 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| A | 5,666,932 | 5,652,419 | 46,491,766 | 1,391 | 97.19% | 79 | 8.569 ms |
| B | 5,670,037 | 4,680,638 | 38,626,486 | 1,123 | 97.74% | 65 | 7.949 ms |
| C | 5,670,037 | 4,680,638 | 38,626,486 | 1,123 | 97.74% | 65 | 8.033 ms |

B 至 C 的 P95 增幅为 1.06%。展开数、平面搜索预算耗尽和移动状态使用独立观测构建计数，不计入耗时。抵达率按 4,160 个地面单位中至少一次抵达的比例计算。末段停滞指末帧仍未就绪且连续至少 60 帧位置不变，可能包含等待让路，不能据此断定永久卡死。

跨版本对照仅在观测构建中统一哈希域并排除规则指纹。两套黄金场景的状态投影 A/B/C 各 500 帧一致。混战 A 与 B 从首帧起分化，B 与 C 逐帧一致。正式录像仍包含规则指纹。用户确认 Release 客户端（SHA-256 前缀 `B1ACBF54`）在 CnCNet `-SPAWN`《The Alamo》（URBAN）盟苏两局手测未发现异常，范围包括步兵共享、炮弹、生产并发和跟驰。

### M6-3a 操作结算

- **格式与范围**。操作阶段、计费状态的哈希与执行语义有变，State Hash / Replay 升至 V60。Rules V46、`.vrules` V3 和 VAMAP V2 的布局保持不变。Windows 本地重录两套 500 帧黄金流，`movement-lifecycle` 末帧为 `210154595e78d10a`，`combat` 为 `ad1897d881531c8a`。上节 V59 的规模实测仅作历史对照。
- **本地验证**。Windows Release 的两份录像均已逐帧回放，1、4、8 worker 生成的同场景文件逐字节相同。混战与迷雾规模场景在关闭观察时各运行 500 帧，三种 worker 数的同场景哈希流一致。生产与技能场景各跑完 500 帧。V60 双平台全量规模校验与真人手测另行验收。

### 基地车与建筑预览

- Windows 无头本地验收录制并验证两套各 500 帧的 V56 黄金录像，1、4、8 worker 的录像字节一致，移动与战斗末帧分别为 `c8bc54df69e0bf9c` 与 `8acf42d86207ac8f`。V56 的 32 玩家、20,000 实体、500 帧混战和迷雾样本末帧分别为 `ceaef9667103b270` 与 `d5dab4769a006c21`。

### YR-Core 规则库

以 `a452e4bd` 的明文包为迁移前对照，本地比较默认公开绑定模式导出，迁移前、迁移后和挂载库三份运行包均为 24,962 字节，SHA-256 均为 `1364cfcf4a725e94b5655811bcbf5b646ac8094caa4ca94e7b69756d698266c1`。该摘要仅记录此次迁移，后续内容更新由[三路回归](../../crates/engine-client/tests/yr_core_equivalence.rs)按同一提交的独立输入验证。
