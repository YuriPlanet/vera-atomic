# 遭遇战包维护指南

[项目主页](../../../../README.md) · [Mod 手册](../../../../docs/manual/README.md) · [生产名录](../../../../docs/reference/skirmish-roster.md) · [同步与选包](../../../../docs/reference/testing-and-replays.md#pack-options) · [验证规则包](../../../../docs/reference/testing-and-replays.md#rule-pack-tests)

[自动电脑席位和本地观战](../../../../docs/milestones/m11-ai.md#如何运行)共用 [ai/roster.ini](ai/roster.ini)。离线转换参数在 [ai/import.ini](ai/import.ini)，观战界面在 [watch-layout.ini](watch-layout.ini)。默认游玩无需指定 AI 文件。

这里是实战包的明文源。先确定要改的是一个对象，还是一组对象共用的默认行为。前者从对象的注册名和实际挂载技能查起，后者沿 `@Preset` 或裸键映射回到 `yr-core/`。每个入口的 `[#include]` 决定加载顺序。

后续默认包以[标准化 YR 主表与正式扩展](../../../../docs/milestones/m10-skirmish-acceptance.md#sources)为核对依据。保留 `HIND` 等已确认的 Atomic 选择。`TestDeliverSpecial` 等测试内容不得进入默认技能授权。外部表仅供离线核对，不覆盖本包原稿。先查[六个优先场景](../../../../docs/milestones/m10-skirmish-acceptance.md#first-six)再调整回归预期。

## 先选入口

| 目标 | 入口与职责 |
| --- | --- |
| 调整国家、初始队伍、房间参数与地图对象 | [skirmish.ini](skirmish.ini) 绑定开局与零售对象。[tiles.ini](tiles.ini) 注册地块。混排、地形与通行样图见 [examples/](examples/)。 |
| 调整生产、经济、战斗、单位属性 | [rules.ini](rules.ini) 先引入[预设库](yr-core/rules.ini)，再引入[宿主规则](rules/rules.ini)。从 [units](rules/units/) 查部队，从 [weapons](rules/weapons/) 查武器。按注册名或中文名搜索分号注释。 |
| 复用能力 | [YR-Core 规则库](yr-core/rules.ini) 管默认值、参数和受检简写。[视觉库](yr-core/visuals.ini) 管可复用表现。具体对象只覆盖差异。 |
| 调整外观与反馈 | [visuals.ini](visuals.ini) 组织 `structures/` 建筑、`units/` 单位、`effects/` 特效、`hud/` 战术标识、`world/` 地图和 `weapons/` 武器。海军外观分在[舰船](visuals/units/fleet.ini)与[船厂](visuals/structures/shipyards.ini)。 |
| 绑定声音 | [audio.ini](audio.ini) 按用途装配。分开维护[参数](audio/settings.ini)、[播放列表](audio/playlist.ini)、[通用语音](audio/voices.ini)与[阵营语音](audio/units.ini)。 |
| 改按钮、布局与按键 | [sidebar.ini](sidebar.ini) 绑定面板和生产卡，[ui-layout.ini](ui-layout.ini) 布局与主题，[hotkeys.ini](hotkeys.ini) 包内默认键。能否下单由规则判定。 |
| 挂载只读素材 | [assets.ini](assets.ini) 控制附加 MIX 及优先级。只对客户端表现生效，详见[挂载规则](../../../../docs/manual/06-battlefield-visuals.md#mix)。 |
| 自动化与本地练习 | [scene.ini](scene.ini) 与 [scenario.map](scenario.map) 配成三方场景。`--scenario skirmish-pack` 从这里启动，复用实战规则与表现。[专题配置](testing/)由各自的[测试入口](../../src/app/skirmish/pack/)显式追加。 |
| 切换测试范围 | [全科技映射](testing/all-tech.ini) 与[可选玩法](rules/profiles/)由同步脚本加入部署副本。普通实战包、测试方和可选包分开验收。 |

## 命名与查找

- 沿用原版注册名。美国大兵查 `E1`，灰熊坦克查 `MTNK`。模型、图像、调色盘和语音仍按实际资产名读取，文件名可以与注册名不同。
- 对象独有的操作和派生物以对象名开头，如 `DRED_Train`、`DredLauncher_Projectile`。多个对象共用的规则以功能开头，如 `Economy_Credits`、`Rank_Experience`。地图对象和测试用例分别按实际用途分组。
- 规则预设以 `YR` 开头并写明用途。以 `YRTrainUnit` 为例，同一宿主可以选择显式预设或 `TrainUnit.*` 裸键中的一种写法。修改参数时对照该预设的 `PresetCompat` 映射。
- 生产卡、规则按钮和下单技能共用对应的操作名。分隔注释标明对象或预设，便于从注册名查到其他功能文件中的同一对象。

<a id="dreadnought"></a>

## 用无畏舰追一条生产链

图中实线表示宿主规则的引用，虚线表示预设展开或表现绑定。普通与精英使用独立弹体，图中展开普通分支。

```mermaid
flowchart LR
    Yard["NAYARD · 船厂"] -->|Abilities| Train["DRED_Train"]
    Train -->|TrainUnit.Product| Hull["DRED · 舰体"]
    Hull -->|Abilities| Gun["DredLauncher"]
    Hull -->|Abilities| Elite["DRED_PrimaryElite"]
    Gun -->|FireProjectile.Round| Round["DredLauncher_Projectile"]
    Round --> Motion["DredLauncher_Flight"]
    Round --> Impact["Blast_1p5Ground · Value_DreadImpact · DMISLWH"]
    TrainPreset["YRTrainUnit"] -.-> Train
    LaunchPreset["YRFireProjectile"] -.-> Gun
    RoundPreset["YRProjectileImpact"] -.-> Round
    Button["生产卡与 UiButton"] -.-> Train
    Art["舰体图层与发射点"] -.-> Hull
    Cue["发射动画与声音"] -.-> Round
```

1. **找生产者**。在[海军名录](rules/units/fleet.ini)找 `[Entity:NAYARD]` 的 `Abilities`，再找 `[Ability:DRED_Train]`。`TrainUnit.Queue`、`TrainUnit.Cost`、`TrainUnit.Frames` 来自[生产预设](yr-core/rules/production.ini)。核对实际厂、科技条件、队列和费用，再核对[生产卡](sidebar/production.ini)的 `RuleButton` 与 `Ability`。
2. **找武器**。从 `[Entity:DRED]` 的 `Abilities` 转到[舰载导弹](rules/weapons/missiles.ini)。`FireProjectile.Round` 由[战斗预设](yr-core/rules/combat.ini)映射到发射操作，`YRProjectileImpact` 组合运动、影响范围、伤害表达式与弹头。改精英武器时一并检查 `CooldownKey`。
3. **找画面与声音**。[舰船外观](visuals/units/fleet.ini)绑定舰体、发射点、空载层与两种导弹。[船厂动画](visuals/structures/shipyards.ini)响应生产交付。[海军声音](audio/fleet.ini)分别按单位和发射弹体匹配。外部配置按名访问的规则符号要有公开绑定。

## 其他跨文件关系

| 从哪里查 | 再跟到哪里 |
| --- | --- |
| [秘密科技实验室](rules/support.ini)的候选、授权与奖励技能 | [YR-Core 抽选绑定](yr-core/rules/support.ini)及[授权撤销用例](../../../../docs/manual/09-presets-and-examples.md#lab-grant)。多来源时检查失去最后一个来源。 |
| [鲍里斯空袭](rules/weapons/soviet.ini)的派遣和补机 | 沿出生事件的 `Source` 查数据链。普通与精英按各自来源恢复，不能混用机群。见[订单与来源关联](../../../../docs/manual/05-abilities-production-and-economy.md#order-revoke)。 |
| [战略设施](rules/superweapons.ini)的技能与时序 | 分别核对[设施画面](visuals/structures/superweapons.ini)、[指令音效](audio/orders.ini)和[公开播报](audio/alerts.ini)。自身就绪、设施落位和技能首次生效各自独立。原始输入与时序证据见[战略验收](../../../../docs/milestones/m10-ability-acceptance.md#nuke-timing)。 |

## 修改后怎么验证

- 新文件以相对路径在所属清单登记一次。挂载 `PresetPack` 时只编译 `rules/rules.ini` 宿主，避免再次引入明文预设库。同步部署时保留入口和子目录。
- 生产状态改变时同步[开放矩阵](../../../../docs/reference/production-access.csv)和[名录](../../../../docs/reference/skirmish-roster.md)。[原始登记](../../../../docs/reference/unit-registry.csv)与[附属关系](../../../../docs/reference/unit-forms.csv)按参考数据维护。未开放条目不能有可扣款的生产入口。
- 从仓库根运行 `cargo test --locked -p engine-client --test yr_core_equivalence`，核对目录、生产挂载、按钮和三路逐帧等价。零售画面、声音与真人操作分别走[对应门禁](../../../../docs/reference/testing-and-replays.md#test-flow)。
