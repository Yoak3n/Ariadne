//! 领域名 → 文件名安全的 slug。
//!
//! 领域字符串**原样**拼进文件名有两个问题（`state-Python 异步编程.db` 的教训）：
//! 空格/特殊字符让 shell 处处要引号；`generate "../x"` 这类输入会越界写出 runs/。
//! 规则：空白折叠成 `-`；路径危险字符（`/` `\` `:` `*` `?` `"` `<` `>` `|` 与控制
//! 字符）丢弃；中文等 unicode 字母保留（可读性优先）；首尾连字符/点裁掉；
//! 产空回退 `domain`。领域名本身（提示词与 DB domain 行）不受影响——只有
//! 文件名用它。

/// 领域名 → 文件名安全 slug。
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
}
