/** Client for a local or hosted Quick Ask Relay. */

export type RelayImage = {
  mime_type: "image/png" | "image/jpeg" | "image/webp";
  data: string;
  detail?: "low" | "high" | "auto";
};

export type RelayHistoryTurn = { question: string; answer: string };

export type RelayRequest = {
  model: string;
  question: string;
  selected_text?: string;
  context_text?: string;
  images?: RelayImage[];
  history?: RelayHistoryTurn[];
  max_output_tokens?: number;
  client_request_id: string;
};

export type RelayAccepted = {
  request_id: string;
  status: "queued" | "running";
  created_at?: string;
  reconnect_until?: string;
  reserved_amount?: number;
};

export type RelayError = {
  code: string;
  message: string;
  request_id?: string | null;
  retryable?: boolean;
  action?: string;
  details?: Record<string, unknown>;
};

export type RelayStatus = {
  request_id: string;
  status: string;
  content_status: "available" | "deleting" | "deleted" | "expired" | "unavailable";
  created_at?: string;
  finished_at?: string | null;
  error?: RelayError | null;
};

export type RelayEvent = {
  id: string | null;
  event: string;
  data: Record<string, unknown>;
};

/** Optional access token for a hosted Relay. Local Relay calls leave this empty. */
export type RelayAuth = string | undefined;

export type RelayModel = {
  id: string;
  name: string;
  description?: string;
  provider: string;
  enabled: boolean;
  supports_images: boolean;
  max_input_tokens?: number;
  max_output_tokens?: number;
  input_token_price?: number;
  output_token_price?: number;
  currency?: string;
  multiplier?: number;
};

export type RelayModelsResponse = {
  catalog_version?: string;
  models: RelayModel[];
};

export class RelayApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly requestId: string | null;
  readonly retryable: boolean;
  readonly action: string | null;

  constructor(status: number, error: RelayError | null) {
    super(error?.message || `Relay 请求失败（${status}）`);
    this.name = "RelayApiError";
    this.status = status;
    this.code = error?.code || "relay_http_error";
    this.requestId = error?.request_id ?? null;
    this.retryable = Boolean(error?.retryable);
    this.action = error?.action ?? null;
  }
}

function base(baseUrl: string) {
  let value = baseUrl.trim().replace(/\/$/, "");
  // Relay routes already add /v1. Accept a pasted OpenAI-style base URL too.
  if (value.endsWith("/v1")) value = value.slice(0, -3).replace(/\/$/, "");
  if (!value) throw new RelayApiError(0, {
    code: "relay_endpoint_missing",
    message: "未配置 Relay 服务地址",
    retryable: false,
    action: "configure",
  });
  return value;
}

function headers(token?: RelayAuth, accept?: string): Record<string, string> {
  const result: Record<string, string> = {};
  if (accept) result.Accept = accept;
  const value = token?.trim();
  if (value) result.Authorization = `Bearer ${value}`;
  return result;
}

async function readError(response: Response): Promise<RelayError | null> {
  try {
    const body = (await response.json()) as unknown;
    if (typeof body !== "object" || body === null) return null;
    if ("error" in body) {
      const wrapped = (body as { error?: unknown }).error;
      return typeof wrapped === "object" && wrapped !== null ? (wrapped as RelayError) : null;
    }
    return body as RelayError;
  } catch {
    return null;
  }
}

async function ensureOk(response: Response) {
  if (!response.ok) throw new RelayApiError(response.status, await readError(response));
}

export async function listModels(
  baseUrl: string,
  signal?: AbortSignal,
  token?: RelayAuth,
): Promise<RelayModelsResponse> {
  const response = await fetch(`${base(baseUrl)}/v1/models`, {
    headers: headers(token),
    signal,
  });
  await ensureOk(response);
  return (await response.json()) as RelayModelsResponse;
}

export async function createQuickAsk(
  baseUrl: string,
  request: RelayRequest,
  signal?: AbortSignal,
  token?: RelayAuth,
): Promise<RelayAccepted> {
  const response = await fetch(`${base(baseUrl)}/v1/quick-ask`, {
    method: "POST",
    headers: { ...headers(token), "Content-Type": "application/json" },
    body: JSON.stringify(request),
    signal,
  });
  await ensureOk(response);
  return (await response.json()) as RelayAccepted;
}

export async function getQuickAsk(
  baseUrl: string,
  requestId: string,
  signal?: AbortSignal,
  token?: RelayAuth,
): Promise<RelayStatus> {
  const response = await fetch(`${base(baseUrl)}/v1/quick-ask/${encodeURIComponent(requestId)}`, {
    headers: headers(token),
    signal,
  });
  await ensureOk(response);
  return (await response.json()) as RelayStatus;
}

/** Read SSE events and retry a dropped stream up to three times. */
export async function* streamQuickAsk(
  baseUrl: string,
  requestId: string,
  lastEventId?: string | null,
  signal?: AbortSignal,
  token?: RelayAuth,
): AsyncGenerator<RelayEvent> {
  const endpoint = `${base(baseUrl)}/v1/quick-ask/${encodeURIComponent(requestId)}/events`;
  let resumeId = lastEventId || null;
  let reconnects = 0;
  const terminal = (event: string) =>
    event === "completed" || event === "failed" || event === "cancelled";
  while (true) {
    let reader: ReadableStreamDefaultReader<Uint8Array> | null = null;
    try {
      const requestHeaders = headers(token, "text/event-stream");
      if (resumeId) requestHeaders["Last-Event-ID"] = resumeId;
      const response = await fetch(endpoint, { headers: requestHeaders, signal });
      await ensureOk(response);
      if (!response.body) {
        throw new RelayApiError(502, {
          code: "relay_stream_missing",
          message: "Relay 没有返回流式响应",
          retryable: true,
          action: "retry",
        });
      }
      reader = response.body.getReader();
      const decoder = new TextDecoder();
      let buffer = "";
      let id: string | null = null;
      let event = "message";
      let data: string[] = [];
      const parse = (line: string): RelayEvent | null => {
        if (line === "") {
          if (!data.length) {
            id = null;
            event = "message";
            return null;
          }
          let payload: Record<string, unknown>;
          try {
            payload = JSON.parse(data.join("\n")) as Record<string, unknown>;
          } catch {
            payload = { text: data.join("\n") };
          }
          const result = { id, event, data: payload };
          id = null;
          event = "message";
          data = [];
          return result;
        }
        if (line.startsWith(":")) return null;
        const separator = line.indexOf(":");
        const field = separator < 0 ? line : line.slice(0, separator);
        const value = separator < 0 ? "" : line.slice(separator + 1).replace(/^ /, "");
        if (field === "id") id = value;
        else if (field === "event") event = value || "message";
        else if (field === "data") data.push(value);
        return null;
      };
      while (true) {
        const chunk = await reader.read();
        buffer += decoder.decode(chunk.value || new Uint8Array(), { stream: !chunk.done });
        buffer = buffer.replace(/\r\n/g, "\n").replace(/\r/g, "\n");
        let newline = buffer.indexOf("\n");
        while (newline >= 0) {
          const item = parse(buffer.slice(0, newline));
          buffer = buffer.slice(newline + 1);
          if (item) {
            if (item.id) resumeId = item.id;
            yield item;
            if (terminal(item.event)) {
              await reader.cancel().catch(() => undefined);
              return;
            }
          }
          newline = buffer.indexOf("\n");
        }
        if (chunk.done) {
          const item = parse(buffer);
          if (item) {
            if (item.id) resumeId = item.id;
            yield item;
            if (terminal(item.event)) return;
          }
          throw new RelayApiError(0, {
            code: "relay_stream_ended",
            message: "Relay 流式连接意外中断",
            retryable: true,
            action: "retry",
          });
        }
      }
    } catch (error) {
      if (reader) await reader.cancel().catch(() => undefined);
      if (signal?.aborted) throw error;
      if (error instanceof RelayApiError && !error.retryable) throw error;
      if (reconnects >= 3) throw error;
      reconnects += 1;
      await new Promise<void>((resolve, reject) => {
        const timer = setTimeout(resolve, 250 * reconnects);
        signal?.addEventListener(
          "abort",
          () => {
            clearTimeout(timer);
            reject(signal.reason || new DOMException("Aborted", "AbortError"));
          },
          { once: true },
        );
      });
    }
  }
}

export async function heartbeatQuickAsk(
  baseUrl: string,
  requestId: string,
  signal?: AbortSignal,
  token?: RelayAuth,
) {
  const response = await fetch(`${base(baseUrl)}/v1/quick-ask/${encodeURIComponent(requestId)}/heartbeat`, {
    method: "POST",
    headers: headers(token),
    signal,
  });
  await ensureOk(response);
  return response.status === 204 ? null : response.json();
}

/** Starts best-effort 60-second heartbeats and returns a stop function. */
export function startHeartbeat(
  baseUrl: string,
  requestId: string,
  intervalMs = 60_000,
  token?: RelayAuth,
): () => void {
  let stopped = false;
  const beat = async () => {
    if (stopped) return;
    try {
      await heartbeatQuickAsk(baseUrl, requestId, undefined, token);
    } catch {
      // The stream owns user-visible errors. Avoid an unhandled rejection here.
    }
  };
  void beat();
  const timer = setInterval(() => void beat(), intervalMs);
  return () => {
    stopped = true;
    clearInterval(timer);
  };
}

export async function cancelQuickAsk(
  baseUrl: string,
  requestId: string,
  signal?: AbortSignal,
  token?: RelayAuth,
): Promise<RelayStatus> {
  const response = await fetch(`${base(baseUrl)}/v1/quick-ask/${encodeURIComponent(requestId)}/cancel`, {
    method: "POST",
    headers: headers(token),
    signal,
  });
  await ensureOk(response);
  return (await response.json()) as RelayStatus;
}

/** Closing a window also purges prompt, images and answer content. */
export async function closeQuickAsk(
  baseUrl: string,
  requestId: string,
  signal?: AbortSignal,
  token?: RelayAuth,
): Promise<RelayStatus | null> {
  const response = await fetch(`${base(baseUrl)}/v1/quick-ask/${encodeURIComponent(requestId)}`, {
    method: "DELETE",
    headers: headers(token),
    signal,
  });
  await ensureOk(response);
  if (response.status === 204) return null;
  return (await response.json()) as RelayStatus;
}
