import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Check, ChevronDown, Cpu } from "lucide-react";
import openaiIcon from "./assets/provider-icons/openai.svg";
import deepseekIcon from "./assets/provider-icons/deepseek.ico";

type Props = {
  endpoint: string;
  token: string;
  value: string;
  onChange: (id: string) => void;
};

type ModelOption = {
  id: string;
  name: string;
  provider?: string;
  multiplier?: number;
  inputPrice?: number;
  outputPrice?: number;
  currency?: string;
};

function currencySymbol(currency?: string) {
  return { USD: "$", CNY: "¥", EUR: "€", GBP: "£" }[currency || ""] || currency || "";
}

function price(value?: number, currency?: string) {
  if (value === undefined || !Number.isFinite(value)) return "—";
  return `${currencySymbol(currency)}${value.toLocaleString("en-US", {
    maximumFractionDigits: 6,
  })}`;
}

function providerIcon(model: ModelOption) {
  const provider = `${model.provider || ""} ${model.name} ${model.id}`.toLowerCase();
  if (provider.includes("openai") || /(^|[-_])gpt[-_\d]/.test(provider)) return openaiIcon;
  if (provider.includes("deepseek")) return deepseekIcon;
  return null;
}

export function CompatibleModel({ endpoint, token, value, onChange }: Props) {
  const input = useRef<HTMLInputElement>(null);
  const [open, setOpen] = useState(false);
  const [models, setModels] = useState<ModelOption[]>([]);
  const [message, setMessage] = useState("");
  const [active, setActive] = useState(-1);
  const [filter, setFilter] = useState("");
  const options = models.filter((model) =>
    `${model.name} ${model.id}`.toLowerCase().includes(filter),
  );

  useEffect(() => {
    if (!open) return;
    // A response from a previous address, credential or opening must not
    // replace the current list. Only send credentials on explicit expansion.
    let current = true;
    setModels([]);
    setActive(-1);
    setMessage("正在获取模型…");
    invoke<ModelOption[]>("compatible_models", { endpoint, token }).then(
      (models) => {
        if (!current) return;
        setModels(models);
        setMessage("");
        setActive(models.findIndex((model) => model.id === input.current?.value));
      },
      (error) => {
        if (current) setMessage(String(error) + "，也可以手动填写模型 ID。");
      },
    );
    return () => {
      current = false;
    };
  }, [open, endpoint, token]);

  useEffect(() => {
    if (open && active >= 0) {
      document
        .getElementById("api-model-" + active)
        ?.scrollIntoView({ block: "nearest" });
    }
  }, [active, open]);

  function expand() {
    if (!endpoint.trim() || open) return;
    input.current?.focus();
    input.current?.select();
    setFilter("");
    setOpen(true);
  }
  function select(id: ModelOption) {
    onChange(id.id);
    setOpen(false);
    input.current?.focus();
  }
  return (
    <div className="field">
      <label htmlFor="api-model">模型名称</label>
      <div className="control compatible-model">
        <input
          ref={input}
          id="api-model"
          role="combobox"
          aria-expanded={open}
          aria-controls={open ? "api-model-options" : undefined}
          aria-autocomplete="list"
          aria-activedescendant={
            open && active >= 0 ? "api-model-" + active : undefined
          }
          placeholder="点击选择或手动填写模型 ID"
          spellCheck={false}
          autoComplete="off"
          value={value}
          onClick={expand}
          onBlur={() => setOpen(false)}
          onChange={(event) => {
            const text = event.target.value;
            onChange(text);
            setFilter(text.trim().toLowerCase());
            setActive(-1);
          }}
          onKeyDown={(event) => {
            if (event.nativeEvent.isComposing) return;
            const key = event.key;
            if (key === "ArrowDown" || key === "ArrowUp") {
              event.preventDefault();
              if (!open) expand();
              else if (options.length) {
                const last = options.length - 1;
                setActive(
                  key === "ArrowDown"
                    ? Math.min(active + 1, last)
                    : active <= 0
                      ? last
                      : active - 1,
                );
              }
            } else if (open && key === "Enter") {
              event.preventDefault();
              if (options[active]) select(options[active]);
              else setOpen(false);
            } else if (open && key === "Escape") {
              event.preventDefault();
              setOpen(false);
            }
          }}
        />
        <button
          type="button"
          className="icon"
          aria-label="选择模型"
          title={endpoint.trim() ? "获取可用模型" : "请先填写服务地址"}
          disabled={!endpoint.trim()}
          onMouseDown={(event) => event.preventDefault()}
          onClick={() => (open ? setOpen(false) : expand())}
        >
          <ChevronDown />
        </button>
        {open && (
          <div
            className="compatible-options"
            id="api-model-options"
            role="listbox"
            aria-label="可用模型"
            onMouseDown={(event) => event.preventDefault()}
          >
            {message || !options.length ? (
              <div role="status">
                {message || "没有匹配项，可直接保存手动填写的模型 ID。"}
              </div>
            ) : (
              options.map((model, index) => (
                <div
                  key={model.id}
                  id={"api-model-" + index}
                  role="option"
                  aria-selected={model.id === value}
                  className={index === active ? "highlight" : ""}
                  onClick={() => select(model)}
                >
                  <span className="model-option-logo" aria-hidden="true">
                    {providerIcon(model) ? (
                      <img src={providerIcon(model) || undefined} alt="" />
                    ) : (
                      <Cpu />
                    )}
                  </span>
                  <span className="model-option-name">
                    <strong>{model.name || model.id}</strong>
                    <small>{model.id}</small>
                  </span>
                  <span className="model-option-pricing">
                    <b>{model.multiplier == null ? "倍率 —" : `倍率 ×${model.multiplier}`}</b>
                    <small>1M 输入 {price(model.inputPrice, model.currency)} · 输出 {price(model.outputPrice, model.currency)}</small>
                  </span>
                  {model.id === value && <Check className="model-option-check" />}
                </div>
              ))
            )}
          </div>
        )}
      </div>
    </div>
  );
}
