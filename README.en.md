# Quick Ask for Linux

[中文说明](README.md) · [Install](#install) · [Update](#update) · [Changelog](CHANGELOG.md)

**v0.1.8** lets you ask about selected text in ChatGPT or a compatible Codex Desktop build on Linux. Select a sentence, formula or code snippet, then click **What is this?** for a quick explanation or type your own question below the button.

![The What is this? button and a two-line question about group and phase velocity](assets/quick-ask-en.png)

| Action | Result |
| --- | --- |
| Click **What is this?** | The plugin asks the model to keep this first explanation within 250 characters. |
| Type your own question | The plugin sets no word, character or sentence limit on the reply, even if you type “What is this?” yourself. |
| Ask a follow-up at the bottom of the panel | The model receives recent exchanges from that panel. The first answer’s brevity instruction never applies to follow-ups. |
| Select text inside an answer | Open another panel while keeping the original answer visible. |

**With context** in the panel header means the model receives a source excerpt. Follow-ups keep that excerpt, and selecting text inside an answer carries the relevant part of the answer into the new panel. If you see **Selection only**, select a longer passage or add background in the question field.

The question field is three times as wide as the button. It grows to six lines, then scrolls. Press **Enter** or click the arrow to send, **Shift+Enter** to insert a line break, or **Esc** to cancel. Answers stream into the panel. Drag the title bar to move it. Bundled KaTeX renders inline and display math locally.

## Install

Install Git and Node.js 22 or newer, then sign in to Codex CLI. Check your setup with `node -v` and `codex login status`. Marketplace installation also requires a CLI that supports `codex plugin --help`.

### 1. Get the plugin

**From Winzler Plugins.** The marketplace lists this plugin as **Codex Selection Explainer**. Complete step 2 to enable the floating panel.

```bash
codex plugin marketplace add Winzler-Botawar/Codex-for-Linux-Quick-Ask-Plugin
codex plugin add codex-selection-explainer@winzler-plugins
cd "${CODEX_HOME:-$HOME/.codex}/plugins/cache/winzler-plugins/codex-selection-explainer/0.1.8"
```

Skip the first line if you already added the marketplace. If the CLI prints a different installation directory, use that directory for step 2.

**From source.** To use the panel without adding a marketplace, run these commands instead.

```bash
git clone https://github.com/Winzler-Botawar/Codex-for-Linux-Quick-Ask-Plugin.git
cd Codex-for-Linux-Quick-Ask-Plugin
```

### 2. Enable the panel for your client

From the directory you entered in step 1, review [install.sh](install.sh) and run the command for your client as your desktop user, without sudo.

#### Official ChatGPT desktop app on Linux X11

This mode supports `/usr/lib/chatgpt/ChatGPT`. Check that `echo "$XDG_SESSION_TYPE"` prints `x11`. It requires X11 PRIMARY selections and does not support native Wayland. You also need a systemd user session and PyGObject, PyCairo, GTK 3, Wnck 3 and WebKit2GTK 4.0 or 4.1 available to `/usr/bin/python3`.

```bash
bash install.sh --desktop
systemctl --user status quick-ask.service --no-pager
```

Once the service shows `active (running)`, select text in ChatGPT. **No app restart is needed.** The companion starts with your desktop session. Clicking away or pressing Esc dismisses the selection menu. It disappears after about seven seconds of inactivity. Clicking the question field stops the timer while you edit.

If the button does not appear, check that ChatGPT is the active window and inspect the service log.

```bash
journalctl --user -u quick-ask.service -n 50 --no-pager
```

#### Legacy Codex Desktop with Linux launcher hooks

This mode requires a Linux build with `start.sh` and `.codex-linux` hooks. The default directory is `~/.local/share/codex-desktop`. The installer automatically prefers the standalone companion when it detects the ChatGPT X11 setup above. Follow these steps only for the legacy launcher.

```bash
bash install.sh
```

For a custom installation directory, use `CODEX_DESKTOP_APP_DIR=/path/to/codex-desktop bash install.sh`. The script adds startup and exit hooks and loads the panel through a local Chromium debugging endpoint. Quit Codex Desktop completely, including the tray process, then reopen it from the launcher. The following checks apply only to the legacy client.

```bash
curl http://127.0.0.1:34891/health
tail -n 50 ~/.local/share/codex-selection-explainer/helper.log
```

Look for `"ok":true` in the health response and `Injected renderer into` in the log. If only the health check passes, verify the launcher directory and client version.

## Data and configuration

When you click the button or question field, the X11 companion reads the selection and checks the local Codex state database for the active account’s local chat. On submission, it searches the most recent 16 MiB of that chat’s local log, using the latest matching occurrence if a phrase repeats. A match includes up to 3,200 characters around the selection and excerpts from up to two preceding messages of up to 1,200 characters each. If local history is unavailable or formatting prevents a match, it uses the selection alone. It never searches other chats or requires a debugging port.

Legacy mode extracts nearby text and preceding messages from the relevant page area and keeps copies of CLI configuration and available authentication files in its local `codex-home/` directory. Both modes send the selection, question, available excerpts and recent panel history to your configured model provider through a temporary read-only Codex CLI session. Check the selection and surrounding text for sensitive information and keep the local runtime directory private.

Edit `~/.local/share/codex-selection-explainer/config.json` to set `codexPath` (absolute CLI path), `model`, `workspaceDir` and `timeoutMs` (backend default of 120000 ms). The panel has a separate 90-second request timeout. Model output limits and timeouts still apply to replies without a plugin length limit.

For a `Codex app-server error`, check `codex --version`, `codex login status` and `codexPath`. You can set `CODEX_CLI_PATH` on first install. After editing the configuration, run `systemctl --user restart quick-ask.service` on X11 or restart the legacy client.

## Update

For marketplace installs, run these commands, enter the new plugin directory printed by the CLI and repeat step 2.

```bash
codex plugin marketplace upgrade winzler-plugins
codex plugin add codex-selection-explainer@winzler-plugins
```

For source installs, run `git pull --ff-only` in the clone, then repeat step 2. Save any panel content you need before updating.

## Uninstall

Run the uninstaller from the installed plugin directory or source clone first. If you set a custom legacy desktop path, use the same `CODEX_DESKTOP_APP_DIR` for removal.

```bash
bash uninstall.sh
```

The default keeps local runtime files and settings. To remove them too, use `bash uninstall.sh --purge` instead. For marketplace installs, then run `codex plugin remove codex-selection-explainer@winzler-plugins`. Fully quit and restart the legacy Codex Desktop client if you used it.

[MIT license](LICENSE) · [KaTeX license](vendor/katex/LICENSE)
