# SHP / VXL 渲染源码对照

> 本文记录当时的静态源码观察。文中的“当前”与“本次”指各节注明的历史工作树，现有版本的行为和验收结果需要另行核实。Atomic 路径已更新至整理后的源码位置，用于定位后续代码。源稿包含未提交修改，固定提交不能完整重建当时工作树。Anytown 场景和无素材网格窗口现已退役。文中的网格回退描述保留为历史记录，可参阅[当时的素材加载代码](https://github.com/YuriPlanet/vera-atomic/blob/d2a0364/crates/engine-client/src/visuals/assets/load.rs)与[窗口入口](https://github.com/YuriPlanet/vera-atomic/blob/d2a0364/crates/engine-client/src/bin/support/window_launch.rs)。当前手测与验收边界见[01 · 上手与沙盒](../manual/01-quickstart.md)。

本记录对照 Atomic 工作树（HEAD `6f6d846`，含当时未提交修改）和 `vera-mod-base`（HEAD `2b49b6823`，仅 `.gitignore` 有本地修改）。结论来自只读源码检查，不代表两边窗口画面、原版逐像素一致性或性能实测。下文 Atomic 路径相对于本仓库，`vera-mod-base:` 路径相对于参考仓库。

## 可选亚帧插值对照

只读核对参考项目 `2b49b6823`：`src/app/presentation/frame.rs` 在已提交的仿真帧调用 `src/app/presentation/render_pose.rs` 读取姿态，`src/app/presentation/render/build_instances.rs` 按 Display 顺序调用 `src/app/presentation/instances/units.rs` 绘制单位；`src/app/match_runtime/redraw_gate.rs` 的 `screen_picture_interval` 根据高刷新选项、滚屏、VSync、绘制耗时与屏幕刷新率决定重绘间隔。`src/app/persistence/options_profile.rs` 则把旧 `RenderInterpolation` 设置列为退役键。这些源码不证明参考项目提供同样的帧间插值。

Atomic 按 C12 独立在客户端快照上实现：默认显示当前逻辑帧，可选开关允许在相邻且观察方一致的帧间插值；断帧、观察方或迷雾不一致时回到当前帧，敌方位置仍受当前视野约束。开关不改变当前 16 ms 重绘间隔。运行时单元测试覆盖开关、观察间隙、观察方、朝向及阴影接收地面；录像校验覆盖仿真结果。未验证真实显示器的刷新表现、流畅度或两项目逐像素一致性。

## M5-P1 实施前核对

Atomic 基线为 `927987e`，参考项目为 `2b49b6823`。以下范围来自参考项目的只读源码核对。Atomic 按 C12 在局内表现层独立实现。

配置入口采用 Atomic 原生 `visuals.ini`。环境光读取 `[Lighting]`，瓦片阴影读取 `[TerrainShadow:名称]` 并匹配已导入的瓦片索引。参考项目中的地图和战区 INI 只用于核对规格，其配置迁移由 M6 离线工具负责。

| 环节 | `vera-mod-base` 调用路径 | 可观测规格与验收范围 |
| :--- | :--- | :--- |
| 地图与局部光照 | `src/map/lighting.rs` 读取环境光参数，`src/rules/building_light.rs` 读取光源字段，`src/sim/light_sources.rs` 发布光源变化。`src/app/presentation/lighting.rs` 计算对象附加亮度和飞机高度光阶，`src/render/terrain_instances.rs` 与 `src/render/batch_shader.wgsl` 接入绘制。 | 暗图的地面和对象同时变暗，亮度与 RGB 色调可分别调整。局部灯光随距离衰减，步兵或建筑可增加自身亮度，空中对象可按离地高度分阶。合成地图验证字段、格采样和输出颜色。 |
| 目标压暗与深度 | `src/app/presentation/instances/voxel_anims.rs` 分别提交阴影及主体，`src/render/sprite_voxel_shader.wgsl` 用遮罩选择要压暗的目标像素，`src/app/presentation/render/terrain_ground_gpu_tests.rs` 验证地形与对象遮挡。 | 合成离屏场景覆盖不同目标色、透明遮罩边缘、重叠阴影和遮挡。阴影只读场景深度并保留目标 alpha。 |
| 对象阴影与锚点 | `src/app/presentation/instances/units.rs` 选择影子姿态和坡面输入，调用 `src/render/unit_shadow.rs`、`src/render/aircraft_shadow.rs` 和 `src/render/vxl_shadow.rs`。独立步兵与弹体影分别见 `src/app/presentation/instances/shp.rs` 和 `src/app/presentation/instances/projectiles.rs`。 | 检查 HVA 第 0 帧投影、坡面方向、半尺寸航空影、着地影锚及步兵和弹体的独立影。合成测试覆盖遮罩与锚点，零售档覆盖既有场景回归。 |
| 地形阴影 | `src/map/theater.rs` 提供地形瓦片投影标志，`src/app/presentation/render/draw_passes.rs` 将瓦片、覆层与桥面阴影分开。原版战区配置的瓦片投影路径默认未启用。 | 用显式配置的合成瓦片核对地形影入口，核对未启用瓦片影的地图是否保持原表现。固定机位画面对照在 P4 记录。 |
| 帧与材质缓存 | `src/render/unit_atlas.rs` 按素材与姿态复用贴图，`src/render/unit_pose_cache.rs` 分别管理稳定图像与临时姿态，`src/render/unit_shadow_cache.rs` 复用已生成阴影。 | 合成测试覆盖帧数、内存字节、访问顺序、淘汰后重建及跨阵营复用。缓存性能需要单独测量。 |

## M5-P2 实施前核对

Atomic 基线为 `30b378e`，参考项目为 `2b49b6823`。本节记录实施前的静态核对范围。Atomic 的资源发现、动作序列与建筑组合均由原生 `visuals.ini` 声明，沿用二进制素材解码。外部工具负责把原版配置转换成原生声明。

| 环节 | `vera-mod-base` 调用路径 | 可观测规格与验收范围 |
| :--- | :--- | :--- |
| 素材发现 | `src/rules/object_image.rs` 建立图像候选，`src/rules/art_data.rs` 展开战区扩展和名称替换，`src/render/sprite_atlas.rs` 选择命中。主件和选配体素来自 `src/rules/voxel_model_plan.rs`、`src/rules/voxel_asset_catalog.rs`，由 `src/render/unit_atlas.rs` 使用。 | 合成素材核对明确配置的扩展名、次字符和通用回退顺序。主件、炮塔、炮管、替代体素各用 VXL/HVA 配对。核对缺失选配与损坏素材、替代条件和热重载的素材身份。 |
| 步兵动作与朝向 | `src/rules/infantry_sequence.rs` 定义 42 个动作和帧跨度，`src/sim/animation.rs` 选择实用动作和步兵朝向帧组，`src/app/presentation/instances/shp.rs` 取帧绘制。 | 验收 42 动作结构、32 向帧组映射、8 向相位、重叠帧组、已有手写序列、涉水动作与死亡切换。Atomic 只根据现有可观察数据及作者配置选择动作。 |
| 建筑部件与动画 | `src/app/presentation/instances/shp.rs` 提交地基、门和主体，`src/render/native_z.rs` 定义地基宽度门限，`src/rules/art_data.rs` 与 `src/sim/building_art.rs` 提供动作槽选择。`src/render/tactical_draw_plan.rs` 决定部件顺序。 | 核对主体帧的前半区、地基宽 7 与 8 的深度差异、地基随主体帧、屋顶及地面门和黄血阈值。验收建造、部署、出售的表现替换和多状态槽组合，检查遮挡、拾取及状态切换。 |

## M5-P3 实施前核对

Atomic 基线为 `a52dc49`，参考项目为 `2b49b6823`。SHP 动画、粒子和体素姿态均由 Atomic 原生配置与现有只读观测驱动。以下为实现前的源码与验收范围。

| 环节 | `vera-mod-base` 调用路径 | 可观测规格与验收范围 |
| :--- | :--- | :--- |
| 命中、开火和多格摧毁 | `src/sim/combat/detonation_anim.rs` 选择命中动画，`src/app/presentation/fire_effects.rs` 从炮口发出开火表现，`src/sim/combat/destruction_effects.rs` 按建筑地基安排爆炸。 | 用已提交的命中、开火和摧毁提示验证动画触发、炮口定位、附着和多格延时。素材与列表由 Atomic 配置。 |
| 透明、深度、排序与声音 | `src/app/presentation/instances/anim_draw.rs` 提交 Flat、Tiled 与透明动画；`src/app/presentation/instances/helpers.rs` 和 `src/sim/anim_class/object.rs` 分别提供深度与排序调整；`src/sim/anim_class/ai.rs` 与 `src/sim/anim_class/lifecycle.rs` 提供起止声音。 | 合成离屏场景核对透明档位、平贴、竖向重复、深度遮挡与同格排序。动画生命周期测试核对起止音、失去附着目标和容量边界。 |
| 跟随粒子 | `src/sim/particles/system_ai.rs` 调度 `src/sim/particles/smoke.rs` 的移动跟随与周期发射，`src/sim/particles/fire.rs` 读取发射者及目标。`src/app/presentation/instances/overlays.rs` 调用 `src/app/presentation/instances/particles.rs` 绘制存活粒子。 | 用在移动的发射者、切换目标和离场行为验证持续创建、停止发射及剩余粒子寿命。以亚帧位置检查平滑，并用真实快照验证句柄隔离。 |
| 体素姿态与来源色盘 | `src/app/presentation/instances/projectiles.rs` 读弹体资料和发射者色盘，`src/render/vxl_raster.rs` 变换弹体和炮管，`src/render/vxl_native.rs` 组合姿态与 HVA。`src/map/voxel_pose.rs`、`src/map/voxel_slope.rs` 提供四元数插值与绘制矩阵。 | 测试速度向量的水平及俯仰角、枢轴平移和缩放、邻接朝向跨零插值与发射者色盘。用连续观测、间断和零速度覆盖姿态回退。 |

## M5-P4 实施前核对

Atomic 基线为 `9ad2288`，参考项目为 `2b49b6823`。下表记录只读源码核对及计划验证的可观测行为。Atomic 从既有表现提示和原生 INI 取得输入，在客户端独立实现。

| 环节 | `vera-mod-base` 调用路径 | 可观测规格与验收范围 |
| :--- | :--- | :--- |
| 染色与亮度 | `src/app/presentation/instances/units.rs` 取得单位的效果染色和光照，`src/render/draw_state.rs` 将效果参数传至 `src/render/batch_shader.wgsl` 和 `src/render/palette_light.wgsl`。 | 在同一机位比较着色、亮度和脉冲叠加，检查条件恢复、车体和部件一致性，以及地图光强与对象染色的组合。 |
| 体素光照和镜像 | `src/render/vxl_raster.rs` 选择绘制光照，`src/render/vxl_normals.rs` 分别生成漫反射量化页与含高光的光照页。`src/render/vxl_native.rs` 的朝向表和 `src/render/voxel_gpu.rs` 的镜像输入决定体素遍历。 | 比较固定朝向、斜坡和俯仰下的同一素材，核对 17 级漫反射、Blinn–Phong 高光和镜像重叠像素。Atomic 沿用硬件深度和现有调色板素材。 |
| 体素碎片和残骸 | `src/sim/combat/destruction_effects.rs` 产生摧毁效果，`src/app/presentation/instances/voxel_anims.rs` 选择碎片的体素部件，`src/render/unit_atlas.rs` 的 `render_tumble` 使用当前姿态成像。 | 验证碎片滚转、落地显示和退场期限，核对锚点及深度。片段姿态、显示寿命和素材由客户端管理。 |
| 命中与摧毁表现 | `src/sim/combat/detonation_anim.rs` 根据命中信息选择爆炸动画，`src/sim/combat/destruction_effects.rs` 另外调度对象摧毁表现。 | 确认可以辨识的同一目标命中链只显示一次内置闪光，核对同格独立命中、不同目标和原生配置的独立效果。 |
| 固定机位与规模 | `src/app/presentation/instances/units.rs` 提交绘制实例，`src/render/tactical_draw_plan.rs` 安排合成顺序。 | 对固定时间、机位、朝向和光照做离屏画面对照，另记录 20,000 实体的实际准入、透明批次、绘制次数和离屏用时。窗口实机手感独立验收。 |

### 沙盒固定机位对照

`retail_sandbox_fixed_camera_visual_states` 在 `retail` 档通过真实 `yr-sandbox` 会话和本机安装的零售二进制素材生成 960×640 截图。捕获包含起始场景的重型坦克阴影与局部光照、真实部署后的通电及低电建造场、示例坦克的护盾染色、重型坦克开火和同一枚炮弹到达，以及装甲靶车摧毁的体素碎片。

一次 RTX 5060 离屏运行中，同帧同机位的低电标记、护盾、炮口和爆炸区域分别有 12、790、10 和 505 个像素变化。三个落地残骸区域分别计数后合计有 230 个像素变化。爆炸覆盖时的飞行碎片由生命周期和姿态测试验收，落地静止后的残骸另有 GPU 像素对照。导出元数据记录帧号、机位、对象朝向、光照、实体数、资源瓦片数、精灵准入和绘制批次。设置 `VERA_TEST_ARTIFACT_DIR` 可留存本地截图和元数据。

体素成像继续使用现有逐像素深度。相机翻转时，同一分节内的等深像素采用视向决定的稳定优先级，分节之间保留既有次序。体素帧生成期间的等深优先级缓冲按光栅尺寸分配，512×512 时占 2 MiB。已生成的材质帧只保留原有颜色和深度数据。

### 20,000 实体离屏实测

2026-12-07 在 NVIDIA GeForce RTX 5060（Vulkan）上，以 Release 构建、1920×1080 和每档 60 次样本测量。两档均使用 11×11 合成 SHP 和空地形缓冲，所有实体的主体精灵矩形均在视口内。准入数取自实际生成的精灵顶点批次。

| 精灵负载 | 实际准入（不透明 / 透明） | 遗漏 | 材质 | 精灵绘制次数（不透明 / 透明） | p50 | p95 | 最大值 |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 全不透明 | 20,000 / 0 | 0 | 1 | 1 / 0 | 4.282 ms | 6.055 ms | 6.493 ms |
| 90% 不透明、10% 半透明 | 18,000 / 2,000 | 0 | 2 | 1 / 1 | 5.062 ms | 5.770 ms | 6.578 ms |

每档预热一次。百分位采用最近秩法。用时是离屏准备、动态上传、编码、提交和等待 GPU 完成的 CPU 墙钟时间，场景构造和像素回读在计时区间之外。完整沙盒画面和可交互窗口的手感各有独立验收范围。

```powershell
$env:VERA_TEST_ARTIFACT_DIR = Join-Path (Get-Location) 'target/m5-p-capture'
cargo test --release --locked -p engine-client --lib window::visuals::scale_capture::gpu_twenty_thousand_visible_entities_gpu_profile -- --ignored --exact --nocapture
```

## M5-3A 采集输入的观察方核对

Atomic 基线为 `84a00e5`，参考项目为 `2b49b6823`。参考的 `src/app/input/context_order/queue.rs` 按观察方检查黑幕后派发格命令，`src/app/input/context_order/click_command.rs` 的 `cell_harvest_order` 通过带观察方的格动作取得采集决策，`src/app/input/radar.rs` 对黑幕格使用默认光标。Atomic 在目标准备阶段用当前视野授权访问资源数量。验收比较同一隐蔽格有矿与无矿时的输入结果。

## 主要差异（历史）

| 环节 | Atomic | vera-mod-base | 可观察影响与证据范围 |
| :--- | :--- | :--- | :--- |
| SHP 普通解码 | 根据格式位选择逐行 RLE-Zero 或原始像素。 | 同样按格式位选择 RLE-Zero 或原始像素。 | 不能把普通解码描述为两边格式不兼容；绘制时的颜色、动画与深度仍须单独比较。见 `crates/engine-assets/src/shp_file.rs`、`vera-mod-base: src/assets/shp_file.rs`。 |
| VXL 成像 | CPU 把体素立方体投影为三角形并做逐像素深度比较；使用 HVA、32 朝向及可选 VPL 平面朝向法线光照页。代码注明立方体光栅是近似。 | 普通解析 VXL 走 native encoded-span 准备和可见性写入，预览放大及无 encoded span 的构造模型保留另一投影；部分 pose 光栅可由 GPU 执行，部分情况留在 CPU。 | 轮廓、细节和光照可能不同，须固定素材、姿态、调色板及环境做画面对照；不能据源码断言某一方更快。见 `crates/engine-client/src/visuals/voxel.rs`、`crates/engine-client/src/visuals/voxel/lighting.rs`、`vera-mod-base: src/render/vxl_raster.rs`、`vera-mod-base: src/render/voxel_gpu.rs`。 |
| HVA 与方向 | VXL 视觉定义要求 `HVA`，光栅时校验 section 数量与名称顺序。默认 32 朝向下，资源解析先按配置朝向数向下量化，再调用朝向索引函数。 | 资产加载入口提供 `require_hva` 开关，某些入口允许缺少 HVA；其 16 位朝向步进函数采用就近取整。 | 缺 HVA 不等于所有参考项目场景都能显示。以 32 朝向且 `FacingOffset=0` 为前提，相位 1024（半档）在 Atomic 解析路径仍落前一档；比较方向前还须消除两边零方向相差 8 格的约定。这里只是源码级预期，未做截图。见 `crates/engine-client/src/visuals/config/parse/definition.rs`、`crates/engine-client/src/visuals/assets/resolve.rs`、`crates/engine-client/src/visuals/voxel.rs`、`crates/engine-client/src/visuals/voxel/lighting.rs`、`vera-mod-base: src/rules/voxel_asset_catalog.rs`、`vera-mod-base: src/render/vxl_raster.rs`。 |
| 阴影 | `Shadow=yes` 仅支持 SHP；使用配对的后半帧，非零索引变为半透明黑色，当前仅 Ground 层输出。 | 有独立 VXL 阴影几何和单位、升空车辆及飞机阴影路径；SHP 飞行步兵也有独立阴影，具体受对象和状态条件约束。 | 无法假定 Atomic VXL 或空中单位具有同等阴影。见 `crates/engine-client/src/visuals/config/parse/definition.rs`、`crates/engine-client/src/visuals/assets/resolve.rs`、`crates/engine-client/src/window/visuals/shadow.rs`、`vera-mod-base: src/render/vxl_shadow.rs`、`vera-mod-base: src/app/presentation/instances/units.rs`、`vera-mod-base: src/app/presentation/instances/shp.rs`。 |
| 视觉组成与动作 | 独立 `visuals.ini` 配置视觉和通用 `Layer`，支持炮塔朝向、后坐和 Idle / Move / Fire / InfDeath 帧布局。Anytown 显式配置车体、炮塔和炮管。当前渲染协议提供位置与朝向，VXL 栅格接收帧和朝向，未见坡面、俯仰或翻滚输入；这不排除 HVA 自身的动画变换。 | 从对象图像、步兵序列及相关 art 数据接入图像和动作，序列表还映射匍匐、游泳等状态；VXL 有坡面、飞行和火箭姿态及炮管俯仰路径。 | 这是当前源码路径的差异，同一素材不意味着自动得到同样的组合、动作或姿态；需核对输入配置和触发时机。见 `crates/engine-render-proto/src/lib.rs`、`crates/engine-client/src/visuals/config.rs`、`crates/engine-client/src/visuals/voxel.rs`、`crates/engine-client/src/window/visuals/mod.rs`、[历史 Anytown 视觉原稿](https://github.com/YuriPlanet/vera-atomic/blob/6f6d846/crates/engine-client/scenarios/anytown/visuals.ini)、`vera-mod-base: src/rules/object_image.rs`、`vera-mod-base: src/rules/infantry_sequence.rs`、`vera-mod-base: src/app/presentation/instances/shp.rs`、`vera-mod-base: src/render/vxl_raster.rs`。 |
| 建筑与深度 | 使用 `buildngz.sha` 深度；深度蒙版以外采样零偏移，保留自定义图像轮廓。精灵 GPU 管线使用深度纹理和深度测试。 | 建筑 Z-shape 路径将主体裁至深度图范围；参考项目的 GPU 光栅也使用深度缓冲。 | 两边都有深度处理，不能说 Atomic 没有遮挡；超出深度图范围的建筑图像可能呈现不同。见 `crates/engine-client/src/visuals/building_depth.rs`、`crates/engine-client/src/gpu/sprite.rs`、`vera-mod-base: src/render/building_zshape.rs`、`vera-mod-base: src/render/voxel_gpu.rs`。 |
| 透明排序 | 精灵先绘制不透明项，透明项按位置深度排序并只读深度。 | 绘制计划按 Display 顺序和材质的 `RenderZPolicy` 分派，提供不同 Z 策略。 | 透明物体的具体交叠须在实际场景验证。见 `crates/engine-client/src/gpu/sprite.rs`、`vera-mod-base: src/render/tactical_draw_plan.rs`、`vera-mod-base: src/app/presentation/render/draw_plan_lowering.rs`。 |
| 调色与缓存 | 帧缓存键含 House remap；GPU 精灵材质缓存 RGBA 与浮点深度图。对象通常以白色 tint 开始，可选状态染色和短时屏幕光斑。 | VXL 单位图集保存 House 中立的调色索引，GPU 侧查调色板和 House remap；对象绘制可从所在格的光照网格取亮度。 | 阵营数量可能影响缓存复用方式，但内存和耗时需实测。Atomic 的状态染色和光斑不等于场景环境光，光斑也不真实照亮周围对象。见 `crates/engine-client/src/visuals/assets.rs`、`crates/engine-client/src/gpu/sprite.rs`、`crates/engine-client/src/window/visuals/mod.rs`（原 `docs/extended-effects.md` 已并入 [06 · 视觉、音频与 UI](../manual/06-visuals-audio-ui.md)）、`vera-mod-base: src/render/unit_atlas.rs`、`vera-mod-base: src/render/palette_textures.rs`、`vera-mod-base: src/app/presentation/lighting.rs`。 |

Atomic 还有明确的资源预算：单个 VXL 解码最多 64 个 limb、65,536 个体素，光栅单轴最多 512 像素、单次像素工作预算 8,000,000；默认场景帧缓存上限为 8,192 帧和 128 MiB，包含阴影帧。超出相关预算会报错。此处只记录源码约束，未证明实际对局触及上限，也未比较参考项目的对应上限。见 `crates/engine-client/src/visuals/voxel.rs`、`crates/engine-client/src/visuals/assets.rs`、`crates/engine-client/src/visuals/assets/resolve.rs`。

## 已核对与待验收

- **已核对**：上述源码分支、配置结构和部分调用路径；本次没有执行测试或启动窗口，也没有测量性能。源码中存在测试不等于本次测试通过。
- **窗口对照待做**：使用同一组合法素材与配置，固定相机、缩放、House、光照、朝向和帧，先统一方向约定，再对照普通及边界朝向、移动与开火、炮塔后坐、HVA、坡面、SHP 配对阴影、地面 VXL 与飞行阴影；记录场景、版本、截图和差异。
- **遮挡与性能待做**：比较建筑、地形、实体、透明层及拾取的前后关系，特别覆盖深度图越界；分别测冷加载、缓存命中、多阵营及大规模同屏的耗时、内存和 draw call。不得由缓存架构直接推断速度。

## 建议优先级

1. 先用可复现的固定视角场景确认 VXL 轮廓、朝向切换、组件位置和阴影，再决定是否调整纯表现实现。
2. 随后核对 SHP 动画、建筑遮挡、地形倾斜和环境光；新增支持时记录输入条件和可观察验收结果。
3. 最后基于同场景测量缓存、带宽与大规模表现，再选择优化；画面差异与运行成本分别记录。

后续实现应保留 INI 配置、纯表现与仿真边界，并按项目 L3 目标独立实现；参考代码的历史仿真耦合或原版怪癖不自动构成 Atomic 需求。

## 动画读取与渲染补充

本节同样是**静态源码对照**：只检查实现与现有测试源码，本次未运行测试；源码显示的运行路径不等于实际窗口或素材验收。尚未执行两边窗口、逐像素、音画同步或性能测试，也不宣称已覆盖参考项目全部 `artmd` 字段或全部原版素材。Atomic 步兵帧配置可参见已有 [历史 Anytown 视觉原稿](https://github.com/YuriPlanet/vera-atomic/blob/6f6d846/crates/engine-client/scenarios/anytown/visuals.ini) 原稿；本节不新增声称已运行的配置示例。

### 配置与素材读取

Atomic 的视觉配置解析 `[Visual:*]`、`[Layer:*]` 与 `[Sequence:*]`。SHP 可以引用具名 `Sequence`，也可以使用内联帧布局，但两者不能混用；VXL 使用内联 Idle / Move / Fire 布局，不能引用 SHP 的 `Sequence`。加载 VXL/HVA 时校验分节数量、名称顺序、矩阵及所配置帧范围。参考项目保留进程选择的 fixed art 输入，通过 art 数据、步兵序列与效果资产目录读取已接入的类型和 SHP 绑定，包括调度器动画的引用闭包；实际绑定与支持范围仍取决于具体入口和素材。见 `crates/engine-client/src/visuals/config/parse.rs`、`crates/engine-client/src/visuals/config/parse/animation.rs`、`crates/engine-client/src/visuals/config/parse/definition.rs`、`crates/engine-client/src/visuals/assets/load.rs`、`vera-mod-base: src/rules/process_owner.rs`、`vera-mod-base: src/rules/art_data.rs`、`vera-mod-base: src/rules/infantry_sequence.rs`、`vera-mod-base: src/rules/effect_asset_catalog.rs`。

沙盒 F5 会校验启动参数指定的视觉等配置；只修改客户端配置时保留当前帧和录像，候选校验失败保留当前对局。参考项目的规则与 ART 是进程保留的源，其 Mod 文档要求修改后重启。本对照仅指配置重载，不保证替换 MIX 内素材后无需重启。见 [Anytown 历史档案](anytown-skirmish.md)（原 `docs/anytown-skirmish.md` 已迁入 `docs/archive/`）、`crates/engine-client/src/window/reload/mod.rs`、`vera-mod-base: src/app/process_assets.rs`、`vera-mod-base: docs/modding.md`。

### 帧选择与时间

Atomic 的 SHP `FrameLayout::frame` 按 `start + direction * stride + (elapsed / ticks) % frames` 选帧；VXL 的 HVA 帧按 `start + (elapsed / ticks) % frames` 选取，方向单独用于光栅。一般视觉状态优先选择有效开火片段，其次移动，否则 idle；idle 使用场景绝对帧，相同布局的单位或建筑通常同步循环。移动由上一次**可连续观察**的位置和当前位置差推断，不要求观察恰好相邻。死亡提示可使用已保存的最近观察朝向，并按匹配的弹头映射 `InfDeath`；未匹配时回退默认 `InfDeath`。死亡片段最多保留 512 个并在到期后移除。亚帧路径要求相邻观察，并重采样插值朝向后重新选图，不会插入新的源动画帧。见 `crates/engine-client/src/visuals/config.rs`、`crates/engine-client/src/visuals/assets/resolve.rs`、`crates/engine-client/src/window/visuals/animation.rs`、`crates/engine-client/src/window/visuals/subframe.rs`。

**死亡观察边界（源码推断，未做纯 INI 或窗口复现）**：`sample` 只在车体转向、炮塔层、主视觉或附加层移动片段、默认 `InfDeath` 等追踪条件之一成立时写入观察记录；这里的 `death_duration()` 只检查默认 `InfDeath`，不检查 `DeathWarhead` 映射。因而主 SHP 仅配置弹头死亡映射、没有默认 `InfDeath` 且没有其他追踪条件时，在没有此前保留记录的情况下，即使死亡弹头匹配映射，也无法取得前态：`Remap=House` 会跳过死亡片段；`Remap=None` 则使用朝向 0。创建后首次观察前就死亡的 House 重映射实体同样可能因没有前态而跳过片段。热重载可复制已有观察记录，不能据此断言每种切换时序都无前态。见 `crates/engine-client/src/window/visuals/animation.rs`、`crates/engine-client/src/visuals/config.rs`。

参考项目的步兵序列和独立 AnimType 路径包含不同的播放机制，包括 `Start`、`LoopStart`、`LoopEnd`、`LoopCount`、`Reverse`、`PingPong`、`Next` 和 `RandomRate` 等字段及相应处理；这不表示每种动画类型的所有组合均已实测。其正数 `Rate` 经 `900 / Rate` 转换为逻辑帧间隔，例如 300 得 3 帧；Atomic 的 `Ticks` 直接指定帧间隔。这个数值例子仅对照间隔，不能推导两边完整循环和生命周期一致。见 `vera-mod-base: src/sim/animation.rs`、`vera-mod-base: src/sim/anim_class/ai.rs`、`vera-mod-base: src/rules/art_data.rs`。

### 独立 SHP 动画与建筑

参考项目的独立 SHP 动画对象有爆炸、炮口、建筑槽、烟火等生产者，显示路径读取对象的当前帧，并根据条件处理 `Flat`、`Tiled`、`Shadow`、层级、透明度、调色及附着。Atomic 当前可用实体视觉层和死亡片段播放 SHP，但命中、摧毁等表现提示在现有 `apply_effects` / `effect` 路径中生成 flare、beam、程序粒子、地面残痕、光斑和 VXL 碎片；该路径未见把任意 SHP 动画作为独立 cue 实例的通用入口。这是当前路径的边界，不对未来组合方式下结论。见 `vera-mod-base: src/sim/anim_class.rs`、`vera-mod-base: src/app/presentation/instances/overlays.rs`、`vera-mod-base: src/app/presentation/instances/anim_draw.rs`、`crates/engine-client/src/window/visuals/mod.rs`、`crates/engine-client/src/window/visuals/animation.rs`。

建筑方面，参考项目动画槽会受受损、驻军和供电状态影响。Atomic 当前绘制层的门控主要区分主体前后及蓝图可见性；Anytown 的建筑活动层使用 idle 全局帧循环，不能因此认定已经接通受损或停电切换。见 `vera-mod-base: src/sim/building_art.rs`、`crates/engine-client/src/window/visuals/mod.rs`、[历史 Anytown 视觉原稿](https://github.com/YuriPlanet/vera-atomic/blob/6f6d846/crates/engine-client/scenarios/anytown/visuals.ini)。

两边的 Layer 名称也不能直接等同：Atomic `[Layer:模板:名称]` 是随实体绘制的视觉部件，`Order` 控制它在主图之前或之后；参考项目 AnimType 的 `Layer=` 选择场景层，再进入 Display 顺序。见 `crates/engine-client/src/visuals/config/parse/definition.rs`、`crates/engine-client/src/window/visuals/mod.rs`、`vera-mod-base: src/rules/art_data.rs`、`vera-mod-base: src/render/tactical_draw_plan.rs`。

Atomic 每个模板最多声明 8 个附加 Layer，不含主 Visual，超过上限会产生配置编译错误。这个数量限制不能直接与参考项目的建筑动画槽数量逐一对应。见 `crates/engine-client/src/visuals/config/parse/definition.rs`、`vera-mod-base: src/sim/building_art.rs`。

### VXL/HVA 动画、碎片与音效

Atomic 一般 VXL 视觉依自己的内联布局选择 HVA 帧；参考项目单位绘制的车体和炮塔帧会结合各自计数及模型 HVA 帧数选择。Atomic 碎片是纯表现状态，按抛物线位置、水平旋转和寿命渐隐，最多 256 个，引用的主视觉必须为 VXL 且 `Remap=None`。参考项目的 voxel animation 类型与实例包含 bounce 姿态矩阵、投影阴影及已有事件和类型字段。参考实现的弹性浮点物理及动画附带玩法不作为 Atomic 的移植建议。见 `crates/engine-client/src/visuals/assets/resolve.rs`、`crates/engine-client/src/visuals/config/parse.rs`、`crates/engine-client/src/window/visuals/extended.rs`、`vera-mod-base: src/app/presentation/instances/units.rs`、`vera-mod-base: src/rules/voxel_anim_type.rs`、`vera-mod-base: src/sim/voxel_anim.rs`、`vera-mod-base: src/app/presentation/instances/voxel_anims.rs`。

Atomic 的 `audio.ini` 可按表现 Cue 独立配置音效，当前并非按 AnimType 开始或结束自动绑定；参考项目有 AnimType `StartSound` / `StopSound` 接入。若将来补充音画同步，表现状态应保持不影响 `state_hash`，需要改变玩法的效果仍由仿真原语驱动。见 [06 · 音频与 EVA 调度](../manual/06-visuals-audio-ui.md#2-音频与-eva-调度-audioini--audio)（原 `docs/presentation-audio.md` 已并入 `06` 章）、`vera-mod-base: src/rules/art_data.rs`、`vera-mod-base: src/sim/anim_class/ai.rs`、`vera-mod-base: src/sim/anim_class/lifecycle.rs`。

### 动画待验收优先级

1. 固定素材与配置，验证 SHP 站立、移动、开火、按弹头死亡的选帧和边界；覆盖间隔、朝向、移动停止、死亡并发与到期。记录实际窗口画面和帧号。
2. 验证建筑活动、受损、驻军、断电、恢复及蓝图，比较独立爆炸、炮口和附着动画的可见性、层次与透明交叠；单独记录实际缺口，避免把参考项目状态逻辑直接搬入表现层。
3. 验证 VXL 多帧 HVA、车体和炮塔、倾斜及碎片的生命周期和阴影，再测声音与画面起止是否同步。最后测多对象、多阵营及瞬时效果并发的帧耗时和缓存占用。

## 粒子、爆炸、烟雾与火焰补充

以下为读取本地粒子机制参考资料及两边源码后的静态对照；本次没有运行测试、游戏、画面对照或性能测试。参考项目涉及规则模式、具体配置与调用条件，不能据此宣称所有素材或全部原版机制均已验证。

### 定义和触发

Atomic 当前 `[Visual:*]` 主视觉可配置一组 `Particle.*` 样式与一个 `Particle.Trigger`，包括数量、寿命、速度和颜色；支持的提示名称包括开火、弹体发射或到达、受伤、销毁、生产和放置。配置校验数量为 1–16、寿命为 1–600 逻辑帧、速度为 1–256。命中触发名后还需要可用位置、地图范围及剩余效果预算。开火粒子可从计算出的炮口发出，其他情况从提示位置发出。它们是表现提示的消费结果，不是仿真粒子系统。见 `crates/engine-client/src/visuals/config/effects.rs`、`crates/engine-client/src/visuals/config/parse/definition.rs`、`crates/engine-client/src/visuals/config.rs`、`crates/engine-client/src/window/visuals/mod.rs`。

参考项目分别读取注册的粒子系统类型和粒子类型：系统 `BehavesLike` 选择 Smoke / Gas / Fire / Spark / Railgun 等调度分支，`HoldsWhat` 关联子粒子类型；子粒子也有自己的行为、图像、寿命、动画、透明度等字段，两者行为并非必须相同。系统和粒子可以由战斗、受伤、场景和其他入口创建；具体是否生效还取决于所走规则分支与绑定素材。见 `vera-mod-base: src/rules/native_processing/processed_type.rs`、`vera-mod-base: src/rules/native_processing/pass_families.rs`、`vera-mod-base: src/rules/particle_system_type.rs`、`vera-mod-base: src/rules/particle_type.rs`、`vera-mod-base: src/sim/particles/spawn.rs`、`vera-mod-base: src/rules/effect_asset_catalog.rs`。

### 烟雾和火焰的附着与生命周期

Atomic 的一次提示生成有限数量粒子，按提示帧和序号确定初始方向及速度；每个粒子以固定速度从生成点移动，随寿命渐隐，到期清除。生成后当前路径没有持续跟随实体的粒子发射器。沙盒已有受伤时灰色短促粒子配置，原稿明确注明它不是持续低血量冒烟；不能从这个配置推断受损状态会自动持续冒烟。见 `crates/engine-client/src/window/visuals/effects.rs`、`crates/engine-client/src/window/visuals/mod.rs`、`crates/engine-client/scenarios/yr-sandbox/visuals.ini`。

参考项目的受损 Smoke 路径可保留对象和粒子系统关联，在符合条件时创建；符合恢复路径时停止继续生成，已有粒子退场后系统再释放。普通 Smoke 系统可跟随移动对象及其既有偏移，受管道等状态影响；已生成粒子的移动与系统后续发射分别处理。武器 `UseFireParticles` 的 Fire 路径可把系统关联射手，按发射间隔从炮口朝目标生成粒子；射手不存在、不再存活或释放关联后停止继续发射，已生成粒子仍按各自生命周期处理。具体门控见 `vera-mod-base: src/sim/particles/spawn.rs`、`vera-mod-base: src/sim/particles/system_ai.rs`、`vera-mod-base: src/sim/particles/smoke.rs`、`vera-mod-base: src/sim/particles/fire.rs`、`vera-mod-base: src/sim/combat/world_fire.rs`。

参考项目的建筑受损火焰则是**独立动画**，并非上述 Smoke 粒子系统：最多八个 `AnimClass` 挂载槽，按建筑是否可驻军分别以 `ConditionRed` / `ConditionYellow` 判断，读取 `DamageFireTypes` 与 `DamageFireOffset`，恢复时清理相应槽。具体生成数量还受偏移和素材等条件限制；不能把它等同于 Atomic 的一次性 `DamageApplied` 程序粒子。见 `vera-mod-base: src/sim/anim_class/damage_fire.rs`。

参考项目按系统行为分派更新，子粒子还有独立状态和生命周期；系统停止生成后仍可能等待已有粒子结束。Fire / Gas 的部分路径可对对象造成伤害，并使用粒子类型的伤害与弹头配置。参考项目还存在 Ares 模式的独立 Smoke、Spark、Railgun 路径，不能把它们与普通路径的时序直接视为一致。Atomic 的粒子样式本身不承载这些玩法；需要伤害、状态或持续区域时，应由确定性仿真原语表达，再向表现层发布只读提示，避免把参考项目的专属仿真逻辑直接搬入渲染器。见 `vera-mod-base: src/sim/particles/mod.rs`、`vera-mod-base: src/sim/particles/system_ai.rs`、`vera-mod-base: src/sim/particles/fire.rs`、`vera-mod-base: src/sim/particles/gas.rs`、`vera-mod-base: src/sim/particles/ares_system.rs`。

### 绘制、爆炸和资源预算

Atomic 的程序粒子在投影后绘制为带深度的彩色小菱形；命中与摧毁等默认短效使用 flare，开火可使用 beam 或 flare。可配置残痕按地图格绘制并渐隐，同格新残痕会替换旧记录。粒子、flare、beam、光斑与 VXL 碎片共享最多 2,048 个活动效果的预算，残痕另有 512 格上限；预算耗尽会丢弃部分表现。代码路径不等于已确认实际场景会触限。见 `crates/engine-client/src/window/visuals/mod.rs`、`crates/engine-client/src/window/visuals/effects.rs`。

参考项目的普通 Smoke / Gas / Fire 粒子走 SHP 精灵帧、调色板和透明度相关绘制路径，Spark / Railgun 有彩色点绘制路径；具体显示还受细节等级、状态与素材绑定等条件影响。爆炸方面，参考项目有弹头 `AnimList` 选择和对象销毁 `Explosion` 动画生产路径；建筑销毁路径可按占地格生成多枚爆炸动画，随后由独立动画绘制链处理。Atomic 现有默认爆炸视觉是短暂程序 flare，另可配置粒子、光斑、残痕与碎片，不能简单视作同一套爆炸动画。见 `vera-mod-base: src/app/presentation/instances/particles.rs`、`vera-mod-base: src/sim/combat/detonation_anim.rs`、`vera-mod-base: src/sim/combat/destruction_effects.rs`、`vera-mod-base: src/sim/anim_class.rs`、`vera-mod-base: src/app/presentation/instances/anim_draw.rs`、`crates/engine-client/src/window/visuals/mod.rs`。

**flare 叠加（源码推断，未实测）**：一次致命弹道命中若客户端同时收到 `ProjectileArrived`、`DamageApplied`、`EntityDestroyed` 且各自位置有效，每个提示可分别生成大小和寿命不同的内置 flare，画面可能叠加。伤害路径在生命值下降时记录 `DamageApplied`，致死时还可能产生 `EntityDestroyed`；弹体路径另有 `ProjectileArrived`。可见性、提示容量、弹道和目标状态等都会影响实际交付，因此不能认定每次命中必然发生。见 `crates/engine-sim/src/combat/damage.rs`、`crates/engine-sim/src/world/presentation.rs`、`crates/engine-sim/src/combat/projectile/step.rs`、`crates/engine-client/src/window/visuals/mod.rs`。

### 待验收

1. 固定同一武器和视角，分别观察炮口、命中、弹体到达及销毁，记录粒子位置、颜色、数量、寿命、爆炸动画和遮挡；区分直接源码判断与素材和窗口实测。
2. 对持续受损、移动、修复及射手销毁场景，检查烟雾与火流的生成停止、跟随与已发射粒子的剩余生命周期；分别记录纯表现与仿真效果。
3. 比较不同细节等级、透明排序、多种材质和大量并发下的视觉结果，再测缓存与帧耗时；当前没有依据推断任何一方的速度或画面一致性。

## 补充：方向、建筑与素材边界

本节是当前代码路径的静态分析，没有进行纯 INI 回归、窗口或画面对照。

### SHP 步兵方向与帧组

对照同一素材和同一地图坐标系，Atomic 的八方向 SHP 帧组随量化方向递增；参考项目步兵使用另一张方向表，组序相反且零点不同。例如稳定朝向分别为地图 `+X`、`+X+Y`，Atomic 配置八方向且 `FacingOffset=0` 时选组 0、1；参考项目步兵对应选组 5、4。两边的朝向数值约定不同，上述是先按实际地图方向对齐后的源码推导。单纯调整 `FacingOffset` 只能改变相位，不能把整个递增顺序反向；边界方向和实际画面仍待验证。见 `crates/engine-sim/src/motion/movement/motion.rs`、`crates/engine-client/src/session/snapshot.rs`、`crates/engine-client/src/visuals/config.rs`、`vera-mod-base: src/sim/animation.rs`、`vera-mod-base: src/util/direction.rs`、`vera-mod-base: src/app/presentation/instances/shp.rs`。

参考项目序列中 `Walk=8,6,6` 的第三项表示方向组步长，允许表达步长小于帧数的重叠组；Atomic 的多方向 SHP 布局校验要求 `Stride >= Frames`。这是当前编译输入的差异，并非所有序列都会遇到。连续开火时，如果新的 `WeaponFired` cue 在已有开火片段结束前到达且通过捕获条件，Atomic 对同一实体写入新起始帧，可能使视觉 Fire 片段从头开始；这是条件推断，未实测其手感。见 `vera-mod-base: src/rules/animation_sequence.rs`、`vera-mod-base: src/rules/infantry_sequence.rs`、`crates/engine-client/src/visuals/config/parse/animation.rs`、`crates/engine-client/src/window/visuals/animation.rs`。

### 建筑动作和生产提示

参考项目的建筑主体有建造和售卖帧选择路径，并根据受损、驻军和供电等条件管理动画槽；替换槽动画时会复制旧动画的当前帧，新对象的计时器和循环等状态则由自身构造。Atomic 当前蓝图可见性与实体视觉层并不等同于这套建造、售卖和状态切换。见 `vera-mod-base: src/sim/building_art.rs`、`vera-mod-base: src/sim/building_art_power.rs`、`crates/engine-client/src/window/visuals/mod.rs`。

参考项目 `IsAnimDelayedFire` 的相关建筑路径在开火前切换至 `SpecialAnim`，并通过另一个倒计时安排开火；Atomic 当前视觉 Fire 片段由已发生的 `WeaponFired` 提示确定起点。两者的状态和触发点不同，具体动画完成与开火时序须分别验收。见 `vera-mod-base: src/sim/world/techno_ai/building_missions.rs`、`vera-mod-base: src/sim/building_art.rs`、`crates/engine-client/src/window/visuals/animation.rs`。

Atomic 的 `UnitProduced` 提示带产物模板和产物位置；当前粒子、残痕等触发匹配按该模板查视觉配置，取该位置为效果点。工厂模板与产物模板不同时，仅在工厂视觉上配置的 `UnitProduced` 样式不会因此命中；这不是对所有生产动画机制的判断。见 `crates/engine-sim/src/abilities/production/birth.rs`、`crates/engine-client/src/session/cues.rs`、`crates/engine-client/src/visuals/config/effects.rs`、`crates/engine-client/src/window/visuals/mod.rs`。

### 素材加载和战区文件名

Atomic 的 VXL/HVA 加载要求 limb 与 section 名称按顺序匹配，不只是名称集合相同；参考普通 VXL 光栅路径按 limb 索引取得 HVA 矩阵，不仅因名称不一致就拒绝，仍不能因此保证姿态正确。Atomic `Shadow=yes` 的 SHP 帧数必须为非零偶数，主图帧布局不得进入后半阴影区；参考部分普通动画阴影使用原始帧数整数除以二作为偏移，奇数也如此处理，这不代表所有阴影路径相同。见 `crates/engine-client/src/visuals/assets/load.rs`、`vera-mod-base: src/render/vxl_native.rs`、`vera-mod-base: src/app/presentation/instances/anim_draw.rs`。

正式 `SceneVisuals::load` 路径中，主 SHP 的 `Optional=yes` 先检查图像和调色板，缺失则跳过；当前配置编译器只接受主 SHP 使用该字段，`OptionalVisual:` 名称本身表示模板缺失时跳过，不能自动让素材可选。普通 VXL 主图和调色板存在但必需 HVA 或已配置 VPL 缺失时仍会报错。`load_allow_missing` 网格模式会预查图像、调色板及适用的 HVA、VPL、建筑深度等依赖；主视觉不完整时回退标记，缺失图层跳过。损坏数据不等于缺失，定义也可存在而材质未加载。见 `crates/engine-client/src/visuals/assets/load.rs`、`crates/engine-client/src/visuals/config/connectivity.rs`、`crates/engine-client/src/visuals/config/parse.rs`、`crates/engine-client/src/window/visuals/mod.rs`。

Atomic 当前视觉定义直接指定素材文件名；参考项目某些 SHP 加载路径会按 `Theater` 选扩展名、按 `NewTheater` 替换文件名字符，并在允许的路径尝试通用 `G` 名称，另有不重试的直接读取路径。不能把该候选顺序推广到所有素材。见 `crates/engine-client/src/visuals/config/parse/definition.rs`、`vera-mod-base: src/rules/object_image.rs`、`vera-mod-base: src/rules/art_data.rs`。

### 粒子配置与绘制时钟

Atomic 的 `Particle.*` 只在主 `Visual` 定义中解析，`VisualConfig::particles` 按提示模板查该定义；`VisualEffects:*` 分支只解析 Tint、Light 和 Debris。这对只想给没有主体图像的弹体配置命中特效有影响：需要可解析的主视觉定义，但定义存在并不证明素材实际加载成功，前述可选素材和网格模式可保留定义而不加载材质。见 `crates/engine-client/src/visuals/config/parse.rs`、`crates/engine-client/src/visuals/config/parse/definition.rs`、`crates/engine-client/src/visuals/config.rs`。

`DamageApplied` 在目标生命实际下降时记录，因此吸收后生命不变或治疗本身不能通过该提示触发受击粒子；当前弹体路径只有 `launcher.is_some()` 且启用表现记录时才记录 `ProjectileArrived`。两者交付到窗口还受观察和容量等条件影响。见 `crates/engine-sim/src/combat/damage.rs`、`crates/engine-sim/src/combat/projectile/step.rs`、`crates/engine-client/src/session/snapshot.rs`。

当前窗口给粒子绘制传入的是整数逻辑帧 `self.frame.frame`，粒子位置以帧差计算；该调用链未见对粒子位置做亚帧采样，预计位置按逻辑帧步进，而非对所有场景或其他表现作一般化结论。此为源码推断，未做高刷窗口对照。见 `crates/engine-client/src/window/loop_events.rs`、`crates/engine-client/src/window/visuals/effects.rs`。

参考项目普通粒子绘制路径在低帧率准入失败时跳过 `damage==0` 的粒子；`detail_level==0` 另行隐藏 Smoke / Spark，不能当作所有粒子共用同一门槛。该条件是源码分支，未做性能实测。见 `vera-mod-base: src/app/presentation/instances/particles.rs`。

参考普通 Smoke 还根据风向、`WindEffect` 和速度衰减更新漂移，并可在退场时按配置生成 `NextParticle`；普通 Fire 粒子部分伤害时机受 `MaxDC` 和 `FinalDamageState` 控制。Atomic 当前程序粒子按初始速度直线移动并渐隐；这些参考路径依赖具体配置，不建议照搬其历史特例。见 `vera-mod-base: src/sim/particles/smoke.rs`、`vera-mod-base: src/sim/particles/fire.rs`、`crates/engine-client/src/window/visuals/effects.rs`。

Atomic 当前 `Effect::particle` 的水平发散角由提示帧、序号和粒子索引生成，水平速度使用该角度、竖直速度向上，不读取武器朝向或目标；炮口计算只决定出生点。参考 Fire 系统则从系统位置朝目标生成粒子。源码据此表明 Atomic 这一路径不能直接形成持续指向目标的火流，实际效果仍待窗口验证。见 `crates/engine-client/src/window/visuals/effects.rs`、`crates/engine-client/src/window/visuals/mod.rs`、`vera-mod-base: src/sim/particles/fire.rs`。

参考普通 Smoke 更新忽略 `Spawns` 和 `ParticleCap`，Spark 则用 `ParticleCap` 计算单次爆发数量；后者也不是统一的同时存活数量上限。参考普通 Railgun 路径沿射线布置螺旋粒子，`ParticlesPerCoord`、`SpiralDeltaPerCoord`、`SpiralRadius` 影响分布，并可选 `Laser`；Atomic 当前 `FireBeam` 是固定颜色、持续 3 帧的直线程序图形，二者并不等价。以上均限定对应代码路径，不建议复制历史特例。见 `vera-mod-base: src/sim/particles/smoke.rs`、`vera-mod-base: src/sim/particles/spark_spawn.rs`、`vera-mod-base: src/sim/particles/railgun.rs`、`vera-mod-base: src/rules/particle_system_type.rs`、`crates/engine-client/src/window/visuals/mod.rs`。

## 光照、阴影、透明度与遮挡补充

本次补充对照 Atomic HEAD `d2a0364` 的工作树，其中 `crates/engine-client/src/visuals/config.rs` 显示有未提交修改；参考项目 HEAD `2b49b6823`，其 `.gitignore` 显示有修改。文首 `6f6d846` 是先前对照的历史基线。

下述是静态源码及调用路径对照；本次未运行游戏、测试或性能基准，没有截图或逐像素比较。实际表现受素材、规则、对象类别和可见性条件影响。

### 光照

Atomic 的 VXL 可选 VPL，根据法线和 32 个平面朝向选择光照页；没有 VPL 时直接使用体素调色索引。地形 GPU 路径采样色纹理，未见场景逐格光照输入；普通对象的精灵 tint 默认白色，另有可配置的状态染色。短时 `Light` 是渐淡的透明屏幕光斑，不计算周围对象的真实照明。见 `crates/engine-client/src/visuals/voxel.rs`、`crates/engine-client/src/visuals/voxel/lighting.rs`、`crates/engine-client/src/gpu/terrain.rs`、`crates/engine-client/src/gpu/sprite.rs`、`crates/engine-client/src/window/visuals/mod.rs`（原 `docs/extended-effects.md` 已并入 [06 · 视觉、音频与 UI](../manual/06-visuals-audio-ui.md)）。

参考项目读取地图 `[Lighting]` 的 Ambient、RGB、Ground、Level，以及建筑的 `LightVisibility`、`LightIntensity` 和 RGB Tint 等字段；仿真发布建筑光源变化，表现层更新受影响格。普通对象绘制可采样所在格光照强度及额外亮度，建筑和动画有各自取光分支，动画的 `UseNormalLight` 分支使用固定基准亮度；细节等级低于 2 时建筑点光源不进入该格更新的光源集合。这是格网与调色板光照路径，不应概括为实时三维阴影，也不表示每类对象、配置均已窗口验证。见 `vera-mod-base: src/map/lighting.rs`、`vera-mod-base: src/rules/building_light.rs`、`vera-mod-base: src/sim/light_sources.rs`、`vera-mod-base: src/app/presentation/lighting.rs`。

### 阴影

Atomic 的 `Shadow=yes` 仅适用于配对 SHP，非零阴影索引转为黑色、alpha 128 的遮罩；当前只给 Ground 层附加，阴影本身不参与拾取。参考项目除了部分 SHP 后半帧阴影，还有由 VXL 指定 section 生成的投影；升空车辆和飞机有各自的位置、地面高度与桥面处理，并受 `NoShadow`、状态及对象类别等条件限制。不能把这些路径理解为所有对象或所有姿态均完整支持；例如参考代码注明被搭载货物的阴影仍有未覆盖情况。见 `crates/engine-client/src/visuals/assets/resolve.rs`、`crates/engine-client/src/window/visuals/shadow.rs`、`vera-mod-base: src/render/vxl_shadow.rs`、`vera-mod-base: src/render/unit_shadow.rs`、`vera-mod-base: src/render/aircraft_shadow.rs`、`vera-mod-base: src/app/presentation/instances/units.rs`、`vera-mod-base: src/app/presentation/instances/anim_draw.rs`。

两边的暗化材料也不可直接等同：Atomic 遮罩使用精灵管线的 alpha 混合；参考项目部分 packed 合成路径对目标的编码像素执行半值暗化，可按顺序累计阴影，另有 VXL shader 使用约 0.782 的黑色 alpha 近似编码空间减半。不同管线的颜色空间、绘制顺序和遮挡均需实测，不能仅凭这些常量断言画面相同。见 `crates/engine-client/src/gpu/sprite.rs`、`vera-mod-base: src/render/terrain_packed.wgsl`、`vera-mod-base: src/render/terrain_depth_resolve.wgsl`、`vera-mod-base: src/render/sprite_voxel_shader.wgsl`。

### 透明度与调色

Atomic 将已解码的精灵帧缓存为 RGBA 与逐像素深度；House 色表参与帧缓存键。GPU 将颜色乘 tint、alpha 乘对象不透明度，alpha 为零的像素丢弃，再使用 alpha 混合。不透明精灵写入深度，透明精灵只读深度、按锚点深度和提交次序排序；半透明像素也属于可见贡献。`CloakFade` 可在表现侧调整不透明度，其可见性仍取决于上游观察结果。见 `crates/engine-client/src/visuals/assets.rs`、`crates/engine-client/src/sprite.rs`、`crates/engine-client/src/gpu/sprite.rs`、`crates/engine-client/src/window/visuals/cloak.rs`。

配置迁移时数值方向不同：Atomic 主视觉 `Alpha` 接受 0–1 小数或百分号形式，表示**不透明度**；参考项目动画 art 的 `Translucency=25/50/75` 是透明档位，对应源颜色权重约为 0.75 / 0.5 / 0.25。参考路径还会根据 `Translucent=yes`、细节等级和运行时状态选择分支，部分普通动画使用编码颜色混合，因此不能无条件逐值替换，也不能据此认定颜色混合完全一致。见 `crates/engine-client/src/visuals/config/parse/definition.rs`、`crates/engine-client/src/visuals/config.rs`、`vera-mod-base: src/rules/art_data.rs`、`vera-mod-base: src/sim/anim_class.rs`、`vera-mod-base: src/app/presentation/instances/overlays.rs`。

**整帧透明分类（源码推断，未做交叠画面验证）**：只要帧内有一个 alpha 为 1–254 的像素，该帧的整个实例就进入透明批次；即使其中另有 alpha 255 的像素，这些像素也走只读深度管线，可能影响与其他对象交叠时的结果。见 `crates/engine-client/src/sprite.rs`、`crates/engine-client/src/gpu/sprite.rs`。

参考 VXL 单位图集保存经 VPL 后、House 重映射前的调色索引，绘制时对索引 16–31 查阵营色，其余查调色板；参考项目的部分 SHP / 地形合成使用按材质和绘制策略选择的编码颜色混合及深度规则。不要将 VXL 这一缓存路径概括成参考项目全部素材的唯一管线，也不能从静态代码推导性能优势。见 `vera-mod-base: src/render/unit_atlas.rs`、`vera-mod-base: src/render/palette_textures.rs`、`vera-mod-base: src/render/terrain_packed.wgsl`、`vera-mod-base: src/render/tactical_draw_plan.rs`。

### 遮挡与拾取

Atomic 地形及不透明精灵都有硬件深度测试；精灵使用逐像素局部深度，建筑深度图越界时保留图像轮廓。点选路径检查非零像素 alpha、精灵深度和可见地形深度，透明项按其绘制次序处理；`PickThrough` 直接排除候选，不可选的装饰像素仍可遮住其他实体，但允许拾取其自身同一实体的可选主体。阴影显式 `pick_through`。见 `crates/engine-client/src/gpu/terrain.rs`、`crates/engine-client/src/gpu/sprite.rs`、`crates/engine-client/src/visuals/building_depth.rs`、`crates/engine-client/src/sprite.rs`、`crates/engine-client/src/window/visuals/shadow.rs`。

深度文件缺失与图内越界是不同情况：配置 Building 深度的主视觉在 Atomic 严格素材加载中，`BUILDNGZ.SHA` 缺失或解码失败会报错；允许缺失的网格入口遇到文件缺失会跳过不完整材质，并非给该建筑降级到平面深度。参考项目在深度文件缺失、不能解析或尺寸超过设备纹理限制时，初始化路径降级为平面建筑深度。见 `crates/engine-client/src/visuals/assets/load.rs`、[历史窗口启动代码](https://github.com/YuriPlanet/vera-atomic/blob/d2a0364/crates/engine-client/src/bin/support/window_launch.rs)、`vera-mod-base: src/render/building_zshape.rs`、`vera-mod-base: src/app/loading/init_helpers.rs`。

拖框与点选也不同：Atomic 拖框先裁到战术视口，以实体投影锚点和可选精灵集合筛选，不逐像素判断遮挡；普通选择提交时还只保留本方实体。这不排除参考项目存在类似的拖框路径。见 `crates/engine-client/src/window/controls/selection.rs`、`crates/engine-client/src/window/controls/mod.rs`。

**渲染与拾取分歧（源码推断，未实测）**：若设备缓冲区实例上限、纹理尺寸或材质准备失败使 GPU 跳过某个世界精灵，CPU 点选仍遍历原始精灵场景，未同步这些 GPU 跳过结果。该项满足其他候选条件时，可能出现看不见的实体仍能被点中，或其像素挡住其他候选；不意味着 20,000 实体场景必然触发。见 `crates/engine-client/src/gpu/sprite.rs`、`crates/engine-client/src/sprite.rs`、`crates/engine-client/src/window/loop_events.rs`、`crates/engine-client/src/window/controls/mod.rs`。

参考项目的普通点选按已准入对象的屏幕锚点距离选最近者，无匹配时回退点击格的地面对象，并检查迷雾、隐形等条件；这与 Atomic 的逐像素 alpha / 深度候选规则不同。参考实现对 `IsVeinhole` 地形对象的锚点选择注明 residual，不能据此宣称全部原版点选行为已实现。参考建筑 Z-shape 和 Display 绘制顺序又与拾取规则各自独立，不能从一个推断另一个。见 `vera-mod-base: src/app/input/entity_pick.rs`、`vera-mod-base: src/render/building_zshape.rs`、`vera-mod-base: src/render/tactical_draw_plan.rs`。

建议后续在相同素材、相机和地点下，逐项验证地面与空中阴影、高低地和桥面、相互重叠的透明精灵、建筑遮挡及点击结果；同时记录亮度来源、阵营色和规则模式。画面结果与硬件耗时须分别实测。

## M5-3B 迷雾、黑幕与雷达的实施前核对

只读核对参考源码提交 `2b49b6823`。Atomic 保持已有观察方权限，使用原生配置独立实现以下可观察行为。

| 行为 | vera-mod-base 相对源码及调用路径 | Atomic 验收 |
| --- | --- | --- |
| 黑幕、迷雾和边缘 | `src/sim/vision/cell_reveal.rs` 维护历史探索、实时视野和邻格边缘索引。`src/app/loading/transitions.rs` 安装 `src/render/shroud_buffer.rs` 的边缘帧。`src/app/presentation/render/terrain_picture.rs` 和 `src/app/presentation/render/draw_passes.rs` 调用合成路径，采样见 `src/render/shroud_compose.wgsl`。 | 固定镜头像素检查黑幕内部、雾内压暗、二者边缘和单位透明度；原生配置可指定 SHP 边缘素材。 |
| 建筑残影 | `src/sim/world/fog_objects.rs` 和 `src/sim/vision/fog_objects.rs` 保存已观测样貌，`src/app/presentation/instances/fogged.rs` 生成静态实例，`src/app/presentation/render/draw_passes.rs` 合成。 | 从观察方实时快照记录最后可见的建筑样貌，雾内绘制冻结残影，复见即替换或清除。测试观察方隔离、重载清理、输入拾取和血条。 |
| 雷达权限 | `src/sim/power_system.rs` 评估当前 House 的雷达，`src/app/presentation/render/minimap_transaction.rs` 把权限交给 `src/render/radar/minimap.rs` 与 `src/render/radar/visibility.rs`；交互入口为 `src/app/input/radar.rs`。 | 同一场景比较离线遮罩、在线三态和事件点；验证离线不绘制实时内容，雾内只绘制许可的历史建筑点。 |

## M5-3B 离屏像素与规模验收

- 合成离屏用例在固定视角核对地形黑幕及压暗、高地坐标、可配黑幕色、两种 SHP 边缘输入、缺帧回退和探索侧渐变。未知地形的跨格贴图、暗化阴影和地表污渍受黑幕覆盖。小地图用例核对黑、暗、亮三个格态、后置遮罩省略时的底图及雷达离线颜色。
- `yr-sandbox` 的原生演示使用正版素材目录中的二进制 SHP。固定镜头回归覆盖敌方车辆退出视野后消失、敌方建筑保留残影、重见时恢复实时主体，以及建筑在雾下被摧毁后复见时清除残影。无头回归走真实侦察移动和局内按钮，验证限时揭幕到期、重盖、低电和独立雷达权限。 [演示步骤](../manual/06-visuals-audio-ui.md#战争迷雾建筑残影与雷达)
- 规模场景由真实启雾仿真生成观察方快照，含 128×128 地形和 20,000 个完全入镜的实例。视口内有 994 个未探索格、365 个雾格及 945 个可见格。实例分布在 860 个地格锚点，允许同格重叠。GPU 接纳 18,000 个不透明和 2,000 个半透明实例，无遗漏，地形、不透明和半透明各一次 draw call。

本机 Windows，RTX 5060 / Vulkan，Release，1920×1080，1× 缩放。两组各采 60 帧，统计 CPU 发起到 GPU 完成提交的墙钟时间，排除场景构造和回读。

| 雾图 | P50 (ms) | P95 (ms) | 最大 (ms) |
| --- | ---: | ---: | ---: |
| 状态稳定 | 6.440 | 7.676 | 9.520 |
| 每帧更改一格并重传纹理 | 5.852 | 7.391 | 8.240 |

更新组的 CPU 纹理入队耗时 P50/P95 为 0.028/0.042 ms。20,000 实例的边缘透明度计算另测得 CPU P50/P95 0.161/0.257 ms。两组使用独立样本，提交耗时包含整个绘制路径。本实测覆盖固定离屏密集场景。

## M5-4B 实施前核对

Atomic 基线为 `008b65e`，参考项目为 `2b49b6823`。以下为实施前的只读源码核对与验收范围。Atomic 沿用现有局内客户端、观察方快照和原生配置，按 C12 在自身 GPU 管线中实现。

| 环节 | `vera-mod-base` 调用路径 | 可观测规格与验收范围 |
| --- | --- | --- |
| 精灵实例 | `src/render/batch.rs` 使用实例步进布局，按材质范围绘制六个顶点。`src/render/zsprite_shader.wgsl` 从顶点序号和实例数据生成矩形。 | 验证矩形、UV 和起止位置一致，记录每实例上传字节、实际准入数和各批次 draw call。 |
| 深度、透明与黑幕 | `src/app/presentation/render/draw_passes.rs` 分派地形、物件与覆盖层，`src/render/tactical_draw_plan.rs` 编排深度读写，`src/render/zsprite_shader.wgsl` 输出逐像素深度。`src/render/shroud_buffer.rs` 提供黑幕采样。 | 对比固定机位像素，覆盖地形遮挡、建筑深度图、目标压暗、半透明与同深度顺序、覆盖层、三态迷雾及其边缘。 |
| 观察方与视觉准备 | `src/app/presentation/render/build_instances.rs` 构造可见绘制项，`src/app/presentation/instances/fogged.rs` 按观察方选择残影，`src/app/input/entity_pick.rs` 从场景数据解析拾取。 | 比较有序的实体、计量条和提示，覆盖物件失去视野、重见、残影和拾取。用分段计时分别记录 Atomic 的快照打包、客户端准备与 GPU 完成耗时。 |

优化前分段在本机 Windows、Intel Arc 140T / Vulkan、Release、1920×1080 下实测。沿用 M5-3B 的 20,000 个完全入镜 SHP、18,000 不透明和 2,000 半透明、128×128 地形与观察方迷雾。三组各采 60 次，实际准入 20,000，遗漏 0，地形和两组精灵各一次绘制。客户端重复读取静态连续两帧，快照和场景准备分别计时。GPU 两组分别使用稳定雾图和交替单格的全量纹理上传。场景构造和回读在 GPU 计时之外。

| 优化前阶段 | P50 (ms) | P95 (ms) | 最大 (ms) |
| --- | ---: | ---: | ---: |
| `SessionHost::snapshot_for` | 1.683 | 3.134 | 3.803 |
| `SceneVisuals::update_with_terrain` | 2.372 | 4.367 | 4.901 |
| 雾边缘透明度 | 0.168 | 0.372 | 0.688 |
| 绘制几何准备 | 0.733 | 1.712 | 2.275 |
| 精灵缓冲准备与上传，雾图稳定 | 4.471 | 6.571 | 7.913 |
| GPU 提交后等待，雾图稳定 | 1.849 | 1.934 | 2.035 |
| 离屏绘制到 GPU 完成，雾图稳定 | 6.503 | 8.615 | 10.084 |
| 精灵缓冲准备与上传，雾图逐帧变化 | 4.463 | 7.063 | 8.963 |
| GPU 提交后等待，雾图逐帧变化 | 1.844 | 1.940 | 2.024 |
| 离屏绘制到 GPU 完成，雾图逐帧变化 | 6.569 | 9.127 | 11.064 |

## M5-4B 同机离屏对照

在同一 Intel Arc 140T / Vulkan、1920×1080、1× 缩放环境，先跑优化前版本，再跑实例化版本，最后复跑优化前版本。每版的稳定雾图和逐帧变动雾图各取 60 次样本。规模用例借助真实 `SessionHost` 和原生 INI 生成观察方快照，使用两种合成 SHP 材质与可共享格位的己方对象，其中有 860 个不同格位锚点。固定机位的真实零售素材、阴影和残影另有沙盒用例。

| 阶段 | 优化前 P50 / P95 / 最大 (ms) | 优化后 P50 / P95 / 最大 (ms) | 优化前复跑 P50 / P95 / 最大 (ms) |
| --- | ---: | ---: | ---: |
| 观察方快照 | 1.704 / 2.918 / 3.457 | 0.405 / 0.771 / 1.118 | 1.765 / 2.222 / 2.940 |
| 场景视觉准备 | 2.423 / 3.840 / 4.582 | 2.236 / 3.827 / 4.574 | 2.484 / 3.277 / 4.371 |
| 精灵缓冲准备与上传，雾图稳定 | 4.511 / 5.744 / 6.062 | 1.879 / 3.589 / 3.791 | 4.468 / 6.197 / 6.822 |
| GPU 提交后等待，雾图稳定 | 1.804 / 2.339 / 3.976 | 1.454 / 1.707 / 1.982 | 1.830 / 2.000 / 2.479 |
| 离屏绘制到 GPU 完成，雾图稳定 | 6.572 / 8.017 / 8.949 | 3.483 / 5.167 / 5.659 | 6.511 / 8.165 / 8.917 |
| 精灵缓冲准备与上传，雾图逐帧变化 | 4.782 / 5.403 / 5.958 | 1.728 / 3.281 / 3.676 | 4.756 / 6.936 / 7.454 |
| GPU 提交后等待，雾图逐帧变化 | 1.887 / 2.160 / 2.326 | 1.609 / 1.959 / 2.676 | 1.835 / 2.396 / 3.119 |
| 离屏绘制到 GPU 完成，雾图逐帧变化 | 7.003 / 7.672 / 8.513 | 3.447 / 5.040 / 5.389 | 6.766 / 8.866 / 10.761 |

窗口交替复用快照里的实体与仪表向量，省去空瞄准列表和空瞬态提示的成员查找表。两条客户端准备路径采用串行复用与条件门控，观察方授权、预算与输出维持既有顺序。视觉准备 P50 降低，P95 落在两次基线观测之间。

每个世界精灵从六条 64 字节顶点改为一条 72 字节实例，固定矩形在顶点着色器生成。每帧世界精灵缓冲从 7,680,000 字节降至实测写入的 1,440,000 字节，缩小约 5.33 倍。全部 20,000 个精灵准入，地形、不透明精灵和半透明精灵各一次 draw call。两组全帧 RGBA 与两次基线逐字节一致。P50 两档均低于 4 ms，P95 为 5.167 和 5.040 ms。表中提交耗时以 CPU 墙钟统计到 GPU 完成，固定离屏负载用于比较渲染路径。

## 沙盒 AMCV 与 HTNK 表现核对

Atomic 基线为 `920d6f6`，参考项目为 `2b49b6823`。下表记录实施前的只读核对。Atomic 配置从原生 `visuals.ini` 和 `audio.ini` 声明，素材由本机提供，表现由已有局内观测驱动。

| 环节 | `vera-mod-base` 调用路径 | 可观测规格与验收范围 |
| --- | --- | --- |
| AMCV 阴影与展开 | `src/app/presentation/instances/units.rs` 选择体素阴影，`src/render/vxl_shadow.rs` 生成投影。`src/sim/mcv_deploy.rs` 提交部署，`src/app/presentation/instances/shp.rs` 在建造期间选择建造动画，`src/render/sprite_atlas.rs` 解析 `Buildup` 素材。 | 验证基地车的投影与拾取、部署后一次性播放建造动画、播完回到建造厂主体。保留现有部署授权。 |
| HTNK 开火与命中 | `src/sim/combat/fire_coord.rs` 使用武器动画配置与炮口坐标，`src/sim/combat/detonation_anim.rs` 按弹头与伤害档选择命中动画。 | 验证原版 `GUNFIRE` 与正在开火的炮口对齐，普通 120mm 炮弹到达后播放对应 AP 命中特效。固定镜头验证素材实际改变像素。 |
| 位移起步音 | `src/sim/world/move_sound.rs` 在移动开始时提交位置音效，持续位移期间维持播放状态。 | 用连续观察帧检查静止到移动、持续移动、停止再起步，以及视野中断和快照切换。Atomic 从可见位置差分产生客户端音效。 |

`yr-sandbox` 从本机零售档案解码 `GACNSTMK` 的 29 个主体帧与配对阴影。展开由连续观察中的同格、同阵营 AMCV 消失及 GACNST 接替触发。建造动画和常态主体共用画面锚点，播完切回常态主体。AMCV 使用向右 3 像素的体素投影偏移。起始朝向的投影被场景遮挡，真实移动命令让车转向后，完整离屏画面中有 58 个像素因车影变暗。犀牛普通炮使用 `GUNFIRE` 和 90 伤害对应的 `S_CLSN22`，配合逐帧阶梯淡出与零售炮声、爆炸声。GPU 回归对照了这些素材实际产生的画面差异。

原生 `MoveStart` 独立于移动命令语音。真实沙盒测试分别观察两台车的位移起步、受阻和停车再起步，零售音频用例解码了声明的起步与战斗音效。 [原生视听配置说明](../manual/06-visuals-audio-ui.md)
