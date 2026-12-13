//! 配置读写的关键路径：创建 / 保留 key / 清空回落缺省 / 保注释与别的表 /
//! 坏文件备份 / 检索与渲染表的写入与关闭。

use std::path::PathBuf;

use ariadne_agent::tools::web::render::RenderConfig;
use ariadne_agent::tools::web::search::{SearchBackend, SearchConfig};

use super::browser::save_browser_settings_at;
use super::llm::save_llm_settings_at;
use super::search::save_search_settings_at;
use super::*;

fn temp_file(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ariadne-config-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("ariadne.local.toml")
}

fn read(path: &std::path::Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn search_config(
    backend: SearchBackend,
    base_url: &str,
    keys: &[&str],
    max_results: usize,
) -> SearchConfig {
    SearchConfig {
        backend,
        base_url: base_url.to_string(),
        api_keys: keys.iter().map(|key| key.to_string()).collect(),
        max_results,
    }
}

#[test]
fn save_llm_creates_file_with_defaults_left_implicit() {
    let path = temp_file("llm-create");
    let status = save_llm_settings_at(&path, "  sk-test  ", "", "").unwrap();

    assert!(status.llm.configured);
    assert_eq!(status.llm.base_url, crate::run::DEFAULT_BASE_URL);
    assert_eq!(status.llm.model, crate::run::DEFAULT_MODEL);
    let text = read(&path);
    assert!(text.contains("api_key = \"sk-test\""), "{text}");
    assert!(!text.contains("base_url"), "空值不写，回落缺省: {text}");
    assert!(!text.contains("model"), "空值不写，回落缺省: {text}");
}

#[test]
fn empty_key_keeps_existing_and_empty_fields_remove() {
    let path = temp_file("llm-keep");
    std::fs::write(
        &path,
        "api_key = \"sk-old\"\nbase_url = \"http://old\"\nmodel = \"m-old\"\n",
    )
    .unwrap();

    let status = save_llm_settings_at(&path, "", "http://new", "").unwrap();
    assert!(status.llm.configured);
    assert_eq!(status.llm.base_url, "http://new");
    assert_eq!(status.llm.model, crate::run::DEFAULT_MODEL);
    let text = read(&path);
    assert!(
        text.contains("api_key = \"sk-old\""),
        "空 key 保持原值: {text}"
    );
    assert!(text.contains("base_url = \"http://new\""));
    assert!(!text.contains("model ="), "空模型删除字段: {text}");
}

#[test]
fn missing_key_without_existing_is_an_error() {
    let path = temp_file("llm-no-key");
    let error = save_llm_settings_at(&path, "", "", "").unwrap_err();
    assert!(error.contains("API Key"), "{error}");
    assert!(!path.exists(), "报错不落盘");
}

#[test]
fn comments_and_other_tables_survive_llm_save() {
    let path = temp_file("llm-preserve");
    std::fs::write(
        &path,
        "# 手写注释\napi_key = \"sk-old\"\n\n[search]\nbackend = \"searxng\"\nbase_url = \"http://127.0.0.1:8080\"\n",
    )
    .unwrap();

    save_llm_settings_at(&path, "sk-new", "", "m-new").unwrap();
    let text = read(&path);
    assert!(text.contains("# 手写注释"), "注释保留: {text}");
    assert!(text.contains("[search]"), "其他表保留: {text}");
    assert!(text.contains("backend = \"searxng\""), "{text}");
    assert!(text.contains("model = \"m-new\""), "{text}");
}

#[test]
fn corrupt_file_needs_key_and_backs_up() {
    let path = temp_file("llm-corrupt");
    std::fs::write(&path, "this is not = [toml").unwrap();

    let error = save_llm_settings_at(&path, "", "", "").unwrap_err();
    assert!(error.contains("请填写 API Key"), "{error}");
    assert!(!path.with_extension("toml.bak").exists(), "没填 key 不备份");

    save_llm_settings_at(&path, "sk-new", "", "").unwrap();
    assert!(
        path.with_extension("toml.bak").exists(),
        "填了 key 备份坏文件"
    );
    assert!(read(&path).contains("api_key = \"sk-new\""));
}

#[cfg(unix)]
#[test]
fn saved_file_is_owner_only() {
    use std::os::unix::fs::PermissionsExt;

    let path = temp_file("llm-perms");
    save_llm_settings_at(&path, "sk-test", "", "").unwrap();
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn save_search_single_key_and_off_removes_table() {
    let path = temp_file("search-single");
    let config = search_config(SearchBackend::Tavily, "", &["tvly-a"], 8);
    let status = save_search_settings_at(&path, Some(&config)).unwrap();

    let summary = status.search.unwrap().expect("检索已启用");
    assert_eq!(summary.backend, "tavily");
    assert_eq!(summary.key_count, 1);
    assert_eq!(summary.max_results, 8);
    let text = read(&path);
    assert!(text.contains("backend = \"tavily\""), "{text}");
    assert!(text.contains("api_key = \"tvly-a\""), "{text}");
    assert!(!text.contains("api_keys"), "单 key 不写列表: {text}");
    assert!(!text.contains("base_url"), "缺省端点不写: {text}");

    let status = save_search_settings_at(&path, None).unwrap();
    assert!(status.search.unwrap().is_none());
    assert!(!read(&path).contains("[search]"));
}

#[test]
fn save_search_multi_keys_custom_base_and_clamped_results() {
    let path = temp_file("search-multi");
    let config = search_config(
        SearchBackend::Tavily,
        "https://example.com/",
        &["tvly-a", "tvly-a", " tvly-b ", ""],
        999,
    );
    let status = save_search_settings_at(&path, Some(&config)).unwrap();
    let summary = status.search.unwrap().expect("检索已启用");
    assert_eq!(summary.base_url, "https://example.com", "尾斜杠去掉");
    assert_eq!(summary.key_count, 2, "去空去重");
    assert_eq!(summary.max_results, crate::run::MAX_RESULTS);
    let text = read(&path);
    assert!(
        text.contains("api_keys = [\"tvly-a\", \"tvly-b\"]"),
        "{text}"
    );
}

#[test]
fn switching_backend_clears_stale_fields() {
    let path = temp_file("search-switch");
    let tavily = search_config(SearchBackend::Tavily, "https://example.com", &["tvly-a"], 8);
    save_search_settings_at(&path, Some(&tavily)).unwrap();

    let searxng = search_config(SearchBackend::Searxng, "http://127.0.0.1:8080", &[], 5);
    let status = save_search_settings_at(&path, Some(&searxng)).unwrap();
    let summary = status.search.unwrap().expect("检索已启用");
    assert_eq!(summary.backend, "searxng");
    assert_eq!(summary.key_count, 0);
    let text = read(&path);
    assert!(!text.contains("api_key"), "切到 searxng 清掉 key: {text}");
    assert!(!text.contains("api_keys"), "{text}");
    assert!(
        text.contains("base_url = \"http://127.0.0.1:8080\""),
        "{text}"
    );
}

#[test]
fn save_search_rejects_invalid_config_without_writing() {
    let path = temp_file("search-invalid");
    let searxng = search_config(SearchBackend::Searxng, "  ", &[], 8);
    let error = save_search_settings_at(&path, Some(&searxng)).unwrap_err();
    assert!(error.contains("实例地址"), "{error}");
    assert!(!path.exists(), "校验失败不落盘");

    let tavily = search_config(SearchBackend::Tavily, "", &[], 8);
    let error = save_search_settings_at(&path, Some(&tavily)).unwrap_err();
    assert!(error.contains("API Key"), "{error}");
}

#[test]
fn save_browser_round_trip_and_off() {
    let path = temp_file("browser");
    let config = RenderConfig {
        executable: Some(PathBuf::from("/usr/bin/chromium")),
        timeout_secs: 1000,
    };
    let status = save_browser_settings_at(&path, Some(&config)).unwrap();
    let summary = status.browser.unwrap().expect("渲染已启用");
    assert_eq!(summary.executable.as_deref(), Some("/usr/bin/chromium"));
    assert_eq!(
        summary.timeout_secs,
        ariadne_agent::tools::web::render::MAX_TIMEOUT_SECS
    );
    assert!(read(&path).contains("executable = \"/usr/bin/chromium\""));

    let auto = RenderConfig {
        executable: Some(PathBuf::from("   ")),
        timeout_secs: 1,
    };
    let status = save_browser_settings_at(&path, Some(&auto)).unwrap();
    let summary = status.browser.unwrap().expect("渲染已启用");
    assert!(summary.executable.is_none(), "空白路径 = 自动探测");
    assert_eq!(
        summary.timeout_secs,
        ariadne_agent::tools::web::render::MIN_TIMEOUT_SECS
    );
    assert!(!read(&path).contains("executable"));

    let status = save_browser_settings_at(&path, None).unwrap();
    assert!(status.browser.unwrap().is_none());
    assert!(!read(&path).contains("[browser]"));
}

#[test]
fn status_reports_bad_search_section_instead_of_off() {
    let path = temp_file("status-bad-search");
    std::fs::write(
        &path,
        "api_key = \"sk-x\"\n\n[search]\nbackend = \"bing\"\n",
    )
    .unwrap();
    let status = settings_status_at(&path).unwrap();
    assert!(status.llm.configured);
    let error = status.search.expect_err("写错要报错，不是没配");
    assert!(error.contains("backend"), "{error}");
}

#[test]
fn status_of_missing_file_is_unconfigured() {
    let path = temp_file("status-missing");
    let status = settings_status_at(&path).unwrap();
    assert!(!status.config_exists);
    assert!(!status.llm.configured);
    assert_eq!(status.llm.base_url, crate::run::DEFAULT_BASE_URL);
    assert!(status.search.unwrap().is_none());
    assert!(status.browser.unwrap().is_none());
}

#[test]
fn candidates_start_at_repo_root_and_end_at_app_data() {
    let candidates = config_candidates();
    assert_eq!(candidates.len(), 3);
    assert_eq!(
        candidates[0],
        PathBuf::from(crate::run::DEFAULT_CONFIG_FILE)
    );
    assert_eq!(
        candidates[1],
        PathBuf::from("..").join(crate::run::DEFAULT_CONFIG_FILE)
    );
    assert!(candidates[2].ends_with(crate::run::DEFAULT_CONFIG_FILE));
}
