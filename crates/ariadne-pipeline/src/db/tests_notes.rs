//! 用户笔记：落库 / 按轮读取 / 空原文拒收 / 删课程连带清理。

use super::*;

#[test]
fn notes_roundtrip_by_turn() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    let note = db
        .add_note(
            &dom,
            Some(3),
            Some("br_1"),
            "  极限的定义  ",
            "  自己的理解  ",
            Some(12),
            Some(13),
        )
        .unwrap();
    assert_eq!(note.quote, "极限的定义", "原文两端空白应被裁掉");
    assert_eq!(note.body, "自己的理解");

    let notes = db.notes_for_turn(&dom, 3).unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].id, note.id);
    assert_eq!(notes[0].line_start, Some(12));
    assert_eq!(notes[0].line_end, Some(13));
    assert!(db.notes_for_turn(&dom, 4).unwrap().is_empty());
}

#[test]
fn note_without_quote_is_rejected() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    assert!(db
        .add_note(&dom, Some(1), None, "   ", "只有正文", None, None)
        .is_err());
}

#[test]
fn deleting_domain_removes_notes() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    db.add_note(&dom, Some(1), None, "原文", "笔记", None, None)
        .unwrap();
    let report = db.delete_domain(&dom).unwrap();
    assert_eq!(report.notes, 1);
    assert!(db.notes_for_turn(&dom, 1).unwrap().is_empty());
}
