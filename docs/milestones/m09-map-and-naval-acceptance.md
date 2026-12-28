# M9 · 统一战区、地图生态、桥隧、寻路与海军验收

[文档目录](../README.md) · [路线图](../roadmap.md#m9-map) · [架构规格](../atomic-engine-spec.md) · [差异清单](../reference/skirmish-behavior-audit.md#sim-map-physics) · [验收流程](../reference/testing-and-replays.md#test-flow)

M9 起点 `7442ec5a`。本页保留当时的样图、对照与未验范围。历史参考为 `vera-mod-base`（VERA `2b49b6823`，下文均为相对路径）、词典与 YR 1.001 配置。现行装配见[作者手册](../manual/README.md)，后续回放变化见 [J38](m10-04-11-combat-and-production-audit.md#verification)。

[地图转换](#m9-1) · [统一战区](#m9-1b) · [地图生态](#m9-2) · [桥隧](#m9-3) · [寻路与驾驶](#m9-4) · [基础海军](#m9-5) · [目标与订单](#shared-admission) · [验收边界](#acceptance) · [后续接入](#followup)

<a id="m9-1"></a>

## M9-1 · 地图普查与开局前自动转换

[逐图审计](../reference/map-inventory.csv)记录 M9-2 的单人开局结果，270 张图中 266 张通过。M9-1 首轮为 265 张通过，[5 张拒绝](#map-rejections)。两次差异为 `XAMAZON01` 的水岸树。

客户端与无头端共用一次 `-SPAWN` 地图捕获。原生图直接装配，旧图由独立 `vera-yr` 转换。三种规则入口按公开名称绑定类型化 ID。缓存覆盖地图、工具、映射、战区和素材，不保存房间选择，转换失败不复用旧结果。可选内容遗漏报告影响，必要占格、起点、桥隧端点、容量或引用错误阻止开局。详见[命令与缓存](../reference/testing-and-replays.md#map-conversion)。

<a id="map-rejections"></a>

### M9-1 本地转换验收

`multi.mix` 97 条、`multimd.mix` 173 条，共 270 个不同指纹，含不同版本及菜单未列项。21 条仅有 MIX ID。温带 139、雪地 77、城市 27、沙漠 14、新城区 13，无月球实图。含可玩边界外对象，桥梁计入覆盖物。

| 层次 | 实测结果 |
| --- | --- |
| 注册与素材 | 78 种地形、250 种覆盖物，分别有 62、106 种出现在档案地图。[素材表](../reference/map-assets.csv)的 1 仅表示对应扩展名可读取，0 表示未命中。`template` 表示当前对象映射，资源层独立绑定 |
| 地图内容 | 113,841 个地形对象、195,927 格覆盖物，154 张图含 15,228 格桥梁标识。显式 `[Tubes]` 为 0，单向和错误端点用合成测试验证 |
| 可选内容 | 12,215 条建筑、1,238 条载具、1,022 条步兵、3 条飞机、1,885 条弹痕和 8,935 个路径点。未映射的单位、弹痕与脚本只报告，M9-1 当时把未映射地形作为静态阻挡，当前处理见 [M9-2](#m9-2)。当前桥隧拓扑与动态通行见 [M9-3](#m9-3) |
| 地块校验 | 注册表 `TilesInSet=o` 按零项继续读取。修正后新城区无需回退。两个温带条目 `1D555268`、`B00A1790` 各有一格 (77,161) 引用废弃的 `hyte01.tem`，使用 `ClearTile` 并保留高度。缺失有效必需素材仍失败 |
| 开局探测 | 全部通过地块素材和场景往返。`skirmish-pack` 单人、默认起点、`UnitCount=0` 实际装配通过 265 条。以下 5 条保留失败诊断，整批检查返回非零。结果不代表多人生效或已验收画面 |

| 被拒绝的条目 | 证据与处理 |
| --- | --- |
| `MP32MW`、`XMP32MW` | (124,96) 油井足迹与 (124,97) 矿柱的静态阻挡重叠。M9-2 已改由两个独占实体检测冲突 |
| `ARENA33FOREVER` | (87,46) 油井与 (88,46) 的 `TREE03` 争用同一格。保留冲突，未移动或删减任一实体 |
| `XAMAZON01` | (75,42) 的 `TREE14` 位于 `Water10.tem`，M9-1 模板只允许地面。M9-2 在模板中开放静止地形的水面足迹，已通过 |
| `RETURNTOFORESTFIRES` | 只有 699、700 号路径点，没有可用的玩家起点 |

[M8 的 XMP20T6](m08-combat-acceptance.md#m8-e22) 在索引 201、(99,139) 失败，原记录没有文件摘要。零售和 CnCNet 样本 SHA-256 前缀分别为 `fab895fc2320`、`ea58d90aaeaa`。原版第 5282 行的 `TREE07` 在 `Shore29.tem` 子格 4，高度 2，底图阻挡，没有覆盖物或邻近建筑冲突。两个样本的最终地图指纹均为 `0af505e56e171d96`，规则指纹均为 `808bfd831528654e`。保留树木实体、岩石等静态基底及动态租约校验。建筑锚点在可玩区域内时，足迹可使用实际存在的边界外地格，边界外不绘制，普通单位没有新增通行权。

**对照来源**。`src/map/theater.rs`、`src/map/theater_tests.rs`、`src/map/resolved_terrain/build.rs`、`src/map/entities.rs`、`src/map/tubes.rs`、`src/map/resolved_terrain/tubes.rs`、`src/map/bridge_facts.rs`、`src/rules/overlay_types.rs` 与 `src/rules/terrain_asset_catalog.rs`，核对地形和覆盖物词典及零售 `rulesmd.ini`、`temperatmd.ini`、`urbannmd.ini`。

本地 CI、GPU 60、零售 64、字体 1 项通过。Release 客户端、无头端与转换器构建成功。另在隔离目录核对客户端、转换器和原生包同步安装。

- `XMP20T6` 零售样本的首次转换、缓存命中与独立场景，以及明文、挂载预设和剥离运行包的 64 帧空命令回放逐帧一致。改图、改映射和损坏缓存会重转。依赖测试覆盖已读文件变化及原先缺失的候选文件出现。独立场景无需转换器，旧图缺少转换器时明确拒绝。
- 合成场景验证阻挡基底、重复占格、冲突起点、缺失地块、校验和、表面合并与重复连接。仅用 F9 包的规则、地图和录像复验 40 帧。两套既有 500 帧回放末帧保持 `32265c7d0eba294e` 与 `a63fdb791edbee4e`。

<a id="m9-1b"></a>

## M9-1b · 统一战区（Theater）与地块同图混排

[作者指南](../manual/02-entities-and-world.md#mixed-tiles)集中说明 `TileSet`、`LandType`、`Biome` 与独立地图层。M9 在同一逻辑地图上核对素材、通行和外观。例如雪山区铺沙漠道路，按 `Road` 通行，邻近建筑沿用雪地外观。仅改色板或外观不改变逻辑指纹。

- [旧图导入](../../crates/engine-map/src/retail.rs)和[编号翻译](../../crates/engine-map/src/theater.rs)按来源区分编号，整块 TMP 共用原点和变体。[LAT 过渡](../../crates/engine-map/src/retail/lat.rs)不改坡形、高度或通行边，缺项保留原铺地并报告。
- [地形解码](../../crates/engine-client/src/app/retail/art.rs)、[TerrainArt](../../crates/engine-render-proto/src/terrain_art.rs)和 [GPU 地形绘制](../../crates/engine-client/src/gpu/terrain.rs)共用去重色板表。跨区建筑整栋取同一[素材配置](../../crates/engine-client/src/visuals/config/parse.rs)，显式指定优先于锚点区域和地图默认值。

对照图仅将[实战包样图](../../crates/engine-client/scenarios/skirmish-pack/examples/mixed.amap)的地块来源与外观替为温带。直线分区检查边界，桥头只验图形与深度，双层通行见 [M9-3](#m9-3)。

**对照来源**。`src/map/theater.rs`、`src/map/lat.rs`、`src/map/resolved_terrain/build.rs`、`src/rules/terrain_asset_catalog.rs`、`src/render/entity_atlas_growth.rs` 与 `src/render/overlay_atlas.rs`，另核对 `NoUseTileLandType`、`rulesmd.ini` 的地表通行、`artmd.ini` 的 NewTheater 和 `temperatmd.ini`、`snowmd.ini`、`urbanmd.ini`、`urbannmd.ini`、`desertmd.ini`、`lunarmd.ini`。六套表的 ClearTile、RampBase、WaterSet、ShorePieces 分别指向 0、9、21、12，雪地 SandTile=62，其他五套为 33。月球水面和岸线集合长度均为 0。VERA 以全图战区为缺省来源，具名跨集和区域外观为 Atomic 扩展。

| 检查 | 本地证据 |
| --- | --- |
| [原生铺地](../../crates/engine-client/src/bin/vera-yr/maps/paint/tests.rs) | 同号跨集与组互连、自动过渡、缺项告警、手铺、整模板和子格、改高后双向断边、水陆资格切换、越界及缺素材拒绝。覆盖层替换一整片地表后高度和指纹不变 |
| [零售预设与旧图](../../crates/engine-client/src/app/map_package/cache/tests.rs) | 六张单一预设对照图核对坡码、雷达颜色表、冷热缓存和各 64 帧回放。五套含水面素材的预设另核对岸线、湖面及索引层。XMP20T6 原图不改，独立层先雪地后沙漠，改层均重新转换，重复启动命中，三条规则包入口及换肤前后回放一致 |
| [同屏混排](../../crates/engine-client/src/window/visuals/mixed_tests.rs) | 样图在一张地图上混用七个地块集。自定义 `Garden` 与 `Temperate` 复用同一素材预设。相同移动命令下基地车产生位移，64 个逐帧哈希一致。三个镜头位置按 0.75、1、1.25 倍缩放，检查地格和跨区油井拾取。退入临时迷雾保留上次可见图像且不可拾取，重新揭雾清理旧影 |
| [水色](../../crates/engine-client/src/gpu/offscreen/water_tests.rs) | 两套循环色使用相同索引，同时推进一相位，逐像素核对独立颜色，陆地不转色。岸线按各行的水面样本计算湿侧，地形保持一次提交 |
| 官方档案复查 | Release 复扫 270 条。逐图报告、两个注册表和总索引共 273 份 JSON 与 M9-1 逐字节一致，仍为 265 条通过、5 条拒绝 |

### 混排开销与复验口径

Debug、Intel Arc 140T、Vulkan、1200×650，600 格、7 个实体，同镜头。冷转换一次，热缓存三轮，每轮先温带后混排。装配含档案读取、校验与会话初始化，画面准备另含视觉表、素材、地形和首帧更新。每轮 40 帧，取三轮 P95 中位数，计提交至 GPU 完成，不含读回。顺序固定，不能据此推断混排更快。

| 指标 | 单温带 | 零售与自定义集合 |
| --- | ---: | ---: |
| 首次装配 / 热缓存装配中位数 | 2.070 / 1.056 秒 | 2.072 / 1.064 秒 |
| 热缓存至画面准备完成中位数 | 1.515 秒 | 2.352 秒 |
| 解码地块图像（含变体）/ 去重色板 | 38 / 1 | 81 / 5 |
| 地形图集 | 1 页，4096×92 | 1 页，4096×124 |
| 地形纹理数据量 | 2,638,848 字节 | 3,560,448 字节 |
| 地形 / 不透明 / 透明 / 特效 / 动态 / 其他贴图提交 | 1 / 16 / 10 / 0 / 0 / 0 | 1 / 16 / 10 / 0 / 0 / 0 |
| 离屏帧 P95 中位数 | 1.642 ms | 1.237 ms |

纹理量按 RGBA、深度、R16 索引和色板上传尺寸计，不含驱动对齐或对象纹理。自定义集合复用雪地色板，相同色表按字节合并。R16 低 11 位为水色索引或岸线距离，高 5 位为色板行。最多 32 套颜色内容和 32 种区域外观，额外开销主要在首帧前加载。

本地 CI、GPU 60、零售 66、字体 1 项和三端 Release 构建通过。两套 500 帧末帧同 M9-1，未重录。此组只验小图与离屏镜头。

<a id="m9-2"></a>

## M9-2 · 地图生态与覆盖物

**入口** · [原生样图](../../crates/engine-client/scenarios/skirmish-pack/examples/ecology.amap) · [YR-Core 预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/terrain.ini) · [规则原稿](../../crates/engine-client/scenarios/skirmish-pack/rules/terrain.ini) · [视觉绑定](../../crates/engine-client/scenarios/skirmish-pack/visuals/world/ecology.ini) · [素材索引](../reference/map-assets.csv) · [逐图记录](../reference/map-inventory.csv)

| 对象 | 组合方式 | 验收结果 |
| --- | --- | --- |
| 树木、可燃地形、残骸 | 纯装饰保留表现数据，固定阻挡归静态地格，可毁对象用实体、生命值、标签、状态和事件 | 每个阻挡仅有一个所有者，摧毁后释放占格，重寻路可穿过缺口 |
| 矿柱 | 实体、周期触发、候选格筛选、`Eff_AddTileResource`，矿区沿用分页稀疏瓦片 | 采空后复产，满格、水面和非法落点拒绝，核对剩余容量与后续周期 |
| 围墙 | 地图墙和自建墙共用连接及损伤规则，沿用 `YRMapWall` 和现有损伤换算 | 增删时仅更新相关邻接，核对 YR 默认色、可选 `WallRemap`、连接方向和受损帧 |
| 预置工具箱 | 接触资格、一次性消费和可配置奖励共用事件事务 | 同帧多单位争抢只结算一次，失败不吞箱，阵营与水陆资格隔离 |

### 原版依据与实际边界

地形物和覆盖物的参考声明取自 `rulesmd.ini` 与 `artmd.ini`，运行时读取 Atomic 配置与编译地图。

- **地形物**。`src/rules/terrain_object_type.rs`、`src/sim/terrain_object.rs`。36 种树和 24 种街景、路牌等单格对象取 `TreeStrength=200`、木甲，未开可燃。水岸允许静止地形，岩石与桥位阻挡不随上层消失。已配映射表的旧图跳过并报告未映射地形，原生图缺映射直接报错。
- **矿柱**。`src/sim/terrain_spawn.rs`、`src/sim/tiberium/mod.rs`。三种 `TIBTRE` 免疫，空闲每帧按 0.3% 尝试。22 帧 SHP 前 11 帧各 3 拍，第 33 拍复查八邻格，最多向一格空闲平地或粗糙地写入 4 份普通矿（密度 3）。不叠加、不累积欠产。确定性乱序查格与参考的随机起点顺查有别，生长、扩散和采集各用原时钟。
- **墙与静态覆盖物**。对照 `src/rules/overlay_types.rs`、`src/sim/overlay_grid.rs`、`src/render/overlay_atlas.rs` 和 `src/app/presentation/instances/overlays.rs`。三类阵营墙为 300 生命、混凝土甲、三段图。沙袋及三种围栏为 100 生命，`CAKRMW` 为 300，均为木甲两段。以 ART 的 `DamageLevels` 为准，不按文件帧数猜测。地图高四位还原初始血量，低四位按实际可见邻接重算。参照 `src/sim/combat/greatest_threat_wall_tests.rs` 与默认 `DestroyWalls=no`，普通警戒忽略被动障碍，仍可强攻。墙分组与表面分隔，增删只改四邻位，受伤不重建连接。默认以观察方着色。有明确归属的墙可选所有者色。岩石和残骸由地图绘制，非实体无拾取。
- **预置箱**。对照 `src/sim/crates/pickup.rs`、`src/sim/crates/effects.rs` 和 `CrateRules`、`Powerups`。本阶段只开基础资金 2000，余额空间不足时保留箱子。水箱图像不强制改写地表，`MP25MW`、`XMP25MW` 的水箱实为陆地格。房间开关、随机投放和八种奖励见 [M10-2](m10-02-economy-and-garrisons-acceptance.md#pickups)，预置箱与原生拾取物的处理路径分开。

### 本地证据与未验项

- Release 转换器复扫 270 条，**266 条通过单人开局预检，4 条拒绝**，批处理返回非零。[原拒绝项](#map-rejections)中仅 `XAMAZON01` 转为通过，未改原图坐标。
- 素材索引保留可读标记，新增 `decoded` 列表示成功解码且至少一帧含非透明像素的扩展名。78 种地形登记中 63 种绑定实物，共 349 个零售素材文件。其中 54 种在六个零售素材来源中都有对应图像，`TREE29..36` 仅有新城区、沙漠及月球，`SPKR01` 仅有城区且官方图未用。其余 `BOXES01..09`、`ICE01..05`、`VEINTREE` 未找到原版图像，保留登记，不捏造外观或阻挡。通过预检的图覆盖 62 种地形及 236 个类型与素材来源组合，均有对应图像。
- 实际出现的 106 种覆盖物包含 48 种资源、8 种墙、2 种预置箱、10 种岩石和 1 种残骸。另 37 种桥梁标识按 M9-3 分类，包含未解码的 `LOBRDG27/28`。不将档案命中当作桥面可通行或完整美术验收。
- [实战包回归](../../crates/engine-client/src/app/skirmish/pack/skirmish_pack_tests/ecology.rs)验证矿车采空后复产、矿柱等待、不覆盖宝石、不可用邻格、毁障后进入原格、满额拒领和同帧竞争。[三路规则验证](../../crates/engine-client/tests/yr_core_equivalence.rs)以相同指令逐帧比较明文、挂载库、运行包，包括预置箱、围栏及矿柱。另验 The Alamo、Anytown 的墙帧和原生样图离屏渲染。
- Release 转换样图拒绝六类输入，包括超出素材段数、超过四位、未映射对象、箱子指定损伤段、陆箱落水、与资源重叠。
- 本地 CI、GPU 60、零售 67、字体 1 项和三端 Release 构建通过。模板改变实战包指纹，两套录像逐帧通过，末帧同 M9-1。

<a id="m9-3"></a>

## M9-3 · 高低桥、断修与隧道

270 张官方遭遇战图中，266 张装配成功，拒绝项同 M9-2。成功图中 149 张有桥梁拓扑，含 6,862 个分段（329 段初始关闭）、7,368 条有向连接和 1,165 处控制位置。另 8 处控制点未匹配邻近桥端，报告警告。未逐桥验证道路可达性，档案无显式 `[Tubes]`。

- [实战包样图](../../crates/engine-client/scenarios/skirmish-pack/examples/crossings.amap)使用原版温带两端桥头、跨层交会、双向隧道、两端洞顶和侧件。`retail_skirmish_crossings` 检查桥上逐帧位移、桥下独立占位、受影差异、进出洞明暗和通道隐藏总帧数。两次隐藏各 30 逻辑帧，前洞口内侧仍沿普通路径步进。车辆穿过洞口时由地形和洞顶逐像素遮挡。
- `timed_crossing_reserves_exit_hides_and_obeys_new_order` 检查堵口、改令、在途空间隔离和销毁释放。[断修用例](../../crates/engine-client/src/app/skirmish/pack/skirmish_pack_tests/crossings.rs)用实战包复验两轮断桥及修复。仅在地图提供关联时，`Cond_LinkedSurface` 和 `Eff_SetLinkedSurface` 才能按位置解析到受控分段，复用表面开闭事务。关闭 `BridgeDestroy` 后不再放置可受损的桥段控制实体。
- 本地新城市 `sov06lmd.map`（SHA-256 前缀 `0304575995fe`，与档案同名图分开）验双向入洞、高低桥与岸波，未运行任务脚本。37 段均有非排他受击实体，含初始关闭 6 段，8 处底层不可通行仍可关联。高桥抬四级，接缝留一像素。洞顶借跨战区轮廓写深度，保留 TMP 色彩。`RetailPortal` 标入口方向，背向仅一列，端点到山壁间两格可见路面。进入遮蔽段后双向各隐藏 40 帧。M9 在 40–49 帧入洞、111–119 帧出洞取样，M10-3 校速后按位置取样。空路面差分验车身像素减至零、出洞增加、外墙无车影。
- 核对 `src/sim/world/object_turn.rs`、`src/map/resolved_terrain.rs` 与 `src/app/presentation/instances/units.rs` 的格坡度与姿态。这段低桥及其两端采样为高度 2、坡度 0，桥头画面起伏不派生额外车身倾角。
- 实战包 `[CastShadows]` 的 `UnitDarkening` 控制地面单位受阴影影响的强度，`EntranceDarkening` 控制出入口暗化，按百分比取最强贡献。静态 SHP 共用世界像素采样基准，VXL 投影保留滤波。直连洞口只在入口格内渐暗，带内侧通行格的洞口在遮蔽段保持暗色，车辆投影随遮蔽减弱。遮光来自可展示的掩码，不影响视野与仿真。

**对照来源**。`src/map/bridge_facts.rs`、`src/sim/map/bridge_topology.rs`、`src/sim/bridge_state/ordinary.rs`、`ordinary_damage.rs`、`ordinary_repair.rs` 和 `occupants.rs` 对应高桥方向、四级高度、断修与乘员处理。对照 `src/app/presentation/instances/bridges.rs`、`overlays.rs` 与 `src/render/bridge_atlas.rs` 核对方向帧及成对影帧。原版 `rulesmd.ini` 的 `BridgeStrength=1500`、`CABHUT` 的维修与免疫资格、`artmd.ini` 的单格地基及词典中的桥梁开关用于实战包。隧道参考 `src/map/tubes.rs`、`src/map/resolved_terrain/tubes.rs`、`src/sim/movement/tube_movement.rs` 以及 `temperatmd.ini` 的 Tunnel Floor 和 Tunnel Side。旧图路径校验方向与终点，按正交 256、斜行 362 的长度和每帧 32 的步幅向上取整，属于离线时间近似。原生作者直接声明时长，详见[运动手册](../manual/03-movement-and-pathfinding.md#桥梁和隧道)。

完整桥坡变体、逐图桥头关联、双向拥挤和车辆混战未在本批验收。基础舰船桥下航行见 [M9-5](#m9-5)，后续[表面身份与命中](../reference/skirmish-parameters.md#m10-3-ab)另列。

<a id="m9-4"></a>

## M9-4 · 三级 Zone、增量剪边、长途前瞻与驾驶

[分层图](../../crates/engine-sim/src/motion/search/zones.rs)按 8×8、32×32、128×128 格构建 L0、L1、L2。墙体、建筑、桥段和连接变化更新相关块、边界及祖先。区域缓存上限 4,096 块，粗搜限制节点与工作量。`ChunkCorridor` 只筛选走廊，细搜和占格仍检查方向、净空与表面。参数见[寻路设置](../manual/03-movement-and-pathfinding.md#寻路设置)。

`src/sim/pathfinding/zone_hierarchy.rs`、`src/sim/pathfinding/zone_incremental.rs`、`src/sim/movement/infantry_scatter.rs` 和 `src/sim/movement/drive_track.rs`。参考轨道存在第 37 点切换的 54 点样本。Atomic 在定点曲线上用 [CornerArcCut](../manual/03-movement-and-pathfinding.md#瞬移与共享子格) 表达比例，预设取 70%，保留追加命令的原弧段。核对 `MovementZone`、`SpeedType`、`Dock` 和 `DockUnload`。两种矿车均为 Crusher，Speed 4、ROT 5。

对照 `src/sim/miner/refinery_dock.rs`、`src/sim/radio/receive.rs` 和 `src/app/presentation/instances/units.rs` 的对正、卸货与遮挡。两座矿厂按 `artmd.ini` 的 4×3 地基保留入口。YR-Core 用 [ReverseApproach](../manual/05-abilities-production-and-economy.md#采矿和卸货) 组合返厂。仿真在实际入口停稳转正后开始服务，倒入厂房的位移由表现层插值，不在厂房内部重复占格。

- [区域缓存](../../crates/engine-sim/src/motion/search/zones/hierarchy.rs)按地表、通行档和边界权限隔离。上两层按平面位置裁剪候选，避免把桥面误剪为桥下绕路。实际节点始终带表面，跨层必须有合法连接。粗层不确定则放宽或回退，细搜与占位事务最终裁决。冷、热缓存扣同一工作预算，缓存本身不入哈希。
- [分段与前瞻](../../crates/engine-sim/src/motion/movement/horizon.rs)用于跨度至少 48 格的长途地面路线。每段最多先取 4 个出口，后续出口轮询检查。无障碍长直线按槽位错开，每 8 帧至多检查 32 次过格。短途保留原有遇阻减速。前瞻只检查指定出口或有限直线段，段内突发堵塞仍走局部重规划。威胁加权、显式通道重试等继续走原有细搜。目标、运动器、段终点、余下有向出口和游标随单位进入状态哈希。
- 集群斜穿仅在同层有可用子格、相容友军正在移动时放宽。让格复用真实步行连接与入口方向，排除延时穿越和同坐标换层。覆盖入口撤销、桥下对象不动、单格水道和两栖登陆。

| 本地对照 | 观测 |
| --- | --- |
| 160×16 绕障，完整细搜与分段 | 均精确抵达，细搜取出候选 267 → 115，转向均为 4 次，321 → 326 帧。分段 4 次，复用 3 次 |
| 160×1 边界反复封闭与恢复 | 封闭时 L0/L1/L2 重建 1/1/1 块，冷建 17/4/1。恢复时 2/1/1，冷建 20/4/1。结果与剩余预算一致 |
| 160×18 单向桥 | 以指令步为 0。开通时全程直行，第 311 步抵达，初查各层各一次，展开 21/5/2，检查 22451/573/533。第 5 步关闭并申请改道，第 7 步在桥前重搜，第 341 步绕行抵达，展开 29/5/2，检查 30771/572/532。两次均无预算耗尽、延期或放宽 |
| 8 路同步封路，关闭与启用前瞻 | 提前改道 0 → 8，单帧细搜取出峰值 486 → 243。均 8/8 抵达，328–329 → 330–331 帧，转向均 64 次，让格均 0 次，最长停顿均 1 帧。启用组 1/4/8 worker 逐帧哈希相同 |
| 《Anytown》实战包基地车 | 从 (28,88) 到 (85,81)，第 1047 帧精确抵达。L0/L1/L2 各查询一次，展开 8/3/1，预算检查 18238/438/24，剪枝 15 次，未耗尽、延期或放宽。分段一次，细搜取出 176 次。使用本次构建导出的 F9 地图、运行规则与录像逐帧复验 |

[层级回归](../../crates/engine-sim/src/motion/search/zones/chunks_tests.rs)还覆盖净空、负坐标、保留边界外通道及交替变更通行权限。L0 同分量多出口优先取前进直线上的过界点，否则取稳定的中间候选。

[驾驶回归](../../crates/engine-sim/src/motion/movement/horizon_tests.rs)只测工作量与模拟帧，八路最长停顿未变，不能推断整帧耗时下降。受限入口桥另验粗层误选后的回退，改选落点时清除旧出口并抵达替代落点。

实图用例见 [retail_skirmish_long_drive](../../crates/engine-client/src/window/visuals/mixed_tests.rs)，仅验证当前转换范围下的基地车长途导航与同构建回放。原图未映射的实体及未执行的脚本不在验收范围。

2026-12-17 本地 CI 2,867 项通过，131 项按档跳过。三路等价、Release 客户端及无头构建通过，两套 500 帧录像末帧同 M9-1，整文件 SHA-256 与当时基准一致。12 月 16 日 GPU 60、零售 69、字体 1 项通过，修正出口和落点回退后复跑零售桥隧、长途 F9 和《Anytown》完整对局三项通过。未测 20,000 实体寻路耗时。

<a id="m9-5"></a>

## M9-5 · 三阵营基础海军与两栖运输

| M9-5 阶段 | 船厂 | 水面作战 | 两栖运输 |
| --- | --- | --- | --- |
| 盟军 | GAYARD | DEST 驱逐舰、AEGIS 神盾巡洋舰 | LCRF |
| 苏军 | NAYARD | HYD 海蝎、DRED 无畏舰 | SAPC |
| 尤里 | YAYARD | 本阶段仅运输 | YHVR |

**12 月 17 日复核**。实战包复用 `YRShipyard`、`YRVehiclePassenger` 与 `YRHull`。GHOST、TANY 游泳及 ROBO 涉水按 `SpeedType` 核对。Clear/Rough、Road、Water、Beach、Ice 的 Amphibious 倍率依次为 80%、100%、100%、60%、50%，Hover 为 50%、75%、100%、75%、100%。

- **建造**。`src/sim/production/production_placement.rs`。陆地厂完成蓝图，预览和落位检查 4×4 水域、实际占格八邻域临岸及基地邻接 12。船厂不扩基地。`ExitSurfaces=Water` 同样约束两栖运输船。从盟苏基地车展开验至造船，海蝎另置雷达。
- **载运**。`src/sim/passenger.rs`。总容量 12，单体上限 6。装载、竞争、变形和 Pip 按尺寸，载具无步兵标签。10 项仿真测试覆盖生产、堵塞、退款、易主、登乘、靠岸、部分卸载、无空位保留、重试、宿主清理、桥下航行与游泳。
- **战斗**。对照 `rulesmd.ini`、`artmd.ini`、`soundmd.ini` 及[实战名录](../reference/skirmish-roster.md#summary)。核对驱逐舰对海 155mm、ARTYHE，海蝎对海 FlakTrackGun、对空 FlakWeapon，均断言实际弹体及伤害。舰载反潜机和潜艇另见 [M10-3 D](../reference/skirmish-parameters.md#m10-3-d)。
- **画面**。`src/sim/world/mod.rs`、`src/sim/world/sim_frame_upkeep.rs`、`src/render/sprite_atlas.rs`、`src/render/sinking.rs`。水上移动时，`DestroyerHull`、`SeaScorpionHull` 每 8 帧，`HoverHull`、`HoverWheels` 每 10 帧发射 WAKE1。`Rate=120` 对应 `floor(900/120)=7` 逻辑帧每图。按 `src/app/presentation/instances/anim_draw.rs` 贴地绘制，取 `YSortAdjust=-288`、`ZAdjust=-1`，泡沫色阶为包内调整。
- **水线**。`ShipSinkingWeight=3.0` 下，驱逐舰（3）、神盾和无畏舰（均 4）启用 `SinkFrames=18`。HYD、LCRF、SAPC、YHVR 不裁剪水线。客户端按代际记首帧水线。离屏验 DEST 沉没、DEST 和 LCRF 航迹上下半区、移镜、槽位复用、`WaterType` 入水换图和离水恢复，未验真人海战手感。

<a id="shared-admission"></a>

### 三大支柱交叉回归 · 目标、承载面与订单

核对 `ini/rulesmd.ini` 中的 `SHAD`、`BFRT`、`LCRF`、`SUB`、`ORCA`、`GAYARD` 及 `ini/artmd.ini` 中的机位和地基。`src/sim/transport_unload.rs` 中可落地的 JumpJet 走载具卸客流程，`src/sim/movement/jumpjet_flight.rs` 在下降前检查承载面。`src/sim/movement/tube_movement.rs` 与 `src/sim/combat/fire_error.rs` 分别用于核对在途意图和开火资格。夜鹰保留 5 格容量、单人尺寸上限 2、飞行高度 500 与升降速度 10。

`Flight` 触地策略表达有命令起飞、空闲等待可用落点，起降仍走向量运动与占位事务。选敌、登乘和按钮共用空间层、容器内容及准入查询。

| 原问题 | 自动化对照与可观察结果 |
|---|---|
| 显式目标绕过隐形 | [隐形与强攻](../../crates/engine-sim/tests/observation/fog_targets.rs)覆盖关雾与开雾。已知 ID 不授予探测权，盲打地格仍可用 |
| 单发跳过复验 | [提交及通行夹具](../../crates/engine-sim/tests/topology_and_objects/shared_admission.rs)中，前一射手使目标失去资格后，单发、连射与蓄能均不扣血。合法对照仍命中 |
| 带人过洞卡住、途中改令丢失 | 同一夹具对比空载、半载、满载和有在图附着物的路线。可通行的带人过洞，需独立占位的走绕路。追加依次到达 7、6，越界改令保留 7，停止停在出口 5 |
| 卸客落到桥下或窄格 | 同一夹具核对宿主与乘员均在表面 7，净空要求 2 的乘员跳过净空 1 的格子。多格足迹仍限基础面，落位失败保留原关系 |
| 夜鹰无法登乘 | [车厂放行](../../crates/engine-client/tests/yr_core_equivalence/nations.rs)验证出厂飞至集结点后允许登乘。[实战包三路](../../crates/engine-client/tests/yr_core_equivalence/naval.rs)逐帧对照两轮载客起降，空中拒绝卸客，地面恢复。桥面被占时悬停等待，空位恢复后落在桥面 |
| 交接后订单丢失 | [接管满队列](../../crates/engine-sim/tests/production/production_during_charge/handoff.rs)保留原顺序及编号，按编号查询和操作观察均能访问双方订单 |
| 服务出口漏掉地表限制 | [服务容量与改降](../../crates/engine-sim/tests/production/service.rs)验证陆地上的水域出口不能出货。普通预付订单保留等待，服务槽零空位拒绝扣款。实体与玩家级队列分别验证两机争用一个空位和释放 |

生产来源按句柄代际和转移代数失效。夺回不恢复旧关联，新关联及其他生产者有效，采集开关不改哈希。服务客户按预约索引宿主，改降只查设施并复用队列准入。单机 Debug 固定 4 个空位，每组 100 次 `observe_production_batch_capacity`，取 31 组中位数。只测查询。

| 无关飞行体 | 原查询（微秒） | 按宿主查询（微秒） |
|---:|---:|---:|
| 0 | 356 | 369 |
| 1,024 | 936 | 374 |
| 4,096 | 2,802 | 367 |

定时通行取消独立待办编码，受影响场景哈希可变。原移动、战斗两套 500 帧末帧同 M9-1。

<a id="acceptance"></a>

## 验收与交付边界

以下补充参考入口。跨集合混排属于 Atomic 扩展。下方规模和真人标准需要独立验收记录。

| 关注点 | 参考入口 |
| --- | --- |
| 选取战区、地块、邻接与色板 | `src/app/loading/init.rs` → `src/map/theater.rs`，另核对 `src/map/lat.rs`、`src/render/overlay_atlas.rs` |
| 桥隧与工程师 | `src/map/bridge_facts.rs`、`src/map/tubes.rs`、`src/sim/movement/tube_movement.rs`、`src/app/input/context_order_retail_bridge_tests.rs` |
| 桥面、船体与水线 | `src/app/presentation/instances/bridges.rs`、`src/render/bridge_atlas.rs`、`src/app/presentation/instances/shp.rs`、`src/render/sinking.rs` |
| 连通层级与变化 | `src/sim/pathfinding/zone_hierarchy.rs`、`src/sim/pathfinding/zone_incremental.rs` |

- **规模标准**。Windows/Linux 远端 `standard` 与 `full` 比较固定指纹、串并行及双平台逐帧结果。同机同配置，32 玩家、20,000 实体、500 帧，基线与候选各三轮，步进 P95 中位数退化超过 5% 阻断。桥隧密集、反复断修、大型水域和远途集群另计导航工作量、内存与同屏渲染耗时。
- **真人范围**。[两分钟清单](../reference/testing-and-replays.md#playtest)覆盖桥梁、矿柱、海战、装卸登陆和《The Alamo》的陆战、机场、采矿。档案无实图隧道，单列参考图或自制图。另验原生混排图和改图重转。

<a id="followup"></a>

### 后续接入

| M9 当时留下的事项 | 后续可核查内容 |
|---|---|
| 房间随机箱、驻军开火与乘员 | [M10-2](m10-02-economy-and-garrisons-acceptance.md#pickups)分别测试八种奖励、预置箱与明文扩展，另有[驻军座位](m10-02-economy-and-garrisons-acceptance.md#garrison) |
| 海军、吊运及分段飞行 | [M10-1 发射与拦截](m10-01-architecture-acceptance.md#launch) · [M10-3 舰载、反潜与潜艇](../reference/skirmish-parameters.md#m10-3-d) |
| 乌贼解缠、舰船特殊状态和工程师拆弹 | [实战与夹具差异](m10-04-11-combat-and-production-audit.md#evidence)分列，当批未覆盖声波沿途及跨机制联验 |
| 旧图完整迁移与工具 | 后续[路线图](../roadmap.md#pending)保留原版内联规则、触发器、编组和作者工具。区域天气、季节变化、动态地貌与自动渡运不在 M9 验收内 |

### 船厂与远程武器复核

- 在 VERA `src/sim/production/factory_lifecycle_tests.rs` 中，每次单位交付触发一次船厂生产动画并恢复待机。Atomic 使用 `When.Event=UnitProduced` 和共享 `Slot`，与蓝图落位分开。素材依据为 `artmd.ini` 的 `IdleAnim`、`ActiveAnimThree`、`ProductionAnim` 及受损区间。岸边船厂的 `YSort=543` 换算为 `YSortAdjust=17`。M9 的 `check-yr-roster.py` 沿清单核对 54 个建筑定义，覆盖 111 个动画、15 个地板、12 个门和 7 个体素挂载层。后续扩大到 219 个定义，统计见 [J39](m10-04-11-combat-and-production-audit.md#captures)。
- 对照 `src/sim/movement/rocket_movement.rs`、`src/sim/spawn_manager.rs` 与 `rulesmd.ini`。无畏舰命中取 `DMislDamage=300`，V3 取 200。`Medusa` 与 `DredLauncher` 不绑定机炮火光，`SAMWH`、`DMISLWH`、`V3WH` 取各自命中动画表。M9 仅用普通弹体和范围伤害近似。M10-1 接通[真实挂载、分段运动与拦截](m10-01-architecture-acceptance.md#launch)。
- 对照 `src/sim/bomb.rs` 和 `src/render/selection_overlay.rs`。定时状态配合 [BOMBCURS 与 MOUSEPAL](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/soviet.ini) 的首帧静态徽章。M10 的[拆弹用例](../../crates/engine-client/tests/yr_core_equivalence/support/intelligence.rs)验证工程师技能、目标生还和维修入口恢复，徽章本身没有倒计时动画。
