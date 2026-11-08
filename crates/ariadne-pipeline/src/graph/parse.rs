//! 从模型回复里抠出图谱 JSON 块。
//!
//! 回复是自由文本，围栏块可能不止一个（模型常先给示例再给正文），
//! 取**最后一个能解析且含 nodes 的块**——正文块总在示例之后。

use super::types::GraphSpec;

/// 从模型回复文本中解析图谱 JSON 块（取最后一个可解析且含 nodes 的 ```json 块）。
pub fn parse_graph(text: &str) -> Result<GraphSpec, String> {
    let mut last_err = "未找到 ```json 围栏块".to_string();
    let mut last_ok: Option<GraphSpec> = None;
    let mut rest = text;
    while let Some(start) = rest.find("```json") {
        let after = &rest[start + 7..];
        if let Some(end) = after.find("```") {
            let body = &after[..end];
            match parse_graph_body(body) {
                Ok(spec) => last_ok = Some(spec),
                Err(e) => last_err = e,
            }
            rest = &after[end + 3..];
        } else {
            break;
        }
    }
    last_ok.ok_or(last_err)
}

/// 解析单个围栏块体；兼容 `{"graph":{…}}` 与裸 `{"nodes":[…]}` 两种外壳。
fn parse_graph_body(body: &str) -> Result<GraphSpec, String> {
    let value: serde_json::Value =
        serde_json::from_str(body.trim()).map_err(|e| format!("JSON 解析失败: {e}"))?;
    let obj = value
        .get("graph")
        .or_else(|| {
            if value.get("nodes").is_some() {
                Some(&value)
            } else {
                None
            }
        })
        .ok_or_else(|| "JSON 块缺 nodes（或 graph.nodes）".to_string())?;
    serde_json::from_value::<GraphSpec>(obj.clone()).map_err(|e| format!("图谱形状不符: {e}"))
}
