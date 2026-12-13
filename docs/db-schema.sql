-- Ariadne SQLite schema · 0.1.0 草案（2026-09-30）
--
-- 分层纪律（与 cos-rs 会话存储同构）：
--   事实源 = SessionEvent JSONL（append-only，含 branch/parent 指针）
--   本库   = 可查询元数据 + 投影（四张表 + 卡片表）
--   规则：历史追加不做元数据推断；元数据由事件流之上推导后写回本库。
--
-- 约定：
--   * id：ULID 文本；时间戳：ISO-8601 UTC 文本
--   * 每张业务表带 domain_id（一份库可放多个领域；设计上"每个领域一份"是使用单位，不是存储单位）
--   * 删除 = retire（retired_at/retire_reason），硬删除留给用户；所有表同理
--   * 事件流引用用 event_seq（JSONL 行号/事件 id），不设外键

PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;

-- ───────────────────────── 领域 ─────────────────────────

CREATE TABLE domain (
  id         TEXT PRIMARY KEY,
  name       TEXT NOT NULL,                        -- 用户学习需求（稳定键：续跑 / 前端定位）
  title      TEXT,                                 -- 课程名（agent 从需求 + 资料推断；空 = 回落 name）
  course_dir TEXT,                                 -- 课程目录（源码/实验用；空 = 没有课程目录）
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

-- ───────────────────────── ① 全景图 ─────────────────────────
-- 节点 + 依赖边 + 来源指纹。存储按 DAG，呈现按树（parent_id 是树形投影的挂载位置）。

CREATE TABLE node (
  id             TEXT PRIMARY KEY,
  domain_id      TEXT NOT NULL REFERENCES domain(id),
  label          TEXT NOT NULL,                    -- 节点名
  summary        TEXT,                             -- 一句话概述
  parent_id      TEXT REFERENCES node(id),         -- 呈现树挂载点（可调整=用户轻编辑之一）
  depth          INTEGER NOT NULL CHECK (depth >= 1), -- 计数域由 scope 决定：子图自下钻根重计
  sort_index     INTEGER,                          -- 手排顺序（全树阅读序的全局序号，0 起）
                                                   --   NULL = 还没手排过，按生成顺序（created_at, id）
                                                   --   同级先后由它决定：第一次手排时整棵树实体化 0..n-1，再交换相邻两个
  scope          TEXT NOT NULL DEFAULT '全景'        -- 深度计数域（全景图冻结 ≠ 子图不长）
                 CHECK (scope IN ('全景','子图')),
  lifecycle      TEXT NOT NULL DEFAULT '待补'      -- 节点生命周期
                 CHECK (lifecycle IN ('待补','学习中','已检查','已巩固')),
  evidence_grade TEXT NOT NULL                     -- 依据等级标签（幻觉可见原则）
                 CHECK (evidence_grade IN ('锚定依据','仅联网源','属推断待验')),
  created_by     TEXT NOT NULL,                    -- 角色+turn（系统写入：gen/trunk/branch/user）
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL,
  retired_at     TEXT,
  retire_reason  TEXT
);

CREATE TABLE edge (
  id          TEXT PRIMARY KEY,
  domain_id   TEXT NOT NULL REFERENCES domain(id),
  pre_id      TEXT NOT NULL REFERENCES node(id),   -- 前置（先学 pre）
  suc_id      TEXT NOT NULL REFERENCES node(id),   -- 后继（后学 suc）
  kind        TEXT NOT NULL DEFAULT 'prereq' CHECK (kind IN ('prereq','related')),
  note        TEXT,                                -- 一句为什么：前置理由 / 相关在哪（可空）
  created_by  TEXT NOT NULL,
  created_at  TEXT NOT NULL,
  retired_at  TEXT,
  retire_reason TEXT,
  UNIQUE (domain_id, pre_id, suc_id, kind)
);

-- 来源指纹（回溯用）：锚定 > 目录级 > 参考
CREATE TABLE source (
  id          TEXT PRIMARY KEY,
  domain_id   TEXT NOT NULL REFERENCES domain(id),
  grade       TEXT NOT NULL CHECK (grade IN ('锚定','目录级','参考')),
  title       TEXT NOT NULL,
  url         TEXT,                                -- 联网源才有
  path        TEXT,                                -- 用户资料的正文路径（相对 research 工作区；网页来源为空）
  fingerprint TEXT NOT NULL,                       -- 内容指纹（hash / 引用定位）
  imported_by TEXT NOT NULL CHECK (imported_by IN ('user','web')), -- user = 用户主动提供的资料（含建课时选的文件 / 网址）
  created_at  TEXT NOT NULL,
  -- 下面三列只从**抓取台账**来（`fetch_source` 真抓过的页才有）；模型凭记忆写的 URL 为空。
  -- 空不是拒收条件（校验器分层：只拒「写了但写错」），但事后一眼分得清「真抓过」与「凭记忆写的」。
  fetched_at   TEXT,                               -- 抓取 / 用户资料摄取的时间（落库时盖章）
  content_hash TEXT,                               -- 抓取正文的短指纹（复核用）
  snippet      TEXT                                -- 正文开头片段（人工眼验用）
);

-- 节点 ↔ 来源（一个节点可多源；冲突显式共存，不静默选边）
CREATE TABLE node_source (
  node_id   TEXT NOT NULL REFERENCES node(id),
  source_id TEXT NOT NULL REFERENCES source(id),
  locator   TEXT,                                  -- 源内定位（章节/页码/段落）
  PRIMARY KEY (node_id, source_id, locator)
);

-- ───────────────────────── ② 术语表 ─────────────────────────
-- term → {一句话解释, 认识等级, 前置依赖, 出处}

CREATE TABLE term (
  id        TEXT PRIMARY KEY,
  domain_id TEXT NOT NULL REFERENCES domain(id),
  term      TEXT NOT NULL,
  definition TEXT,                                 -- ≤15 字的一句话解释（chip hover 用；未登记=NULL）
  familiarity TEXT NOT NULL DEFAULT '没见过'       -- 认识等级（决定解释深度与比喻复用）
              CHECK (familiarity IN ('没见过','见过','查过','已掌握')),
  node_id   TEXT REFERENCES node(id),              -- 挂图位置（没挂上的术语=NULL，防递归展开）
  source_id TEXT REFERENCES source(id),            -- 出处
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  retired_at TEXT,
  retire_reason TEXT,
  UNIQUE (domain_id, term)
);

-- 术语前置依赖（未接触前置 → 标"待补"，不递归展开——术语爆炸治理）
CREATE TABLE term_prereq (
  term_id       TEXT NOT NULL REFERENCES term(id),
  prereq_term_id TEXT NOT NULL REFERENCES term(id),
  PRIMARY KEY (term_id, prereq_term_id)
);

-- 术语别名（常见叫法：英文名 / 缩写 / 译名；只做提及匹配，不参与 term 唯一键）
CREATE TABLE term_alias (
  domain_id  TEXT NOT NULL REFERENCES domain(id),
  term_id    TEXT NOT NULL REFERENCES term(id),
  alias      TEXT NOT NULL,
  created_at TEXT NOT NULL,
  PRIMARY KEY (term_id, alias)
);

-- ───────────────────────── ③ 路径 ─────────────────────────
-- 过程状态（丢不起）：当前位置、岔路记录、待补节点

CREATE TABLE path_state (
  domain_id      TEXT PRIMARY KEY REFERENCES domain(id),
  current_node_id TEXT REFERENCES node(id),        -- 当前位置
  updated_at     TEXT NOT NULL
);

CREATE TABLE path_entry (
  id         TEXT PRIMARY KEY,
  domain_id  TEXT NOT NULL REFERENCES domain(id),
  kind       TEXT NOT NULL CHECK (kind IN ('digression','pending')),
                                                     -- 岔路记录 / 待补节点
  node_id    TEXT REFERENCES node(id),
  branch_ref TEXT,                                   -- 树状会话支线引用（branch id）
  note       TEXT,
  resolved_at TEXT,
  created_at TEXT NOT NULL
);

-- ───────────────────────── ④ 行为信号 ─────────────────────────
-- 问过什么、检查时错在哪类（调提示词与检查策略的依据）

CREATE TABLE behavior_signal (
  id        TEXT PRIMARY KEY,
  domain_id TEXT NOT NULL REFERENCES domain(id),
  kind      TEXT NOT NULL CHECK (kind IN ('question_asked','check_error','digression','user_mark')),
  category  TEXT,                                    -- 错在哪类（事实/前置/表述…）
  detail    TEXT,
  event_seq TEXT,                                    -- 指回事件流（JSONL seq），用于回溯
  created_at TEXT NOT NULL
);

-- ───────────────────────── ⑤ 研究计划（计划即状态） ─────────────────────────
-- 线① 的执行状态：计划 = 覆盖型子问题列表，每步四态（pending/running/completed/blocked）。
-- 恢复语义：中断后重跑「取第一个未完成 step」续跑——已完成步不重做（幂等路由）。
-- 同一领域可以有多份计划（重新规划不覆盖历史）；执行取最新一份。

CREATE TABLE research_plan (
  id         TEXT PRIMARY KEY,
  domain_id  TEXT NOT NULL REFERENCES domain(id),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE research_step (
  id            TEXT PRIMARY KEY,
  plan_id       TEXT NOT NULL REFERENCES research_plan(id),
  domain_id     TEXT NOT NULL REFERENCES domain(id),
  seq           INTEGER NOT NULL,                    -- 计划内顺序（1 起）
  question      TEXT NOT NULL,                       -- 子问题
  search_hint   TEXT,                                -- 检索式 / 目标来源等级（模型给的提示）
  status        TEXT NOT NULL DEFAULT 'pending'
                CHECK (status IN ('pending','running','completed','blocked')),
  execution_res TEXT,                                -- close_step 落下的执行结果摘要
  created_at    TEXT NOT NULL,
  updated_at    TEXT NOT NULL,
  UNIQUE (plan_id, seq)
);

-- ───────────────────────── 知识卡片 ─────────────────────────
-- 三条线的共同货币。concept + 一句用户自己的话 + 挂载位置 +（可选）疑问标记

CREATE TABLE card (
  id            TEXT PRIMARY KEY,
  domain_id     TEXT NOT NULL REFERENCES domain(id),
  concept       TEXT NOT NULL,                       -- 概念名
  one_line      TEXT NOT NULL,                       -- 一句话表述（费曼检查的判定对象）
  anchor_node_id TEXT REFERENCES node(id),           -- 挂到图上哪个节点
  source_grade  TEXT NOT NULL                        -- 依据等级
                CHECK (source_grade IN ('锚定','目录级','参考','推断')),
  reason        TEXT NOT NULL                        -- 三类才落卡的审计痕迹
                CHECK (reason IN ('新概念','用户标记','可复用结论')),
  origin        TEXT NOT NULL                        -- 来源字段：谁的产物
                CHECK (origin IN ('初始生成','提问沉淀','用户编写')),
  doubt_flag    INTEGER NOT NULL DEFAULT 0,          -- 疑问标记
  creator_role  TEXT NOT NULL,                       -- 系统写入，模型自称不算
  creator_turn  TEXT,                                -- 落卡发生在哪个 turn（可指回 event_seq）
  creator_branch TEXT,                               -- 落卡所在的支线（主干与生成线为 NULL）
                                                     --   术语追问凭它回会话取完整回答
  created_at    TEXT NOT NULL,
  updated_at    TEXT NOT NULL,
  retired_at    TEXT,                                -- delete = retire，回收站可恢复
  retire_reason TEXT
);

-- ───────────────────────── 用户笔记 ─────────────────────────
-- 选段笔记：quote = 选中的原文（用来在正文里重新定位），body = 用户写的理解。
-- turn / branch 指向会话轮；turn 为空 = 以后可能出现的课程级笔记。

CREATE TABLE note (
  id         TEXT PRIMARY KEY,
  domain_id  TEXT NOT NULL REFERENCES domain(id),
  turn       INTEGER,
  branch     TEXT,
  quote      TEXT NOT NULL,
  body       TEXT NOT NULL DEFAULT '',
  line_start INTEGER,
  line_end   INTEGER,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  retired_at TEXT,
  retire_reason TEXT
);

-- ───────────────────────── 选择题作答历史 ─────────────────────────
-- 每次「显示答案」记一条；question_hash 防止正文改动后把旧答案套到新题上。

CREATE TABLE quiz_attempt (
  id            TEXT PRIMARY KEY,
  domain_id     TEXT NOT NULL REFERENCES domain(id),
  turn          INTEGER NOT NULL,
  block_index   INTEGER NOT NULL,
  question_hash TEXT NOT NULL,
  selected_json TEXT NOT NULL,                       -- 1 起的选项序号数组
  correct       INTEGER NOT NULL,                    -- 0 / 1
  created_at    TEXT NOT NULL
);

-- ───────────────────────── 索引 ─────────────────────────

CREATE INDEX idx_node_domain_parent ON node (domain_id, parent_id);
CREATE INDEX idx_node_domain_lifecycle ON node (domain_id, lifecycle);
CREATE INDEX idx_edge_domain ON edge (domain_id);
CREATE INDEX idx_term_domain_familiarity ON term (domain_id, familiarity);
CREATE INDEX idx_term_alias_domain ON term_alias (domain_id);
CREATE INDEX idx_card_domain_anchor ON card (domain_id, anchor_node_id);
CREATE INDEX idx_card_domain_reason ON card (domain_id, reason);
-- 活跃卡片同域同概念唯一：工具层查重只管本轮内存，跨轮重复落卡由这条兜底。
-- 是**部分**唯一索引：delete = retire，撤下后同名概念可以再落一张。
CREATE UNIQUE INDEX idx_card_domain_concept_active ON card (domain_id, concept)
  WHERE retired_at IS NULL;
CREATE INDEX idx_signal_domain_kind ON behavior_signal (domain_id, kind);
CREATE INDEX idx_note_domain_turn ON note (domain_id, turn);
CREATE INDEX idx_quiz_attempt_turn ON quiz_attempt (domain_id, turn, block_index, question_hash, created_at);
-- ───────────────────────── ⑥ 分章规格（P3） ─────────────────────────
-- 与图谱**同形、有序、层级分明**：一个 spec 对应一个节点（1:1），父子关系不重复存
-- （层级由 node.parent_id 决定）；order_index 与图谱阅读序同源；role 由深度推出
-- （1=章 / 2=节 / 3 及更深=条目，校验时重算）。写入顺序即字段顺序。
-- 不覆盖历史：同一 (domain_id, node_id) 重交即更新（幂等，续跑安全）。

CREATE TABLE chapter_spec (
  id              TEXT PRIMARY KEY,
  domain_id       TEXT NOT NULL REFERENCES domain(id),
  node_id         TEXT NOT NULL REFERENCES node(id),
  role            TEXT NOT NULL CHECK (role IN ('章','节','条目')),
  order_index     INTEGER NOT NULL,                  -- 与图谱阅读序同源（0 起）
  objectives_json TEXT NOT NULL DEFAULT '[]',        -- 可验证的学习目标
  scope_in_json   TEXT NOT NULL DEFAULT '[]',        -- 讲什么
  scope_out_json  TEXT NOT NULL DEFAULT '[]',        -- 不讲什么
  prereqs_json    TEXT NOT NULL DEFAULT '[]',        -- 前置节点行 id（来自依赖边，不新编）
  terms_json      TEXT NOT NULL DEFAULT '[]',        -- 术语名（须能在 term 表解析）
  evidence_json   TEXT NOT NULL DEFAULT '[]',        -- 来源行 id（必须是已抓取过的 source）
  length_budget   TEXT,                              -- 篇幅预算（自由文本，可省）
  acceptance_json TEXT NOT NULL DEFAULT '[]',        -- 验收点（写作阶段的检查项）
  status          TEXT NOT NULL DEFAULT 'ready'
                  CHECK (status IN ('draft','ready')),
  created_at      TEXT NOT NULL,
  updated_at      TEXT NOT NULL,
  UNIQUE (domain_id, node_id)
);

CREATE INDEX idx_research_step_plan_status ON research_step (plan_id, status);
