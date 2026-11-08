//! 启动装配与全局生命周期：插件注册、状态注入、托盘创建、事件循环。

use tauri::{AppHandle, Builder, Manager, RunEvent};
use tauri_plugin_log::{Target, TargetKind};

/// 装配插件与 setup 钩子。
pub fn configure(builder: Builder<tauri::Wry>) -> Builder<tauri::Wry> {
    let builder = builder
        .plugin(tauri_plugin_opener::init())
        // 新建课程时选择参考资料（原生文件选择框）。
        .plugin(tauri_plugin_dialog::init());

    let builder = builder.plugin(
        tauri_plugin_log::Builder::new()
            .targets([
                // 输出到控制台
                Target::new(TargetKind::Stdout),
                // 输出到前端控制台
                Target::new(TargetKind::Webview),
                // 输出到日志文件
                Target::new(TargetKind::Folder {
                    path: dirs::data_dir()
                        .unwrap_or_default()
                        .join("ariadne")
                        .join("logs"),
                    file_name: Some("app".into()),
                }),
            ])
            .level(log::LevelFilter::Info)
            .build(),
    );

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let builder = {
        use tauri_plugin_autostart::MacosLauncher;
        builder.plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ))
    };

    builder.setup(|app| {
        app.manage(crate::app::state::AppState::default());
        crate::app::handle::Handle::global().init(app.handle().clone());
        let _ = crate::app::tray::create_tray_icon(app, false);

        // 启动即显示主窗口。模板是「托盘优先」：tauri.conf.json 的 windows 为空、
        // 只有点托盘才 toggle_window，启动后没有窗口。Ariadne 是知识浏览器，
        // 启动无窗口等于没启动。
        let main = crate::shell::window::schema::WindowType::Main;
        crate::shell::window::manager::Manager::global().show_window(main, None);
        // 窗口就绪后再挂监听（原来在窗口不存在时调用，等于空转）
        crate::shell::lightweight::add_window_listeners(main);

        Ok(())
    })
}

/// 全局事件处理：关闭即隐藏（配合轻量模式），无退出码时不真退出。
pub fn app_event_handle(app_handle: &AppHandle, event: RunEvent) {
    match event {
        tauri::RunEvent::Ready | tauri::RunEvent::Resumed => {}
        tauri::RunEvent::ExitRequested { api, code, .. } => {
            if code.is_none() {
                api.prevent_exit();
            }
        }
        tauri::RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::CloseRequested { api, .. },
            ..
        } => {
            api.prevent_close();
            if let Some(window) = app_handle.get_webview_window(&label) {
                let _ = window.hide();
            }
        }
        _ => {}
    }
}
