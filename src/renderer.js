(() => {
  const RENDERER_VERSION = "__RENDERER_VERSION__";
  if (window.__codexSelectionExplainerVersion === RENDERER_VERSION) {
    return;
  }

  // Replace an older renderer in the already-open window without requiring a
  // full application restart. Old anonymous event handlers are harmless once
  // this renderer's later-registered handlers remove their stale UI elements.
  document.querySelectorAll(
    "#codex-selection-explainer-action-group, #codex-selection-explainer-action, .codex-selection-explainer-window",
  ).forEach((element) => element.remove());
  document.querySelectorAll("style").forEach((styleElement) => {
    const content = styleElement.textContent || "";
    if (
      styleElement.dataset.codexSelectionExplainer
      || content.includes(".codex-selection-explainer-window")
    ) {
      styleElement.remove();
    }
  });

  window.__codexSelectionExplainerInjected = true;
  window.__codexSelectionExplainerVersion = RENDERER_VERSION;

  const BUTTON_ID = "codex-selection-explainer-action";
  const GROUP_ID = BUTTON_ID + "-group";
  const WINDOW_CLASS = "codex-selection-explainer-window";
  const MAX_SELECTION_LENGTH = 12000;
  const MAX_CONTEXT_LENGTH = 4800;
  const MAX_NEARBY_LENGTH = 4000;
  const MAX_WINDOWS = 12;
  const REQUEST_TIMEOUT_MS = 90000;
  const MAX_FOLLOWUP_LENGTH = 2000;
  const APP_LANGUAGE = "__APP_LANGUAGE__";
  const KATEX_CSS = "__KATEX_CSS__";
  const katex = globalThis.katex;
  const UI_STRINGS = {
    zh: {
      withContext: "已附上下文",
      selectionOnly: "仅选区",
      questionHint: "针对选中文字提问…",
      action: "这是什么？",
      title: "这是什么？",
      loading: "解释中…",
      followupPlaceholder: "继续追问…",
      ask: "发送",
      asking: "回答中…",
      errorPrefix: "解释失败：",
      timeout: "解释请求超时",
      close: "关闭",
    },
    en: {
      withContext: "With context",
      selectionOnly: "Selection only",
      questionHint: "Ask about the selection…",
      action: "What is this?",
      title: "What is this?",
      loading: "Explaining...",
      followupPlaceholder: "Ask a follow-up...",
      ask: "Send",
      asking: "Answering...",
      errorPrefix: "Explain failed:",
      timeout: "Explain request timed out",
      close: "Close",
    },
    ja: {
      withContext: "文脈あり",
      selectionOnly: "選択範囲のみ",
      questionHint: "選択した内容について質問…",
      action: "これは何？",
      title: "これは何？",
      loading: "説明中...",
      followupPlaceholder: "続けて質問...",
      ask: "送信",
      asking: "回答中...",
      errorPrefix: "説明に失敗しました：",
      timeout: "説明リクエストがタイムアウトしました",
      close: "閉じる",
    },
    ko: {
      withContext: "문맥 포함",
      selectionOnly: "선택 영역만",
      questionHint: "선택한 내용에 대해 질문…",
      action: "이건 뭐예요?",
      title: "이건 뭐예요?",
      loading: "설명 중...",
      followupPlaceholder: "계속 질문하기...",
      ask: "보내기",
      asking: "답변 중...",
      errorPrefix: "설명에 실패했습니다:",
      timeout: "설명 요청 시간이 초과되었습니다",
      close: "닫기",
    },
    fr: {
      withContext: "Avec contexte",
      selectionOnly: "Sélection seule",
      questionHint: "Question sur la sélection…",
      action: "Qu'est-ce que c'est ?",
      title: "Qu'est-ce que c'est ?",
      loading: "Explication...",
      followupPlaceholder: "Poser une question...",
      ask: "Envoyer",
      asking: "Réponse...",
      errorPrefix: "Échec de l'explication :",
      timeout: "La demande d'explication a expiré",
      close: "Fermer",
    },
    de: {
      withContext: "Mit Kontext",
      selectionOnly: "Nur Auswahl",
      questionHint: "Zur Auswahl fragen…",
      action: "Was ist das?",
      title: "Was ist das?",
      loading: "Erklärung...",
      followupPlaceholder: "Rückfrage stellen...",
      ask: "Senden",
      asking: "Antwort wird erstellt...",
      errorPrefix: "Erklärung fehlgeschlagen:",
      timeout: "Zeitüberschreitung der Erklärungsanfrage",
      close: "Schließen",
    },
    es: {
      withContext: "Con contexto",
      selectionOnly: "Solo selección",
      questionHint: "Pregunta sobre la selección…",
      action: "¿Qué es esto?",
      title: "¿Qué es esto?",
      loading: "Explicando...",
      followupPlaceholder: "Haz una pregunta...",
      ask: "Enviar",
      asking: "Respondiendo...",
      errorPrefix: "Error al explicar:",
      timeout: "Se agotó el tiempo de la solicitud",
      close: "Cerrar",
    },
    ru: {
      withContext: "С контекстом",
      selectionOnly: "Только выделение",
      questionHint: "Спросить о выделенном…",
      action: "Что это?",
      title: "Что это?",
      loading: "Объясняем...",
      followupPlaceholder: "Задать уточняющий вопрос...",
      ask: "Отправить",
      asking: "Готовим ответ...",
      errorPrefix: "Не удалось объяснить:",
      timeout: "Время запроса истекло",
      close: "Закрыть",
    },
    pt: {
      withContext: "Com contexto",
      selectionOnly: "Só seleção",
      questionHint: "Pergunte sobre a seleção…",
      action: "O que é isto?",
      title: "O que é isto?",
      loading: "Explicando...",
      followupPlaceholder: "Fazer outra pergunta...",
      ask: "Enviar",
      asking: "Respondendo...",
      errorPrefix: "Falha ao explicar:",
      timeout: "O tempo da solicitação expirou",
      close: "Fechar",
    },
    it: {
      withContext: "Con contesto",
      selectionOnly: "Solo selezione",
      questionHint: "Chiedi del testo selezionato…",
      action: "Cos'è questo?",
      title: "Cos'è questo?",
      loading: "Spiegazione...",
      followupPlaceholder: "Fai una domanda...",
      ask: "Invia",
      asking: "Risposta in corso...",
      errorPrefix: "Errore durante la spiegazione:",
      timeout: "Richiesta di spiegazione scaduta",
      close: "Chiudi",
    },
  };

  function detectAppLanguage() {
    if (APP_LANGUAGE && APP_LANGUAGE !== "__APP_LANGUAGE__") {
      return APP_LANGUAGE;
    }
    const htmlLanguage = document.documentElement?.getAttribute("lang")
      || document.documentElement?.lang;
    if (htmlLanguage) {
      return htmlLanguage;
    }
    const navigatorLanguage = navigator.language || navigator.languages?.[0];
    if (navigatorLanguage) {
      return navigatorLanguage;
    }
    for (const key of ["codex:locale", "localeOverride", "locale", "i18nextLng"]) {
      try {
        const value = localStorage.getItem(key);
        if (value) {
          return value;
        }
      } catch {
        // Ignore storage access errors.
      }
    }
    return "zh-CN";
  }

  function getUiStrings() {
    const baseLanguage = String(detectAppLanguage() || "zh-CN")
      .toLowerCase()
      .replace("_", "-")
      .split("-")[0];
    return UI_STRINGS[baseLanguage] || UI_STRINGS.en;
  }

  const native = window.webkit?.messageHandlers?.quickAsk;
  const postNative = (data) => native.postMessage(JSON.stringify(data));
  const bridge = {
    pending: [],
    callbacks: new Map(),
    nextId: 1,
    enqueue(request, onDelta) {
      return new Promise((resolve, reject) => {
        const id = this.nextId;
        this.nextId += 1;
        if (native) postNative({ id, request });
        else this.pending.push({ id, request });
        this.callbacks.set(id, {
          resolve,
          reject,
          onDelta: typeof onDelta === "function" ? onDelta : null,
        });
        setTimeout(() => {
          if (this.callbacks.delete(id)) {
            reject(new Error(getUiStrings().timeout));
          }
        }, REQUEST_TIMEOUT_MS);
      });
    },
    resolve(id, payload) {
      const callback = this.callbacks.get(id);
      if (!callback) {
        return;
      }
      this.callbacks.delete(id);
      if (payload?.ok) {
        callback.resolve(payload.text);
      } else {
        callback.reject(new Error(payload?.error || getUiStrings().errorPrefix));
      }
    },
    append(id, delta) {
      const callback = this.callbacks.get(id);
      if (callback?.onDelta) {
        callback.onDelta(delta);
      }
    },
  };
  window.__codexSelectionExplainerBridge = bridge;

  const hasBuiltInKatexStyles = Array.from(document.styleSheets).some((sheet) => {
    try {
      return Array.from(sheet.cssRules).some((rule) => (
        String(rule.cssText || "").includes(".katex")
      ));
    } catch {
      return false;
    }
  });

  const style = document.createElement("style");
  style.dataset.codexSelectionExplainer = RENDERER_VERSION;
  style.dataset.katexSource = hasBuiltInKatexStyles ? "app" : "bundled";
  style.textContent = `${hasBuiltInKatexStyles ? "" : KATEX_CSS}
    body, body * {
      -webkit-user-select: text !important;
      user-select: text !important;
    }
    #${GROUP_ID}, .${WINDOW_CLASS} {
      --qa-bg: var(--color-background-elevated-primary-opaque, var(--color-token-main-surface-primary, light-dark(#fff, #252525)));
      --qa-fg: var(--color-token-text-primary, var(--vscode-foreground, light-dark(#191919, #ededed)));
      --qa-muted: var(--color-token-text-secondary, color-mix(in srgb, var(--qa-fg) 64%, var(--qa-bg)));
      --qa-line: var(--color-token-border-default, color-mix(in srgb, var(--qa-fg) 12%, transparent));
      --qa-soft: color-mix(in srgb, var(--qa-fg) 6%, var(--qa-bg));
      --qa-focus: var(--color-token-focus-border, var(--qa-muted));
      position: fixed;
      box-sizing: border-box;
      color: var(--qa-fg);
      background: var(--qa-bg);
      border: 1px solid var(--qa-line);
      font: 400 14px/1.6 var(--font-sans, system-ui, sans-serif);
      letter-spacing: normal;
      -webkit-app-region: no-drag;
    }
    :is(#${BUTTON_ID}, .${WINDOW_CLASS} header, .${WINDOW_CLASS} button) {
      display: flex;
      align-items: center;
      gap: 7px;
      user-select: none !important;
    }
    #${BUTTON_ID}, .${WINDOW_CLASS} button {
      cursor: pointer;
      justify-content: center;
      transition: background-color .12s, opacity .12s;
    }
    #${GROUP_ID} {
      z-index: 2147483600;
      width: min(324px, 100vw - 16px);
      background: none;
      border: none;
      pointer-events: none;
    }
    #${GROUP_ID} button, #${GROUP_ID} form {
      pointer-events: auto;
      font: inherit;
      box-sizing: border-box;
      color: var(--qa-fg);
      background: var(--qa-bg);
      border: 1px solid var(--qa-line);
    }
    #${GROUP_ID} form {
      display: flex;
      align-items: end;
      gap: 6px;
      width: 100%;
      margin: 5px 0 0;
      padding: 6px 7px 6px 13px;
      border-radius: 21px;
      box-shadow: 0 2px 5px #0000000a, 0 6px 20px #0002;
    }
    #${GROUP_ID} form:focus-within {
      border-color: color-mix(in srgb, var(--qa-fg) 38%, transparent);
    }
    #${GROUP_ID} textarea {
      flex: 1;
      padding: 4px 0;
      border: none;
      background: transparent;
      box-shadow: none;
      outline: none;
      min-width: 0;
      height: 28px;
      max-height: 128px;
      resize: none;
      box-sizing: border-box;
      overflow-y: auto;
      scrollbar-width: thin;
      color: inherit;
      font: inherit;
      font-size: 13px;
      line-height: 20px;
    }
    #${GROUP_ID} textarea::placeholder { color: var(--qa-muted); }
    #${GROUP_ID} form button {
      display: grid;
      place-items: center;
      width: 28px;
      height: 28px;
      border: none;
      border-radius: 50%;
      padding: 0;
      cursor: pointer;
      color: var(--qa-bg);
      background: var(--qa-fg);
    }
    #${GROUP_ID} form button:disabled { opacity: .28; cursor: default; }
    #${GROUP_ID} #${BUTTON_ID} {
      width: calc(100% / 3);
      height: 34px;
      font-size: 13px;
      font-weight: 500;
      padding: 6px 7px;
      border-radius: 11px;
      white-space: nowrap;
      box-shadow: 0 2px 5px #0000000a, 0 6px 20px #0002;
    }
    .${WINDOW_CLASS} {
      z-index: 2147483500;
      display: flex;
      flex-direction: column;
      width: 400px;
      min-width: min(280px, 100vw - 16px);
      max-width: min(640px, 100vw - 16px);
      height: min(460px, 75vh);
      min-height: min(210px, 100vh - 16px);
      max-height: calc(100vh - 16px);
      border-radius: 18px;
      overflow: hidden;
      resize: both;
      box-shadow: 0 2px 6px #0000000a, 0 12px 40px #0000001c;
    }
    .${WINDOW_CLASS} *, .${WINDOW_CLASS} *::before { box-sizing: border-box; }
    .${WINDOW_CLASS} header {
      padding: 10px 12px 8px 17px;
      cursor: grab;
      font-size: 13px;
      font-weight: 550;
      touch-action: none;
    }
    .${WINDOW_CLASS} header:active { cursor: grabbing; }
    .${WINDOW_CLASS} button {
      flex: none;
      width: 29px;
      height: 29px;
      padding: 0;
      border: none;
      border-radius: 50%;
      color: var(--qa-muted);
      background: transparent;
    }
    .${WINDOW_CLASS} .source-status {
      margin-left: auto;
      font-size: 12px;
      font-weight: 400;
      color: var(--qa-muted);
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    #${GROUP_ID} #${BUTTON_ID}:hover, .${WINDOW_CLASS} header button:hover {
      color: var(--qa-fg);
      background: var(--qa-soft);
    }
    #${BUTTON_ID}:focus-visible, .${WINDOW_CLASS} button:focus-visible {
      outline: 2px solid var(--qa-focus);
      outline-offset: 1px;
    }
    .${WINDOW_CLASS} .body {
      flex: 1;
      min-height: 0;
      padding: 6px 18px 14px;
      overflow: auto;
      overscroll-behavior: contain;
      scrollbar-width: thin;
      user-select: text;
      overflow-wrap: anywhere;
    }
    .${WINDOW_CLASS} .quote {
      border-left: 2px solid color-mix(in srgb, var(--qa-fg) 22%, transparent);
      padding-left: 11px;
      margin-bottom: 16px;
      color: var(--qa-muted);
      font-size: 13px;
      white-space: pre-wrap;
      max-height: 6.4em;
      overflow: auto;
      scrollbar-width: thin;
    }
    .${WINDOW_CLASS} .turn-user {
      margin: 20px 0 13px auto;
      width: fit-content;
      max-width: 88%;
      border-radius: 16px;
      padding: 8px 14px;
      background: var(--qa-soft);
      white-space: pre-wrap;
    }
    .${WINDOW_CLASS} .output { white-space: pre-wrap; }
    .${WINDOW_CLASS} .follow-up {
      margin: 0 12px 12px;
      display: flex;
      align-items: center;
      gap: 8px;
      padding: 7px 8px 7px 14px;
      border: 1px solid color-mix(in srgb, var(--qa-fg) 16%, transparent);
      border-radius: 22px;
      box-shadow: 0 1px 3px #00000009;
    }
    .${WINDOW_CLASS} .follow-up:focus-within {
      border-color: color-mix(in srgb, var(--qa-fg) 36%, transparent);
    }
    .${WINDOW_CLASS} input {
      flex: 1;
      min-width: 0;
      padding: 0;
      background: transparent;
      border: none;
      outline: none;
      box-shadow: none;
      color: inherit;
      font: inherit;
    }
    .${WINDOW_CLASS} input::placeholder { color: var(--qa-muted); }
    .${WINDOW_CLASS} .follow-up button {
      background: var(--qa-fg);
      color: var(--qa-bg);
    }
    .${WINDOW_CLASS} .follow-up button:disabled { opacity: .25; cursor: default; }
    .${WINDOW_CLASS} .follow-up button:enabled:hover { opacity: .8; }
    .${WINDOW_CLASS} .error { color: var(--color-token-error-foreground, light-dark(#b42318, #ff928a)); }
    .${WINDOW_CLASS} .loading { color: var(--qa-muted); }
    .${WINDOW_CLASS} .formula-inline {
      display: inline;
    }
    .${WINDOW_CLASS} .formula-block {
      display: block;
      margin: 8px 0;
      overflow-x: auto;
      overflow-y: hidden;
    }
  `;
  (document.head || document.documentElement).appendChild(style);

  let actionGroup = null;
  const windows = [];
  const sources = new WeakMap();

  if (native) {
    window.openQuickAsk = (selection, question, context = {}) => openWindow({
      selection, rect: { top: 0, left: 0, right: 0 }, context,
    }, question);
  }

  document.addEventListener("pointerdown", (event) => {
    if (actionGroup && !actionGroup.contains(event.target)) removeActionButton();
  }, true);
  document.addEventListener("mouseup", (event) => {
    if (actionGroup?.contains(event.target)) return;
    setTimeout(handleSelectionChange, 20);
  });
  document.addEventListener("selectionchange", () => {
    if (actionGroup && !actionGroup.contains(document.activeElement) && window.getSelection()?.isCollapsed) {
      removeActionButton();
    }
  });
  document.addEventListener("keyup", (event) => {
    if (actionGroup?.contains(event.target)) return;
    if (event.key === "Escape") {
      removeActionButton();
      return;
    }
    handleSelectionChange();
  });
  document.addEventListener("scroll", (event) => {
    if (!actionGroup?.contains(event.target)) removeActionButton();
  }, true);
  window.addEventListener("resize", () => {
    windows.forEach(keepWindowInsideViewport);
  });

  function handleSelectionChange() {
    if (actionGroup?.contains(document.activeElement)) return;
    const snapshot = readSelectionSnapshot();
    if (!snapshot) {
      removeActionButton();
      return;
    }
    showActionButton(snapshot);
  }

  function readSelectionSnapshot() {
    const selection = window.getSelection();
    if (!selection || selection.rangeCount === 0 || selection.isCollapsed) {
      return null;
    }
    const text = selection.toString().trim();
    if (!text) {
      return null;
    }
    const range = selection.getRangeAt(0);
    const rect = getRangeRect(range);
    if (!rect) {
      return null;
    }
    const container = range.commonAncestorContainer;
    const element = container.nodeType === Node.ELEMENT_NODE
      ? container
      : container.parentElement;
    return {
      selection: truncate(text, MAX_SELECTION_LENGTH),
      rect,
      context: collectSelectionContext(element, range, text),
    };
  }

  function collectSelectionContext(element, range, text) {
    const panel = element?.closest(`.${WINDOW_CLASS}`);
    if (panel) {
      const parent = sources.get(panel);
      const source = element.closest(".output, .turn-user, .quote") || panel.querySelector(".body");
      if (!parent || !source.contains(element)) return {};
      const nearby = excerpt(source, range, text, true);
      const question = element.closest(".turn")?.querySelector(".turn-user")?.textContent;
      const conversation = [
        parent.context.conversation, parent.context.nearby || parent.selection, question,
      ].filter(Boolean).join("\n").slice(-MAX_CONTEXT_LENGTH);
      return { conversation, nearby };
    }

    // Only use ancestors of this selection. A second thread or panel can be
    // much larger than the one containing the selected text.
    const message = element?.closest(
      '[data-message-author-role], [data-testid*="message"], [class*="markdown"], [class*="message"], article',
    );
    const chat = element?.closest(
      '[data-thread-id], [data-conversation-id], [role="log"], main, .app-shell-main-content-viewport, .main-surface, [class*="thread-page"]',
    );
    const root = message || element?.closest("p, li, pre, blockquote, tr") || element;
    const nearby = excerpt(root, range, text);
    // Start before the message so even a very long answer keeps its question.
    let conversation = "";
    if (chat && chat !== root && chat.contains(root)) {
      const walker = document.createTreeWalker(chat, NodeFilter.SHOW_TEXT);
      walker.currentNode = root;
      let node;
      while (conversation.length < MAX_CONTEXT_LENGTH && (node = walker.previousNode())) {
        if (visibleText(node, false)) conversation = node.data + "\n" + conversation;
      }
      conversation = conversation.slice(-MAX_CONTEXT_LENGTH).trim();
    }
    return { conversation, nearby };
  }

  function visibleText(node, inPanel) {
    const el = node.parentElement;
    if (!el || el.closest(`#${GROUP_ID}, style, script, noscript, svg, nav, header, button, [hidden], [aria-hidden="true"]`)) return false;
    if (!inPanel && el.closest(`.${WINDOW_CLASS}`)) return false;
    return el.getClientRects().length && getComputedStyle(el).visibility !== "hidden";
  }

  // Clip around the actual range, even for a repeated word in the middle of
  // a long message. Keep the preceding question separate from the excerpt.
  function excerpt(root, range, text, inPanel = false) {
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    let before = "";
    let after = "";
    let node;
    while ((node = walker.nextNode())) {
      if (!visibleText(node, inPanel)) continue;
      const part = node.data;
      if (range.comparePoint(node, 0) < 0) {
        const left = node === range.startContainer ? part.slice(0, range.startOffset) : part;
        before = (before + "\n" + left).slice(-MAX_CONTEXT_LENGTH);
      }
      if (range.comparePoint(node, part.length) > 0) {
        const right = node === range.endContainer ? part.slice(range.endOffset) : part;
        after += right + "\n";
        if (after.length >= MAX_NEARBY_LENGTH) break;
      }
    }
    const room = Math.max(0, MAX_NEARBY_LENGTH - text.length);
    const left = Math.min(before.length, Math.max(Math.floor(room / 2), room - after.length));
    return (before.slice(before.length - left) + text + after.slice(0, room - left))
      .slice(0, MAX_NEARBY_LENGTH).trim();
  }

  function getRangeRect(range) {
    const rects = Array.from(range.getClientRects()).filter(
      (rect) => rect.width > 0 && rect.height > 0,
    );
    const rect = rects[0] || range.getBoundingClientRect();
    if (!rect || rect.width === 0 || rect.height === 0) {
      return null;
    }
    return {
      left: rect.left,
      top: rect.top,
      right: rect.right,
      bottom: rect.bottom,
    };
  }

  function truncate(text, maxLength) {
    if (text.length <= maxLength) {
      return text;
    }
    return `${text.slice(0, Math.max(0, maxLength - 7)).trimEnd()}\n[已截断]`;
  }

  function icon(path) {
    return `<svg aria-hidden="true" width="17" height="17" viewBox="0 0 24 24"
      fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"
      stroke-linejoin="round"><path d="${path}"/></svg>`;
  }

  const askIcon = icon("M20.5 11.3a8.5 8.5 0 0 1-8.5 8.4 9 9 0 0 1-4-.9l-4.7 1.5 1.5-4.6a8.5 8.5 0 1 1 15.7-4.4ZM9.6 9a2.4 2.4 0 1 1 3.6 2.1c-.9.5-1.2.8-1.2 1.6M12 15.6h.01");

  function showActionButton(snapshot) {
    removeActionButton();
    const strings = getUiStrings();
    const group = document.createElement("div");
    group.id = GROUP_ID;
    group.innerHTML = `
      <button id="${BUTTON_ID}" type="button">${askIcon}${strings.action}</button>
      <form>
        <textarea rows="1" maxlength="${MAX_FOLLOWUP_LENGTH}"
          placeholder="${strings.questionHint}" aria-label="${strings.questionHint}"></textarea>
        <button type="submit" aria-label="${strings.ask}" title="${strings.ask}" disabled>
          ${icon("M12 20V4m-7 7 7-7 7 7")}
        </button>
      </form>`;
    actionGroup = group;
    const button = group.querySelector("button");
    const form = group.querySelector("form");
    const input = group.querySelector("textarea");
    const send = form.querySelector("button");
    const ask = question => {
      if (group !== actionGroup) return;
      removeActionButton();
      window.getSelection()?.removeAllRanges();
      if (native) postNative({ selection: snapshot.selection, question, context: snapshot.context });
      else openWindow(snapshot, question);
    };
    button.addEventListener("mousedown", event => event.preventDefault());
    button.addEventListener("click", () => ask(""));
    input.addEventListener("input", () => {
      send.disabled = !input.value.trim();
      input.style.height = "auto";
      input.style.height = `${input.scrollHeight}px`;
      positionActionButton(group, snapshot.rect);
    });
    input.addEventListener("keydown", event => {
      event.stopPropagation();
      if (event.isComposing || event.keyCode === 229) return;
      if (event.key === "Escape") {
        event.preventDefault();
        removeActionButton();
      } else if (event.key === "Enter" && !event.shiftKey) {
        event.preventDefault();
        form.requestSubmit();
      }
    });
    form.addEventListener("submit", event => {
      event.preventDefault();
      const question = input.value.trim();
      if (question) ask(question);
    });
    document.documentElement.append(group);
    // Allow extra room for longer translations while preserving the 3:1 ratio.
    if (button.scrollWidth > button.clientWidth) {
      group.style.width = `min(${(button.scrollWidth + 16) * 3}px, 100vw - 16px)`;
    }
    positionActionButton(group, snapshot.rect);
  }

  function positionActionButton(button, rect) {
    const width = button.offsetWidth || 80;
    const height = button.offsetHeight || 32;
    const left = clamp(rect.right + 8, 8, window.innerWidth - width - 8);
    const top = clamp(rect.bottom + 8, 8, window.innerHeight - height - 8);
    button.style.left = `${left}px`;
    button.style.top = `${top}px`;
  }

  function removeActionButton() {
    document.querySelectorAll(`#${GROUP_ID}, #${BUTTON_ID}`).forEach(el => el.remove());
    actionGroup = null;
  }

  function openWindow(snapshot, customQuestion = "") {
    if (windows.length >= MAX_WINDOWS) {
      return;
    }
    const strings = getUiStrings();
    const question = customQuestion || strings.action;
    const title = customQuestion ? "Quick Ask" : strings.title;
    const win = document.createElement("section");
    win.className = WINDOW_CLASS;
    win.setAttribute("role", "dialog");
    win.setAttribute("aria-label", title);
    win.innerHTML = `
      <header>
        ${askIcon}${title}
        <span class="source-status"></span>
        <button type="button" title="${strings.close}" aria-label="${strings.close}">${icon("M6 6l12 12M18 6 6 18")}</button>
      </header>
      <div class="body">
        <div class="quote"></div>
        <div class="thread">
          <div class="turn turn-assistant">
            <div class="output loading">${strings.loading}</div>
          </div>
        </div>
      </div>
      <form class="follow-up">
        <input
          type="text"
          maxlength="${MAX_FOLLOWUP_LENGTH}"
          placeholder="${strings.followupPlaceholder}"
          aria-label="${strings.followupPlaceholder}"
        />
        <button type="submit" title="${strings.ask}" aria-label="${strings.ask}">${icon("M12 20V4m-7 7 7-7 7 7")}</button>
      </form>
    `;
    sources.set(win, snapshot);
    const { nearby, conversation } = snapshot.context;
    const attached = conversation || (nearby && nearby !== snapshot.selection);
    win.querySelector(".source-status").textContent = attached ? strings.withContext : strings.selectionOnly;
    win.querySelector(".quote").textContent = snapshot.selection;
    const output = win.querySelector(".output");
    if (customQuestion) {
      const bubble = document.createElement("div");
      bubble.className = "turn-user";
      bubble.textContent = customQuestion;
      output.before(bubble);
    }
    const close = win.querySelector("header button");
    const followUpForm = win.querySelector(".follow-up");
    const followUpInput = followUpForm.querySelector("input");
    const history = [];
    close.addEventListener("click", () => closeWindow(win));
    followUpInput.addEventListener("input", () => {
      updateFollowUpState(followUpForm);
    });
    followUpForm.addEventListener("submit", (event) => {
      event.preventDefault();
      submitFollowUp({
        win,
        snapshot,
        history,
        input: followUpInput,
      });
    });
    win.addEventListener("pointerdown", () => {
      for (const panel of windows) panel.style.zIndex = panel === win ? "2147483501" : "";
    });
    if (native) {
      win.querySelector("header").addEventListener("mousedown", event => {
        if (!event.target.closest("button")) postNative({ drag: true });
      });
    } else enableDrag(win, win.querySelector("header"));
    document.documentElement.append(win);
    positionWindow(win, snapshot.rect);
    if (customQuestion) {
      const body = win.querySelector(".body");
      body.scrollTop = body.scrollHeight;
    }
    windows.push(win);
    for (const panel of windows) panel.style.zIndex = "";

    setWindowBusy(followUpForm, true);
    runWindowRequest({
      snapshot,
      history,
      question,
      output,
      quickExplain: !customQuestion,
      loadingText: customQuestion ? strings.asking : strings.loading,
    }).then((text) => {
      if (text) {
        history.push({ question, answer: text });
      }
    }).finally(() => {
      setWindowBusy(followUpForm, false);
      followUpInput.focus();
    });
  }

  async function submitFollowUp({ win, snapshot, history, input }) {
    const question = input.value.trim();
    if (!question || input.disabled) {
      return;
    }
    const strings = getUiStrings();
    const form = win.querySelector(".follow-up");
    const thread = win.querySelector(".thread");
    const turn = document.createElement("div");
    turn.className = "turn turn-follow-up";
    turn.innerHTML = `
      <div class="turn-user"></div>
      <div class="output loading"></div>
    `;
    turn.querySelector(".turn-user").textContent = question;
    const output = turn.querySelector(".output");
    thread.append(turn);
    const body = win.querySelector(".body");
    body.scrollTop = body.scrollHeight;
    input.value = "";
    setWindowBusy(form, true);
    await runWindowRequest({
      snapshot,
      history,
      question,
      output,
      loadingText: strings.asking,
    }).then((text) => {
      if (text) {
        history.push({ question, answer: text });
      }
    }).finally(() => {
      setWindowBusy(form, false);
      input.focus();
    });
  }

  function setWindowBusy(form, busy) {
    const input = form.querySelector("input");
    input.disabled = busy;
    form.dataset.busy = String(busy);
    updateFollowUpState(form);
    form.setAttribute("aria-busy", String(busy));
  }

  function updateFollowUpState(form) {
    const input = form.querySelector("input");
    const button = form.querySelector("button");
    button.disabled = form.dataset.busy === "true" || !input.value.trim();
  }

  function runWindowRequest({ snapshot, history, question, output, loadingText, quickExplain = false }) {
    let expired = false;
    let streamedText = "";
    output.textContent = loadingText;
    output.classList.add("loading");
    output.classList.remove("error");
    const onDelta = (delta) => {
      if (expired) {
        return;
      }
      streamedText += delta;
      renderRichText(output, formatExplanation(streamedText));
      output.classList.remove("loading");
    };
    const watchdog = setTimeout(() => {
      expired = true;
      output.textContent = `${getUiStrings().errorPrefix}${getUiStrings().timeout}`;
      output.classList.remove("loading");
      output.classList.add("error");
    }, REQUEST_TIMEOUT_MS);

    return requestExplanation(snapshot, onDelta, question, history, quickExplain)
      .then((text) => {
        if (expired) {
          return "";
        }
        renderRichText(output, formatExplanation(text));
        output.classList.remove("loading");
        return text;
      })
      .catch((error) => {
        if (expired) {
          return "";
        }
        output.textContent = `${getUiStrings().errorPrefix}${error.message || String(error)}`;
        output.classList.remove("loading");
        output.classList.add("error");
        return "";
      })
      .finally(() => {
        clearTimeout(watchdog);
      });
  }

  function closeWindow(win) {
    const index = windows.indexOf(win);
    if (index >= 0) {
      windows.splice(index, 1);
    }
    win.remove();
    if (native) postNative({ close: true });
  }

  function enableDrag(win, handle) {
    handle.addEventListener("pointerdown", (event) => {
      if (event.target.closest("button")) {
        return;
      }
      const startX = event.clientX;
      const startY = event.clientY;
      const startLeft = win.offsetLeft;
      const startTop = win.offsetTop;
      const onMove = (moveEvent) => {
        win.style.left = `${clamp(startLeft + moveEvent.clientX - startX, 4, window.innerWidth - win.offsetWidth - 4)}px`;
        win.style.top = `${clamp(startTop + moveEvent.clientY - startY, 4, window.innerHeight - win.offsetHeight - 4)}px`;
      };
      const onUp = () => {
        window.removeEventListener("pointermove", onMove);
        window.removeEventListener("pointerup", onUp);
      };
      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", onUp);
    });
  }

  function positionWindow(win, anchorRect) {
    const right = anchorRect.right + 12;
    const left = anchorRect.left - win.offsetWidth - 12;
    const x = right + win.offsetWidth <= window.innerWidth - 8 || left < 8 ? right : left;
    win.style.left = `${x}px`;
    win.style.top = `${anchorRect.top}px`;
    keepWindowInsideViewport(win);
  }

  function keepWindowInsideViewport(win) {
    win.style.left = `${clamp(win.offsetLeft, 8, Math.max(8, window.innerWidth - win.offsetWidth - 8))}px`;
    win.style.top = `${clamp(win.offsetTop, 8, Math.max(8, window.innerHeight - win.offsetHeight - 8))}px`;
  }

  async function requestExplanation(snapshot, onDelta, question, history, quickExplain) {
    return bridge.enqueue(
      {
        selection: snapshot.selection,
        context: {
          ...snapshot.context,
          appLanguage: detectAppLanguage(),
        },
        question,
        history,
        quickExplain,
        outputLanguage: quickExplain ? "input" : "question",
      },
      onDelta,
    );
  }

  function formatExplanation(text) {
    return String(text || "")
      .replace(/^```[^\n]*$/gm, "")
      .replace(/\*\*([^*]+)\*\*/g, "$1")
      .replace(/\*([^*]+)\*/g, "$1")
      .replace(/`([^`]+)`/g, "$1")
      .replace(/^#{1,6}\s+/gm, "");
  }

  function renderRichText(container, text) {
    const value = String(text || "");
    const fragment = document.createDocumentFragment();
    for (const segment of splitFormulaSegments(value)) {
      if (!segment.math) {
        fragment.append(document.createTextNode(segment.value));
        continue;
      }
      const formula = document.createElement("span");
      formula.className = segment.display ? "formula-block" : "formula-inline";
      try {
        if (!katex?.renderToString) {
          throw new Error("KaTeX is unavailable");
        }
        formula.innerHTML = katex.renderToString(segment.value, {
          displayMode: segment.display,
          throwOnError: true,
          strict: "ignore",
          trust: false,
        });
      } catch {
        formula.textContent = segment.raw;
      }
      fragment.append(formula);
    }
    container.replaceChildren(fragment);
  }

  function splitFormulaSegments(text) {
    const segments = [];
    let plainStart = 0;
    let index = 0;
    while (index < text.length) {
      const match = readFormulaAt(text, index);
      if (!match) {
        index += 1;
        continue;
      }
      if (match.start > plainStart) {
        segments.push({
          math: false,
          value: text.slice(plainStart, match.start),
        });
      }
      segments.push({
        math: true,
        value: match.value,
        raw: match.raw,
        display: match.display,
      });
      index = match.end;
      plainStart = index;
    }
    if (plainStart < text.length) {
      segments.push({ math: false, value: text.slice(plainStart) });
    }
    return segments;
  }

  function readFormulaAt(text, index) {
    if (text.startsWith("$$", index)) {
      return readDelimitedFormula(text, index, "$$", "$$", true);
    }
    if (text.startsWith("\\[", index)) {
      return readDelimitedFormula(text, index, "\\[", "\\]", true);
    }
    if (text.startsWith("\\(", index)) {
      return readDelimitedFormula(text, index, "\\(", "\\)", false);
    }
    if (
      text[index] !== "$"
      || text[index + 1] === "$"
      || isEscaped(text, index)
    ) {
      return null;
    }
    const closing = findClosingDelimiter(text, index + 1, "$");
    if (closing < 0) {
      return null;
    }
    const value = text.slice(index + 1, closing);
    if (
      !value.trim()
      || /^\s|\s$/.test(value)
      || value.includes("\n")
      || /\d/.test(text[closing + 1] || "")
    ) {
      return null;
    }
    return {
      start: index,
      end: closing + 1,
      value,
      raw: text.slice(index, closing + 1),
      display: false,
    };
  }

  function readDelimitedFormula(text, start, opening, closing, display) {
    const contentStart = start + opening.length;
    const closingIndex = findClosingDelimiter(text, contentStart, closing);
    if (closingIndex < 0) {
      return null;
    }
    const value = text.slice(contentStart, closingIndex);
    if (!value.trim()) {
      return null;
    }
    return {
      start,
      end: closingIndex + closing.length,
      value,
      raw: text.slice(start, closingIndex + closing.length),
      display,
    };
  }

  function findClosingDelimiter(text, start, delimiter) {
    let index = text.indexOf(delimiter, start);
    while (index >= 0) {
      if (!isEscaped(text, index)) {
        return index;
      }
      index = text.indexOf(delimiter, index + delimiter.length);
    }
    return -1;
  }

  function isEscaped(text, index) {
    let backslashes = 0;
    for (let cursor = index - 1; cursor >= 0 && text[cursor] === "\\"; cursor -= 1) {
      backslashes += 1;
    }
    return backslashes % 2 === 1;
  }

  function clamp(value, min, max) {
    return Math.min(Math.max(value, min), max);
  }
})();
