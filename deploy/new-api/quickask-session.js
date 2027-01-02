// Served on api.quickask.app. Keep all New API tokens on this origin.
(() => {
  "use strict";
  if (parent === window || location.origin !== "https://api.quickask.app") return;
  const site = "https://quickask.app";
  const send = data => parent.postMessage({type: "quickask-session", ...data}, site);
  const channel = typeof BroadcastChannel === "function" ? new BroadcastChannel("new-api:auth-session") : null;
  const source = crypto.randomUUID();
  let sid;
  let recent;
  let clearRecent;
  const hasSession = () => document.cookie.split(";").some(c => c.trim().startsWith("new_api_has_session="));

  function announce(kind) {
    channel?.postMessage({kind, sid, source, nonce: crypto.randomUUID(), timestamp: Date.now()});
  }
  channel?.addEventListener("message", ({data}) => {
    if (data?.kind === "authenticated" || data?.kind === "signed_out") {
      recent = null;
      send({changed: true});
    }
  });

  async function post(path, body, headers = {}) {
    const response = await fetch("/api/user/" + path, {
      method: "POST", credentials: "same-origin", redirect: "error", cache: "no-store",
      signal: AbortSignal.timeout(12000),
      headers: body ? {"Content-Type": "application/json"} : headers,
      body: body && JSON.stringify(body),
    });
    if (response.status === 429) throw new Error("请求过于频繁，请稍后重试");
    const result = await response.json();
    if (path === "auth/refresh" && response.status === 401) return null;
    if (!response.ok || result.success !== true) {
      const error = new Error(result.message || "账户请求失败");
      error.code = result.code;
      throw error;
    }
    return result.data;
  }

  async function refresh() {
    // Same hint, refresh lock and rotation retry used by the New API console.
    if (!hasSession()) return null;
    for (const delay of [0, 80, 200, 500]) {
      if (delay) await new Promise(resolve => setTimeout(resolve, delay));
      try { return await post("auth/refresh"); }
      catch (error) { if (error.code !== "AUTH_REFRESH_RACE") throw error; }
    }
    throw new Error("会话更新中，请稍后重试");
  }

  async function run({action, username, password, email, challenge}) {
    let bundle;
    if (action === "register" || action === "login") {
      if (action === "register") await post("register", {username, password, email});
      bundle = await post("login", {username, password});
      if (!bundle?.session?.sid || !bundle.user) throw new Error("登录未完成，请检查账户验证设置");
      sid = bundle.session.sid;
      announce("authenticated");
    } else {
      // Avoid rotating the refresh cookie again immediately after displaying consent.
      bundle = action === "desktop" && recent && channel && hasSession() && recent.challenge === challenge
        ? recent.bundle : await refresh();
      recent = null;
      if (action === "desktop") {
        if (!sid || bundle?.session?.sid !== sid || bundle.user.username !== username) {
          send({changed: true});
          throw new Error("登录状态已更改，请重新确认");
        }
        const response = await fetch("/desktop-auth/authorize", {
          method: "POST", credentials: "omit", redirect: "error", cache: "no-store",
          signal: AbortSignal.timeout(10000),
          headers: {"Content-Type": "application/json", Authorization: "Bearer " + bundle.access_token},
          body: JSON.stringify({username, challenge}),
        });
        const result = await response.json();
        if (!response.ok || !result.success) throw new Error(result.message || "桌面授权失败");
        return result.data.code;
      }
      if (action === "logout" && bundle) {
        if (!sid || bundle.session.sid !== sid) {
          send({changed: true});
          throw new Error("登录账户已更换，请重新确认");
        }
        await post("auth/logout", null, {
          Authorization: "Bearer " + bundle.access_token, "X-Auth-Session": sid,
        });
        announce("signed_out");
        bundle = null;
      }
      sid = bundle?.session.sid;
    }
    if (challenge && bundle) {
      recent = {challenge, bundle};
      clearTimeout(clearRecent);
      clearRecent = setTimeout(() => { recent = null; }, 60000);
    }
    const user = bundle?.user;
    return user ? {username: user.username, email: user.email} : null;
  }

  window.addEventListener("message", async ({origin, source, data}) => {
    if (origin !== site || source !== parent || data?.type !== "quickask-session") return;
    if (!["login", "register", "restore", "logout", "desktop"].includes(data.action)) return;
    const id = data.id;
    try {
      const result = navigator.locks
        ? await navigator.locks.request("new-api:auth-refresh", () => run(data))
        : await run(data);
      send(data.action === "desktop" ? {id, code: result} : {id, user: result});
    } catch (error) {
      send({id, error: error.message || "账户服务暂时不可用"});
    }
  });
  send({ready: true});
})();
