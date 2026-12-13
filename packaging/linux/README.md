# Linux 安装（通用包）

发布包里的文件：

- `ariadne-gpui` —— 桌面端二进制（CLI 是另一个包里的 `ariadne`）
- `io.github.Yoak3n.Ariadne.desktop` —— 桌面项（`Exec=ariadne-gpui`，`StartupWMClass` 与程序里的 app id 对齐）
- `io.github.Yoak3n.Ariadne.svg` —— 图标（占位图，后续可换）

装到用户目录（不需要 root）：

```bash
install -Dm755 ariadne-gpui ~/.local/bin/ariadne-gpui
install -Dm644 io.github.Yoak3n.Ariadne.desktop ~/.local/share/applications/
install -Dm644 io.github.Yoak3n.Ariadne.svg ~/.local/share/icons/hicolor/scalable/apps/
update-desktop-database ~/.local/share/applications 2>/dev/null || true
```

确保 `~/.local/bin` 在 `PATH` 里。首次启动后到侧栏底部「设置」填模型 key（写到应用数据目录的
`ariadne.local.toml`，Unix 上权限 0600）。

运行期依赖（由发行版提供）：`libxkbcommon`、`libxcb`、`libwayland-client`、`libEGL`/`libvulkan`
（Mesa）、`libzstd`、`libbrotli`。OpenSSL 是**静态链入**的（`openssl-sys` 的 vendored 特性），
不依赖目标机的 libssl 版本。可选：Chromium 系浏览器（网页渲染）、`tesseract`（OCR）、
`yt-dlp`（视频字幕）。
