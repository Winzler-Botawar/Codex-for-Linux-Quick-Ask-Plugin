/**
 * Account and Relay API-key client.
 *
 * This module deliberately keeps credentials in the caller's memory. In
 * particular, the one-time `secret` returned by createApiKey is never written
 * to the desktop settings file. The Relay request client can use the
 * short-lived access token as its Bearer token.
 */

export type AuthChannel = "email" | "phone";

export type DeviceInfo = {
  name: string;
  platform: string;
  app_version: string;
};

export type AuthAccount = {
  id: string;
  email?: string;
  status: string;
  currency?: string;
  created_at?: string;
};

export type AuthResponse = {
  access_token: string;
  refresh_token: string;
  expires_in: number;
  account: AuthAccount;
};

export type RegistrationPending = {
  email: string;
  expires_in: number;
};

/** Summary returned by API-key list endpoints. */
export type RelayApiKey = ApiKeySummary & {
  /** One-time secret, present only in createApiKey's in-memory result. */
  key?: string;
  secret?: string;
};

export type ChallengePurpose = "register" | "login" | "change_contact";

export type ChallengeResponse = {
  challenge_id: string;
  expires_in: number;
  retry_after: number;
};

export type ApiKeySummary = {
  id: string;
  prefix: string;
  name: string;
  scopes?: string[];
  created_at: string;
  expires_at?: string | null;
  last_used_at: string | null;
};
export type ApiKeyResponse = {
  key: ApiKeySummary;
  /** Returned only once. Never save this in desktop settings. */
  secret: string;
};

export type AuthErrorBody = {
  code?: string;
  message?: string;
  request_id?: string | null;
  retryable?: boolean;
  action?: string;
  details?: Record<string, unknown>;
};

export class AuthApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly requestId: string | null;
  readonly retryable: boolean;
  readonly action: string | null;

  constructor(status: number, error: AuthErrorBody | null) {
    super(error?.message || `认证请求失败（${status}）`);
    this.name = "AuthApiError";
    this.status = status;
    this.code = error?.code || "auth_http_error";
    this.requestId = error?.request_id ?? null;
    this.retryable = Boolean(error?.retryable);
    this.action = error?.action ?? null;
  }
}

function base(baseUrl: string) {
  let value = baseUrl.trim().replace(/\/$/, "");
  // The desktop settings accept either https://host or https://host/v1.
  if (value.endsWith("/v1")) value = value.slice(0, -3).replace(/\/$/, "");
  if (!value) {
    throw new AuthApiError(0, {
      code: "auth_endpoint_missing",
      message: "未配置中转站服务地址",
      action: "configure",
    });
  }
  return value;
}

function bearer(accessToken: string): Record<string, string> {
  const token = accessToken.trim();
  if (!token)
    throw new AuthApiError(0, {
      code: "auth_token_missing",
      message: "请先登录中转站",
      action: "login",
    });
  return { Authorization: `Bearer ${token}` };
}

async function readError(response: Response): Promise<AuthErrorBody | null> {
  try {
    const body = (await response.json()) as unknown;
    if (typeof body !== "object" || body === null) return null;
    if ("error" in body) {
      const wrapped = (body as { error?: unknown }).error;
      return typeof wrapped === "object" && wrapped !== null
        ? (wrapped as AuthErrorBody)
        : null;
    }
    return body as AuthErrorBody;
  } catch {
    return null;
  }
}

async function ensureOk(response: Response): Promise<void> {
  if (!response.ok) throw new AuthApiError(response.status, await readError(response));
}

async function json<T>(
  baseUrl: string,
  path: string,
  init: RequestInit,
): Promise<T> {
  const response = await fetch(`${base(baseUrl)}${path}`, init);
  await ensureOk(response);
  return (await response.json()) as T;
}

export function requestChallenge(
  baseUrl: string,
  channel: AuthChannel,
  address: string,
  purpose: ChallengePurpose,
  signal?: AbortSignal,
): Promise<ChallengeResponse> {
  return json<ChallengeResponse>(baseUrl, "/v1/auth/challenge", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ channel, address: address.trim(), purpose }),
    signal,
  });
}

async function authenticate<T>(
  baseUrl: string,
  path: "/register" | "/login",
  email: string,
  password: string,
  signal?: AbortSignal,
): Promise<T> {
  return json<T>(baseUrl, `/v1/auth${path}`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ email: email.trim(), password }),
    signal,
  });
}

export function register(
  baseUrl: string,
  email: string,
  password: string,
  signal?: AbortSignal,
): Promise<RegistrationPending | AuthResponse> {
  return authenticate<RegistrationPending | AuthResponse>(baseUrl, "/register", email, password, signal);
}

export function login(
  baseUrl: string,
  email: string,
  password: string,
  signal?: AbortSignal,
) {
  return authenticate<AuthResponse>(baseUrl, "/login", email, password, signal);
}

export function refresh(
  baseUrl: string,
  refreshToken: string,
  signal?: AbortSignal,
): Promise<AuthResponse> {
  return json<AuthResponse>(baseUrl, "/v1/auth/refresh", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ refresh_token: refreshToken }),
    signal,
  });
}

export async function logout(
  baseUrl: string,
  accessToken: string,
  signal?: AbortSignal,
): Promise<void> {
  const response = await fetch(`${base(baseUrl)}/v1/auth/logout`, {
    method: "POST",
    headers: bearer(accessToken),
    signal,
  });
  await ensureOk(response);
}

export function listApiKeys(
  baseUrl: string,
  accessToken: string,
  signal?: AbortSignal,
): Promise<{ keys: ApiKeySummary[] }> {
  return json<{ keys: ApiKeySummary[] }>(baseUrl, "/v1/api-keys", {
    headers: bearer(accessToken),
    signal,
  });
}

export function createApiKey(
  baseUrl: string,
  accessToken: string,
  name = "Quick Ask Desktop",
  scopes?: string[],
  expiresAt?: string,
  signal?: AbortSignal,
): Promise<ApiKeyResponse> {
  const body: { name: string; scopes?: string[]; expires_at?: string } = {
    name: name.trim(),
  };
  if (scopes?.length) body.scopes = scopes;
  if (expiresAt) body.expires_at = expiresAt;
  return json<ApiKeyResponse>(baseUrl, "/v1/api-keys", {
    method: "POST",
    headers: { ...bearer(accessToken), "Content-Type": "application/json" },
    body: JSON.stringify(body),
    signal,
  });
}

export async function revokeApiKey(
  baseUrl: string,
  accessToken: string,
  keyId: string,
  signal?: AbortSignal,
): Promise<void> {
  const response = await fetch(`${base(baseUrl)}/v1/api-keys/${encodeURIComponent(keyId)}`, {
    method: "DELETE",
    headers: bearer(accessToken),
    signal,
  });
  await ensureOk(response);
}

/** Keep access and refresh tokens together without writing either token to disk. */
export type AuthSession = AuthResponse;
