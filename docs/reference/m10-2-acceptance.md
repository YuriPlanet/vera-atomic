# M10-2 · 经济与载员验收

## A1 · 修改前对照

本地 main 的 `d08b7164`，在修改前分别使用 vera-headless 录制并逐帧复验。以下是对照值，后续验证必须独立重录比较。

|场景|帧数|末帧|录像 SHA-256|
|---|---:|---|---|
|yr-sandbox|10|3ce4a0a1315e0a61|371AAE93D53C51CA719962BA1380BC32599B561CCE4A4C42CD79A4DE931F1557|
|movement-lifecycle|500|32265c7d0eba294e|BBE15D6DA3ED30E27C2C00A506631B965D96A9E8AA99C4F7F67A14D9DD871959|
|combat|500|a63fdb791edbee4e|BED117DDB83CE5DCE872EE3129928E78C30053832304583D9D0E8CDA982118AC|

`yr_core_equivalence` 通过 55 项，另有 1 项零售专项默认跳过。三路等价范围以实际独立构造输入并逐帧比较的测试为准。

相同 Debug 构建、RTX 5060、1920×1080。运行 `gpu_twenty_thousand_visible_entities_gpu_profile` 三轮，每轮每种画面 60 样本。P95 为提交到 GPU 完成的墙钟时间，不含构造场景与读回。第一轮与地图普查有重叠的可能，接近 5% 排查线时须隔离负载复核。

|20,000 实体|三次 P95（ms）|中位数（ms）|
|---|---|---:|
|不透明|6.403 / 6.281 / 6.421|6.403|
|九成不透明|15.426 / 14.297 / 13.264|14.297|
|载荷|11.990 / 11.435 / 11.590|11.590|
|满血条|7.113 / 8.315 / 8.125|8.125|

真人复测、远端双平台规模验收另行记录。

## A2 · 官方地图复扫

按本地正版档案重新执行 `vera-yr map --official`。对 270 份报告逐文件比较战区及可驻军建筑的注册名、坐标和归属，和 M9-3 的同名报告差异为零。原版 BuildingTypes 中 164 种可进驻且可开火，151 份报告命中 145 种民房。[按类型和战区汇总](m10-2-garrisons.csv) 中 4,334 条界内记录的原归属为 none，另有 73 条 outside。每种 ART 的 MuzzleFlash 键数均不小于容量。这只证明地图需求与静态声明，未证明素材或实战进驻。

全量命令退出 1。MP32MW、XMP32MW 的 TIBTRE01 在 (124,97)、ARENA33FOREVER 的 TREE03 在 (88,46) 未通过占地验证，RETURNTOFORESTFIRES 出生点不足。四份失败报告仍计入统计。

## B · 仓储与支付

默认包仍按货值直接入账。独立 Storage 通过 `Reserve.Items` 绑定实体存货、单价和源载荷，`Reserve.Stores` 指定仓库标签。容量按总份数计算，空位不足时默认保留余货，`Reserve.Overflow=Discard` 仅丢弃合法交付的超额部分。支出先付现金，库存补差后找零。收起的移动矿场保有库存但不参与支付。出售时优先转存其他仓库。

参考 `src/sim/miner/refinery_dock.rs`、`src/sim/ares_tiberium_storage.rs` 和 `src/sim/building_art_storage.rs`。灯只向所属玩家显示。六战区解码通过，盟军第四组缺零售 SHP，按 `src/rules/effect_asset_catalog.rs` 的素材边界保持第三组，苏军四组，尤里没有声明。自动化验证了混矿、满仓释放泊位与恢复、五人采矿与收放、出售、阈值、三路矿车交货。production 174 项、yr_core_equivalence 59 项通过，后者另有 1 项忽略。尚未真人复测。
