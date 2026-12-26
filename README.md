# Quick Ask for Linux

[English](README.en.md) · [安装](#安装) · [更新](#更新) · [版本记录](CHANGELOG.md)

**v0.1.8** 支持在 Linux 上的 ChatGPT 或兼容的 Codex Desktop 中划词提问。选中一句话、一个公式或一段代码，点击 **这是什么？** 快速查看解释，或在按钮下方直接输入自己的问题。

![划词后出现的“这是什么？”按钮和两行自定义问题](assets/quick-ask-zh.png)

| 操作 | 效果 |
| --- | --- |
| 点击 **这是什么？** | 仅这次首答要求模型用 250 字以内简短解释。 |
| 在提问栏输入问题 | 直接回答你的问题。即使手动输入“这是什么？”，插件也不限制回答字数或句数。 |
| 在回答浮窗底部追问 | 沿用该浮窗的问答历史。所有追问都不受首答的精简要求限制。 |
| 在回答中再次划词 | 新开一个浮窗，保留原回答。 |

浮窗标题栏显示 **已附上下文** 时，模型会参考选区附近的原文和相关问答。追问沿用打开浮窗时的原文，在回答里再次划词也会带上该回答的片段。显示 **仅选区** 时，可以多选一句原文，或在提问栏补充背景。

提问栏宽度为按钮的 3 倍，随文字增高，超过 6 行后在栏内滚动。按 **Enter** 或点击箭头发送，**Shift+Enter** 换行，**Esc** 取消。回答逐步显示，可拖动标题栏移动浮窗。行内和独立公式由内置 KaTeX 在本地渲染。

## 安装

准备好 Git、Node.js 22 或更高版本，以及已登录的 Codex CLI。用 `node -v` 和 `codex login status` 检查环境。市场安装还需要 `codex plugin --help` 可用。

### 1. 获取插件

**通过 Winzler Plugins 安装**。插件在市场中的名称是 **Codex Selection Explainer**。添加市场后仍需执行第 2 步才能启用浮窗。

```bash
codex plugin marketplace add Winzler-Botawar/Codex-for-Linux-Quick-Ask-Plugin
codex plugin add codex-selection-explainer@winzler-plugins
cd "${CODEX_HOME:-$HOME/.codex}/plugins/cache/winzler-plugins/codex-selection-explainer/0.1.8"
```

如果已添加市场，请跳过第一行。若安装命令显示的插件目录与上面不同，请进入命令实际输出的目录。

**直接从源码安装**。如果只想使用浮窗，也可以跳过市场，改用以下两条命令。

```bash
git clone https://github.com/Winzler-Botawar/Codex-for-Linux-Quick-Ask-Plugin.git
cd Codex-for-Linux-Quick-Ask-Plugin
```

### 2. 按客户端启用浮窗

在上一步进入的目录中查看 [install.sh](install.sh)，以当前桌面用户身份运行对应命令，无需 sudo。

#### 官方 ChatGPT 桌面端（Linux X11）

适用于 `/usr/lib/chatgpt/ChatGPT`。运行 `echo "$XDG_SESSION_TYPE"` 应显示 `x11`。此模式依赖 X11 PRIMARY 选区，暂不支持原生 Wayland。还需 systemd 用户会话，以及可供 `/usr/bin/python3` 使用的 PyGObject、PyCairo、GTK 3、Wnck 3 和 WebKit2GTK 4.0 或 4.1。

```bash
bash install.sh --desktop
systemctl --user status quick-ask.service --no-pager
```

看到 `active (running)` 后即可划词，**无需重启 ChatGPT**。独立浮窗随桌面会话启动。取消选中或按 Esc 会收起入口。未操作时入口约 7 秒后消失，点击提问栏开始编辑后不会超时。

如果按钮没有出现，请确认当前窗口是 ChatGPT，并查看最近的服务日志。

```bash
journalctl --user -u quick-ask.service -n 50 --no-pager
```

#### 旧版 Codex Desktop（Linux 启动钩子）

需要带 `start.sh` 和 `.codex-linux` 钩子的 Linux 构建。默认目录为 `~/.local/share/codex-desktop`。脚本自动识别上述 ChatGPT X11 环境并优先选择独立浮窗。仅在使用旧版启动器时执行以下步骤。

```bash
bash install.sh
```

如安装位置不同，请使用 `CODEX_DESKTOP_APP_DIR=/path/to/codex-desktop bash install.sh`。脚本会添加启动和退出钩子，通过本机 Chromium 调试端点加载浮窗。完全退出 Codex Desktop（包括托盘进程），再从启动器打开。以下检查仅适用于旧版。

```bash
curl http://127.0.0.1:34891/health
tail -n 50 ~/.local/share/codex-selection-explainer/helper.log
```

健康检查应返回 `"ok":true`，日志中应出现 `Injected renderer into`。若只有健康检查通过，请确认启动器目录和应用版本。

## 数据与配置

点击按钮或提问栏时，X11 模式读取选中文字，并通过本地 Codex 状态库定位当前账号的本地会话。提交时，插件只在这条会话最近的 16 MiB 记录中匹配选区。匹配成功后，最多附上选区附近 3200 个字符和之前两条消息的摘录，每条最多 1200 个字符。同一词出现多次时优先采用最近的匹配。未保存到本地、排版差异较大或无法匹配时，仅使用选区，不会搜索其他会话。此模式无需调试端口。

旧版模式从选区所在的页面区域提取附近文字和前文，并在本地 `codex-home/` 中保存 CLI 配置及可用的认证文件副本。两种模式都会通过本机 Codex CLI 的只读临时会话，将选区、问题、可用的上下文和该浮窗的近期问答发送给配置的模型提供方。请注意选区和附近内容中的敏感信息，也不要分享本地运行目录。

配置文件为 `~/.local/share/codex-selection-explainer/config.json`。可设置 `codexPath`（CLI 绝对路径）、`model`、`workspaceDir` 和 `timeoutMs`（后台默认 120000 毫秒）。浮窗另有 90 秒请求超时。回答没有插件字数限制时，模型本身的输出限制和超时仍然适用。

如果出现 `Codex app-server error`，先检查 `codex --version`、`codex login status` 和 `codexPath`。首次安装可通过 `CODEX_CLI_PATH` 指定 CLI 路径。修改配置后，X11 模式可运行 `systemctl --user restart quick-ask.service`，旧版请重启客户端。

## 更新

市场用户运行下列命令，进入输出中的新版插件目录，再按第 2 步重新启用浮窗。

```bash
codex plugin marketplace upgrade winzler-plugins
codex plugin add codex-selection-explainer@winzler-plugins
```

源码用户在仓库目录执行 `git pull --ff-only`，再按第 2 步重新启用浮窗。更新前请保存需要保留的浮窗内容。

## 卸载

先在插件安装目录或源码目录运行卸载脚本。若自定义了旧版桌面路径，请同时设置原来的 `CODEX_DESKTOP_APP_DIR`。

```bash
bash uninstall.sh
```

默认保留本地运行文件和设置。若要一并删除，请改用 `bash uninstall.sh --purge`。市场用户随后运行 `codex plugin remove codex-selection-explainer@winzler-plugins`。旧版 Codex Desktop 还需完全退出并重启。

[MIT 许可证](LICENSE) · [KaTeX 许可证](vendor/katex/LICENSE)
