//! 选择题作答历史：按轮读取、插入顺序即历史顺序、删课程连带清理。

use super::*;

#[test]
fn quiz_attempts_keep_history_in_insertion_order() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    db.add_quiz_attempt(&dom, 2, 1, "hash", &[1], true).unwrap();
    db.add_quiz_attempt(&dom, 2, 1, "hash", &[2], false)
        .unwrap();

    let rows = db.quiz_attempts_for_turn(&dom, 2).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].selected, vec![1]);
    assert!(rows[0].correct);
    assert_eq!(rows[1].selected, vec![2], "最新一次排在最后");
    assert!(!rows[1].correct);
    assert!(db.quiz_attempts_for_turn(&dom, 3).unwrap().is_empty());
}

#[test]
fn deleting_domain_removes_quiz_attempts() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    db.add_quiz_attempt(&dom, 1, 0, "hash", &[1], true).unwrap();
    let report = db.delete_domain(&dom).unwrap();
    assert_eq!(report.quiz_attempts, 1);
    assert!(db.quiz_attempts_for_turn(&dom, 1).unwrap().is_empty());
}
