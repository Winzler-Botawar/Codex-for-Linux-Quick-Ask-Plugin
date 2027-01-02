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
import type { RelayModel } from "./RelayModelPicker";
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
  KeyRound,
  Globe,
  LogIn,
  LogOut,
} from "lucide-react";
import Markdown from "react-markdown";
import remarkMath from "remark-math";
import rehypeKatex from "rehype-katex";
import "katex/dist/katex.min.css";
import logo from "../src-tauri/icons/quick-ask.svg";
import { CompatibleModel } from "./CompatibleModel";
import { RelayModelPicker } from "./RelayModelPicker";
import { LANGUAGES, observeLocale, translate, type LanguageCode } from "./i18n";
import "./style.css";

type Config = {
  language: LanguageCode;
  provider: "api" | "codex" | "relay";
  codexModel: string;
  endpoint: string;
  model: string;
  relayModel: string;
  token: string;
  refreshToken: string;
  remember: boolean;
  askKey: string;
  context: boolean;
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
  account?: AuthAccount;
  language?: LanguageCode;
};
type AuthAccount = { username: string; email: string };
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
  ["账户", KeyRound],
] as const;
function Preferences({ boot }: { boot: Boot }) {
  const [c, set] = useState(boot.config!);
  const [saved, setSaved] = useState(c);
  const [tab, go] = useState(boot.error ? 1 : 0);
  const [error, fail] = useState(boot.error);
  const [success, done] = useState(false);
  const [visible, reveal] = useState(false);
  const [saving, wait] = useState(false);
  const [accountUsername, setAccountUsername] = useState("");
  const [accountPassword, setAccountPassword] = useState("");
  const [browserPending, setBrowserPending] = useState(false);
  const [accountBusy, setAccountBusy] = useState(false);
  const [accountError, setAccountError] = useState("");
  const [accountMessage, setAccountMessage] = useState("");
  const [accountProfile, setAccountProfile] = useState<AuthAccount | null>(boot.account ?? null);
  const [registerMode, setRegisterMode] = useState(false);
  const [models, setModels] = useState<RelayModel[]>([]);
  const [modelsBusy, setModelsBusy] = useState(false);
  const [modelsError, setModelsError] = useState("");
  useEffect(() => observeLocale(document.body, c.language), [c.language]);
  useEffect(() => { void win.setTitle(`Quick Ask · ${translate("设置", c.language)}`); }, [c.language]);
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
  const accountLogin = async (browser = false) => {
    if (!browser && (!accountUsername.trim() || !accountPassword)) {
      setAccountError("请输入用户名和密码");
      return;
    }
    if (accountBusy) return;
    setAccountBusy(true);
    setAccountError("");
    setAccountMessage("");
    try {
      setBrowserPending(browser);
      const profile = browser
        ? await invoke<AuthAccount>("browser_login")
        : await invoke<AuthAccount>("relay_login", {
            username: accountUsername.trim(), password: accountPassword, register: registerMode,
          });
      setBrowserPending(false);
      setAccountPassword("");
      setAccountProfile(profile);
      setModels([]);
      const next = { ...c, provider: "relay" as const };
      const available = await invoke<RelayModel[]>("relay_models");
      if (!available.some(m => m.id === next.relayModel)) {
        next.relayModel = available.length === 1 ? available[0].id : "";
      }
      set(next);
      await invoke("save", {config: next});
      setSaved(next);
      loadedAtLogin.current = true;
      setModels(available);
      setModelsBusy(false);
      setModelsError(available.length ? "" : "暂无可用的对话模型");
      go(0);
    } catch (e) {
      if (String(e) !== "已取消登录") setAccountError(String(e));
    } finally {
      setBrowserPending(false);
      setAccountBusy(false);
    }
  };
  const accountLogout = async () => {
    setAccountBusy(true);
    setAccountError("");
    try {
      await invoke("relay_logout");
      setAccountProfile(null);
      setModels([]);
      setRegisterMode(false);
      setAccountMessage("已退出登录");
    } catch (e) {
      setAccountError(String(e));
    } finally {
      setAccountBusy(false);
    }
  };
  const loadedAtLogin = useRef(false);
  const catalogRequest = useRef(0);
  const loadModels = async () => {
    if (c.provider !== "relay") return;
    const id = ++catalogRequest.current;
    setModelsBusy(true);
    setModelsError("");
    try {
      const available = await invoke<RelayModel[]>("relay_models");
      if (id !== catalogRequest.current) return;
      setModels(available);
      if (!available.length) setModelsError("暂无可用的对话模型");
      else if (!available.some(m => m.id === c.relayModel)) {
        if (!c.relayModel && available.length === 1) edit({relayModel: available[0].id});
        else setModelsError("请从列表中选择可用模型");
      }
    } catch (e) {
      if (id === catalogRequest.current) setModelsError(String(e));
    } finally {
      if (id === catalogRequest.current) setModelsBusy(false);
    }
  };
  useEffect(() => {
    if (tab === 0 && c.provider === "relay") {
      if (loadedAtLogin.current) loadedAtLogin.current = false;
      else void loadModels();
    }
    return () => { ++catalogRequest.current; };
  }, [tab, c.provider, accountProfile]);
  const field = (
    label: string,
    v: string,
    placeholder: string,
    fn: (s: string) => void,
    extra?: ReactNode,
    inputType = "text",
  ) => (
    <label className="field">
      <span>{label}</span>
      <div className="control">
        <input
          type={inputType}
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
              disabled={accountBusy && tab !== i}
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
          Linux&nbsp; · &nbsp;v0.1.7
        </div>
      </aside>
      <main>
        <header onMouseDown={drag}>
          <h1>{tabs[tab][0]}</h1>
          {xButton}
        </header>
        <section
          className={
            tab === 0 && (c.provider === "api" || c.provider === "relay")
              ? "page api"
              : "page"
          }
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
                <button
                  className={c.provider === "relay" ? "chosen" : ""}
                  onClick={() => edit({provider: "relay"})}
                >
                  <Cpu />
                  <div>
                    <b>Quick Ask 中转站</b>
                    <small>登录后自动配置</small>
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
                        的登录和模型配置。如需发送截图，请选用支持图片输入的模型。发送前可以在浮窗里预览选区。
                      </small>
                    </div>
                  </div>
                </>
              ) : c.provider === "relay" ? (
                <>
                  <div className="relay-service-card">
                    <div>
                      <b>Quick Ask 中转站</b>
                      <small>
                        {accountProfile?.username || "未登录"}
                      </small>
                    </div>
                    <button type="button" className="reset" onClick={() => go(4)}>
                      {accountProfile ? "管理账户" : "登录中转站"}
                    </button>
                    {accountProfile && (
                      <button type="button" className="reset" onClick={() =>
                        void invoke("open_wallet").catch(e => fail(String(e)))
                      }>打开钱包</button>
                    )}
                  </div>
                  <div className="field">
                    <span>模型</span>
                    <div className="control model-select-control">
                      <RelayModelPicker
                        models={models}
                        value={c.relayModel}
                        onOpen={() => { if (!modelsBusy) void loadModels(); }}
                        onChange={(relayModel) => { edit({ relayModel }); setModelsError(""); }}
                      />
                      <button
                        type="button"
                        className="icon"
                        title="刷新模型列表"
                        disabled={modelsBusy}
                        onClick={() => void loadModels()}
                      >
                        <RotateCcw />
                      </button>
                    </div>
                    <small>{modelsError || (modelsBusy ? "正在同步模型…" : "")}</small>
                  </div>
                </>
              ) : (
                <>
                  <div className="presets">
                    快速填写
                    <button
                      onClick={() =>
                        edit({
                          endpoint: "https://api.deepseek.com",
                          token: "",
                          model: "deepseek-flash",
                          remember: false,
                        })
                      }
                    >
                      DeepSeek
                    </button>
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
                    // Keep the endpoint and credential independent. Editing
                    // the endpoint must not erase a key the user has already
                    // entered, and an empty endpoint must not block key entry.
                    (endpoint) => edit({ endpoint }),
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
                  <CompatibleModel
                    endpoint={c.endpoint}
                    token={c.token}
                    value={c.model}
                    onChange={(model) => edit({ model })}
                  />
                </>
              )}
            </>
          )}
          {tab === 1 && (
            <>
              <p>点击组合键即可重新录入。Win 指键盘上的 Super 键。</p>
              <div className="option">
                <div>
                  <b>快速提问</b>
                  <small>看到问号后，像平时一样划选文字，或单击控件。</small>
                </div>
                <Key value={c.askKey} change={(askKey) => edit({ askKey })} />
              </div>
              <button
                className="reset"
                onClick={() => edit({ askKey: "Shift+Win+Q" })}
              >
                <RotateCcw />
                恢复默认快捷键
              </button>
              <div className="note">
                <ScanLine />
                <div>
                  <b>拖动框选截图</b>
                  <small>
                    从非文字区域拖动框选，画面保持实时更新，松开鼠标时截图。
                    <br />
                    要从可选文字上开始框选，请在问号出现后按住 Ctrl 再拖动。
                  </small>
                </div>
              </div>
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
                detail="尝试读取附近文字、控件信息或本地 Codex 对话。开启后，框选时还会默认附上当前显示器的整屏截图。"
                enabled={c.context}
                set={(context) => edit({ context })}
              />
              <div className="note">
                <MousePointer2 />
                <div>
                  <b>快捷键只对下一次选取生效</b>
                  <small>
                    平时划词或复制不会弹窗。按 {c.askKey}{" "}
                    后，下一次选取会打开提问浮窗。完成选取或按 Esc
                    即退出选取模式。
                  </small>
                </div>
              </div>
              <div className="note">
                <ShieldCheck />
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
              <label className="field">
                <span>界面语言</span>
                <div className="control">
                  <select
                    value={c.language}
                    onChange={(event) => edit({ language: event.target.value as LanguageCode })}
                  >
                    {LANGUAGES.map(({ code, label }) => <option key={code} value={code}>{label}</option>)}
                  </select>
                </div>
              </label>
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
          {tab === 4 && (
            <>
              {!accountProfile && c.provider !== "relay" && (
                <div className="warning" role="status">
                  登录后会自动切换到 Quick Ask 中转站，并配置服务地址。
                </div>
              )}
              {browserPending ? (
                <div className="profile-card" role="status">
                  <Globe />
                  <b>请在浏览器中确认登录</b>
                  <button className="reset account-logout" onClick={() => void invoke("cancel_browser_login")}>
                    取消
                  </button>
                </div>
              ) : !accountProfile ? (
                <>
                  {field(
                    registerMode ? "用户名" : "用户名或电子邮件",
                    accountUsername,
                    "与官网账户一致",
                    setAccountUsername,
                  )}
                  {field(
                    "密码",
                    accountPassword,
                    "至少 8 个字符",
                    setAccountPassword,
                    undefined,
                    "password",
                  )}
                  <div className="account-actions">
                    <button
                      className="save"
                      disabled={accountBusy || saving}
                      onClick={() => void accountLogin()}
                    >
                      <LogIn />
                      {accountBusy ? "处理中…" : registerMode ? "注册并登录" : "登录"}
                    </button>
                    {!registerMode && (
                      <button
                        className="browser-login"
                        disabled={accountBusy || saving}
                        onClick={() => void accountLogin(true)}
                      >
                        <Globe />
                        使用浏览器登录
                      </button>
                    )}
                  </div>
                  <button
                    type="button"
                    className="account-register-link"
                    disabled={accountBusy}
                    onClick={() => setRegisterMode((mode) => !mode)}
                  >
                    {registerMode ? "已有帐号？登录" : "还没有帐号？注册"}
                  </button>
                </>
              ) : (
                <>
                  <div className="profile-card">
                    <div className="profile-avatar" aria-hidden="true">
                      {(accountProfile.username || "Q").slice(0, 1).toUpperCase()}
                    </div>
                    <div>
                      <b>{accountProfile.username}</b>
                      {accountProfile.email && <small>{accountProfile.email}</small>}
                    </div>
                    <button
                      className="reset account-logout"
                      disabled={accountBusy}
                      onClick={() => void accountLogout()}
                    >
                      <LogOut />
                      退出登录
                    </button>
                  </div>
                </>
              )}
              {(accountError || accountMessage) && (
                <div className={accountError ? "warning" : "good"} role="status">
                  {accountError || accountMessage}
                </div>
              )}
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
            disabled={accountBusy || saving || (!dirty && !error)}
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
  useEffect(() => observeLocale(document.body, boot.language || "zh-CN"), [boot.language]);
  useEffect(() => {
    input.current?.focus();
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
  useEffect(() => {
    // A selection preview is transient. Once the user clicks elsewhere, the
    // unfocused floating window should disappear until a new selection is made.
    if (chat) return;
    // Tauri maps the newly-created webview through a focus transition. Arm the
    // outside-click close after that transition so the initial map is not
    // mistaken for the user leaving the preview.
    let armed = false;
    const timer = window.setTimeout(() => {
      armed = true;
    }, 300);
    const closePreview = () => {
      if (armed) close();
    };
    window.addEventListener("blur", closePreview);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener("blur", closePreview);
    };
  }, [chat]);
  const send = async (brief: boolean) => {
    const q = brief ? "这是什么？" : question.trim();
    if (!q || pending) return;
    const id = ++generation.current;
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
    try {
      const events = new Channel<{ delta: string }>();
      events.onmessage = ({ delta }) => {
        turn.answer += delta;
        show();
      };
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
    void win.show().then(() => win.setFocus());
  })
  .catch((e) => {
    root.render(<div className="warning">{String(e)}</div>);
    void win.show();
  });
