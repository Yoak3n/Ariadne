//! XMind 文件解析：`.xmind` 是 zip，读 `content.json`（XMind 2020+）或
//! `content.xml`（XMind 8）里的话题树。

use std::io::{Cursor, Read};

use ariadne_agent::domain::DraftNode;
use roxmltree::Document;
use serde_json::Value;

/// 解析 XMind 字节流；返回顶层话题森林（通常一个根）。
pub(super) fn parse(bytes: &[u8]) -> Result<Vec<DraftNode>, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| format!("不是合法 zip（XMind 文件应是一个 zip 容器）: {e}"))?;
    if let Ok(mut file) = archive.by_name("content.json") {
        let mut text = String::new();
        file.read_to_string(&mut text)
            .map_err(|e| format!("读 content.json 失败: {e}"))?;
        return parse_content_json(&text);
    }
    if let Ok(mut file) = archive.by_name("content.xml") {
        let mut text = String::new();
        file.read_to_string(&mut text)
            .map_err(|e| format!("读 content.xml 失败: {e}"))?;
        return parse_content_xml(&text);
    }
    Err("XMind 里没有 content.json / content.xml（不支持的版本？）".to_string())
}

fn parse_content_json(text: &str) -> Result<Vec<DraftNode>, String> {
    let value: Value =
        serde_json::from_str(text).map_err(|e| format!("content.json 不是合法 JSON: {e}"))?;
    let sheets = value
        .as_array()
        .or_else(|| value.get("sheets").and_then(Value::as_array))
        .ok_or_else(|| "content.json 顶层不是数组 / sheets".to_string())?;
    let mut roots = Vec::new();
    for sheet in sheets {
        if let Some(topic) = sheet.get("rootTopic") {
            roots.push(json_topic(topic));
        }
    }
    if roots.is_empty() {
        return Err("content.json 里没有 rootTopic".to_string());
    }
    Ok(roots)
}

fn json_topic(topic: &Value) -> DraftNode {
    let label = topic
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let children = topic
        .get("children")
        .and_then(|children| {
            children
                .get("attached")
                .and_then(Value::as_array)
                .or_else(|| children.as_array())
        })
        .map(|items| items.iter().map(json_topic).collect())
        .unwrap_or_default();
    DraftNode { label, children }
}

fn parse_content_xml(text: &str) -> Result<Vec<DraftNode>, String> {
    let doc = Document::parse(text).map_err(|e| format!("content.xml 不是合法 XML: {e}"))?;
    let root = doc
        .descendants()
        .find(|node| node.is_element() && node.has_tag_name("topic"))
        .ok_or_else(|| "content.xml 里没有 topic".to_string())?;
    Ok(vec![xml_topic(root)])
}

fn xml_topic(topic: roxmltree::Node<'_, '_>) -> DraftNode {
    let label = topic
        .children()
        .find(|child| child.is_element() && child.has_tag_name("title"))
        .and_then(|title| title.text())
        .unwrap_or("")
        .trim()
        .to_string();
    let children = topic
        .children()
        .find(|child| child.is_element() && child.has_tag_name("children"))
        .into_iter()
        .flat_map(|children| children.children())
        .filter(|child| child.is_element() && child.has_tag_name("topics"))
        .flat_map(|topics| topics.children())
        .filter(|child| child.is_element() && child.has_tag_name("topic"))
        .map(xml_topic)
        .collect();
    DraftNode { label, children }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_xmind_json_tree() {
        let text = r#"[{"rootTopic":{"title":"异步编程","children":{"attached":[
            {"title":"事件循环"},
            {"title":"协程","children":{"attached":[{"title":"async/await"}]}}
        ]}}}]"#;
        let roots = parse_content_json(text).unwrap();
        assert_eq!(roots.len(), 1);
        assert_eq!(roots[0].label, "异步编程");
        assert_eq!(roots[0].children[1].children[0].label, "async/await");
    }

    #[test]
    fn parses_xmind_8_xml_tree() {
        let text = r#"<xmap-content><sheet><topic><title>异步编程</title>
            <children><topics type="attached">
                <topic><title>事件循环</title></topic>
                <topic><title>协程</title>
                    <children><topics type="attached">
                        <topic><title>async/await</title></topic>
                    </topics></children>
                </topic>
            </topics></children>
        </topic></sheet></xmap-content>"#;
        let roots = parse_content_xml(text).unwrap();
        assert_eq!(roots[0].label, "异步编程");
        assert_eq!(roots[0].children[1].children[0].label, "async/await");
    }

    #[test]
    fn parses_a_real_zip_container() {
        use std::io::Write;
        let json = r#"[{"rootTopic":{"title":"异步编程","children":{"attached":[
            {"title":"事件循环"}
        ]}}}]"#;
        let mut buffer = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut buffer);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            writer.start_file("content.json", options).unwrap();
            writer.write_all(json.as_bytes()).unwrap();
            writer.finish().unwrap();
        }
        let bytes = buffer.into_inner();
        let roots = parse(&bytes).unwrap();
        assert_eq!(roots[0].label, "异步编程");
        assert_eq!(roots[0].children[0].label, "事件循环");
    }

    #[test]
    fn missing_topic_is_an_error() {
        assert!(parse_content_json("[]").is_err());
        assert!(parse_content_xml("<xmap-content/>").is_err());
    }
}
