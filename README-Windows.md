# Quick Ask Desktop · Windows x64

基于上游 `quick-ask-desktop` 分支的 0.1.7 版（`d53c3f0`），保留原有 Rust、Tauri 2、React 和 TypeScript 界面，在 Windows 上使用 Win32、UI Automation 和 WebView2。许可见 `LICENSE`。

## 安装版与便携版

**安装版** · 双击 `QuickAsk-Windows-x64-Setup.exe`。程序安装到当前用户的 `%LOCALAPPDATA%\Programs\Quick Ask`，添加开始菜单入口、可选桌面快捷方式及系统卸载记录。升级前请从托盘退出旧版，然后再次运行安装包。安装包和 Quick Ask 主程序均未签名，请在运行前核对来源。

安装程序和安装后的应用每次启动时都会先检查 Microsoft Edge WebView2。已有运行时时直接使用。缺失时自动运行内置的微软签名安装引导程序，**需要联网下载 WebView2**。安装后会再次检测。遇到网络或组织策略限制时，按提示重试，或自行安装 Microsoft Edge WebView2 Runtime 后再运行。安装版没有捆绑完整离线运行时。

**便携版** · 解压 `QuickAsk-Windows-x64.zip`，双击 `QuickAsk.exe`。便携版使用已有的 WebView2，缺失时需手动准备。

两个版本均面向 Windows 10 / 11 x64，应用本身无需安装 Rust、Python 或 Node.js。**不会自动安装 Codex CLI 或为它安装依赖，也不会自动登录。** 没有 CLI 时可直接选择「兼容接口」或「Quick Ask 中转站」。

## 开始使用

1. 启动 Quick Ask，首次运行会打开设置。
2. 默认使用已登录的本机 **Codex CLI**。可以留空模型名称，沿用 CLI 默认配置。也可以选择「兼容接口」或「Quick Ask 中转站」。更改后点击「保存设置」。
3. 关闭设置窗口，程序会留在系统托盘。按 **Shift + Win + Q**，光标旁将出现问号。若组合键已被占用，在「快捷键」中改成其他组合，如 **Ctrl + Alt + Q**，也可以从托盘选择「快速提问」。
4. 选取内容后，点「预览选区」检查文字或图片。点「这是什么？」让模型简要解释，或输入问题后按 Enter 发送。Shift + Enter 换行。可以停止生成、继续追问，或选中回答中的文字另开浮窗。

| 问号出现后的操作 | 结果 |
| --- | --- |
| 在工字形光标处拖选文字 | 读取本次选中的文字。程序不模拟复制，也不读取剪贴板 |
| 单击按钮、图标等控件 | 优先根据控件边界截取图片。无法获取时尝试识别局部轮廓 |
| 从非文字区域拖动 | 实时显示框线和像素尺寸，松开鼠标后截图 |
| 按住 Ctrl 再拖动 | 强制框选截图，也适用于可选文字、自绘界面和远程桌面图像 |
| Esc 或鼠标右键 | 取消选取。浮窗中按 Esc 可关闭窗口 |

一次快捷键只处理一次成功选取。未识别到文字或控件时，可以在问号再次出现后按住 Ctrl 框选。等待选取约 60 秒后自动取消。普通划词、复制不会触发提问。

## 模型与隐私

- 程序在首次使用 Codex CLI 提问时依次探测 PATH、桌面客户端的本地安装目录以及常见的 npm 目录。它通过 `codex app-server` 使用独立的只读临时会话。若提示找不到 CLI，请检查 `codex --version` 是否能运行及本机登录状态，修改 PATH 后重新启动程序。
- 兼容接口使用 Chat Completions 协议。可填以 `/v1` 结尾的地址或完整接口地址。外部接口要求 HTTPS，本机服务可用 `http://127.0.0.1:11434/v1` 等回环地址。可选择或手动填写模型。截图需要支持图片输入的模型。中转站沿用原项目的账户与服务。
- 选取和预览不会发起模型提问。点击发送或「这是什么？」后，选区、问题、勾选的附件和最近最多 6 轮问答会发给当前浮窗对应的模型服务。不同服务可能产生费用。模型列表、账户登录等操作会连接相应服务。
- Windows 版默认关闭「取景与隐私 → 获取附近上下文」。开启后，划词和点选会尝试读取附近文字或控件说明。**框选时会默认附上起点所在显示器的整屏图**，其中可能包含其他窗口或通知。可在发送前取消「附上整屏」。划词和点选控件不会附加整屏。Windows 版不读取本地 Codex 聊天数据库。
- 多显示器框选以拖动起点所在屏幕为界，单张图片长边最多 2048 像素。Codex CLI 使用临时 PNG 文件，正常结束请求后清理。受保护画面可能为空白。自绘控件或以更高权限运行的应用可能无法提供文字选区，请改用手动框选并在发送前核对范围。
- 设置位于 `%LOCALAPPDATA%\quick-ask-desktop\settings.json`，中转站账户位于同目录下的 `new-api.json`。保存的兼容接口密钥和中转站桌面密钥使用当前 Windows 用户的 DPAPI 加密。跨用户复制这些文件后需要重新输入密钥或登录。
- 「通用 → 登录桌面后自动启动」默认关闭。开启后会在当前用户的 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下写入 `QuickAskDesktop`。安装版请在系统「设置 → 应用」中卸载 Quick Ask。卸载时会移除指向安装版的登录启动项，保留用户设置和共享的 WebView2。移除便携版前请先关闭自启动并保存，再从托盘退出并删除便携版文件。

## 命令行

双击程序等同于 `--settings`。同一用户会话内，后续命令会交给已运行的实例。

~~~powershell
.\QuickAsk.exe --settings
.\QuickAsk.exe --tray
.\QuickAsk.exe --ask
.\QuickAsk.exe --quit
~~~

## 从源码构建

准备 Windows x64 的 Rust 稳定版（`x86_64-pc-windows-msvc`）、Visual Studio C++ 桌面开发工具和 Windows SDK、Node.js 22.12 或更新版本、npm。运行时需要 WebView2。进入源码根目录，在 PowerShell 中执行以下命令。

~~~powershell
.\scripts\build-windows.ps1
~~~

脚本按锁文件安装前端依赖、编译界面、运行 Rust 测试并构建 release。输出在 `dist-windows\`，包含 `QuickAsk.exe`、本文档和许可证。可用 `-OutputDirectory` 指定目录。已执行过 `npm ci` 且锁文件未变时可加 `-SkipInstall`。原有 Linux 构建入口保留在 `scripts/build.sh`。

要生成安装版，在相同环境中运行以下命令。

~~~powershell
.\scripts\build-windows-setup.ps1
~~~

输出为 `dist-windows\QuickAsk-Windows-x64-Setup.exe`。脚本按需下载 NSIS 编译器以及 WebView2 Evergreen 引导程序，在构建前校验 NSIS 压缩包的 SHA-256 和微软的 Authenticode 签名。下载缓存位于 `dist-windows\setup-tools`，可用 `-CacheDirectory` 修改。安装版启用 `webview2-bootstrapper` 特性。`scripts/windows/QuickAsk.nsi` 使用同一份主程序的 `--ensure-webview2` 模式准备运行时，这个模式不会打开设置、启动托盘或调用 CLI。

Windows 原生代码位于 `src-tauri/src/win/`。可在具备 Python、pywin32 和 Pillow 的独立、已解锁测试桌面运行交互测试。测试需要临时移动鼠标、发送快捷键并创建测试窗口，请在这段时间让出鼠标和键盘。它使用独立配置、合成控件及本机回环模拟接口。

~~~powershell
python -X utf8 tests/windows.py .\dist-windows\QuickAsk.exe
~~~

可单独验证已安装的 Codex CLI 能否完成初始化。此命令不提交问题。不要直接运行所有忽略的测试，原项目的 `live_codex_roundtrip` 会向实际模型提交问题。

~~~powershell
cargo test --release --locked --manifest-path src-tauri/Cargo.toml windows_cli_handshake -- --ignored
~~~
