# macOS 安装

包内容：`Ariadne.app`（桌面端）、`ariadne`（CLI）、本说明。

把 `Ariadne.app` 拖到「应用程序」即可；CLI 可以放到 `PATH` 里（例如 `/usr/local/bin`）。

包是 **ad-hoc 签名、未公证** 的：从浏览器下载后第一次打开会被 Gatekeeper 拦。任选其一放行：

- 右键 `Ariadne.app` → 打开 → 再点「打开」；
- 或终端执行：`xattr -dr com.apple.quarantine /Applications/Ariadne.app`

`ariadne` CLI 同样带 quarantine，首次运行前：`xattr -d com.apple.quarantine ariadne`

数据目录：`~/Library/Application Support/ariadne`。首次启动后到侧栏底部「设置」填模型 key。
可选外部程序：Chromium 系浏览器（网页渲染）、`tesseract`（OCR）、`yt-dlp`（视频字幕）。
