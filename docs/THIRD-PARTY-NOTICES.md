# THIRD-PARTY NOTICES

本仓库包含或运行期使用以下第三方作品。各作品的版权归原作者/权利人所有，本仓库仅按各自许可条款使用。

## Mana 图标字体（`mana-font`）

- 包名/版本：`mana-font` 1.18.0（MIT 包许可）
- 字体：Mana font，作者 Andrew Gioia（<andrew@gioia.email>，https://mana.andrewgioia.com）
- 字体许可：SIL Open Font License 1.1（全文见 [`licenses/SIL-OFL-1.1.txt`](licenses/SIL-OFL-1.1.txt)）
- 说明：mana/tap/卡牌类别符号图像版权归 Wizards of the Coast；本项目不主张这些符号的所有权
- 打包策略：构建时仅保留 `Mana` 字体（`woff2` + `woff`），并**移除**同包内未使用的 WotC 卡面字体 `MPlantin`（见 `config/vite.config.ts` 与 `tools/check_dist_assets.py`）

## 卡牌中文名 / 系列名数据（seed）

- 来源：大学院废墟 mtgch.com / `magic-cards-zhs`（社区翻译）
- 许可：CC BY-SA 4.0（https://creativecommons.org/licenses/by-sa/4.0/）
- 打包范围：`src-tauri/resources/seed/` 仅包含**有限的中英卡牌名与系列名映射**（约 78KB），**不包含卡图、官方规则文本或完整卡库**；规则文本由本地 `.mtga`（Layer 1）/ mtgch（Layer 2）/ Scryfall（Layer 3）在运行时补全
- 义务：再分发本仓库该数据子集时需保留本署名与 CC BY-SA 4.0 许可说明

## 17Lands 公开评分数据（运行期 + 测试）

- 来源：17Lands（https://www.17lands.com），评分接口 `/card_ratings/data` 与公开数据集（https://www.17lands.com/public_datasets）
- 许可：公开数据集 CC BY 4.0（https://creativecommons.org/licenses/by/4.0/）；站点评分数据按 [Usage Guidelines](https://www.17lands.com/usage_guidelines) 使用
- 使用方式：Phase 4A 起仅在用户显式触发时按需拉取评分并缓存至本地 SQLite（不随安装包分发原始数据集、不下载卡图）；新系列发布后前 12 天不展示（embargo）
- 署名：应用内（Dashboard 页脚/限制赛相关面板）与本文档保留「数据来自 17Lands」的可见署名与链接；本项目与 17Lands 无关联，署名不代表 17Lands 背书
- 测试样本：`src-tauri/tests/fixtures/seventeen_lands_*.json` 为最小响应子集/结构示例（见该目录 README），仅用于离线测试

## MTGTop8 赛事结果聚合统计（Phase 4B 起）

- 来源：MTGTop8（https://www.mtgtop8.com），公开赛事/牌表页面；robots.txt 允许抓取（仅 `/compare` 禁止），管线遵守 `Crawl-delay: 5`，不抓取 magic.gg / melee.gg。
- 使用方式：离线 GitHub Actions 仅在每周生成**聚合统计**（原型占比、卡名纳入率、样本量），不包含原始牌表、牌手名、卡图或规则文本；客户端只拉取静态聚合 JSON 并缓存，不直连源站。
- 署名：快照 JSON 内保留 `source`/`license`/`attribution` 字段；应用内 Meta 相关 UI（Phase 4B-3）展示「数据来自 MTGTop8」与链接；本项目与 MTGTop8 无关联，署名不代表其背书。
- 合规边界：若未来上线第三方数据源，须先按 ADR-004 流程核查 robots/ToS 并由用户确认。

## Rust / npm 依赖

- Rust crate 与 npm 包各自遵循其仓库/包内声明的开源许可（MIT / Apache-2.0 / BSD / ISC 等）；随安装包分发时以各依赖自身许可为准。
- 本文件不改变上述依赖的许可条款。

## 商标声明

Magic: The Gathering Arena 与万智牌相关名称、符号、卡牌文本版权归 Wizards of the Coast LLC 所有。本项目与 Wizards of the Coast LLC 无关联，不包含官方卡图、版权字体或完整官方卡库。
