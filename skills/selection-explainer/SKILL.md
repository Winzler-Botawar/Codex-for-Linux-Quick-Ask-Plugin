---
name: selection-explainer
description: "Manage and troubleshoot the Codex Selection Explainer local helper for ChatGPT on Linux X11 and legacy Codex Desktop. Use when the user asks to install, uninstall, start, stop, or check the floating selected-text explainer."
---

# Codex Selection Explainer

The ChatGPT X11 companion runs in a separate GTK window. Legacy Codex Desktop builds use a local Chromium debugging endpoint.
The Codex plugin manifest itself provides install metadata and instructions;
the actual floating UI is implemented by `src/renderer.js`, and the explanation
backend is implemented by `src/server.mjs`.

## Official ChatGPT on Linux X11

When the foreground application is /usr/lib/chatgpt/ChatGPT, use bash install.sh --desktop from the plugin root. The standalone panel receives the PRIMARY selection only when clicked. Check systemctl --user status quick-ask.service and journalctl --user -u quick-ask.service. No CDP, HTTP service or restart is required for this mode. The launcher hook instructions below apply only to legacy Codex Desktop.

## What it does

- Selecting text in Codex shows a small floating `这是什么？` button.
- Only the initial button-triggered answer asks for a brief explanation within 250 characters. Custom questions and follow-ups are unrestricted in length.
- Clicking the button opens a draggable explanation popup. Users can also click the growing question field beneath it and send their own first question with Enter or the arrow. Shift+Enter adds a line break.
- Clicking outside the panel keeps the answer open. Use the close button to dismiss it.
- Selecting text inside an explanation popup shows the same button and can open
  a new popup while the original popup remains visible.
- Each popup has its own follow-up input. Follow-up answers are appended to that
  popup and reuse its source excerpt and recent question-and-answer history.
- “已附上下文” (“With context”) indicates a source excerpt. On X11 the helper matches the selection in the active account's current local chat, using the most recent match. If the header says “仅选区” (“Selection only”), try selecting a longer sentence or adding context to the question. An unavailable local thread or a formatted selection may have no match. Never fall back to searching unrelated conversations.
- Inline and display LaTeX formulas are rendered locally with the bundled KaTeX
  assets; invalid formulas fall back to their original text.

## Legacy Codex Desktop installation

Run from the plugin source directory:

```bash
bash install.sh
```

The installer writes three files into the Codex Linux app runtime hook
directories:

- `.codex-linux/env.d/20-codex-selection-explainer`
- `.codex-linux/launcher.d/20-codex-selection-explainer`
- `.codex-linux/after-exit.d/20-codex-selection-explainer`

It also copies the helper to `~/.local/share/codex-selection-explainer/`.

After installing, fully quit Codex Desktop (including the tray process) and
start it again. The launcher then exposes the local CDP port and starts the
helper automatically.

## Legacy Codex Desktop troubleshooting

Check the helper log:

```bash
cat ~/.local/share/codex-selection-explainer/helper.log
```

Check the HTTP service:

```bash
curl http://127.0.0.1:34891/health
```

If the floating button does not appear, check the launcher log for the current
`--remote-debugging-port` value (the default is 9222), then restart Codex Desktop.
