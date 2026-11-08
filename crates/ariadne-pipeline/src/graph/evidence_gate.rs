//! 证据硬门槛（docs/research-agents §6.5）：**声称锚定必须带已抓取来源**。
//!
//! 工具层校验器的第二条硬约束（第一条是 [`super::validate`] 的结构校验）：
//! 它只拒「写了但写错」的另一种形态——**声称了核验等级却拿不出核验证据**：
//!
//! - 节点标【锚定依据】→ 必须挂至少一个**已真抓过**（`fetch_source`）的来源；
//! - 来源标【锚定】→ 必须有网址、且被真抓过。
//!
//! 未通过即**整块拒收**（管线不落库），违规逐条进行为信号。
//!
//! 「悬置」口径：**不新增词表**（老库 `node.evidence_grade` 的 CHECK 约束会把新值挡在
//! 门外，加档位得先做迁移）——无法核验的主张一律降级到既有档位：
//! 【仅联网源】（有网址、没抓过）或【属推断待验】（连网都没上）。

use std::collections::HashSet;

use ariadne_agent::domain::normalize_url;

use super::types::GraphSpec;

/// 跑证据门槛：`fetched_urls` = 「算已抓过」的 URL 集合（本轮台账 ∪ 本领域历史已抓）；
/// `user_hashes` = 用户提供的参考资料指纹（本地资料没有 URL，按内容指纹核验）。
///
/// 返回违规清单，空 = 通过。URL 按 [`normalize_url`] 归一后比对（与落库时
/// `find_fetched` 同一口径：请求 URL 或最终 URL 任一命中都算抓过）。
pub fn evidence_gate(
    spec: &GraphSpec,
    fetched_urls: &HashSet<String>,
    user_hashes: &HashSet<String>,
) -> Vec<String> {
    let fetched: HashSet<String> = fetched_urls.iter().map(|url| normalize_url(url)).collect();
    let user_hashes: HashSet<String> = user_hashes
        .iter()
        .map(|hash| hash.trim().to_ascii_lowercase())
        .collect();
    let mut violations = Vec::new();

    // 1）来源：标【锚定】的必须可核验（真抓过的网页，或用户提供的参考资料）。
    for source in &spec.sources {
        if source.grade != "锚定" {
            continue;
        }
        match verified(source, &fetched, &user_hashes) {
            true => {}
            false => violations.push(match source_url(source) {
                Some(_) => format!(
                    "来源 {} 标了【锚定】但没真抓过——先 fetch_source 真抓，或降级为【目录级】/【参考】",
                    source.id
                ),
                None => format!(
                    "来源 {} 标了【锚定】但既没有网址、也不是本轮读入的用户资料（指纹对不上）——\
                     只能标【参考】",
                    source.id
                ),
            }),
        }
    }

    // 2）节点：标【锚定依据】的必须挂一个可核验来源。
    let supported: HashSet<&str> = spec
        .sources
        .iter()
        .filter(|source| verified(source, &fetched, &user_hashes))
        .map(|source| source.id.as_str())
        .collect();
    for node in &spec.nodes {
        if node.evidence != "锚定依据" {
            continue;
        }
        let anchored = node
            .sources
            .iter()
            .any(|reference| supported.contains(reference.id()));
        if !anchored {
            violations.push(format!(
                "节点 {}（{}）标了【锚定依据】但没有可核验来源（真抓过的网页或用户提供的参考资料）——\
                 先取材，或降级为【仅联网源】/【属推断待验】",
                node.id, node.label
            ));
        }
    }

    violations
}

/// 来源的非空 URL。
fn source_url(source: &super::types::SourceSpec) -> Option<&str> {
    source
        .url
        .as_deref()
        .map(str::trim)
        .filter(|url| !url.is_empty())
}

/// 来源是否可核验：有 URL 且真抓过，或无 URL 且指纹命中用户资料。
fn verified(
    source: &super::types::SourceSpec,
    fetched: &HashSet<String>,
    user_hashes: &HashSet<String>,
) -> bool {
    match source_url(source) {
        Some(url) => fetched.contains(&normalize_url(url)),
        None => user_hashes.contains(&source.fingerprint.trim().to_ascii_lowercase()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec_of(json: &str) -> GraphSpec {
        serde_json::from_str(json).expect("测试图谱应可解析")
    }

    /// 标【锚定依据】且有真抓来源 → 放行。
    #[test]
    fn accepts_anchored_node_with_fetched_source() {
        let spec = spec_of(
            r#"{"nodes":[{"id":"A","label":"语言基础","evidence":"锚定依据","sources":["S1"]}],
                "sources":[{"id":"S1","title":"官方文档","url":"https://docs.example/guide",
                            "grade":"锚定","fingerprint":"toc"}]}"#,
        );
        let fetched: HashSet<String> = ["https://docs.example/guide".to_string()].into();
        assert!(evidence_gate(&spec, &fetched, &HashSet::new()).is_empty());
    }

    /// 归一化口径一致：尾部斜杠不影响命中（与落库 find_fetched 同源）。
    #[test]
    fn url_matching_is_normalized() {
        let spec = spec_of(
            r#"{"nodes":[{"id":"A","label":"x","evidence":"锚定依据","sources":["S1"]}],
                "sources":[{"id":"S1","title":"t","url":"https://docs.example/guide/",
                            "grade":"锚定","fingerprint":"f"}]}"#,
        );
        let fetched: HashSet<String> = ["https://docs.example/guide".to_string()].into();
        assert!(evidence_gate(&spec, &fetched, &HashSet::new()).is_empty());
    }

    /// 用户提供的本地资料（无 URL、指纹命中）→ 可标【锚定】，节点也可锚定。
    #[test]
    fn accepts_user_reference_by_fingerprint() {
        let spec = spec_of(
            r#"{"nodes":[{"id":"A","label":"语言基础","evidence":"锚定依据","sources":["S1"]}],
                "sources":[{"id":"S1","title":"讲义","grade":"锚定","fingerprint":"abc123"}]}"#,
        );
        let user: HashSet<String> = ["abc123".to_string()].into();
        assert!(evidence_gate(&spec, &HashSet::new(), &user).is_empty());
    }

    /// 用户资料的指纹对不上 → 仍然拒（不许编一个本地指纹）。
    #[test]
    fn rejects_local_source_with_unknown_fingerprint() {
        let spec = spec_of(
            r#"{"nodes":[{"id":"A","label":"x","evidence":"属推断待验"}],
                "sources":[{"id":"S1","title":"某本书","grade":"锚定","fingerprint":"made-up"}]}"#,
        );
        let user: HashSet<String> = ["abc123".to_string()].into();
        let violations = evidence_gate(&spec, &HashSet::new(), &user);
        assert_eq!(violations.len(), 1);
        assert!(violations[0].contains("指纹对不上"), "{}", violations[0]);
    }

    /// 声称锚定却没抓过 → 整条违规（两种形态都有）。
    #[test]
    fn rejects_claims_without_fetch() {
        let node_claim = spec_of(
            r#"{"nodes":[{"id":"A","label":"语言基础","evidence":"锚定依据","sources":["S1"]}],
                "sources":[{"id":"S1","title":"t","url":"https://docs.example/guide",
                            "grade":"目录级","fingerprint":"f"}]}"#,
        );
        let violations = evidence_gate(&node_claim, &HashSet::new(), &HashSet::new());
        assert_eq!(violations.len(), 1);
        assert!(violations[0].contains("锚定依据"), "{}", violations[0]);

        let source_claim = spec_of(
            r#"{"nodes":[{"id":"A","label":"x","evidence":"属推断待验"}],
                "sources":[{"id":"S1","title":"t","url":"https://docs.example/guide",
                            "grade":"锚定","fingerprint":"f"}]}"#,
        );
        let violations = evidence_gate(&source_claim, &HashSet::new(), &HashSet::new());
        assert_eq!(violations.len(), 1);
        assert!(violations[0].contains("没真抓过"), "{}", violations[0]);
    }

    /// 只拒「写了但写错」：没标锚定的节点 / 没写来源的节点一律放行。
    #[test]
    fn lenient_when_nothing_is_claimed() {
        let spec = spec_of(
            r#"{"nodes":[
                 {"id":"A","label":"甲","evidence":"属推断待验"},
                 {"id":"B","label":"乙","evidence":"仅联网源","sources":["S1"]}],
                "sources":[{"id":"S1","title":"t","url":"https://docs.example/guide",
                            "grade":"参考","fingerprint":"f"}]}"#,
        );
        assert!(evidence_gate(&spec, &HashSet::new(), &HashSet::new()).is_empty());
    }

    /// 标【锚定】却没网址、也不是用户资料 → 拒。
    #[test]
    fn anchored_source_without_url_is_rejected() {
        let spec = spec_of(
            r#"{"nodes":[{"id":"A","label":"x","evidence":"属推断待验"}],
                "sources":[{"id":"S1","title":"某本书","grade":"锚定","fingerprint":"p.12"}]}"#,
        );
        let violations = evidence_gate(&spec, &HashSet::new(), &HashSet::new());
        assert_eq!(violations.len(), 1);
        assert!(violations[0].contains("不是本轮读入"), "{}", violations[0]);
    }
}
