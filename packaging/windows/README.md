# Windows 安装

包是一个 NSIS 安装程序（`ariadne-<版本>-windows-x86_64-setup.exe`），按用户安装、不需要管理员权限：

- 默认目录：`%LOCALAPPDATA%\Programs\Ariadne`（可改）；
- 开始菜单创建「Ariadne」与「Uninstall Ariadne」；
- 控制面板「应用」里能看到 Ariadne，可卸载；
- 卸载**不会**删除用户数据（`%APPDATA%\ariadne`：状态库 / 会话 / 配置）。

程序未签名，SmartScreen 可能提示「Windows 已保护你的电脑」：点「更多信息」→「仍要运行」。

首次启动后到侧栏底部「设置」填模型 key。
可选外部程序：Chromium 系浏览器（网页渲染）、`tesseract`（OCR）、`yt-dlp`（视频字幕）。

CLI（`ariadne.exe`）装在同一个目录里，需要时把该目录加进 `PATH` 或用完整路径调用。
