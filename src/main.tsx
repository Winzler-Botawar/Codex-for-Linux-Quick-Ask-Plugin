import {
  useEffect,
  useRef,
  useState,
  type ReactNode,
  type KeyboardEvent,
} from "react";
import { createRoot } from "react-dom/client";
import { Channel, invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  ArrowUp,
  Check,
  CircleHelp,
  Command,
  Cpu,
  Eye,
  EyeOff,
  Image as Picture,
  Keyboard,
  Monitor,
  MousePointer2,
  RotateCcw,
  ScanLine,
  Settings2,
  ShieldCheck,
  SlidersHorizontal,
  Square,
  Terminal,
  TextSelect,
  Unplug,
  X,
  MessageCircleQuestion,
  ChevronDown,
  CircleAlert,
} from "lucide-react";
import Markdown from "react-markdown";
import remarkMath from "remark-math";
import rehypeKatex from "rehype-katex";
import "katex/dist/katex.min.css";
import logo from "../src-tauri/icons/quick-ask.svg";
import "./style.css";

type Config = {
  provider: "api" | "codex";
  codexModel: string;
  endpoint: string;
  model: string;
  token: string;
  remember: boolean;
  askKey: string;
  captureKey: string;
  context: boolean;
  automatic: boolean;
  autostart: boolean;
};
type Source = {
  name: string;
  text: string;
  image: string;
  screen: string;
  context: string;
};
type Boot = {
  config?: Config;
  source?: Source;
  provider: string;
  error: string;
  passive: boolean;
};
type Turn = {
  question: string;
  answer: string;
  error?: string;
  brief: boolean;
};
const win = getCurrentWindow();
const close = () => void win.close();
const drag = (e: React.MouseEvent) => {
  if (e.button === 0 && !(e.target as Element).closest("button,input,textarea"))
    void win.startDragging();
};
const xButton = (
  <button className="icon" aria-label="关闭" title="关闭 · Esc" onClick={close}>
    <X />
  </button>
);
function Switch({
  enabled,
  set,
  label,
  detail,
}: {
  enabled: boolean;
  set: (v: boolean) => void;
  label: string;
  detail: string;
}) {
  return (
    <div className="option">
      <div>
        <b>{label}</b>
        <small>{detail}</small>
      </div>
      <button
        aria-label={label}
        role="switch"
        aria-checked={enabled}
        className="switch"
        onClick={() => set(!enabled)}
      >
        <span />
      </button>
    </div>
  );
}
function Key({
  value,
  change,
}: {
  value: string;
  change: (s: string) => void;
}) {
  const [editing, set] = useState(false);
  const heldWin = useRef(false);
  function read(e: KeyboardEvent<HTMLButtonElement>) {
    if (!editing) return;
    if (e.key === "Tab") {
      set(false);
      return;
    }
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") {
      set(false);
      return;
    }
    // Some WebKitGTK builds omit the X11 Super mask on the letter event.
    if (/^(Meta|Super|OS)/.test(e.key) || /^(Meta|Super|OS)/.test(e.code))
      heldWin.current = true;
    const superKey =
      e.metaKey || heldWin.current || e.getModifierState("Super");
    if ((e.ctrlKey || e.altKey || superKey) && /^Key[A-Z]$/.test(e.code)) {
      change(
        [
          e.ctrlKey ? "Ctrl" : "",
          e.shiftKey ? "Shift" : "",
          e.altKey ? "Alt" : "",
          superKey ? "Win" : "",
          e.code.slice(-1),
        ]
          .filter(Boolean)
          .join("+"),
      );
      set(false);
    }
  }
  return (
    <button
      className={"key " + (editing ? "editing" : "")}
      onBlur={() => set(false)}
      onClick={(e) => {
        heldWin.current = false;
        e.currentTarget.focus();
        set(true);
      }}
      onKeyUp={(e) => {
        if (/^(Meta|Super|OS)/.test(e.key) || /^(Meta|Super|OS)/.test(e.code))
          heldWin.current = false;
      }}
      onKeyDown={read}
    >
      {editing
        ? "请按下新组合键"
        : value.split("+").map((v) => <kbd key={v}>{v}</kbd>)}
    </button>
  );
}
const tabs = [
  ["模型来源", Cpu],
  ["快捷键", Keyboard],
  ["取景与隐私", ScanLine],
  ["通用", SlidersHorizontal],
] as const;
function Preferences({ boot }: { boot: Boot }) {
  const [c, set] = useState(boot.config!);
  const [saved, setSaved] = useState(c);
  const [tab, go] = useState(boot.error ? 1 : 0);
  const [error, fail] = useState(boot.error);
  const [success, done] = useState(false);
  const [visible, reveal] = useState(false);
  const [saving, wait] = useState(false);
  const edit = (p: Partial<Config>) => {
    set((prev) => ({ ...prev, ...p }));
    fail("");
    done(false);
  };
  const dirty = JSON.stringify(saved) !== JSON.stringify(c);
  const save = async () => {
    wait(true);
    try {
      await invoke("save", { config: c });
      setSaved(c);
      done(true);
      fail("");
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  };
  const field = (
    label: string,
    v: string,
    placeholder: string,
    fn: (s: string) => void,
    extra?: ReactNode,
  ) => (
    <label className="field">
      <span>{label}</span>
      <div className="control">
        <input
          spellCheck={false}
          autoComplete="off"
          value={v}
          placeholder={placeholder}
          onChange={(e) => fn(e.target.value)}
        />
        {extra}
      </div>
    </label>
  );
  return (
    <div className="prefs">
      <aside onMouseDown={drag}>
        <div className="brand">
          <img src={logo} />
          Quick Ask
        </div>
        <div className="nav">
          {tabs.map(([name, I], i) => (
            <button
              key={name}
              className={tab === i ? "on" : ""}
              onClick={() => go(i)}
            >
              <I />
              {name}
            </button>
          ))}
        </div>
        <div className="ver">
          <span className="dot" />
          Linux&nbsp; · &nbsp;v0.1.4
        </div>
      </aside>
      <main>
        <header onMouseDown={drag}>
          <h1>{tabs[tab][0]}</h1>
          {xButton}
        </header>
        <section
          className={tab === 0 && c.provider === "api" ? "page api" : "page"}
        >
          {tab === 0 && (
            <>
              <p>保存后，新打开的提问窗口将使用所选服务。</p>
              <div className="providers">
                <button
                  className={c.provider === "codex" ? "chosen" : ""}
                  onClick={() => edit({ provider: "codex" })}
                >
                  <Terminal />
                  <div>
                    <b>Codex CLI</b>
                    <small>使用本机登录</small>
                  </div>
                  <i />
                </button>
                <button
                  className={c.provider === "api" ? "chosen" : ""}
                  onClick={() => edit({ provider: "api" })}
                >
                  <Unplug />
                  <div>
                    <b>兼容接口</b>
                    <small>云端或本地模型</small>
                  </div>
                  <i />
                </button>
              </div>
              {c.provider === "codex" ? (
                <>
                  {field(
                    "模型名称（可选）",
                    c.codexModel,
                    "跟随 Codex 默认模型",
                    (codexModel) => edit({ codexModel }),
                  )}
                  <div className="note">
                    <ShieldCheck />
                    <div>
                      <b>使用独立的临时会话</b>
                      <small>
                        沿用本机 Codex CLI
                        的登录和模型配置。截图提问需要支持图片输入的模型。发送前可以在浮窗里预览选区。
                      </small>
                    </div>
                  </div>
                </>
              ) : (
                <>
                  <div className="presets">
                    快速填写
                    <button
                      onClick={() =>
                        edit({
                          endpoint: "https://api.openai.com/v1",
                          token: "",
                          model: "",
                          remember: false,
                        })
                      }
                    >
                      OpenAI
                    </button>
                    <button
                      onClick={() =>
                        edit({
                          endpoint: "http://127.0.0.1:11434/v1",
                          token: "",
                          model: "",
                          remember: false,
                        })
                      }
                    >
                      本机 Ollama
                    </button>
                  </div>
                  {field(
                    "服务地址",
                    c.endpoint,
                    "https://example.com/v1",
                    (endpoint) =>
                      edit({ endpoint, token: "", remember: false }),
                  )}
                  {field(
                    "模型名称",
                    c.model,
                    "填写服务商提供的模型 ID",
                    (model) => edit({ model }),
                  )}
                  <label className="field">
                    <span>API 密钥（本地服务可留空）</span>
                    <div className="control">
                      <input
                        type={visible ? "text" : "password"}
                        autoComplete="off"
                        value={c.token}
                        placeholder="仅发送至上方地址"
                        onChange={(e) => edit({ token: e.target.value })}
                      />
                      <button
                        type="button"
                        className="icon"
                        onClick={(e) => {
                          e.preventDefault();
                          reveal(!visible);
                        }}
                      >
                        {visible ? <EyeOff /> : <Eye />}
                      </button>
                    </div>
                  </label>
                  <label className="checkbox">
                    <input
                      type="checkbox"
                      checked={c.remember}
                      onChange={(e) => edit({ remember: e.target.checked })}
                    />
                    在本机保存明文密钥（仅当前用户可读）
                  </label>
                  <small>
                    使用 Chat Completions 格式。更改服务地址会清空密钥。
                  </small>
                </>
              )}
            </>
          )}
          {tab === 1 && (
            <>
              <p>点击组合键即可重新录入。Win 指键盘上的 Super 键。</p>
              <div className="option">
                <div>
                  <b>点选提问</b>
                  <small>出现小问号后，划选文字或单击控件。</small>
                </div>
                <Key value={c.askKey} change={(askKey) => edit({ askKey })} />
              </div>
              <div className="option">
                <div>
                  <b>截图提问</b>
                  <small>冻结当前屏幕，拖动框选。</small>
                </div>
                <Key
                  value={c.captureKey}
                  change={(captureKey) => edit({ captureKey })}
                />
              </div>
              <button
                className="reset"
                onClick={() =>
                  edit({ askKey: "Shift+Win+Q", captureKey: "Shift+Win+A" })
                }
              >
                <RotateCcw />
                恢复默认快捷键
              </button>
              <div className="note">
                <Command />
                <div>
                  <b>浮窗内操作</b>
                  <small>
                    Enter 发送，Shift + Enter 换行，Esc 取消选取或关闭浮窗。
                  </small>
                </div>
              </div>
            </>
          )}
          {tab === 2 && (
            <>
              <p>每次由你选择内容，确认提问后才会发送给模型。</p>
              <Switch
                label="获取附近上下文"
                detail="尝试读取附近文字、控件信息或本地 Codex 对话。开启后，截图提问还会默认附上当前显示器的整屏截图。"
                enabled={c.context}
                set={(context) => edit({ context })}
              />
              <Switch
                label="划词后自动弹出"
                detail="在其他应用中选中文字后显示提问框。关闭后只响应快捷键或托盘操作。"
                enabled={c.automatic}
                set={(automatic) => edit({ automatic })}
              />
              <div className="note">
                <MousePointer2 />
                <div>
                  <b>发送前检查截图</b>
                  <small>
                    整屏截图可能包含其他窗口和通知。点击「预览选区」检查图片，取消勾选「附上整屏」即可只发送选区图片。文字上下文可单独取消。
                  </small>
                </div>
              </div>
            </>
          )}
          {tab === 3 && (
            <>
              <p>关闭设置窗口后，Quick Ask 会留在系统托盘。</p>
              <Switch
                label="登录桌面后自动启动"
                detail="启动后只显示托盘图标。"
                enabled={c.autostart}
                set={(autostart) => edit({ autostart })}
              />
              <div className="note">
                <MessageCircleQuestion />
                <div>
                  <b>关于 Quick Ask</b>
                  <small>
                    Linux X11 原型 · Rust + Tauri
                    <br />
                    每个浮窗独立保存本次追问。点击「这是什么？」只要求首答简短，自定义问题和追问不限制篇幅。
                  </small>
                </div>
              </div>
            </>
          )}
        </section>
        <footer>
          {error ? (
            <span className="warning" role="alert">
              {error}
            </span>
          ) : success ? (
            <span className="good">
              <Check />
              已保存
            </span>
          ) : (
            <span>{dirty ? "有未保存的更改" : ""}</span>
          )}
          <button
            className="save"
            disabled={saving || (!dirty && !error)}
            onClick={save}
          >
            保存设置
          </button>
        </footer>
      </main>
    </div>
  );
}
function Panel({ boot }: { boot: Boot }) {
  const s = boot.source!;
  const [turns, update] = useState<Turn[]>([]);
  const [question, type] = useState("");
  const [pending, busy] = useState(false);
  const [checking, preview] = useState(false);
  const [context, include] = useState(Boolean(s.context));
  const [screen, includeScreen] = useState(Boolean(s.screen));
  const [viewScreen, setViewScreen] = useState(false);
  const [sel, select] = useState<{ text: string; excerpt: string } | null>(
    null,
  );
  const input = useRef<HTMLTextAreaElement>(null);
  const scroll = useRef<HTMLDivElement>(null);
  const generation = useRef(0);
  const chat = turns.length > 0;
  const image = !!s.image;
  const [details, showDetails] = useState(false);
  const compact = !chat && !details;
  const heightRef = useRef(84);
  const [zoom, expand] = useState(false);
  const active = () => void invoke("activate");
  useEffect(() => {
    if (!boot.passive) input.current?.focus();
  }, []);
  useEffect(() => {
    const area = input.current!;
    area.style.height = "auto";
    area.style.height = Math.min(128, area.scrollHeight) + "px";
    const height =
      (details ? (image ? 320 : 210) : 84) +
      (details && s.screen ? 34 : 0) +
      Math.max(0, Math.min(128, area.scrollHeight) - 22) +
      (details && checking ? 128 : 0) +
      (details && zoom ? 215 : 0);
    if (!chat && height !== heightRef.current) {
      heightRef.current = height;
      void invoke("grow", { height, chat: false, compact });
    }
  }, [question, checking, zoom, details, chat]);
  useEffect(() => {
    const el = scroll.current;
    if (el && el.scrollHeight - el.scrollTop - el.clientHeight < 130)
      el.scrollTop = el.scrollHeight;
  }, [turns]);
  const send = async (brief: boolean) => {
    const q = brief ? "这是什么？" : question.trim();
    if (!q || pending) return;
    const id = ++generation.current;
    active();
    busy(true);
    type("");
    preview(false);
    expand(false);
    select(null);
    const turn: Turn = { question: q, brief, answer: "" };
    const show = () => {
      if (generation.current === id) update([...turns, { ...turn }]);
    };
    show();
    if (!chat) void invoke("grow", { height: 460, chat: true, compact: false });
    requestAnimationFrame(() => {
      if (scroll.current)
        scroll.current.scrollTop = scroll.current.scrollHeight;
    });
    const events = new Channel<{ delta: string }>();
    events.onmessage = ({ delta }) => {
      turn.answer += delta;
      show();
    };
    try {
      await invoke("ask", {
        request: {
          question: q,
          brief,
          context,
          screen,
          history: turns.filter((t) => !t.error && t.answer),
        },
        events,
      });
    } catch (e) {
      turn.error = String(e);
      show();
    } finally {
      if (id === generation.current) {
        busy(false);
        input.current?.focus();
      }
    }
  };
  const halt = () => {
    generation.current++;
    void invoke("stop");
    busy(false);
    update((ts) =>
      ts.map((t, i) => (i === ts.length - 1 ? { ...t, error: "已停止" } : t)),
    );
  };
  function selected() {
    const selection = getSelection(),
      str = selection?.toString().trim();
    const parent = selection?.anchorNode?.parentElement?.closest(".answer");
    if (str && parent) {
      const v = parent.textContent || "";
      const pos = v.indexOf(str);
      select({
        text: str,
        excerpt: v.slice(Math.max(0, pos - 900), pos + str.length + 1100),
      });
    } else select(null);
  }
  return (
    <div
      className={"panel " + (chat ? "chat" : compact ? "compact" : "preview")}
      onMouseDown={active}
      onKeyDown={active}
    >
      <header onMouseDown={drag}>
        <img src={logo} />
        <b>Quick Ask</b>
        <span className="service">{boot.provider}</span>
        <button
          className="icon"
          title="打开设置"
          onClick={() => void invoke("preferences")}
        >
          <Settings2 />
        </button>
        {xButton}
      </header>
      <div className="feed" ref={scroll} onMouseUp={selected}>
        {s.screen && (
          <div className="image-options">
            <div role="group" aria-label="预览图片">
              <button
                aria-pressed={!viewScreen}
                onClick={() => setViewScreen(false)}
              >
                <ScanLine />
                选区
              </button>
              <button
                aria-pressed={viewScreen}
                onClick={() => setViewScreen(true)}
              >
                <Monitor />
                整屏
              </button>
            </div>
            <span>
              {screen ? "将附上当前显示器的整屏截图" : "仅发送选区图片"}
            </span>
          </div>
        )}
        {image ? (
          <img
            className={"shot" + (zoom ? " zoom" : "")}
            title="点击放大或还原"
            onClick={() => expand(!zoom)}
            src={"data:image/png;base64," + (viewScreen ? s.screen : s.image)}
            alt={viewScreen ? "整屏截图预览" : "选区截图预览"}
          />
        ) : (
          <div className="quote">{s.text}</div>
        )}
        <div className="meta">
          {viewScreen ? <Monitor /> : image ? <Picture /> : <TextSelect />}
          <span>{viewScreen ? "当前显示器" : s.name}</span>
          {s.context ? (
            <button
              className={context ? "good" : ""}
              onClick={() => preview(!checking)}
            >
              {s.screen
                ? context
                  ? "已附文字"
                  : "未附文字"
                : context
                  ? "已附上下文"
                  : "仅选区"}
              <ChevronDown />
            </button>
          ) : !s.screen ? (
            <span>{image ? "仅截图" : "仅选区"}</span>
          ) : null}
        </div>
        {checking && (
          <div className="inspect">
            <label className="checkbox">
              <input
                type="checkbox"
                checked={context}
                onChange={(e) => include(e.target.checked)}
              />
              {s.screen ? "发送时附上以下文字" : "发送时附上以下内容"}
            </label>
            <div>{s.context}</div>
          </div>
        )}
        {turns.map((t, i) => (
          <article key={i}>
            <div className="question">{t.question}</div>
            <div className="answer">
              {t.answer ? (
                <Markdown
                  remarkPlugins={[remarkMath]}
                  rehypePlugins={[rehypeKatex]}
                  components={{
                    img: () => null,
                    a: ({ children }) => (
                      <span className="link">{children}</span>
                    ),
                  }}
                >
                  {t.answer
                    .replace(
                      /\\\[([\s\S]*?)\\\]/g,
                      (_, v) => "\n$$\n" + v + "\n$$\n",
                    )
                    .replace(/\\\((.*?)\\\)/g, (_, v) => "$" + v + "$")}
                </Markdown>
              ) : !t.error ? (
                <span className="waiting">正在思考…</span>
              ) : null}
              {t.error && (
                <div className="warning">
                  <CircleAlert />
                  {t.error}
                </div>
              )}
            </div>
          </article>
        ))}
      </div>
      {sel && (
        <button
          className="nest"
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => {
            void invoke("nested", {
              selection: sel.text,
              excerpt: sel.excerpt,
            });
            select(null);
            getSelection()?.removeAllRanges();
          }}
        >
          <MessageCircleQuestion />
          就选中内容打开新浮窗
        </button>
      )}
      {!chat && (
        <div className="launch-row" onMouseDown={drag}>
          <button className="brief" onClick={() => send(true)}>
            <CircleHelp />
            这是什么？
          </button>
          <div className="peek-tools">
            <button
              className="peek"
              aria-expanded={details}
              onClick={() => showDetails(!details)}
            >
              {image ? (
                <img src={"data:image/png;base64," + s.image} alt="" />
              ) : (
                <TextSelect />
              )}
              {details ? "收起预览" : "预览选区"}
            </button>
            {compact && xButton}
          </div>
        </div>
      )}
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void send(false);
        }}
      >
        <textarea
          ref={input}
          rows={1}
          maxLength={5000}
          placeholder={
            chat ? "继续追问…" : image ? "针对选区提问…" : "针对选中文字提问…"
          }
          value={question}
          onChange={(e) => type(e.target.value)}
          onKeyDown={(e) => {
            if (
              e.key === "Enter" &&
              !e.shiftKey &&
              !e.nativeEvent.isComposing &&
              e.keyCode !== 229
            ) {
              e.preventDefault();
              void send(false);
            }
          }}
        />
        {s.screen && (
          <button
            className="include-screen"
            type="button"
            role="checkbox"
            aria-checked={screen}
            aria-label="提问时附上当前显示器的整屏截图"
            title={
              screen ? "点击取消附加整屏截图" : "点击附上当前显示器的整屏截图"
            }
            onClick={() => includeScreen(!screen)}
          >
            <span>{screen && <Check />}</span>
            附上整屏
          </button>
        )}
        {pending ? (
          <button
            key="stop"
            className="send"
            type="button"
            aria-label="停止"
            onClick={halt}
          >
            <Square size={12} fill="currentColor" />
          </button>
        ) : (
          <button
            key="send"
            aria-label="发送"
            type="submit"
            className="send"
            disabled={!question.trim()}
          >
            <ArrowUp />
          </button>
        )}
      </form>
    </div>
  );
}
const root = createRoot(document.getElementById("root")!);
window.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && !e.defaultPrevented && !e.isComposing) close();
});
invoke<Boot>("boot")
  .then((boot) => {
    root.render(
      boot.config ? <Preferences boot={boot} /> : <Panel boot={boot} />,
    );
    void win.show().then(() => {
      if (!boot.passive) return win.setFocus();
    });
  })
  .catch((e) => {
    root.render(<div className="warning">{String(e)}</div>);
    void win.show();
  });
