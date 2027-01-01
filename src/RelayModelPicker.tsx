import { useEffect, useRef, useState } from "react";
import { Check, ChevronDown, Cpu } from "lucide-react";
import openaiIcon from "./assets/provider-icons/openai.svg";
import deepseekIcon from "./assets/provider-icons/deepseek.ico";
import type { RelayModel } from "./local-api";

type Props = {
  models: RelayModel[];
  value: string;
  onChange: (id: string) => void;
  disabled?: boolean;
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

function providerIcon(model: RelayModel) {
  const provider = `${model.provider} ${model.name} ${model.id}`.toLowerCase();
  if (provider.includes("openai") || /(^|[-_])gpt[-_\d]/.test(provider)) return openaiIcon;
  if (provider.includes("deepseek")) return deepseekIcon;
  return null;
}

function modelDetails(model: RelayModel) {
  const input = model.max_input_tokens
    ? `上下文 ${model.max_input_tokens.toLocaleString("en-US")} tokens`
    : "";
  return [
    model.id,
    model.description,
    model.supports_images ? "支持图片" : "仅文本",
    input,
  ]
    .filter(Boolean)
    .join(" · ");
}

function ModelLogo({ model }: { model: RelayModel }) {
  const icon = providerIcon(model);
  return (
    <span className="model-option-logo" aria-hidden="true">
      {icon ? <img src={icon} alt="" /> : <Cpu />}
    </span>
  );
}

export function RelayModelPicker({ models, value, onChange, disabled }: Props) {
  const root = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  const selected = models.find((model) => model.id === value) || models[0];

  useEffect(() => {
    if (!open) return;
    const close = (event: MouseEvent) => {
      if (!root.current?.contains(event.target as Node)) setOpen(false);
    };
    document.addEventListener("mousedown", close);
    return () => document.removeEventListener("mousedown", close);
  }, [open]);

  return (
    <div className={`relay-model-picker${open ? " open" : ""}`} ref={root}>
      <button
        type="button"
        className="relay-model-trigger"
        role="combobox"
        aria-expanded={open}
        aria-haspopup="listbox"
        disabled={disabled || !models.length}
        onClick={() => setOpen((current) => !current)}
      >
        {selected ? (
          <>
            <ModelLogo model={selected} />
            <span className="model-option-name">
              <strong>{selected.name || selected.id}</strong>
              <small>{modelDetails(selected)}</small>
            </span>
            <span className="model-option-pricing">
              <b>
                {selected.multiplier == null ? "倍率 —" : `倍率 ×${selected.multiplier}`}
              </b>
              <small>
                1M 输入 {price(selected.input_token_price, selected.currency)} · 输出 {price(selected.output_token_price, selected.currency)}
              </small>
            </span>
          </>
        ) : (
          <span className="relay-model-empty">{disabled ? "请先登录中转站" : "暂无可用模型"}</span>
        )}
        <ChevronDown className="relay-model-chevron" aria-hidden="true" />
      </button>
      {open && models.length > 0 && (
        <div className="compatible-options relay-model-options" role="listbox" aria-label="中转站可用模型">
          {models.map((model) => (
            <button
              type="button"
              key={model.id}
              role="option"
              aria-selected={model.id === (selected?.id || value)}
              onClick={() => {
                onChange(model.id);
                setOpen(false);
              }}
            >
              <ModelLogo model={model} />
              <span className="model-option-name">
                <strong>{model.name || model.id}</strong>
                <small>{modelDetails(model)}</small>
              </span>
              <span className="model-option-pricing">
                <b>{model.multiplier == null ? "倍率 —" : `倍率 ×${model.multiplier}`}</b>
                <small>
                  1M 输入 {price(model.input_token_price, model.currency)} · 输出 {price(model.output_token_price, model.currency)}
                </small>
              </span>
              {model.id === (selected?.id || value) && <Check className="model-option-check" />}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
