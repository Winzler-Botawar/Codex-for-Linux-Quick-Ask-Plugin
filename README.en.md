# Quick Ask for Codex on Linux

[中文说明](README.md) · [Install from Winzler Plugins](#install-from-winzler-plugins)

Select text in Codex Desktop and click **What is this?** to open a draggable explanation. Ask follow-up questions in the same window or select text inside an answer to open another one. Answers stream as they arrive, and bundled KaTeX renders formulas locally.

## Official ChatGPT desktop app on Linux X11

For `/usr/lib/chatgpt/ChatGPT` on X11, run `bash install.sh --desktop` from the plugin directory. This is the default on supported X11 installs. Requires Python 3 with PyGObject, GTK 3, Wnck 3, WebKit2GTK 4.0 or 4.1, Node.js 22+, a signed-in Codex CLI and user systemd.

Select text and click **What is this?** for a brief first answer (up to 250 characters), or type a question in the expanding field below it. The plugin sets no length or sentence limit for custom questions or follow-ups. Enter or the arrow sends your question. Shift+Enter inserts a line break and Esc cancels. The seven-second timeout stops when you start editing.

Clicking the button or field reads the X11 PRIMARY selection. Only requesting an explanation or sending a question passes the selection, question and in-panel history through the CLI. The surrounding chat stays out of the request. Check `systemctl --user status quick-ask.service` or uninstall with `bash uninstall.sh`. No desktop restart or debugging port is required. Native Wayland is unsupported. The launcher hooks and HTTP diagnostics below apply only to legacy Codex Desktop.

## Before you install

- Use a Linux build of Codex Desktop with a `start.sh` launcher and support for `.codex-linux` hooks. The floating UI depends on these hooks.
- Install Git and a recent Codex CLI with `codex plugin` support. Sign in to the CLI. Use Node.js 22 or newer with built-in WebSocket support.
- The setup script enables a local Chromium debugging endpoint and adds startup and exit hooks. Review [install.sh](install.sh) before running it. Run it as your desktop user without sudo.
- The helper listens on `127.0.0.1:34891` by default. It passes selected text, nearby conversation context and follow-ups to Codex CLI, which can send them to your configured model provider. Avoid sensitive content.

## Install from Winzler Plugins

**1. Add the marketplace and install the plugin.** The plugin appears as **Codex Selection Explainer**.

```bash
codex plugin marketplace add Winzler-Botawar/Codex-for-Linux-Quick-Ask-Plugin
codex plugin add codex-selection-explainer@winzler-plugins
```

**2. Enable the floating UI.** Installing the plugin alone does not run the desktop setup script. For version 0.1.7, run the following in a terminal. For a different version, use the installed plugin root printed by the previous command.

```bash
cd "${CODEX_HOME:-$HOME/.codex}/plugins/cache/winzler-plugins/codex-selection-explainer/0.1.7" && bash install.sh
```

**3. Quit Codex Desktop completely**, including the tray process, and reopen it. Select text in a conversation and click the explanation button.

## Alternative installation from source

To set up the floating UI directly without registering the marketplace, run these commands and restart the app as above.

```bash
git clone https://github.com/Winzler-Botawar/Codex-for-Linux-Quick-Ask-Plugin.git
cd Codex-for-Linux-Quick-Ask-Plugin
bash install.sh
```

For a custom desktop location, set `CODEX_DESKTOP_APP_DIR` to the directory containing `start.sh` when running either installer. If the CLI is outside your PATH, set `CODEX_CLI_PATH` to its absolute path on first install. For an existing installation, edit `codexPath` in `~/.local/share/codex-selection-explainer/config.json`.

## Check the installation

```bash
curl http://127.0.0.1:34891/health
tail -n 50 ~/.local/share/codex-selection-explainer/helper.log
```

Look for `"ok":true` in the health response and `Injected renderer into` in the log. If the helper responds but the button is missing, check the desktop path and restart from the Linux launcher.

## Update or uninstall

For marketplace updates, run `codex plugin marketplace upgrade winzler-plugins`, repeat the plugin installation command and run `bash install.sh` from the updated plugin root. For source installs, run `git pull --ff-only` and `bash install.sh` in the clone. Restart the desktop app.

To uninstall, run `bash uninstall.sh` from the installed plugin root or the clone **before** removing the plugin. Use the same custom desktop path if applicable. For marketplace installs, then run `codex plugin remove codex-selection-explainer@winzler-plugins`. Restart the app. The helper files and settings remain unless you explicitly run `bash uninstall.sh --purge`.

[MIT license](LICENSE) · [KaTeX license](vendor/katex/LICENSE)
