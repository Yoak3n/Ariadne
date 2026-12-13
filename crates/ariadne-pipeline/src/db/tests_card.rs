//! 卡片落库的库级不变量：同域同概念的**活跃**卡只允许一张
//! （部分唯一索引 + 老库自动去重迁移 + flush 幂等）。见 ADR-0011。

use super::tests_fixture::{card, sample_cards, sample_spec};
use super::*;

/// 落卡幂等：同域同概念的**活跃**卡只留一张，重复落同一批被唯一索引跳过并回报。
#[test]
fn flush_cards_skips_active_duplicates() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    let g = db.insert_graph(&dom, &sample_spec(), "gen").unwrap();

    let first = db.flush_cards(&dom, &sample_cards(), &g.label_ids).unwrap();
    assert_eq!(first.inserted, 2);
    assert!(first.skipped.is_empty());

    let again = db.flush_cards(&dom, &sample_cards(), &g.label_ids).unwrap();
    assert_eq!(again.inserted, 0, "同概念活跃卡不重复落库");
    assert_eq!(
        again.skipped,
        vec!["装饰器".to_string(), "推导式".to_string()],
        "被库级去重拦下的概念要回报（调用方据此留痕）"
    );
    assert_eq!(db.list_cards(&dom).unwrap().len(), 2, "库里仍只有两张");
}

/// 落卡把「落在哪条支线」一并写进库——术语追问凭它回会话取完整回答。
#[test]
fn flush_cards_records_creator_branch() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    let g = db.insert_graph(&dom, &sample_spec(), "gen").unwrap();

    let mut asked = card("装饰器", "语言基础", 2);
    asked.stamp_branch(Some("br_1"));
    db.flush_cards(&dom, &[asked], &g.label_ids).unwrap();

    let rows = db.list_cards(&dom).unwrap();
    assert_eq!(rows[0].creator_branch.as_deref(), Some("br_1"));
    assert_eq!(rows[0].creator_turn.as_deref(), Some("2"), "turn 照旧");
}

/// 唯一索引是**部分**索引：撤下（retire）之后同名概念可以再落一张。
#[test]
fn retired_card_does_not_block_the_same_concept() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    let g = db.insert_graph(&dom, &sample_spec(), "gen").unwrap();
    db.flush_cards(&dom, &[card("装饰器", "语言基础", 1)], &g.label_ids)
        .unwrap();
    let id = db.list_cards(&dom).unwrap()[0].id.clone();
    db.retire_card(&id, "过时了").unwrap();

    let again = db
        .flush_cards(&dom, &[card("装饰器", "语言基础", 2)], &g.label_ids)
        .unwrap();
    assert_eq!(again.inserted, 1, "撤下后同名可再落");
    assert_eq!(db.list_cards(&dom).unwrap().len(), 1);

    // 恢复会撞上「一张活跃卡」：同概念已有活跃卡时拒绝恢复，并给人能看懂的话
    let err = db.restore_card(&id).unwrap_err();
    assert!(err.contains("同名概念已有活跃卡片"), "{err}");
    assert_eq!(db.trash(&dom).unwrap().cards.len(), 1);
}

/// 老库迁移：脏数据（活跃重复卡）先被退役、再建唯一索引；保留**最早**的一张。
#[test]
fn legacy_duplicate_cards_are_retired_on_open() {
    let dir = std::env::temp_dir().join(format!("ariadne-dedup-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("state.db");
    let _ = std::fs::remove_file(&path);

    let (dom, first_id) = {
        let db = StateDb::open(&path).unwrap();
        let dom = db.ensure_domain("Python").unwrap();
        let g = db.insert_graph(&dom, &sample_spec(), "gen").unwrap();
        db.flush_cards(&dom, &[card("装饰器", "语言基础", 1)], &g.label_ids)
            .unwrap();
        let first_id = db.list_cards(&dom).unwrap()[0].id.clone();
        let created: String = super::state::conn(&db)
            .query_row(
                "SELECT created_at FROM card WHERE id = ?1",
                [&first_id],
                |row| row.get(0),
            )
            .unwrap();

        // 退回「没有唯一约束」的老库形态：摘掉索引，再插一张同概念活跃卡
        // （created_at 与原卡相同，靠 id 决定次序：`zzz_dup` 排在 `crd_…` 之后）
        super::state::conn(&db)
            .execute("DROP INDEX idx_card_domain_concept_active", [])
            .unwrap();
        super::state::conn(&db)
            .execute(
                "INSERT INTO card (id, domain_id, concept, one_line, anchor_node_id, source_grade,
                                   reason, origin, doubt_flag, creator_role, creator_turn, created_at, updated_at)
                 VALUES ('zzz_dup', ?1, '装饰器', '后来那张', NULL, '推断', '新概念', '初始生成', 0, 'gen', '2', ?2, ?2)",
                rusqlite::params![dom, created],
            )
            .unwrap();
        assert_eq!(db.list_cards(&dom).unwrap().len(), 2, "脏数据已就位");

        (dom, first_id)
    };

    // 再打开一次 = 老库升级路径：先修数据（退役重复），再建唯一索引
    let db = StateDb::open(&path).unwrap();
    let cards = db.list_cards(&dom).unwrap();
    assert_eq!(cards.len(), 1, "活跃重复卡应只剩一张");
    assert_eq!(cards[0].id, first_id, "保留最早的一张");

    let trash = db.trash(&dom).unwrap();
    assert_eq!(trash.cards.len(), 1);
    assert_eq!(trash.cards[0].id, "zzz_dup");
    assert!(
        trash.cards[0]
            .retire_reason
            .as_deref()
            .unwrap_or_default()
            .contains("迁移去重"),
        "回收站理由要写清是哪次迁移干的：{:?}",
        trash.cards[0].retire_reason
    );

    // 索引确实建起来了：再落同概念活跃卡会被跳过
    let after = db
        .flush_cards(
            &dom,
            &[card("装饰器", "语言基础", 3)],
            &std::collections::HashMap::new(),
        )
        .unwrap();
    assert_eq!(after.skipped.len(), 1);
    assert_eq!(db.list_cards(&dom).unwrap().len(), 1);
}
