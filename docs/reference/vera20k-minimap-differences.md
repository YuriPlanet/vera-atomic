# VERA Atomic 与 VERA 20K 表现差异审查（六）：小地图 / 战术雷达专题复核

> 二次追查日期：2026-12-18。本文固定基线：
>
> `vera-atomic`
>
>
>
> `main`
>
>  @
>
> `23ee3fc0`
>
> ，只读参考
>
> `vera-mod-base`
>
>  @
>
> `2b49b6823`
>
> 。结论来自两仓源码、场景 INI 与仓内文档的静态只读核对；
>
> **未运行实机、无头截图或逐帧画面对照**
>
> ，所有 “观感” 判断在实际对照前只算待验证假设。本册对
>
> [第一册](vera20k-ui-mouse-differences.md)
>
>  §6 的小地图首轮审查做二次深挖与纠偏，第一册的鼠标按键摘要仍保留作入口。

## 0. 一眼结论



| 级别 | 主题         | Atomic 当前状态                                                                                                                                                                                  | Base（VERA 20K）参考                                                                                                                                                                                                                                                                    | 归类                      |
| -- | ---------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------- |
| P1 | 雷达地表底图     | 只取 TMP 每个 tile 的 `radar_left`、`radar_right` 两半，各自减半后贴在投影格中心两侧；无 overlay / 矿石 / 墙 / 桥 / 树颜色，运行中不更新                                                                                            | 读取 `RadarLeft` 单色并乘 theater 雷达亮度后 `>>1` 复制两像素；按当前格解析地形对象、结构桥、Tiberium/GEM、CellAnim、Overlay SHP 颜色，支持 dirty cell 增量更新                                                                                                                                                                | 核心缺口                    |
| P1 | 原生雷达几何与投影  | 按 `TerrainPacket` 全格投影包围盒（含地形高度）直接线性 aspect-fit 到小地图 `content` 矩形；`skirmish-pack` 的 `168×110` 减去 `ContentInsets=16,1,12,1` 恰好得到 `140×108` 逻辑内容框                                              | `LocalSize` /mode-1 playfield 生成原生 primary radar surface，x87 缩放、aspect-fit、居中放入 `140×108` aperture；`cell_to_surface_pixel` / 逆向格严格对应；shroud 测试按格中心抬升高度及奇数层邻格                                                                                                                        | 核心差异                    |
| P1 | 对象追踪器与像素过滤 | 每帧遍历 `frame.entities`，只画 `FogCell::Visible` 且非 `Ballistic` locomotor 的活实体；每个 footprint 格投一个 `2×2` 逻辑像素实色块；受击脉冲白闪                                                                             | 保留式 `RetainedRadarTracker`（256 桶、按 stable\_id 缓存、本地对象桶首优先）；建筑用随 radar zoom 缩放的菱形 brush；按原生顺序过滤 `type_invisible`/`sinking`/`limbo`/ 发现状态 /playfield/ 伪装 / 隐形 / 高度 / 老兵雷达隐形 / 建筑雾与双角 shroud / 传感器 /`RadarInvisible`/`Insignificant`；同像素 first-winner，支持伪装色、LightGrey 特例与 RGB565 反色战斗闪 | 核心缺口                    |
| P1 | 雷达事件       | 只有通用 `Pulse`（4 个旋转小方点、半径 `8+12(1-t)^3`、alpha 衰减、每 10 tick 5 帧白提亮）与 `EventHistory` 8 点轮巡；事件源只来自本地玩家且当前可见的若干 `CueKind`                                                                         | 17 类 `RadarEventType`；每类 `unique`/ 去重距离 / 可见帧 / 生命期；白 / 灰、青、黄三组旋转菱形四边 outline 与 brightness fade；被接纳事件才进入 8 格 review ring；传感器目击触发 EVA 并受闸门；存读档保留 live 事件数组                                                                                                                           | 核心缺口                    |
| P1 | 雷达点击与光标    | `radar_camera` 把光标映射到世界点，再走同一套战场 `pick_entity` / `issue_context_click` / 工具模式；支持按下即拖 `dragging_minimap`；Mini 光标只有 6 态；无 tracker 像素对象身份                                                       | `GetObjectAtRadarPixel` 取保留 tracker 对象身份与格；左键动作走保留白名单，无动作只回中；右键始终按 / 回中；四段 i16 夹取回中格；完整 Mini 光标集（含超武、Ares、Shroud 变体、Beacon）；无按下拖动平移                                                                                                                                                 | 交互 / 表现缺口 + Atomic 便利差异 |
| P1 | 雷达可用性与外壳音画 | `[FogOfWar] RadarCondition` 纯 INI 条件；实战包配置 `RadarAvailable = HasPower + RadarReady`；有 `0..32` 帧外壳开合动画（`Motion::radar`，32 ticks）、离线色与 `radar.shp` / Yuri `radary.shp`；无 `RadarOn/Off`、无雷达通信影片 | `FreeRadar` 地图优先、别墅雷达宕机计时、低电 / 断电、`Radar=yes` provider、`SpySat` 独立揭示；Ares `RadarJamRadius`；原生 0..32 帧外壳（4×16ms 桶 ≈64ms / 帧）；`RadarOn/RadarOff`、`MovieOn/MovieOff` 与 Bink 通信影片接管雷达面                                                                                                  | 核心缺口（影片与全量 Bink 归第二册）   |
| P2 | 增强与玩法依赖    | 无 `HdRadar`、无雷达信标、无雷达干扰器、无 `FreeRadar`/ 宕机 / SpySat 路径                                                                                                                                       | `[VERA] HdRadar=` 细分原生面，对象 / 事件 / 信标保持原生像素块；`VERA MinimapBeacons`；`RadarJamRadius`                                                                                                                                                                                                  | 已在册或依赖后续玩法              |

**一句话判断**：Atomic 不是 “没有小地图”，而是把它做成了一层有界的**简化投影**：地形底图、点标记、通用脉冲和 Mini 光标缩略都自洽可用；与 Base 的差距集中在**地表语义（overlay / 动态格）、原生几何与追踪器、事件类型系统、雷达像素级交互与外壳音画**。这些差距是表现层的，不需要把 Base 的 `gamemd` 内存布局搬进来，但需要干净的只读投影模型与 INI 配置。



***

## 1. 对照范围与第一册纠偏

本轮重新核对的文件范围：



* **Atomic**：`crates/engine-client/src/window/minimap/{mod.rs,terrain.rs,fog.rs,tests.rs,tests_fog.rs}`、`window/hud/{draw.rs,motion.rs,input.rs}`、`window/display.rs`、`window/controls/{radar.rs,feedback.rs,feedback/pointer.rs,keyboard.rs,hotkeys.rs}`、`window/loop_events/`、`window/mod.rs`、`window/reload/mod.rs`、`window/visuals/fog_memory.rs`、`window/visuals/map_overlays.rs`、`window/visuals/mod.rs`、`window/launch.rs`、`app/retail/art.rs`、`crates/engine-client/scenarios/skirmish-pack/{ui/radar.ini,ui/allied.ini,ui/soviet.ini,ui/themes.ini,visuals/hud/tactical.ini,rules/common.ini}`、`crates/engine-sim/src/world/ui_view.rs`、`crates/engine-client/src/session/snapshot.rs`、`visuals/config/cursor.rs`。

* **Base**：`vera-mod-base:src/render/radar/{minimap.rs,terrain.rs,terrain_updates.rs,projection.rs,geometry.rs,viewport.rs,interaction.rs,visibility.rs,tracker.rs,events.rs,current_cell.rs,compose.rs,compose.wgsl,hd.rs,helpers.rs,anim.rs}`、`src/app/input/radar.rs`、`src/app/radar_movie.rs`、`src/app/match_runtime/beacons.rs`、`src/app/match_runtime/sim_tick.rs`、`src/app/input/dispatch/hotkey_dispatch.rs`、`src/app/presentation/render/build_instances.rs`、`src/sim/radar.rs`、`src/sim/radar_jammer.rs`、`src/rules/radar_event_config.rs`、`src/map/...` 中雷达清洗相关测试与文档。

### 第一册 §6 的纠偏点



| 第一册原文口径                  | 二次追查后应补充 / 纠正                                                                                                                                                         |
| ------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| “建筑投影、受击闪、事件轮巡”          | 建筑投影是 Atomic 自己按 footprint 格逐个投 `2×2` 屏幕块，不是 Base 的菱形缩放 brush；“事件轮巡” 确为 8 点环 + `Space` + 1600ms，与 Base 的 8 格环同日而语，但进入环的事件集合、脉冲造型、去重和配色与 Base 完全不同；不要读成已有 Base 原生雷达事件。 |
| “原生 radar 保留表、追踪器与右键重定位” | 需要展开为：Base 保留 tracker 对象身份、像素 first-winner 覆盖、动作白名单、四段点击夹取、完整 Mini 光标与点击回中 / 下令分支；Atomic 对应的是世界投影 `pick_entity` 与完整战场上下文派发，二者不是同一条路径。                                 |
| “Base 未发现按下拖动小地图”        | 在 `app/input/radar.rs` 主路径中确无按下拖动；native 明确过滤 held-left 事件，右键只在按下时回中。Atomic 按下即拖是**额外便利**，需作为设计差异手测，不算 “缺动画 / 缺交互”。                                                   |
| “Base 只写雷达保留表”           | 应补上：Atomic 的离线色 `RadarOfflineColor`、32 帧外壳开合、`Motion::radar` 反向回落与 `radary` Yuri 覆盖都存在；缺的是 `RadarOn/Off` 音、`MovieOn/Off`、Bink 通信影片与原生动作白名单，而不是 “没有雷达外壳”。              |



***

## 2. 底图渲染：几何、投影与地表叠层

### 2.1 几何与像素映射



| 维度       | Atomic                                                                                                                                                                                                                              | Base                                                                                                                                                                                                  |
| -------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 分辨率 / 孔径 | `Minimap::new` 建 `64×64` fallback 网格；有 TMP art 时按投影包围盒 `extent / (30, 15)` 向上取整生成纹理，侧栏最长边封顶 `1024` texel；`Minimap::content_rect` 做等比例 aspect-fit。实战包控件 `168×110`、`ContentInsets=16,1,12,1`，1× 时 content 为 `140×108` 逻辑像素，恰好等于原生孔径尺寸 | 固定 `140×108` aperture；`NativeRadarSurfaceGeometry::from_playfield` 以 `LocalSize` /mode-1 有效格求 raw 矩形，`native_aspect_fit` 得到 `generated_width/height` 与 `zoom`，`RebuildRadarSurfaces` 居中放入 aperture 黑边 |
| 投影来源     | 全 `TerrainPacket.cells` 的 `project_cell(x, y, height)` 外接框，四边各加 `30/15`；`project_cell` 包含绝对地形高度，因而高台会改变雷达上格子的纵向位置                                                                                                                   | `cell_to_surface_pixel` 由 playfield 与地形格经原生整数 /x87 公式求像素；格高度只用于 playfield 合法性与 shroud lattice 抬升 / 高度视线测试，底图格本身按平面菱形网格排布                                                                              |
| 鼠标逆映射    | `world_at` 把 content 矩形内归一化坐标线性反映射到投影包围盒的世界点；`pan_minimap` 拖动时 `clamp=true` 夹到地图边缘                                                                                                                                                  | `NativeRadarSurfaceGeometry` 提供 `surface_pixel_to_signed_cell` / `surface_pixel_to_visibility_cell` 与 HD 细分逆映射；点击直接反查格与 tracker 对象                                                                    |
| 地形尺寸变化   | `Minimap::new` 只在启动时由 terrain 决定 `min/extent`；`set_terrain_art` 仅更新纹理缓存                                                                                                                                                             | 雷达面随 playfield / HD scale 重建；有 `RebuildRadarSurfaces` 对应物                                                                                                                                             |
| 白框视野     | `camera.world(tactical 四角)` → 小地图坐标画 1px 白色 `outline`，裁剪到 content                                                                                                                                                                   | `NativeRadarViewportState` 生成原生 viewport quad / 边界线；坐标框架在 aperture /generated surface 上                                                                                                               |

**判断**：实战包 1× 下两者孔径像素尺寸一致，这是容易误判 “已经完全一致” 的陷阱；真正差异在**投影基准**（完整地形含高度包围盒 vs playfield 生成面 + x87 缩放）、**边缘留白 / 格对像素的取整**、**鼠标反查格**，以及**非 1× UI 缩放与超大地图降采样下的细节**。特别是 Atomic 在降采样（`MAX_EXTENT=1024`）时每格只在投影中心两侧写 2 个 texel，超大地图可能留下未归属 texel（`owners=0` 按 Unexplored 变黑）；官方最大地图是否触发需手测，但属于静态可推演的风险。

### 2.2 地形颜色与 TMP 元数据



* **Atomic**：`app/retail/art.rs` 从 TMP 资产同时解出 `radar_left`、`radar_right`，`minimap/terrain.rs::texture` 对每个格分别取两半坐标 `x-1`、`x` 写入相邻两 texel，颜色各 `>>1`（代码保留为 `/2`）；这是唯一的地表颜色来源。`art.rs` 不校验 TMP radar 元数据的有效位，约等于零 / 无效的元数据也会按原值进入底图；只有缺图导致无 `art`、或 `TerrainArt` /cells/colors 长度不匹配使 `texture` 返回 `None` 时，才退回 `Minimap::new` 的 `64×64` 高度 / 阻挡近似图（`shade = clamp(0.29 + height*0.018, 0.12, 0.48)`，blocked 偏灰褐，否则偏绿褐）。

* **Base**：`helpers.rs::radar_colors_for_tmp_metadata` 明确忽略 `RadarRight`：`radar_color_valid` 为假时两像素均 `[60,60,60]`；否则取 `radar_left`，经 x87 `ApplyTheaterBrightness(theater)` 缩放并截断后每通道 `>>1`，再把同一三元组复制给左右两像素。即**原生底图是单色半像素复制**，Atomic 的 “保留两个 authored 半格” 是与 Base 不同的设计选择，道路 / 海岸 / 坡道两半有差时视觉会不同；同时 Atomic 没有 theater 雷达亮度缩放，只固定减半。

* **判断**：两仓都会让 TMP 底图落到约 50% 亮度，不能说 “Atomic 的底图没减半 / 太亮是 bug”；差异是**单色复制 vs 两半保留**、**theater 亮度系数**、**缺资源时灰 / 绿褐近似回退**，以及 Atomic 未校验 TMP radar 有效位。

### 2.3 Overlay、矿石、墙、桥与动态底图更新（P1 核心缺口）

**Atomic**：底图只来自 TMP 雷达元数据。`RenderFramePacket` 里的 `resources`（稀疏矿层）没有进入 `Minimap::draws*`；静态地图 overlay 在 `window/visuals/map_overlays.rs` 单独作为世界精灵加载，不进小地图。因此实战中：



* 矿石 / GEM 田、道路上的 overlay、围墙、树、岩石、桥面 overlay 在雷达底图上没有专门颜色；只有它们所在格的 TMP 地表颜色（或空色）；

* 桥被摧毁 / 修复、墙被毁、矿被采空或再生、建筑覆盖地形等**运行中格状态变化不会更新雷达纹理**——`set_terrain_art` 只在启动与测试调用，`Raster` 是一次性缓存的静态图；

* `fog_memory` 只记录已探索的敌方建筑与资源格给世界层冻结贴图使用；小地图只用 `remembered_buildings`，不会为矿石或地表变化重绘底图。

**Base**：`current_cell.rs::CurrentRadarCellAuthority` 与 `helpers.rs::current_cell_radar_source` 按当前格实况选择：



* 存在 terrain object（地形附着物）→ `[200,200,160]`；

* 存在 structural bridge → 取 overlay `(24, 0)` 的 SHP 雷达 RGB，缺省 `[0,0,0]`；

* 否则看 overlay：Tiberium 且没有 CellAnim → 固定 khaki `[170,170,130]`；有 CellAnim → 该动画 SHP 帧雷达色（缺帧黑）；有 TiberiumType → khaki；GEM 等前缀分类同走 overlay 分支；普通 overlay → overlay atlas 的 `(id, 规范化 frame)` 雷达色；id `239` → `None` 不绘制；

* `projection.rs` 把这些 overlay pixels 与 terrain pixels 一起建立 `NativeRadarTerrainSurface`；`terrain_updates.rs` 支持 dirty cell 增量更新（桥破坏 / 修复、墙或矿石变化、地形损坏、切换控制等），由仿真侧发布 dirty generation，表现层只读消费。

**判断**：这是小地图 “看起来像不像同一张图” 的第一大缺口。即使不逐像素复刻，Atomic 至少需要一份**由规则 / 资产驱动的雷达地表层**：先覆盖矿石 / GEM、围墙、桥、普通 overlay 与地形对象，再由 dirty cell 事件驱动更新；并把 “每像素归属哪一格” 保留下来供 shroud/fog 与鼠标反查复用。



***

## 3. 迷雾、Shroud 与高度



| 维度      | Atomic                                                                                                                             | Base                                                                                                                                                  |
| ------- | ---------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| 数据来源    | `Raster.owners` 每个 texel 记录最后一个写入格的 index；`fog.rs::make` 查该格 `FogView.get(x,y)`                                                    | `TerrainShroudLattice` 每个格预计算抬升后的 shroud cell（奇数 level 还包括邻格）；`RenderCellPixel` 对 shroud/fog 都用格中心抬高后的格去问 `IsShrouded` / `IsFogged`                   |
| 三态外观    | `Unexplored` → 黑色底图 + `fog_mask` alpha 255 遮罩；`Fog` → 对底图做 sRGB→线性空间 ×0.5 再回 sRGB；`Visible` → 原色；无二次压暗                             | `cell_visibility_color`：可见 / 已揭示 → 原色；己方或盟友 gap generator 覆盖 → 原色 ×0.5；未揭示 → 黑；GPU `compose.wgsl` 先合成地形 + 可见性，再叠 shroud/fog 标志，或 mapless CPU fallback |
| Gap 发生器 | 无 gap 特定分支；仅用 `FogCell` 三态                                                                                                         | `is_cell_gap_fog` 优先于 shroud 检查，先半暗；敌对 gap 清 `revealed` 则黑                                                                                            |
| 缓存刷新    | `fog_mask` 按 `observer / min / size / cells` 相等复用；observer 与 `frame.fog.observer` 不一致时直接黑屏；`observe_events` 跨 observer 或离线清 pulses | 随 `NativeRadarTerrainSurface` revision 与 shroud /fog 输入上传；HD 另行细分                                                                                     |
| 对象可见性   | 活实体要求 `fog.get(entity cell) == Visible`，否则不画；`remembered_buildings` 在 `Fog` 画半阵营色 2×2 方块                                           | 对象不靠 “底图像素当前亮不亮” 统一判定，而按 `visibility.rs` 的移动 / 建筑注册事实：已发现、fresh in playfield、cloak/height/sensor/both-corners shrouded/`is_object_fogged` 等分支决定       |

**判断**：



1. **Atomic 有基础迷雾**（探索黑 / 记忆半暗 / 可见原色，且不会双次压暗；观察者不一致时黑屏而不是漏雾），不要写成 “无小地图战争迷雾”。

2. Atomic 用 “一个 texel 的最后写入格” 近似整片可见性，语义简单且可预测；Base 用**格中心抬升 + 奇数层双格**做高度感知的 shroud 测试，坡地 / 高台下会露出或遮住不同像素。是否需要复刻高度感知属于 L3 口径决策，但低坡 / 高台地图上的雷达明暗边界会对不上。

3. Atomic 的 `remembered_buildings` 是**额外的雷达残影**：Base 对 fogged / 缺 sensor 的敌方建筑不画点（`radar_building_registration_visibility`），Atomic 则在 `Fog` 中画半亮 enemy 建筑。它和世界层 `fog_memory` 一样属于冻结观测记忆，但雷达上保留旧建筑点会改变 “扫雷达找漏网建筑” 的信息量，建议列为可配置项并手测。



***

## 4. 雷达对象追踪、标记与过滤

### 4.1 Atomic 当前实现



* 数据源：`Minimap::draws_with_memory` 直接顺序遍历 `frame.entities`；

* 顺序：按 `frame.entities` 顺序逐个画 `2×2` 屏幕矩形，后写覆盖先写（非 first-winner）；

* 跳过：`blueprint_pending`、有 `fog` 且所在格非 `Visible`、模板 locomotor `mode == Ballistic`；

* 形状：按规则 footprint 取多格，每格投影后加上等距偏移 `[30*(dx-dy), 15*(dx+dy)]`，映射到 content rect 后画 `[p-1,p+1]` 的方点；单格对象等价一个 2×2 点；

* 颜色：`house_colors[house]`，来自 `VisualConfig::representative_color`，无配置时 32 色 fallback（互异）；同一模板的受击 `DamageApplied` pulse 绑定实体 handle，`frame.frame - pulse.at % 10 < 5` 期间该实体所有点画纯白（覆盖阵营色）；

* 无类型 / 规则字段过滤：未读 `RadarInvisible`、`Insignificant`、伪装、雷达隐形、传感器、高度差、建筑双角 shroud、兵营 / 空军特殊分支；`frame.entities` 里只要有当前可见格就会画。

### 4.2 Base 原生追踪器



* `RetainedRadarTracker`：256 个桶，按 stable\_id 缓存对象；`add` 对本地玩家对象插入桶首，非本地对象追加桶尾；同一像素格沿用首次胜者 `register`，可在 256 桶里保留多个候选；

* 生命周期：`remove_absent_or_ineligible` 清 limbo / 死亡对象；普通更新保留建筑已缓存坐标（action 40 强制重算）；建筑注册形状由 `radar_foundation_brush(W, H, radar_scale)` 生成：按 x87 `cells * radar_scale + 0.5` 后取下界，最小 1（单格）或 2（多格），逐行形成**等距菱形**像素集合，不是 footprint 方块的逐格方点；

* 过滤（`visibility.rs` / `tracker.rs`）：


  * 通用：`type_invisible`、`sinking`、`!object_alive`、`in_limbo` 一律隐藏；

  * 人类玩家对象：依赖 `discovered`（已发现才注册）；非人类对象还要求 fresh in playfield（`fresh_in_playfield` 可被 PlayfieldBounds 拒绝）；

  * 移动对象：`cloak_state == 2`、高度 `height_leptons < -20`、`veteran_radar_invisible`、`shrouded` 任一成立则要求 `has_sensor`，否则隐藏；通过时 `out_code` 1 或 2 可生成 `EnemyObjectSensed`（type 5）并触发 `EVA_CloakedUnitDetected` / `EVA_SubterraneanUnitDetected`（带防刷计时）；桥面高度扣 `BRIDGE_DECK_HEIGHT_LEPTONS`；点 `IsShrouded` 也按点高度抬升测；

  * 建筑：`cloak_state == 2`、`building_cloak_stage == 15`、`is_object_fogged`、`both_corners_shrouded`（Location 与 foundation 远角，按地基宽高偏移）任一成立则需要 `has_sensor`，否则隐藏；

  * `radar_pixel_candidate_eligible` 还会看跟踪器侧的 `radar_invisible`、`insignificant` 等规则位；

  * 出界：位置落在生成面外但格仍在 playfield 时，从 Location 重投影夹到面边；否则隐藏；

* 颜色与闪烁：`radar_entity_owner_color` 支持伪装 `disguise_house`（按伪装阵营色），以及 LightGrey palette index 16 特例；`radar_combat_flash_inverts` 按 `General.FlashFrameTime` 对正在战斗闪烁的对象做 RGB565 反色，而非纯白覆盖；

* 绘制顺序：按 bucket/update 顺序把对象 `RadarStore` 像素写入合成器（先写先得），然后叠雷达事件 outline，最后画信标（`beacons` 在事件之后、且只在生成面内）。

**判断**：Atomic 的追踪器是 “每帧重新投影活实体”，实现极小、无状态、不会漏清理，适合当前玩法集；它缺的是**已发现记忆、规则隐藏位、传感器 / 伪装 / 雾中建筑处理、原生菱形建筑 brush、像素级稳定身份**。其中伪装 / 雷达隐形 / 传感器依赖 M10 状态，但 `RadarInvisible`/`Insignificant`、建筑 brush、已发现标记与 `Fog`/`Shroud` 边界可以在纯表现 / 只读投影层先补；不要把已发现标记塞进仿真 `state_hash` 状态，除非它本来就是仿真事实（Base 的发现状态属于仿真 / 雾系统）。



***

## 5. 雷达事件、脉冲与 Space 轮巡

### 5.1 Atomic 当前实现



* **事件接收**：`window/display.rs::tactical_events` 仅接受 `CueKind::UnitProduced / BlueprintPlaced / EntityDestroyed / DamageApplied / WeaponFired`；要求 cue 对应实体属于 `LOCAL_HOUSE`（通过仿真查询或上一帧实体表），并要求 `minimap::point_visible(frame.fog, point)`；有 `TacticalStyle` 时：`DamageApplied` 按攻击模板映射 `attack_class`（Combat/Base/Collector），`WeaponFired` 映射 `Combat`；通过 `EventHistory::accept` 以 “同 alert 类 + 格心距离 < `RadarDistance` + 存在时间 < `RadarSuppress` ticks” 去重，最大 128 条 recent 窗口；通过后再压入 `controls.events` 的 8 点环，并（如果 `style.removals` 允许且不是 blueprint pending）把 cue 送入 `minimap.observe_events`。

* **脉冲显示**：`Minimap` 的 `pulses` 上限 128，可被观察者切换、离线、跨观察者雾视图清空；默认每脉冲存活 `PULSE_FRAMES=40` tick，有 `TacticalFeedback` 时 `RadarVisible=200` ticks；风格存在时跳过 `UnitProduced`/`EntityDestroyed`（由 `removals` 决定是否接收）。每个脉冲画 4 个半径 `1.5` 逻辑像素的旋转小方点：半径 `8 + 12*(1-t)^3`，alpha `1-t`，角度 `age * spin + i*π/2`，每 10 tick 的 5 帧把颜色最低通道 `max(flash, 0.35)`；默认色 `[255,191,25]`，实战包 `RadarColor=#FF280A`、`RadarRotationMilli=50`。

* **受击闪**：`DamageApplied` pulse 携带 entity handle；每个实体若存在于有效 pulse 的 `hit` 列表且 `frame.frame - pulse.at % 10 < 5`，其所有 `2×2` 标记变为纯白。

* **Space 轮巡**：`controls/feedback.rs::EventHistory` 维护 `VecDeque` 8 个世界投影点（新点 `push_front`，超过 8 丢弃队尾）；`Space` 默认绑定 `Action::Event`（可配置 ASCII 字母或 `Space`），按 `Instant` 计：距上次 `<1600ms` 则 index+1 取更旧项，否则重置为最新项，然后 `center_tactical(point)`。观察者切换时整个历史清空。

* **缺失**：无事件类型表、无按类型去重 / 生命期 / 可见帧分离、无 outline 多边形、无多色组、无传感器 / EVA 语音闸门、无事件数组存读档、无 `EnemyObjectSensed`（因为 tracker 不存在）、无 `BeaconPlaced` 等事件类别。

### 5.2 Base 当前实现



* **仿真发布、客户端裁决**：`sim/radar.rs` 定义 `RadarEventRequest` 与 17 类 `RadarEventType`：`Combat`、`Noncombat`、`Dropzone`、`BaseUnderAttack`、`HarvesterUnderAttack`、`EnemyObjectSensed`、`UnitReady`、`UnitLost`、`UnitRepaired`、`SpyInfiltration`、`BuildingCaptured`、`BeaconPlaced`、`ConstructionComplete`、`ImpactSilent`、`BridgeRepaired`、`StructureAbandoned`、`AllyUnderAttack`。仿真只发 “到达了什么事件”，准入 / 去重 / 动画 / 声纹由 `render/radar/events.rs` 的客户端本地 `ClientRadarEvents` 管。

* **逐类参数**：`events.rs::config_for` 固定表给出每类 `unique`、`dedup_distance_cells`、`visible_frames`、`lifetime_frames`；全局标量来自 `[General] RadarEventMinRadius / RadarEventSpeed / RadarEventRotationSpeed / RadarEventColorSpeed`，以及 `RadarEventSuppressionDistances` 等表（`rules/radar_event_config.rs`）。

* **去重与准入**：`create` 对 `unique` 类型遍历当前 live events，同类且截断整数格欧氏距离 `< dedup_distance_cells` 则拒绝；被拒事件不进入 8 格 review ring，native 调用方也正是以该返回值门控 EVA 语音。已停止绘制但仍在 `lifetime_frames` 窗口中的事件仍参与去重；`expired` 后清出数组。

* **存活与显示分离**：`visible_frames` 控制 `needs_draw`；`lifetime_frames` 决定数组保留与去重时长；`phase_started_frame` 管扩展 / 收缩切换；扩展阶段半径从 “事件中心到生成面四边的最大有符号距离” 起算，收至 `min_radius`；`fade` 在 0..1 间往复。

* **动画形状与配色**：`corners()` 用 `radius * cos(rotation)` / `sin` 生成旋转菱形四角，`draw` 用 Bresenham 画四条边，颜色为 `blend(dim, bright, fade)`；`outline_colors` 分三组：


  * 白 / 灰：`Combat`、`BaseUnderAttack`、`HarvesterUnderAttack` → `[255,255,255]` / `[128,128,128]`；

  * 青 / 暗青：`EnemyObjectSensed` → `[0,255,255]` / `[0,128,128]`；

  * 黄 / 暗黄：`Noncombat`、`Dropzone`、`BeaconPlaced`、`ConstructionComplete` → `[255,255,0]` / `[128,128,0]`；

  * 其余类型返回 `None`：占数组、占 review ring、参与去重，但不画 outline；

  * 旋转速度递减到基值下限（原生 x87 余数运算）；事件绘制在对象之后、信标之前，按生成面裁剪并偏移到 aperture。

* **EVA / 传感器**：tracker 的 type-5 目击（`out_code 1/2`）可触发 `sensor_speech`，按 `EVA_CloakedUnitDetected` / `EVA_SubterraneanUnitDetected` 与人声延迟计时器播音；载入或切换视角后的首次扫描是 baseline，被压制不得把全图对象误报为目击。

* **Space 轮巡**：`cycle_cell` 同样 8 格 + `CYCLE_RESTART=1600ms`：首次 / 超时回到最新，小于 1600ms 则 index−1 向前一个已填 slot 走，越界回最新；到达文字（reinforcement arrival）也能通过 `remember_event_cell` / `Push660B80` 进入同一 ring 但不产生 outline 或 EVA；`CenterOnRadarEvent` 热键调用它并回中视角。

* **存读档**：`saved()` / `from_saved()` 按插入顺序保存 live events（含造型 / 去重参数、`phase_started_frame`），读档恢复数组但不恢复 review ring，且检查动画浮点有限性；`restart_tracker_baseline` 在 tracker 重建后压制伪目击。

**判断**：Atomic 的 8 点环与 1600ms 窗口已是原生轮巡的良好近似，但**事件语义完全不是同一层**：Base 是 “仿真发请求 → 客户端按 17 类规则裁决 → outline/ring/EVA/ 存读档”；Atomic 是 “可见己方 cue → 通用脉冲 + alert 类抑制”。在未接超级武器、间谍、驻军、信标、传感器等玩法前，不必硬凑 17 类全部可用；应先建立**类型化的 INI 事件配置表 + 通用 outline 管线**，把现有 `Alert`/`CueKind` 映射到 `Combat/BaseUnderAttack/HarvesterUnderAttack/Noncombat/UnitLost/UnitReady/...` 的可用子集，并保留 “未接类不出请求” 的干净边界，避免把脉冲数值继续堆成特判。



***

## 6. 雷达可用性、外壳动画与音画

### 6.1 可用性判定



* **Atomic**：`session/snapshot.rs` 的 `radar_enabled = observer.is_none_or(|h| sim.radar_enabled(h))`：`observer = None`（无头 / 内部快照）默认为 `true`，正常对局按本地 House 查条件；若观测 House 不存在（`snapshot_for_into` 走 invalid 分支）则 `fog` 用 `invalid_view` 且 `radar_enabled = false`。仿真 `engine-sim/src/world/ui_view.rs::radar_enabled` 只评估 `[FogOfWar] RadarCondition` 指向的 House 条件。实战包 `rules/common.ini` 配 `RadarAvailable = All(HasPower, RadarExists)`，`RadarExists = Cond_OwnerHasEntityWithTag(RadarReady)`，各雷达建筑预设 `@Preset=YRPowerService(Tag=RadarReady)`，部分地图建筑组合 `YRMapService` 与 `YRPowerService(Tag=RadarReady)`；因此实战包中 “造出雷达建筑且电力足够” 即开雷达，断电或失去雷达建筑即离线。该条件为纯 INI，可被 Mod 覆盖，符合数据驱动合同。

* **Base**：`sim/radar.rs::has_radar_for_owner` 是 House 级判定：地图 `[Basic] FreeRadar` 优先（独立于建筑与电）；然后看 House 雷达宕机计时（`radar outage`）；再要求存在 `Radar=yes` 的 provider 且 House 不在低电；`SpySat=yes` 走独立 shroud 揭示路径；Ares `RadarJamRadius=` 让干扰者每 30 帧扫描范围内敌方 Radar/SpySat 建筑，被 jam 的 provider 失效、解除后恢复。

* **判断**：Atomic 的实战包行为已经对齐 “雷达建筑 + 供电” 这一主线，**不是完全没有雷达解锁条件**；缺的是 `FreeRadar` 等地图 / 任务开关、House 宕机 / 间谍卫星路径、干扰器玩法与对应表现反馈（雷达失去瞬间无 `RadarOff` 音）。这些多数依赖后续玩法或联机 / 任务脚本，但 `FreeRadar` 与 `RadarOff` 音可在纯表现 / 小规则层先做。

### 6.2 外壳（housing）动画



| 维度   | Atomic                                                                                                                                                                                                                                                                     | Base                                                                                                                                                                           |
| ---- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 素材与帧 | `ui/radar.ini`：`Type=Minimap`、`Mask=AlliedRadarOffline / SovietRadarOffline`、`TransitionTicks=32`、`OnlineFrame=32`、`ContentInsets=16,1,12,1`、`168×110`；Allied/Soviet `UiImage` 用 `radar.shp` + `sidebar.pal`，Yuri `UiVariant` 覆盖为 `radary.shp` + `radaryuri.pal`           | 原生外壳 0..32 帧，GDI/Allied/Soviet/Yuri 用各自 `radar.shp` / `radary.shp` 与调色板；`valid_frames` 要求至少 33 帧                                                                               |
| 过渡形态 | `hud/draw.rs` 取 `Motion::radar(id, 0, OnlineFrame, TransitionTicks, online)`：按逻辑帧线性走 0..32，离线反向回落，不重置；`online && transition.is_none()` 时不画 mask；离线画 `RadarOfflineColor` 矩形（默认 `[16,24,32]`，可由 `[FogOfWar] RadarOfflineColor` / `VisualConfig::radar_offline` 配置）+ mask 帧 0 | `RadarPresentation` 维护 `Offline/Opening/Online/Closing` 及 `MovieOpening/MovieRestoring`；`advance_draw` 每累计 4 个 `wall_ms>>4` 桶（约 64ms）推进一帧，32 帧约 2.05s；过渡中抑制在线内容写入，离线显示帧 0 / 黑底 |
| 时序对照 | 32 ticks @ 15 TPS ≈ 2.13s                                                                                                                                                                                                                                                  | 32 × 64ms ≈ 2.05s                                                                                                                                                              |
| 评判   | 两者都是 “0→32 单向缓动 + 掉电 / 失去反向回落 + 在线隐藏外壳”，**开合动画不是缺口**；Atomic 的离线矩形在无 mask 或缺帧时仍可见，是安全回退                                                                                                                                                                                     | native 有额外 `MovieOpening/MovieRestoring` 与暂停 / 恢复状态                                                                                                                            |

### 6.3 音与影片（P1/P2，部分与第二册交叉）



* **Atomic**：音频配置与 `presentation/audio.rs` 中没有 `RadarOn` / `RadarOff` / `MovieOn` / `MovieOff` 事件；雷达上下线没有提示音；没有雷达通信影片。

* **Base**：`render/radar/anim.rs` 在可用性切换时发出 `RadarAvailabilityCue::On/Off`，`app/radar_movie.rs` 分别以未绑定全局音播放 `RadarOn` / `RadarOff`（unbound，可能受语音开关影响需按原生配置）；建雷达 / 触发通信时在雷达面内播放 Bink 影片：先排队 `EVA_IncomingTransmission`，进入 `MovieOpening` 开壳（phase 4 帧 25..32 打开）、播放影片、结束时 `MovieOff` 并 `ResumeAfterMovie`；暂停、恢复、退出时 `EndLooping` / `MovieOn` / `MovieOff` 有完整状态机；`MovieOn/MovieOff` 是 `random loop all attack decay` 声音。

* **判断**：`RadarOn/Off` 是独立的轻量音频缺口，应随音频事件表补齐并接入现有 Audio/EVA 总线；雷达 Bink 通信影片属于全仓 Bink 缺失（第二册已记录）的一个应用场景，在接入 Bink 播放器前不单列实现任务；`MovieOn/MovieOff` 同理。



***

## 7. 鼠标、拾取、光标与信标



| 路径         | Atomic                                                                                                                                                                                                                                 | Base                                                                                                                                                                                                                                                                                                                                                                       |
| ---------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 命中门控       | `minimap_point` 要求节点非 disabled / 条件可用 / `radar_enabled` 且 `radar_drag_allowed(prev_disabled, now_disabled, radar_enabled)`、canvas `eligible_now_with_frame`、指针在 `content_rect` 内（拖动时允许越界夹取）；`radar_camera` 用 `clamp=false`             | `RadarClass::Action` 只接收在线雷达图像上的左右键；过滤 held-left（flags `0x22`）；`GetObjectAtRadarPixel` 得到 `(0,0)` 空格时直接忽略                                                                                                                                                                                                                                                                  |
| 按下         | `pan_on_press`：右键在经典模式（`!right_click_orders`）按下即平移；左键在非显式修饰（无工具 / Control/Alt）且（现代右键下令 或 当前无可用移动 / 技能动作）按下即平移；进入 `dragging_minimap=true`，每次移动 `pan_minimap` 夹取到地图边并 `center_tactical`。可用动作的左键经典 / 右键现代则按下不下令、不平移                       | 左键：先问 `RadarAction`（armed 超武或选中对象 `What_Action`，经过 keep table）；有动作时按下不做任何事，释放时把 pick/action 交给 `BandBox_LeftUp`，不移动镜头；无动作时按下立即把视角回中到夹取格。右键：按下立即回中；释放不做任何事                                                                                                                                                                                                                  |
| 动作范围 / 白名单 | 无独立白名单：`release_radar` 依次走 `canvas_cast`、`tactical_mode`、`target_mode`、`issue_context_click(&camera,false)`（经典左键 / 现代右键），与战场共用选择、上下文令、工具与超武目标模式；因此部署 / 停止 / 维修 / 任何未来 `context_cast` 在雷达上也会生效                                          | `RadarAction::kept` 只保留：`Move`、`AttackMove`、`NoMove`、`Enter/Capture`、`Attack`、`Harvest`、`Sabotage→Demolish`、`GuardArea`、七类 `SuperWeapon` 瞄准（Nuke/LightningStorm/ParaDrop/AmerParaDrop/PsychicDominator/SpyPlane/PsychicReveal），以及 Ares 雷达动作与 VERA `PlaceBeacon`；`Deploy/Select/FriendlyUnit/FriendlyStructure/RepairAction/IvanBomb/Demolish/Airstrike/...` 全部丢弃，表现为无动作→回中 |
| 对象命中       | `pick_camera` 把光标下的世界点移到光标处但仍用 `pick_entity(&camera)` 做世界像素拾取；没有 “雷达像素上的保留对象 id” 概念，密集小点 / 重叠单位以世界投影为准                                                                                                                                 | `NativeRadarInputTarget` 由 tracker 的 `object_at_pixel` 给出 `tracker_hit`（稳定对象 id）与 `click_cell`（tracker 有格用 tracker 格，否则由生成面像素逆算格）；HD 时对象仍取原生命名像素块、地形格可走细分逆算；`clamp_native_radar_click_cell` 用战术视口 / 地图尺寸做四段 i16 夹取后再回中                                                                                                                                                     |
| 光标         | pointer 在小地图上先把提示用的临时 `radar_camera` 与 `pick_entity` 结果降级为 6 个 `CursorState::Mini*`：Attack/AttackMove/ForceAttack→`MiniAttack`；NoMove→`MiniBlocked`；Enter/Capture→`MiniEnter`；Guard→`MiniGuard`；Move/Rally→`MiniMove`；其余→`MiniDefault` | `RadarAction::cursor` 按白名单返回完整 Mini 集：`MinimapMove`、`MinimapAttack`、`MinimapNoMove`、`MinimapEnter`、`MinimapGuardArea`、`DefaultMini`、七类超武 `*Mini`、`Demolish`、Ares 自定义光标、`Beacon`；`lead_moves_to_shroud` 且目标处于 shroud 时部分动作会回退到 `MinimapMove` 或 `DefaultMini`                                                                                                                |
| 信标         | 无信标玩法 / 放置状态、无 VRB 信标绘制                                                                                                                                                                                                                | `VERA MinimapBeacons` 可放置；`PlaceBeacon` 动作与 `Beacon` 光标；信标绘制在事件之后、生成面内；`docs/minimap-beacons.md` 另述                                                                                                                                                                                                                                                                        |
| 观察者 / 失效   | 观察者不一致时 `minimap_point` 可受节点可用性 / 帧门控；离线清 pulse 并画离线色；`eligible_now_with_frame` 处理 disabled 预览                                                                                                                                         | 视角切换清空 review ring 并重建 tracker baseline；离线 radar 不接受点击                                                                                                                                                                                                                                                                                                                     |

**判断**：



1. Atomic 的**按下即拖平移**是确有的现代便利，Base 原生没有；它需要与经典左键、现代右键和工具模式并存的手测，确保不会把 “本想给雷达上的敌方单位下令” 误判为拖动，也不会在拖动抬起时被 `issue_context_click` 再执行一次定位命令（源码上按下平移与释放上下文派发是否互斥需手测）。

2. Atomic 把雷达点击直接灌入完整战场上下文，优点是所有新工具自动可用、代码少；副作用是**比原生雷达保留表更 “万能”**：原生在雷达上按部署 / 停止 / 强制维修等只回中，Atomic 可能下达动作。建议将 “雷达可派发动作集” 做成 `[UiWidget:Minimap]` 的显式 INI 选项（默认偏现代可用或按 L3 直觉），而不是继续隐式继承全部上下文。

3. Atomic 没有 tracker 像素身份，命中靠世界投影；对普通点击 / 移动命令通常等价，但对重叠建筑、伪装对象、雷达缩放后的 1px 点、以及 “点雷达选雷达上那一格显示的对象” 会与原生不同。若补 tracker，也应把它放在**只读表现投影**，不要进 `state_hash`。

4. 完整 Mini 光标与超武 / Shroud 变体应在对应玩法（超武、伪装、信标）落地时一并补齐；当前 6 态是已知缩略，不应误报为 “完全没有小地图光标”。



***

## 8. 增强项与玩法依赖



| 项                           | Atomic                                                                                                                       | Base                                                                              | 归类                                                  |
| --------------------------- | ---------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------- | --------------------------------------------------- |
| `[VERA] HdRadar=`           | 无；小地图纹理固定按 `MAX_EXTENT=1024` 与当次 widget content 尺寸缩放                                                                         | 侧栏整数倍绘制时把生成面按 scale 细分，HD 地形 / 迷雾独立采样，对象 / 事件 / 信标仍占原生命名像素块，点击用地形 HD 像素逆算格而对象取块像素 | M11-4 已知选配，第一册已列；本轮补充其与 tracker / 事件的交互约束           |
| `VERA MinimapBeacons`       | 无信标玩法、PlaceBeacon 热键 / 光标 / 雷达图元                                                                                             | 可配置信标放置与绘制，受 `RADBEACN` 门控，事件后叠画                                                  | 依赖信标玩法；不要只做 UI 假按钮                                  |
| Ares 雷达干扰                   | 无 `RadarJamRadius` 与干扰系统；雷达条件只走 House 条件                                                                                     | 干扰者 30 帧扫描范围敌方 Radar/SpySat 建筑，被 jam 的 provider 失效，解除 / 改阵营 / 移除自动恢复              | 玩法依赖（M10-5 范围）                                      |
| `FreeRadar` / 雷达宕机 / SpySat | 无 map FreeRadar 读取、无 house radar outage 计时器、无 SpySat 揭示路径；仅 `[FogOfWar] RadarCondition` + 实战包 `RadarReady`                   | 原生 House 判定链                                                                      | 需要地图 / 任务 / 间谍玩法支持；`FreeRadar` 可先做薄规则条件             |
| 原生事件 / 脉冲配置                 | `[TacticalFeedback]` 全局 `RadarVisible/Suppress/Distance/RotationMilli/Color`、`[FogOfWar] RadarOfflineColor`、`Color*` House 色 | `[General] RadarEventMinRadius/Speed/RotationSpeed/ColorSpeed`、每类固定去重 / 时限表       | 两仓都可配，但粒度与语义不同；补齐时沿用 Atomic 的 INI 扩展方式，不新增文件读取旧规则入口 |



***

## 9. 对等能力与易误报清单



1. **外壳开合动画不是缺口**：Atomic 有 `0..32` 帧 `radar.shp` mask 过渡（32 ticks ≈2.13s，反向回落），Base 有 33 帧 4×16ms 桶（≈2.05s），肉眼看节奏接近。缺的是 `RadarOn/Off` 音与影片接管。

2. **1× 孔径尺寸不是缺口**：实战包 `168×110` 减去 `ContentInsets=16,1,12,1` 后 content 为 `140×108`，与原生 aperture 同尺寸；但投影算法、取整、地形高度、overlay 与鼠标逆映射不同，不能据此写 “几何完全一致”。非 1× 缩放还需手测。

3. **8 格事件轮巡不是缺口**：Atomic `EventHistory` 有 8 点环、1600ms 重置、`Space`（可重绑）回中；Base 有同规格 ring，但多了 “被接纳事件才入环、去重返回门控 EVA、援军格无 outline、存读档清 ring” 等语义；Atomic 的差异在事件准入与内容而非轮巡框架。

4. **不是 “没有小地图”**：白色视野框、多格建筑投影、受击白闪、32 House 颜色 fallback、观察者 / 离线清脉冲、HUD 预算与 `draws_budgeted`、重载后清 pulse 都已存在。

5. **敌方建筑雾中残影是 Atomic 额外表现**：`fog_memory`/`remembered_buildings` 在 `Fog` 画半暗敌建筑方块；Base tracker 对 fogged / 双角 shrouded 且无传感器建筑隐藏。它属于现代化 / 记忆设计，不是 Base 对等项；建议显式做配置或列入手测决策，不要误报为 “Base 有，Atomic 没有”。

6. `RadarOfflineColor`**&#x20;与 Yuri 美术已存在**：离线底色可配，`radary.shp` / `radaryuri.pal` 经 `UiVariant:Yuri` 覆盖；不要把离线黑屏或 Yuri 外壳列为缺口。

7. **实战包雷达解锁不是缺失**：`RadarAvailable = HasPower + RadarReady` 已把建造雷达建筑与低电离线接到纯 INI 条件；差距是 `FreeRadar`、宕机、SpySat、干扰器与雷达开关语音。

8. **基础迷雾不是缺失**：Atomic 已有黑 / 半暗 / 亮三态与不双次压暗的 `fog_mask`；差的是高度抬升 shroud lattice、gap 发生器半暗、逐 texel 单格归属造成的边界差，以及对象可见性模型。

9. **TMP 两半颜色不是 Base 行为**：Atomic 保留 `radar_left`/`radar_right` 各半亮度，Base 只取 `RadarLeft` 并做 theater 亮度后复制两像素；这会导致道路 / 海岸 / 坡面等 authored 半边有差的地块观感不同，需截图判断是否保留 Atomic 设计。

10. **Bink 影片、HdRadar、信标、干扰器**：分别已在第二册（Bink / 视频）、第一册 / M11-4（HdRadar、信标）、M10-5 玩法依赖中记录；本册只补充它们在小地图上的接口 / 表现约束，不重复排期。



***

## 10. 建议行动与验证清单



1. **雷达地表层（P1，优先）**：在表现层定义只读 `RadarTerrain` 投影：底图取当前地形格雷达色（先按原子风格保留两半或切换为原生 `RadarLeft` 可配置）、按当前格解析 overlay / 矿石 / GEM / 墙 / 桥 / 地形对象颜色，并接收 dirty cell 增量更新；增加按格 `cell_to_pixel` / `pixel_to_cell` 对应；超大地图降采样时补全覆盖或提高 / 分块上限，避免未归属 texel 黑点。验收用带桥、矿、围墙和高台的官方图对照像素与爆炸 / 建桥后的更新。

2. **对象追踪与可见性（P1）**：把当前每帧实体扫描升级为只读保留投影（或等价的稳定缓存）：记录 `discovered`（发现后保留 / 隐藏按规则）、规则 `RadarInvisible`/`Insignificant`、隐形 / 下沉 /limbo/playfield 边界、高度低于阈值、老兵雷达隐形、建筑 fogged / 双角 shroud / 传感器分支；建筑标记改用按雷达缩放计算的等距菱形 brush；同像素采用确定性的 first-winner 排序（本地对象桶首优先）；颜色支持后续伪装，战斗闪改为可配置反色 / 白闪模式；把 `remembered_buildings` 残影做成显式选项。

3. **类型化雷达事件（P1）**：定义 Atomic 自己的 INI 事件表（类型名、`Unique`、`DedupDistance`、`VisibleFrames`、`LifetimeFrames`，接 `[General] RadarEvent*` 或 Atomic 等价键），现有 cue 先映射可用子集（Combat/Base/Harvester/Noncombat/UnitReady/UnitLost/UnitRepaired/...），保留 `[TacticalFeedback]` 旧键作为兼容映射或统一替换；绘制替换为三组颜色的旋转菱形四边 outline + fade，保留通用脉冲作为可选现代风格；`EventHistory` 只在事件被准入后入环，补援军式无 outline 入环入口；将来接存读档时按 Base 语义保留 live events、清 ring。

4. **交互收敛（P1/P2）**：为小地图增补可配置的雷达动作集合（是否继承全部战场上下文 vs 原生白名单）与完整 Mini 光标映射（超武 / Shroud / 信标等随玩法补）；保留按下拖动平移作为可关闭选项并验证释放时不重复派发；若补 tracker，则实现类似 `GetObjectAtRadarPixel` 的稳定对象命中与原生四段夹取回中；不要在 `minimap_point` 里继续散落特判。

5. **可用性与外壳音画（P2）**：把 `RadarOn/Off` 加入音频事件与配置；`FreeRadar` 作为 House 条件 / 地图标志先在规则层补齐；雷达宕机 / SpySat / 干扰器随玩法实现；Bink 雷达通信影片与 `MovieOn/MovieOff` 随全仓视频管线落地，不单独造第二套视频系统。

6. **运行时对手测清单（尚未执行）**：

* **底图**：温带 / 雪地 / 城市官方图，带桥、围墙、矿 / GEM、高台、水面；对比建桥 / 毁桥、采矿 / 再生、墙毁、采矿车经过后的雷达底图变化；观察矿石 / 墙 / 桥是否在雷达上可见。

* **几何 / 缩放**：长方形与高台图、1920×1080 / 1280×800 及 2×/3× UI 缩放；点小地图四角、边缘、高倍镜头下点击回中精度；白框与地图边缘对齐；超大地图降采样是否出现黑点 / 条纹。

* **迷雾**：探索 / 半暗 / 可见边界、己方与敌方 gap generator（若玩法可用）、坡地与高台 shroud 边界、观察者切换 / 离线黑屏；敌方建筑在雾中（Atomic 残影 vs Base 隐藏）。

* **对象**：同像素堆叠多单位、32 阵营混战、1×1/2×2/3×3/4×4 建筑、建筑在生成面边缘夹取、炮击 / 爆炸受击闪、隐形 / 伪装 / 地下 / 雷达隐形规则项（接入后）；确认标记菱形尺寸、颜色与 first-winner。

* **事件**：攻击基地 / 矿车 / 部队、交火、修理、造完单位、失单位、建筑占领、间谍渗透、桥修、信标（接入后）；验证白 / 青 / 黄 outline、旋转与 fade、同格去重距离、新事件覆盖 8 格最旧项、`Space` 顺序与 1600ms 重置；事件在暂停 / 变速下是否按逻辑帧推进。

* **外壳**：建雷达 / 断电 / 恢复 / 毁雷达 / 观察者；记录 0..32 过渡时长与方向（约 2.1s），确认无 `RadarOn/Off` 音为已知缺口；Yuri `radary.shp` 素材正确。

* **交互**：经典 / 现代左键右键在雷达上的组合、工具模式（维修 / 出售 / 部署 / 停止 / 强制维修 / 选择 / 攻击移动 / 区域警戒 / 超武瞄准）是否下令或只回中、按住拖动平移与释放行为、Mini 光标形状、信标放置（接入后）、雷达离线点击拒绝。



***

## 11. 依据索引



* **Atomic**：`crates/engine-client/src/window/minimap/{mod.rs,terrain.rs,fog.rs,tests.rs,tests_fog.rs}`、`crates/engine-client/src/window/display.rs`、`crates/engine-client/src/window/mod.rs`、`crates/engine-client/src/window/hud/{draw.rs,motion.rs,input.rs}`、`crates/engine-client/src/window/controls/{radar.rs,feedback.rs,feedback/pointer.rs,keyboard.rs,hotkeys.rs}`、`crates/engine-client/src/window/visuals/{fog_memory.rs,map_overlays.rs,mod.rs}`、`crates/engine-client/src/window/launch.rs`、`crates/engine-client/src/app/retail/art.rs`、`crates/engine-client/src/session/snapshot.rs`、`crates/engine-client/src/visuals/config/cursor.rs`、`crates/engine-sim/src/world/ui_view.rs`、`crates/engine-client/scenarios/skirmish-pack/{ui/radar.ini,ui/allied.ini,ui/soviet.ini,ui/themes.ini,visuals/hud/tactical.ini,visuals/world/environment.ini,rules/common.ini}`。

* **Base**：`vera-mod-base:src/render/radar/{minimap.rs,terrain.rs,terrain_updates.rs,projection.rs,geometry.rs,viewport.rs,interaction.rs,visibility.rs,tracker.rs,events.rs,current_cell.rs,compose.rs,compose.wgsl,hd.rs,helpers.rs,anim.rs}`、`vera-mod-base:src/app/input/radar.rs`、`vera-mod-base:src/app/input/dispatch/hotkey_dispatch.rs`、`vera-mod-base:src/app/radar_movie.rs`、`vera-mod-base:src/app/match_runtime/{beacons.rs,sim_tick.rs}`、`vera-mod-base:src/app/presentation/render/build_instances.rs`、`vera-mod-base:src/rules/radar_event_config.rs`、`vera-mod-base:src/sim/{radar.rs,radar_jammer.rs}`、`vera-mod-base:docs/minimap-beacons.md`。



***

## 12. 分册关系与修订记录



* 本册是继[第一册](vera20k-ui-mouse-differences.md)（UI / 鼠标 / 小地图交互首查）、[第二册](vera20k-world-presentation-differences.md)（世界渲染 / 音视频 / Bink）、[第三册](vera20k-hud-gameplay-differences.md)（终局 / 战绩 / 对局管理）、[第四册](vera20k-boundary-and-open-items.md)（边界与总表）、[第五册](vera20k-text-and-world-indicators.md)（文字 / 本地化 / 战场辅助指示）后的第六本独立专题册。第一册 §6 保留作首轮交互摘要，小地图渲染、追踪器、事件、外壳音画与交互细节以本册为准。后续[第七册：鼠标输入与光标专题复核](vera20k-mouse-input-differences.md)补充通用鼠标捕获、UI 按下时机与光标平面差异。

* 2026-12-18：建立第六册；固定 Atomic `23ee3fc0` / Base `2b49b6823`；二次只读追查小地图，补充并校正底图与 overlay 动态格、原生几何与投影、TMP 两半颜色、shroud 高度 /gap、对象 tracker 与可见性、17 类雷达事件与 Space 环、外壳动画与 `RadarOn/Off`/ 影片、点击 / 动作白名单 / Mini 光标 / 信标、`HdRadar`/ 干扰器 /`FreeRadar` 及运行时验证清单；未执行实机验证。