# Quick Ask Desktop

Linux X11 原型 0.1.3 · Rust、Tauri 2、React 和 TypeScript

按 **Shift + Win + Q**，原生光标右上角会出现一个小问号。像平时一样拖动选中文字，或单击按钮、图标等控件。松开鼠标后，提问浮窗出现在旁边。Win 对应 Linux 的 Super 键。

## 使用

| 操作 | 功能 |
| --- | --- |
| Shift + Win + Q | 进入点选模式。原生箭头、手形和文字光标保持原有大小，移动时没有选取框 |
| Shift + Win + A | 冻结鼠标所在的屏幕，适合框选瞬间变化的内容 |
| 托盘中的「使用已选文字」 | 读取当前应用的 X11 PRIMARY 选区。无可用选区时进入截图模式 |
| 在文字上拖动 | 使用原应用的文字高亮，松手后读取这次划选的新文字 |
| 单击控件 | 查询鼠标所在的控件并预览其截图。未识别到目标时，可改用截图提问 |
| Esc | 取消选取或关闭当前窗口。选取时也可用鼠标右键取消 |
| Enter、Shift + Enter | 发送自定义问题、输入换行 |
| 点击「这是什么？」 | 请求在 250 字内解释首个问题。自定义问题和后续追问不带这个篇幅要求 |
| 选中回答中的文字 | 从当前回答继续打开独立浮窗 |

浮窗上方是「这是什么？」按钮，下方输入框宽度为按钮的三倍，输入多行文字时自动增高。点击「预览选区」可以检查图片或文字，再点「已附上下文」查看或取消附加内容。原文、截图和模型来源固定在当前浮窗内。点击截图可以展开预览。点方形停止按钮会停止显示回答，远程服务可能继续处理已经收到的请求。

设置窗口关闭后应用留在托盘。点击托盘菜单的「模型与设置」可以修改模型、快捷键、划词自动弹出、上下文读取和登录自启动。默认关闭自动弹出和自启动。重新打开应用也能进入设置。

## 模型

默认使用已登录的本机 Codex CLI，通过 app-server 创建只读临时对话。可在「模型来源」中指定模型，留空时使用 CLI 默认值。应用在首次提问时按顺序尝试 PATH、用户安装目录和 nvm 中的 Codex，并让每个 CLI 优先使用同目录的 Node.js。启动失败时自动尝试下一份安装，本次运行优先复用已成功初始化的 CLI。只有初始化成功后才会提交选区和问题。提交后即使断开也不会自动重复发送。

选择「兼容接口」即可填写 OpenAI Chat Completions 格式的服务地址、模型 ID 和密钥。服务地址可填写以 /v1 结尾的基础地址，或完整的 /chat/completions 接口。支持 JSON 或 SSE 响应，外部服务需要 HTTPS。连接本机 Ollama 时可以选择对应预设并填写已安装的模型名。截图提问需要模型支持图片。

保存设置只影响新开的提问窗口。密钥默认保存到当前进程退出为止。选择本地保存会将密钥以明文写入仅当前用户可读的设置文件。变更地址时请重新输入密钥。

## 安装和启动

预编译包面向 x86_64 的 Linux 桌面，在 Ubuntu 22.04 GNOME X11 上测试。需要 GTK 3、WebKitGTK 4.1、Ayatana AppIndicator 和可显示托盘图标的桌面环境。原生 Wayland 未适配。在解压目录内运行以下命令即可安装到当前用户账号。

```bash
bash install.sh
"$HOME/.local/bin/quick-ask-desktop" --tray
```

从应用列表搜索 Quick Ask 打开设置。也可以通过命令行操作同一个实例。

```bash
quick-ask-desktop --settings
quick-ask-desktop --ask
quick-ask-desktop --text
quick-ask-desktop --capture
quick-ask-desktop --quit
```

在 GNOME 上，应用运行期间向系统快捷键服务注册「Quick Ask · 选取元素」和「Quick Ask · 截图提问」。从托盘正常退出或使用 `--quit` 后移除这两项。应用不会修改输入法的 Shift 设置。其他 X11 桌面直接使用 X11 组合键。

更新时先退出旧实例，再安装并启动新版。若使用旧的 Codex 划词插件，它仍可在 ChatGPT 内独立自动弹出。临时停用旧入口可用 `systemctl --user stop quick-ask.service`，恢复请用 `systemctl --user start quick-ask.service`。

## 选区和隐私

- Q 模式下，文字拖选由原应用处理。松手后仅使用本次操作产生的新 X11 PRIMARY 选区，不复用旧选区。还可以从托盘选用「使用已选文字」、运行 `--text` 或开启划词自动弹出。自动弹出默认关闭。选择和预览本身不发送模型请求。
- Q 模式移动时不截图。点选控件后优先获取该控件的边界。应用没有提供控件信息时，程序会在内存中分析点击处附近的画面，尝试按图标、标签或按钮轮廓裁剪。无法确定目标时不生成固定大小的截图。非文字区域也可以按住拖动，直接截取起止点之间的范围。
- A 模式在内存中冻结鼠标所在屏幕，开始拖动后才显示手动选区。两种模式都只将预览中的图片随问题发送。长边超过 2048 像素时等比缩小。Codex CLI 需要本地图片路径，应用会在私有临时目录内生成 PNG，正常结束请求后清理。
- 当开启上下文读取时，应用使用内嵌的可选 Python 辅助脚本和系统的 AT-SPI 接口尝试读取鼠标所在应用提供的控件名称和描述，或在文字提问时读取附近文字。依赖 /usr/bin/python3、python3-gi 和 gir1.2-atspi-2.0。应用不会更改桌面无障碍开关。自绘控件或不提供 X11 文字选区的应用可能无法准确识别，可按 **Shift + Win + A** 手动选择范围。
- 对官方 ChatGPT Linux 客户端，还会尝试只读匹配当前账号当前本地 Codex 对话最近的 16 MiB 记录。重复出现的词优先使用最近匹配。匹配失败时保留选区。该能力沿用旧插件的选区匹配代码。
- 发送时会将选区或图片、问题、勾选的上下文和最近最多 6 轮问答交给所选模型。请在发送前检查敏感信息。关闭附加上下文不会删除已经发送给提供方的内容。
- 单实例控制套接字和设置保存在 `~/.config/quick-ask-desktop/`（遵循 XDG_CONFIG_HOME）。如果托盘不可见，可直接运行设置命令。若有快捷键冲突，进入快捷键页选择新的组合并保存。

## 从源码构建

需要稳定版 Rust（建议 1.89 或更新）、Node.js 22.12 或更新、npm、C 编译器和 pkg-config。Ubuntu 还需要 libgtk-3-dev、libwebkit2gtk-4.1-dev、libayatana-appindicator3-dev、librsvg2-dev、libxdo-dev 等开发包。有本地开发包目录时可将 QUICK_ASK_SDK 设为包含 usr 的绝对路径。

```bash
npm ci
bash scripts/build.sh
bash install.sh
```

构建脚本同时运行 Rust 单元测试。可运行 `bash tests/desktop.sh` 在临时 Xvfb、Openbox 和独立 D-Bus 会话中验证默认快捷键、模型协议、窗口和改键功能，依赖 Xvfb、Openbox、XTest、Python GTK 3 及 AT-SPI，测试模型只使用本地模拟服务。另可使用 `bash tests/desktop.sh --gnome` 在隔离的 GNOME Shell、dconf、Fcitx5 拼音环境中验证两种按键顺序、输入法状态和退出时的快捷键清理。前端放在 src，Rust、截图和系统接口位于 src-tauri/src。

## 卸载

先在设置中关闭登录自启动并从托盘退出。删除 `~/.local/bin/quick-ask-desktop`、`~/.local/share/applications/quick-ask-desktop.desktop` 和 `~/.local/share/icons/hicolor/128x128/apps/quick-ask-desktop.png`。如不再需要，可自行移除设置目录和 `~/.config/autostart/quick-ask-desktop.desktop`。自定义了 XDG_DATA_HOME 或 XDG_CONFIG_HOME 时使用对应路径。
