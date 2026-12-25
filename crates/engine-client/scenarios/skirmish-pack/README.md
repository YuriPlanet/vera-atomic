# 遭遇战包维护指南

改对象时先搜注册名。例如，调整无畏舰先找 `[Entity:DRED]`，沿 `Abilities` 找发射技能，再由 `Shot.Round` 找弹体。侧栏以生产技能 `TrainDRED` 为入口。文件夹只用于组织配置，加载顺序以各入口的 `[#include]` 为准。

| 要改什么 | 从哪里开始 | 配置职责 |
| --- | --- | --- |
| 开局与地图 | [skirmish.ini](skirmish.ini) | 国家、初始单位、地图对象映射 |
| 规则 | [rules.ini](rules.ini) → [规则清单](rules/rules.ini) | 公共系统按功能分文件，阵营增量在 `allied/`、`soviet/`、`yuri/`，跨阵营海军在 `naval/` |
| 公共预设 | [规则库](yr-core/library.ini) · [视觉库](yr-core/visuals.ini) | 放可复用的默认值和映射。具体对象只填差异 |
| 外观与反馈 | [visuals.ini](visuals.ini) | `structures/` 建筑、`units/` 单位、`effects/` 特效、`hud/` 战术标识、`world/` 地图、`naval/` 船厂与舰船 |
| 声音 | [audio.ini](audio.ini) | 按用途与阵营维护音效、语音和事件路由 |
| 可点什么 | [sidebar.ini](sidebar.ini) | 生产卡按阵营和海军归档，操作在 `commands.ini` |
| 界面位置 | [ui-layout.ini](ui-layout.ini) · [hotkeys.ini](hotkeys.ini) | 布局、主题、控件、热键 |

## 用无畏舰追一条生产链

1. 在 [海军名录](rules/naval/roster.ini) 里检查生产者 `NAYARD` 已挂载 `TrainDRED`，该技能指向 `DRED`，前置与队列由规则负责。新增一个按钮不会自动让工厂获得生产能力。
2. 在 [导弹](rules/naval/missiles.ini) 调整发射、弹道与命中，在 [舰船外观](visuals/naval/fleet.ini)、[船厂动画](visuals/naval/shipyards.ini)、[海军声音](audio/naval.ini) 和 [生产卡](sidebar/naval.ini) 维护对应表现。跨到表现层的规则符号需公开绑定。
3. 未开放对象使用带原因的只读预览，不挂生产技能。同步[注册表](../../../../docs/reference/m8-roster.csv)、[开放矩阵](../../../../docs/reference/m8-access.csv) 和[名录](../../../../docs/reference/skirmish-pack-roster.md)。
4. 新文件用相对路径在所属清单登记一次。独立挂载预设包时只编译 `rules/rules.ini`，不要再次引入明文规则库。分发时保留入口和子目录。

在仓库根目录运行 `cargo test --locked -p engine-client --test yr_core_equivalence` 检查目录、生产挂载和三路等价。零售图像与声音另走 [retail 门禁](../../../../docs/reference/cncnet-and-testing.md#test-flow)。

**设施授权和支援任务**　实验室的固定与加权配置见[预设用例](../../../../docs/manual/07-presets-cookbook.md#lab-grant)。候选、效果和设施授权在 `rules/support.ini`，抽选绑定在 `yr-core/support.ini`。空袭派遣、子机建链和补充判定在 `rules/soviet/weapons.ini`。替换时保持所属关系按派遣来源隔离。
