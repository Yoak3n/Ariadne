# 架构决策记录（ADR）

这里放**已经生效、但光读代码推不出来**的决策：为什么这么切、当时排除了什么。

与其它文档的分工：

- [`AGENTS.md`](../../AGENTS.md)：**当前约定**（改代码前必须遵守的规则）。
- [`docs/framework.md`](../framework.md)：**现在长什么样**（数据与领域框架）。
- [`docs/development.md`](../development.md)：**怎么跑**（目录、命令、日常入口）。
- 本目录：**为什么是这样**（决策当时的取舍，不随代码更新）。

规则：

- 一篇 ADR 只记一个决策，写完**不再改**；要改就新写一篇并在旧文顶部标 `已被 ADR-XXXX 取代`。
- 必须写清「当时排除了什么」，否则下一个人会把已否掉的方案重新提一遍。
- 编号连续，文件名 `NNNN-短标题.md`。

| 编号 | 决策 |
|------|------|
| [0001](0001-three-layer-split.md) | 三层分工：cos / ariadne-agent / ariadne-pipeline，装配只有一个入口 |
| [0002](0002-bin-name-collision.md) | ~~`src-tauri` 包名必须是 `ariadne-desktop`（二进制重名）~~ 已失效：Tauri 桌面端已删除，现为 `ariadne-gpui` |
| [0003](0003-prompts-as-data.md) | 提示词是数据，且角色段按线分离 |
| [0004](0004-validator-layering.md) | 校验器只拒「写了但写错」，不拒「没写」 |
| [0005](0005-retire-not-delete.md) | 删除一律是 retire，没有硬删除 |
| [0006](0006-store-dag-render-tree.md) | 底层存 DAG，呈现成树；呈现顺序 = 手排优先，否则生成顺序 |
| [0007](0007-frontend-four-layers.md) | ~~前端四层纵切 + 零依赖分层检查~~ 已失效：Vue 前端已删除；「规则用脚本强制」由 `check-rust-layers.mjs` 延续 |
| [0008](0008-session-tree-branch-and-turn.md) | 会话树 = 分支 + 轮两种节点（投影 / IPC / 前端两种卡片均已落地；沉统计与 schema 相关的待定项见文末） |
| [0009](0009-fanout-and-scope-parent.md) | fan-out 子 agent：每子一独立 root，scope 父子链绑在子侧（介入面 = ParentScope，drop 即卸载） |
| [0010](0010-in-flight-tool-interruption.md) | 在途工具打断：协作取消信号（RunSignal）+ 宽限后硬弃；子 agent 用 AbortCause::Parent 收尾 |
| [0011](0011-card-active-uniqueness.md) | 落卡库级兜底：同域同概念的**活跃**卡只允许一张（部分唯一索引 + 老库自动去重迁移 + flush 幂等） |
| [0012](0012-headless-rendering.md) | 无头浏览器渲染：`[browser]` 配置门控 + chromiumoxide（CDP）+ 滚动收敛触发懒加载 + 渲染失败显式回退 |
| [0013](0013-term-ask-and-answer-reuse.md) | 术语追问：「问过没有」以活跃卡为准，回答凭 `card.creator_branch` 从会话调出（不回到支线命名） |
| [0014](0014-streaming-activity-in-waiting.md) | 生成中过程上屏：等待期显示思考与工具往返（挂 cos 公开事件，不改驱动器；轮末由投影接手） |
| [0015](0015-textbook-mode.md) | 教材模式：主教材定骨架与 locator，资料当教材不只当证据；课程目录内放 `.ariadne/` |
| [0016](0016-shell-approval.md) | 课程目录内的命令：Allow / Confirm / Deny 三档 + 桌面弹窗审批；围栏不是沙箱 |
| [0017](0017-course-purge.md) | 课程级删除是唯一的硬删除：库行 + 应用私有文件；节点 / 卡片仍 retire |
| [0018](0018-course-revision.md) | 课程修订：按用户要求改「节点 + 规格」，干跑 + 预览 + 备份后应用；重开课程只归档会话、清学习状态 |
| [0019](0019-lesson-granularity.md) | 教学粒度按节：章只分组、课表树前序；位置面包屑 + 会话树章分隔线 |
| [0020](0020-no-node-count-cap.md) | 取消图谱节点数 20–40 硬限：规模按内容定；提示词/任务消息同步删预算；分支 5–8 等结构约束保留 |
| [0021](0021-interactive-generation-workspace.md) | 生成线交互工作台：用户框架可手搭/导入，六阶段仍是内核；澄清与阶段提问统一 `ask_user`；用户框架不套 5–8；补齐复用课程修订 |
| [0022](0022-depth-cap-five.md) | 图谱深度上限从 4 放宽到 5：运行期可把一级节点嵌到二级节点下；默认 3 层与角色口径不变 |
