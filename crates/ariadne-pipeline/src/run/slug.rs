//! 课程键（学习需求提示词）→ 文件名安全的 slug。
//!
//! 需求字符串**原样**拼进文件名有两个问题（`state-Python 异步编程.db` 的教训）：
//! 空格/特殊字符让 shell 处处要引号；`generate "../x"` 这类输入会越界写出 runs/。
//! 规则：空白折叠成 `-`；路径危险字符（`/` `\` `:` `*` `?` `"` `<` `>` `|` 与控制
//! 字符）丢弃；中文等 unicode 字母保留（可读性优先）；首尾连字符/点裁掉；
//! 产空回退 `domain`。超长截断并附全量指纹前缀。需求本身（提示词与 DB domain 行）
//! 不受影响——只有文件名用它。

/// 文件名 slug 的字符上限。用户输入是**需求提示词**，可能很长；截断后附全量指纹前缀，
/// 避免同前缀的不同需求共用会话 / 工作区目录。
const MAX_SLUG_CHARS: usize = 60;

/// 课程键 → 文件名安全 slug。
pub fn slugify_domain(domain: &str) -> String {
    let mut out = String::with_capacity(domain.len());
    let mut prev_dash = true; // 抑制开头的连字符
    for ch in domain.chars() {
        if ch.is_whitespace() {
            if !prev_dash {
                out.push('-');
                prev_dash = true;
            }
        } else if matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
            || ch.is_control()
        {
            // 路径危险字符：直接丢弃
        } else {
            out.push(ch);
            prev_dash = matches!(ch, '-' | '.');
        }
    }
    let trimmed = out.trim_matches(['-', '.']);
    if trimmed.is_empty() {
        return "domain".to_string();
    }
    if trimmed.chars().count() > MAX_SLUG_CHARS {
        let head: String = trimmed.chars().take(MAX_SLUG_CHARS).collect();
        let hash = ariadne_agent::domain::content_hash(domain);
        return format!("{head}-{}", &hash[..8]);
    }
    trimmed.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chinese_and_spaces_become_dashes() {
        assert_eq!(slugify_domain("Python 异步编程"), "Python-异步编程");
        assert_eq!(slugify_domain("  Rust 所有权  "), "Rust-所有权");
        assert_eq!(slugify_domain("a   b"), "a-b", "连续空白折叠成一个连字符");
    }

    #[test]
    fn path_dangerous_characters_are_dropped() {
        assert_eq!(slugify_domain("a/b\\c:d*e?f\"g<h>i|j"), "abcdefghij");
        assert_eq!(slugify_domain("../evil"), "evil", "穿越序列失去路径语义");
        assert_eq!(slugify_domain(".."), "domain", "产空回退");
        assert_eq!(slugify_domain(""), "domain");
    }

    #[test]
    fn plain_names_pass_through() {
        assert_eq!(slugify_domain("Python"), "Python");
        assert_eq!(slugify_domain("py-3.13"), "py-3.13");
    }

    #[test]
    fn long_prompt_is_capped_with_a_hash_suffix() {
        let first = slugify_domain(&"学".repeat(200));
        assert!(first.chars().count() <= MAX_SLUG_CHARS + 9);
        let second = slugify_domain(&format!("{}不", "学".repeat(199)));
        assert_ne!(first, second, "同前缀的不同需求不能共用会话 / 工作区");
    }
}
