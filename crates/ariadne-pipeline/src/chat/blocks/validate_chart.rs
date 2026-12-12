//! chart 块校验：字段、点数、标签与数值长度、有限数。

use super::types::{ChartKind, ChartSpec};
use super::validate::ValidBlock;

const MIN_CHART_POINTS: usize = 2;
const MAX_CHART_POINTS: usize = 12;
const MAX_CHART_TITLE_CHARS: usize = 80;
const MAX_CHART_UNIT_CHARS: usize = 12;

pub(super) fn chart(attr: Option<&str>, body: &str) -> Result<ValidBlock, String> {
    let kind = ChartKind::parse(attr)
        .ok_or_else(|| format!("chart 只支持 bar，收到「{}」", attr.unwrap_or("")))?;
    let mut title: Option<String> = None;
    let mut labels: Option<Vec<String>> = None;
    let mut values: Option<Vec<f64>> = None;
    let mut unit: Option<String> = None;

    for raw in body.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let (key, value) = line
            .split_once(':')
            .ok_or_else(|| format!("chart 无法解析的行：{line}"))?;
        let value = value.trim();
        match key.trim().to_ascii_lowercase().as_str() {
            "title" => {
                title = Some(value.to_string()).filter(|text| !text.is_empty());
            }
            "labels" => labels = Some(pipe_list(value, "labels")?),
            "values" => values = Some(pipe_values(value)?),
            "unit" => unit = Some(value.to_string()).filter(|text| !text.is_empty()),
            other => return Err(format!("chart 未知字段「{other}」")),
        }
    }

    let labels = labels.ok_or_else(|| "chart 缺 labels".to_string())?;
    let values = values.ok_or_else(|| "chart 缺 values".to_string())?;
    if labels.len() != values.len() {
        return Err(format!(
            "chart labels 有 {} 项、values 有 {} 项，长度不一致",
            labels.len(),
            values.len()
        ));
    }
    if !(MIN_CHART_POINTS..=MAX_CHART_POINTS).contains(&values.len()) {
        return Err(format!(
            "chart 点数应为 {MIN_CHART_POINTS}–{MAX_CHART_POINTS}，实际 {}",
            values.len()
        ));
    }
    if let Some(title) = &title {
        if title.chars().count() > MAX_CHART_TITLE_CHARS {
            return Err(format!("chart 标题超过 {MAX_CHART_TITLE_CHARS} 字"));
        }
    }
    if let Some(unit) = &unit {
        if unit.chars().count() > MAX_CHART_UNIT_CHARS {
            return Err(format!("chart 单位超过 {MAX_CHART_UNIT_CHARS} 字"));
        }
    }

    Ok(ValidBlock::Chart(ChartSpec {
        kind,
        title,
        labels,
        values,
        unit,
    }))
}

/// `|` 分隔的文本列（标签）。
fn pipe_list(input: &str, field: &str) -> Result<Vec<String>, String> {
    let items: Vec<String> = input
        .split('|')
        .map(|item| item.trim().to_string())
        .collect();
    if items.is_empty() || items.iter().any(String::is_empty) {
        return Err(format!("chart {field} 有空项"));
    }
    Ok(items)
}

/// `|` 分隔的数值列：必须是有限数。
fn pipe_values(input: &str) -> Result<Vec<f64>, String> {
    input
        .split('|')
        .map(|item| {
            let item = item.trim();
            let value: f64 = item
                .parse()
                .map_err(|_| format!("chart values「{item}」不是数字"))?;
            if !value.is_finite() {
                return Err(format!("chart values「{item}」不是有限数"));
            }
            Ok(value)
        })
        .collect()
}
