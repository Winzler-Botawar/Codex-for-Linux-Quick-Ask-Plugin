import { useEffect, useRef, useState } from "react";
import { Check, ChevronDown, Cpu } from "lucide-react";
import openaiIcon from "./assets/provider-icons/openai.svg";
import deepseekIcon from "./assets/provider-icons/deepseek.ico";
export type RelayModel = {
  id: string;
  name: string;
  provider?: string;
  supports_images?: boolean;
  max_input_tokens?: number;
  input_token_price?: number;
  output_token_price?: number;
  currency?: string;
  multiplier?: number;
  variable?: boolean;
};

type Props = {
  models: RelayModel[];
  value: string;
  onChange: (id: string) => void;
  onOpen: () => void;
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
    model.name !== model.id ? model.id : "",
    model.supports_images == null ? "" : model.supports_images ? "支持图片" : "仅文本",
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

function Pricing({model}: {model: RelayModel}) {
  return <span className="model-option-pricing">
    {model.variable ? <b>动态计价</b> : <>
      {model.multiplier != null && <b>倍率 ×{model.multiplier}</b>}
      {model.input_token_price != null && <small>
        1M 输入 {price(model.input_token_price, model.currency)} · 输出 {price(model.output_token_price, model.currency)}
      </small>}
    </>}
  </span>;
}

export function RelayModelPicker({ models, value, onChange, onOpen }: Props) {
  const root = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  const selected = models.find((model) => model.id === value);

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
        onClick={() => { if (!open) onOpen(); setOpen(!open); }}
      >
        {selected ? (
          <>
            <ModelLogo model={selected} />
            <span className="model-option-name">
              <strong>{selected.name || selected.id}</strong>
              <small>{modelDetails(selected)}</small>
            </span>
            <Pricing model={selected} />
          </>
        ) : (
          <span className="relay-model-empty">{value || "选择模型"}</span>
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
              <Pricing model={model} />
              {model.id === (selected?.id || value) && <Check className="model-option-check" />}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
