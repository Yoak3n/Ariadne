//! 节点轻编辑（总体设计 5.3 的四类 + 撤下/恢复）。
//!
//! 这些是**用户侧**操作，不是 agent 工具面；门槛仍在这一层：
//! 生命周期词表、改挂载的深度预算与防环、撤下不留下孤儿。
//! 删除一律是 retire（可恢复），硬删除不在本层。

use rusqlite::{params, Connection, OptionalExtension};

use super::order;
use super::tree::{self, Parents, MAX_DEPTH};
use super::util::now_iso;
use super::StateDb;

/// 节点生命周期词表（与 schema `node.lifecycle` 对齐，顺序即推进方向）。
pub const LIFECYCLES: [&str; 4] = ["待补", "学习中", "已检查", "已巩固"];

impl StateDb {
    /// 节点所属领域行 id；不存在或已撤下则报错。
    fn live_node_domain(&self, node_id: &str) -> Result<String, String> {
        Self::live_node_domain_on(&self.conn, node_id)
    }

    /// [`Self::live_node_domain`] 的连接版（课程修订事务里用）。
    pub(crate) fn live_node_domain_on(conn: &Connection, node_id: &str) -> Result<String, String> {
        conn.query_row(
            "SELECT domain_id FROM node WHERE id = ?1 AND retired_at IS NULL",
            params![node_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| format!("查节点失败: {e}"))?
        .ok_or_else(|| format!("节点不存在或已撤下: {node_id}"))
    }

    /// 领域内未撤下节点的父指针表。
    fn live_parents(conn: &Connection, domain_id: &str) -> Result<Parents, String> {
        let mut stmt = conn
            .prepare("SELECT id, parent_id FROM node WHERE domain_id = ?1 AND retired_at IS NULL")
            .map_err(|e| format!("准备节点树查询失败: {e}"))?;
        let rows = stmt
            .query_map(params![domain_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
            })
            .map_err(|e| format!("节点树查询失败: {e}"))?;
        let mut map = Parents::new();
        for row in rows {
            let (id, parent) = row.map_err(|e| format!("节点树读取失败: {e}"))?;
            map.insert(id, parent);
        }
        Ok(map)
    }

    /// 按父指针重算并写回深度（改挂载后调用；**在调用方的事务里**执行）。
    fn refresh_depths(conn: &Connection, domain_id: &str) -> Result<(), String> {
        let parents = Self::live_parents(conn, domain_id)?;
        let now = now_iso();
        for (id, depth) in tree::depths(&parents) {
            conn.execute(
                "UPDATE node SET depth = ?1, updated_at = ?2 WHERE id = ?3",
                params![depth as i64, now, id],
            )
            .map_err(|e| format!("写回深度失败: {e}"))?;
        }
        Ok(())
    }

    /// 重命名节点。
    pub fn rename_node(&self, node_id: &str, label: &str) -> Result<(), String> {
        Self::rename_node_on(&self.conn, node_id, label)
    }

    /// [`Self::rename_node`] 的连接版（课程修订事务里用）。
    pub(crate) fn rename_node_on(
        conn: &Connection,
        node_id: &str,
        label: &str,
    ) -> Result<(), String> {
        let label = label.trim();
        if label.is_empty() {
            return Err("节点名不能为空".to_string());
        }
        Self::live_node_domain_on(conn, node_id)?;
        conn.execute(
            "UPDATE node SET label = ?1, updated_at = ?2 WHERE id = ?3",
            params![label, now_iso(), node_id],
        )
        .map_err(|e| format!("重命名失败: {e}"))?;
        Ok(())
    }

    /// 新建一个用户节点（手搭框架用）；返回新节点行 id。
    ///
    /// `parent_id` 为空 = 挂到根（只允许一个根时不要传空）；
    /// `before` = 插到哪个同级兄弟前面（`None` = 同级末尾）。
    /// 生命周期固定 `待补`，`created_by='user'`，证据默认由调用方给（三档词表）。
    pub fn add_node(
        &self,
        domain_id: &str,
        label: &str,
        parent_id: Option<&str>,
        evidence: &str,
        before: Option<&str>,
    ) -> Result<String, String> {
        let label = label.trim();
        if label.is_empty() {
            return Err("节点名不能为空".to_string());
        }
        if !crate::graph::EVIDENCE_GRADES.contains(&evidence) {
            return Err(format!(
                "依据等级非法: {evidence}（词表 {:?}）",
                crate::graph::EVIDENCE_GRADES
            ));
        }
        let exists: bool = self
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM node
                   WHERE domain_id = ?1 AND label = ?2 AND retired_at IS NULL)",
                params![domain_id, label],
                |r| r.get(0),
            )
            .map_err(|e| format!("查重名失败: {e}"))?;
        if exists {
            return Err(format!("节点名重复：「{label}」（节点名是唯一锚点键）"));
        }
        let depth = match parent_id {
            Some(parent) => {
                if Self::live_node_domain_on(&self.conn, parent)? != domain_id {
                    return Err("父节点不属于同一领域".to_string());
                }
                Self::node_depth_on(&self.conn, parent)? + 1
            }
            None => 1,
        };
        if depth > MAX_DEPTH as i64 {
            return Err(format!("节点深度 {depth} 超过上限 {MAX_DEPTH} 层"));
        }

        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| format!("开启加节点事务失败: {e}"))?;
        let node_id = Self::insert_node_on(
            &tx, domain_id, label, None, parent_id, depth, evidence, "user",
        )?;
        if let Some(before) = before {
            Self::move_sibling_before_on(&tx, &node_id, Some(before))?;
        }
        tx.commit()
            .map_err(|e| format!("提交加节点事务失败: {e}"))?;
        Ok(node_id)
    }

    /// 改挂载位置（`None` = 挂到根）；拒绝成环与「移动后子树深度超过全景图上限」。
    ///
    /// 全景图冻结是设计硬约束（5.3）：深度预算固定为 `graph::MAX_DEPTH`
    /// （默认三层、确需细分时最多五层），不因为「用户想挂深一点」而无限放宽。
    pub fn reparent_node(&self, node_id: &str, parent_id: Option<&str>) -> Result<(), String> {
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| format!("开启改挂载事务失败: {e}"))?;
        Self::reparent_node_on(&tx, node_id, parent_id)?;
        tx.commit()
            .map_err(|e| format!("提交改挂载事务失败: {e}"))?;
        Ok(())
    }

    /// [`Self::reparent_node`] 的连接版（课程修订事务里用；调用方负责事务）。
    pub(crate) fn reparent_node_on(
        conn: &Connection,
        node_id: &str,
        parent_id: Option<&str>,
    ) -> Result<(), String> {
        let domain_id = Self::live_node_domain_on(conn, node_id)?;
        if let Some(p) = parent_id {
            if p == node_id {
                return Err("不能把节点挂到自己下面".to_string());
            }
            if Self::live_node_domain_on(conn, p)? != domain_id {
                return Err("父节点不属于同一领域".to_string());
            }
        }

        let parents = Self::live_parents(conn, &domain_id)?;
        if let Some(p) = parent_id {
            if tree::descendants(&parents, node_id).iter().any(|d| d == p) {
                return Err("不能挂到自己的后代下面（会成环）".to_string());
            }
        }
        let max = tree::max_depth_after_move(&parents, node_id, parent_id);
        if max > MAX_DEPTH {
            return Err(format!(
                "移动后子树最深 {max} 层，超过全景图上限 {MAX_DEPTH} 层——挪到更浅的位置，或先整理子树"
            ));
        }

        conn.execute(
            "UPDATE node SET parent_id = ?1, updated_at = ?2 WHERE id = ?3",
            params![parent_id, now_iso(), node_id],
        )
        .map_err(|e| format!("改挂载失败: {e}"))?;
        Self::refresh_depths(conn, &domain_id)?;
        Ok(())
    }

    /// 拖拽落位（可跨父）：一个事务里改挂载 + 插到 `before` 前（`None` = 同级末尾）。
    ///
    /// 与 [`Self::move_sibling_before`] 的区别：那个只认同级，跨父直接拒；这里先
    /// `reparent` 再排序，供画布拖拽一次完成。成环 / 深度预算仍由 `reparent` 守。
    pub fn move_node(
        &self,
        node_id: &str,
        parent_id: &str,
        before: Option<&str>,
    ) -> Result<(), String> {
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| format!("开启拖拽事务失败: {e}"))?;
        Self::reparent_node_on(&tx, node_id, Some(parent_id))?;
        let _ = Self::move_sibling_before_on(&tx, node_id, before)?;
        tx.commit().map_err(|e| format!("提交拖拽事务失败: {e}"))?;
        Ok(())
    }

    /// 同级上移 / 下移（手排顺序）；返回是否真的动了。
    ///
    /// 语义：`sort_index` 是**全树阅读序的全局序号**。第一次手排时把整棵树按当前顺序
    /// 实体化成 `0..n-1`（顺序本身不变，只是从"靠 created_at 推"变成"写死"），
    /// 然后交换相邻两个兄弟的序号。这样做的好处：
    /// - 只动两个值，其他节点的相对顺序天然不变，不需要"按 parent 分组排序"
    ///   （那种排法会把整个读取顺序打乱，挪位下拉框之类的地方会看着莫名其妙）
    /// - 之后新生成的节点 `sort_index` 为 NULL，排在所有手排过的之后（同级里落到末尾），
    ///   不需要每次插入都去重排
    ///
    /// 边界（第一个再上移 / 最后一个再下移）返回 `Ok(false)` 而不是报错——
    /// 界面上按钮本来就该禁用，这只是兜底。
    pub fn move_sibling(&self, node_id: &str, direction: &str) -> Result<bool, String> {
        let up = match direction {
            "up" => true,
            "down" => false,
            other => return Err(format!("方向只能是 up / down，收到 {other}")),
        };
        let domain_id = self.live_node_domain(node_id)?;
        let order = self.nodes_in_reading_order(&domain_id)?;
        let Some((from, to)) = order::sibling_swap(&order, node_id, up) else {
            return Ok(false);
        };
        let now = now_iso();
        // n+2 条 UPDATE 一个事务：整棵树实体化到一半崩掉会留下部分 sort_index
        // （NULL 排最后 → 阅读序被静默打乱）。
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| format!("开启手排事务失败: {e}"))?;
        // 整棵树实体化：下标即序号（顺序与当前一致，纯幂等）
        for (i, (id, _)) in order.iter().enumerate() {
            tx.execute(
                "UPDATE node SET sort_index = ?1 WHERE id = ?2",
                params![i as i64, id],
            )
            .map_err(|e| format!("写入手排顺序失败: {e}"))?;
        }
        // 交换这两个（此刻它们的序号就是自己的下标）
        tx.execute(
            "UPDATE node SET sort_index = ?1, updated_at = ?2 WHERE id = ?3",
            params![to as i64, now, order[from].0],
        )
        .map_err(|e| format!("交换手排顺序失败: {e}"))?;
        tx.execute(
            "UPDATE node SET sort_index = ?1, updated_at = ?2 WHERE id = ?3",
            params![from as i64, now, order[to].0],
        )
        .map_err(|e| format!("交换手排顺序失败: {e}"))?;
        tx.commit().map_err(|e| format!("提交手排事务失败: {e}"))?;
        Ok(true)
    }

    /// 同级拖拽落位：把节点挪到兄弟 `before` 前面（`None` = 同级末尾），返回是否真的动了。
    ///
    /// 与 [`Self::move_sibling`]（↑↓）走同一套「整棵树实体化 + 只置换这一组兄弟的槽位」：
    /// 其他节点的相对顺序天然不变，不需要按 parent 分组重排。跨父落点直接报错——
    /// 拖拽只负责排序，「改挂载」是 `reparent_node` 的事。
    pub fn move_sibling_before(&self, node_id: &str, before: Option<&str>) -> Result<bool, String> {
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| format!("开启手排事务失败: {e}"))?;
        let moved = Self::move_sibling_before_on(&tx, node_id, before)?;
        tx.commit().map_err(|e| format!("提交拖拽事务失败: {e}"))?;
        Ok(moved)
    }

    /// [`Self::move_sibling_before`] 的连接版（课程修订事务里用；调用方负责事务）。
    pub(crate) fn move_sibling_before_on(
        conn: &Connection,
        node_id: &str,
        before: Option<&str>,
    ) -> Result<bool, String> {
        let domain_id = Self::live_node_domain_on(conn, node_id)?;
        let order = Self::nodes_in_reading_order_on(conn, &domain_id)?;
        let Some(new_siblings) = order::sibling_reorder(&order, node_id, before)? else {
            return Ok(false);
        };

        // n+2 条 UPDATE 一个事务：整棵树实体化到一半崩掉会留下部分 sort_index
        // （NULL 排最后 → 阅读序被静默打乱）。
        // 整棵树实体化：下标即序号（顺序与当前一致，纯幂等）
        for (i, (id, _)) in order.iter().enumerate() {
            conn.execute(
                "UPDATE node SET sort_index = ?1 WHERE id = ?2",
                params![i as i64, id],
            )
            .map_err(|e| format!("写入手排顺序失败: {e}"))?;
        }

        // 该父下的槽位（升序）就是它们原来的下标；按新兄弟顺序逐个填回。
        let parent = order
            .iter()
            .find(|(id, _)| id == node_id)
            .and_then(|(_, p)| p.clone());
        let slots: Vec<usize> = order
            .iter()
            .enumerate()
            .filter(|(_, (_, p))| *p == parent)
            .map(|(i, _)| i)
            .collect();
        let now = now_iso();
        for (slot, sibling) in slots.iter().zip(new_siblings.iter()) {
            conn.execute(
                "UPDATE node SET sort_index = ?1, updated_at = ?2 WHERE id = ?3",
                params![*slot as i64, now, sibling],
            )
            .map_err(|e| format!("写入拖拽顺序失败: {e}"))?;
        }
        Ok(true)
    }

    /// 领域内未撤下节点的当前阅读序（`(id, parent_id)`），规则与 `list_nodes` 一致。
    ///
    /// 手排必须基于**用户看到的那份顺序**，所以这里刻意复用同一条 ORDER BY——
    /// 两边规则一旦漂移，"上移"就会跳到看不见的地方去。
    fn nodes_in_reading_order(
        &self,
        domain_id: &str,
    ) -> Result<Vec<(String, Option<String>)>, String> {
        Self::nodes_in_reading_order_on(&self.conn, domain_id)
    }

    /// [`Self::nodes_in_reading_order`] 的连接版（课程修订事务里用）。
    pub(crate) fn nodes_in_reading_order_on(
        conn: &Connection,
        domain_id: &str,
    ) -> Result<Vec<(String, Option<String>)>, String> {
        let mut stmt = conn
            .prepare(
                "SELECT id, parent_id FROM node
                 WHERE domain_id = ?1 AND retired_at IS NULL
                 ORDER BY sort_index IS NULL, sort_index, created_at, id",
            )
            .map_err(|e| format!("准备节点顺序查询失败: {e}"))?;
        let rows = stmt
            .query_map(params![domain_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
            })
            .map_err(|e| format!("节点顺序查询失败: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("节点顺序读取失败: {e}"))
    }

    /// 设置生命周期（词表校验）。
    pub fn set_node_lifecycle(&self, node_id: &str, lifecycle: &str) -> Result<(), String> {
        Self::set_node_lifecycle_on(&self.conn, node_id, lifecycle)
    }

    /// [`Self::set_node_lifecycle`] 的连接版（课程修订 / 重开课程事务里用）。
    pub(crate) fn set_node_lifecycle_on(
        conn: &Connection,
        node_id: &str,
        lifecycle: &str,
    ) -> Result<(), String> {
        if !LIFECYCLES.contains(&lifecycle) {
            return Err(format!("生命周期非法: {lifecycle}（词表 {LIFECYCLES:?}）"));
        }
        Self::live_node_domain_on(conn, node_id)?;
        conn.execute(
            "UPDATE node SET lifecycle = ?1, updated_at = ?2 WHERE id = ?3",
            params![lifecycle, now_iso(), node_id],
        )
        .map_err(|e| format!("改生命周期失败: {e}"))?;
        Ok(())
    }

    /// 撤下节点（可恢复）。有未撤下的子节点时拒绝——避免留下孤儿。
    ///
    /// **引用随撤下一起处理**（一个事务里）：
    /// - 边：随节点退役（`edge.retired_at`，读侧本就按它过滤），`retire_reason` 记住
    ///   是哪个节点带下来的，恢复时按它精确回滚；
    /// - `path_state.current_node_id` 若指向它就清空——"当前位置"不能落在看不见的节点上；
    /// - 卡片 / 术语 / 待补**不级联**：它们的锚点是节点行本身（撤下 ≠ 删除，标签仍可解析），
    ///   级联删会破坏"可恢复"，也会丢用户数据。
    pub fn retire_node(&self, node_id: &str, reason: &str) -> Result<(), String> {
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| format!("开启撤下事务失败: {e}"))?;
        Self::retire_node_on(&tx, node_id, reason)?;
        tx.commit().map_err(|e| format!("提交撤下事务失败: {e}"))?;
        Ok(())
    }

    /// [`Self::retire_node`] 的连接版（课程修订事务里用；调用方负责事务）。
    pub(crate) fn retire_node_on(
        conn: &Connection,
        node_id: &str,
        reason: &str,
    ) -> Result<(), String> {
        let domain_id = Self::live_node_domain_on(conn, node_id)?;
        let children: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM node WHERE parent_id = ?1 AND retired_at IS NULL",
                params![node_id],
                |r| r.get(0),
            )
            .map_err(|e| format!("查子节点失败: {e}"))?;
        if children > 0 {
            return Err(format!(
                "该节点下还有 {children} 个未撤下的子节点——先把它们挪走或撤下"
            ));
        }
        let now = now_iso();
        let edge_reason = format!("随节点撤下：{node_id}");
        conn.execute(
            "UPDATE node SET retired_at = ?1, retire_reason = ?2 WHERE id = ?3",
            params![now, reason, node_id],
        )
        .map_err(|e| format!("撤下节点失败: {e}"))?;
        conn.execute(
            "UPDATE edge SET retired_at = ?1, retire_reason = ?2
             WHERE (pre_id = ?3 OR suc_id = ?3) AND retired_at IS NULL",
            params![now, edge_reason, node_id],
        )
        .map_err(|e| format!("撤下关联边失败: {e}"))?;
        conn.execute(
            "UPDATE path_state SET current_node_id = NULL, updated_at = ?1
             WHERE domain_id = ?2 AND current_node_id = ?3",
            params![now, domain_id, node_id],
        )
        .map_err(|e| format!("清当前位置失败: {e}"))?;
        Ok(())
    }

    /// 恢复撤下的节点；返回是否命中一条已撤下的记录。
    ///
    /// 随它撤下的边一并恢复（按 `retire_reason` 精确匹配——别的节点带下来的边不动）；
    /// `current_node_id` 不回填（当前位置是用户行为，不替用户猜）。
    pub fn restore_node(&self, node_id: &str) -> Result<bool, String> {
        let edge_reason = format!("随节点撤下：{node_id}");
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| format!("开启恢复事务失败: {e}"))?;
        let n = tx
            .execute(
                "UPDATE node SET retired_at = NULL, retire_reason = NULL WHERE id = ?1 AND retired_at IS NOT NULL",
                params![node_id],
            )
            .map_err(|e| format!("恢复节点失败: {e}"))?;
        tx.execute(
            "UPDATE edge SET retired_at = NULL, retire_reason = NULL WHERE retire_reason = ?1",
            params![edge_reason],
        )
        .map_err(|e| format!("恢复关联边失败: {e}"))?;
        tx.commit().map_err(|e| format!("提交恢复事务失败: {e}"))?;
        Ok(n > 0)
    }
}
