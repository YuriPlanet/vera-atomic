# Anytown 双阵营遭遇战（历史档案）

> **历史归档**：本场景已由 `yr-sandbox`（[yrsandbox.map](../../crates/engine-client/scenarios/yr-sandbox/yrsandbox.map)）取代；本文保留已退役 `anytown` / `classic-ai` 场景的历史配置参考与实测证据，不再作为当前手动或 CI 测试入口。当前手测入口见 [01 · 上手与沙盒](../manual/01-quickstart.md)。

这一局从基地车和矿车开局，对方拥有已部署建造场、步兵与坦克，部署、解锁、排队、采矿入账、交战和胜负均由纯 INI 组合。两个阵营共用单位规则，以颜色区分。[场景设置](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/anytown/scene.ini) · [玩法规则](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/anytown/rules.ini) · [侧栏](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/anytown/sidebar.ini) · [视觉](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/anytown/visuals.ini)

## 历史对局与映射特性摘要

1. 建筑使用原版 `Foundation` 占地（建造场 4×4、电厂 2×2、矿场 4×3、兵营 3×2、重工 5×3），结合 `DepthMode=Building` 与 `BUILDNGZ.SHA` 深度图及 `ZShapePointMove` 微调对齐；矿场与重工地基采用 `DepthMode=Ground`。
2. 灰熊坦克通过主视觉 + `Layer` 车体/炮塔/炮管按深度合成并接入 `VPL=voxels.vpl` 与后坐提示；步兵配置 `Sequence` 与 `DeathWarhead.*` 按致死弹头区分死亡动画。
3. 资源格每逻辑帧读取只读库存、容量与高度，历史原型曾以 12 档点阵绘制；后在 M4b/M4c 与 `yr-sandbox` 中统一为完整表现与结构化零售资源映射。
4. 双 AI 无头历史基线（V32）：Classic 48×28 场景在 1,194 输入帧内结算（House 0 胜，末帧 `39881746d324762c`）；零售 Anytown 856 输入帧由 House 0 获胜（末帧 `32c59dca9525abf6`），第 241 帧同机位 GPU 离屏读回确认 470/470 矿格与矿场/兵营/重工像素绘制、拾取对齐。

![合成素材上的蓝图确认效果图](../media/m4a-anytown.png)
