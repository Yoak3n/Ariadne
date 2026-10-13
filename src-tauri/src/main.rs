// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // webkit2gtk 2.54.1（Arch 2026-10-08 滚动升级）的 DMABUF 渲染器在本机出白窗：
    // DOM 与网络都活着（无头 webkit 复现正常、dev server 有连接），就是画面画不出来。
    // 必须在 GTK/webkit 初始化（`ariadne_lib::run`）之前设置才生效。
    // 本应用不吃 GPU，关掉 DMABUF 渲染器无感知代价；webkit 修好后可移除。
    #[cfg(target_os = "linux")]
    std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    ariadne_lib::run()
}
