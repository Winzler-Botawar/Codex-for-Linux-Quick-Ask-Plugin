# Changelog

## 0.1.8 - 2026-12-26

- Include the matching passage and preceding messages for local X11 chats. Show whether the panel has source context.
- Keep the original excerpt for follow-ups and pass the relevant answer to nested panels.
- Anchor legacy desktop excerpts to the selected passage, including selections in the middle of long answers.

## 0.1.7 - 2026-12-26

- Add the Chinese question mark to “这是什么？” and reserve the brevity prompt for the first button-triggered answer.

## 0.1.6 - 2026-12-26

- Ask a custom question about selected text directly from the selection menu. The field grows to six lines.
- Keep the first question in follow-up history. Clear the selection menu when the user dismisses it.

## 0.1.5 - 2026-12-26

- Add a standalone X11 selection button and panel for the official ChatGPT Linux app.

## 0.1.4 - 2026-12-26

- Match the Codex theme and typography in the selection action, explanation panel and follow-up composer.
- Keep the panel on screen near window edges and show the latest follow-up when sent.

## 0.1.3 - 2026-09-11

- Reused the KaTeX stylesheet already bundled with Codex when it is available.
- Kept the bundled KaTeX stylesheet as a fallback for builds without native math CSS.
- Limited the bundled font sources to the installed `woff2` files.
- Fixed the launcher when `CODEX_MANAGED_NODE_RUNTIME_DIR` is unset.

## 0.1.2 - 2026-09-11

- Fixed formula rendering in Codex windows that still contain an older injected renderer.
- Added versioned in-page renderer upgrades that replace stale floating UI and styles.
- Added an explicit renderer version marker and compatible helper replacement.

## 0.1.1 - 2026-09-11

- Added local KaTeX rendering for inline and display formulas.
- Added formula parsing for `$...$`, `$$...$$`, `\(...\)`, and `\[...\]`.
- Added streaming-safe formula re-rendering and raw-text fallback for invalid formulas.
- Added bundled KaTeX assets and local font serving, with no runtime CDN dependency.
- Added per-window follow-up questions with streamed answers.

## 0.1.0 - 2026-08-27

- Added selected-text `这是什么` action for Codex Linux Desktop.
- Added draggable explanation windows that remain open until explicitly closed.
- Added recursive selection and explanation inside existing windows.
- Added multilingual UI and input-language-aware explanations.
- Added streaming output through `codex app-server --stdio`.
- Added local installation and uninstall scripts.
