"""Single-use, S256-bound browser grants for Quick Ask Desktop. Loopback only."""
import base64
from contextvars import ContextVar
import hashlib
import ipaddress
import http.client
import json
import re
import secrets
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

ORIGIN = "https://api.quickask.app"
NAME = "Quick Ask Desktop"
PARAM = re.compile(r"[A-Za-z0-9_-]{43}")
grants = {}
lock = threading.Lock()
visitor = ContextVar("visitor", default="127.0.0.1")


class Failure(Exception):
    pass


def expire():
    now = time.monotonic()
    with lock:
        for code in [k for k, v in grants.items() if v[0] <= now]:
            del grants[code]


def issue(challenge, token, username):
    with lock:
        if len(grants) >= 1024:
            raise Failure("登录服务繁忙，请稍后重试")
        code = secrets.token_urlsafe(32)
        grants[code] = (time.monotonic() + 60, challenge, token, username)
        return code


def redeem(code, verifier):
    digest = hashlib.sha256(verifier.encode("ascii")).digest()
    challenge = base64.urlsafe_b64encode(digest).rstrip(b"=").decode()
    with lock:
        grant = grants.get(code)
        if not grant or grant[0] <= time.monotonic() or not secrets.compare_digest(grant[1], challenge):
            raise Failure("授权无效或已过期，请从客户端重新登录")
        del grants[code]
        return grant[2:]


def api(token, path, body=None):
    # Fixed upstream and paths. Never forward the browser's cookies or follow redirects.
    conn = http.client.HTTPConnection("127.0.0.1", 13000, timeout=4)
    try:
        conn.request("GET" if body is None else "POST", "/api/" + path,
                     json.dumps(body) if body is not None else None,
                     {"Authorization": "Bearer " + token, "Content-Type": "application/json",
                      "X-Forwarded-For": visitor.get(), "X-Real-IP": visitor.get()})
        response = conn.getresponse()
        if response.status == 429:
            raise Failure("操作过于频繁，请稍后重试")
        if response.status != 200:
            raise Failure("无法验证中转站会话，请重新登录")
        result = json.load(response)
        if result.get("success") is not True:
            raise Failure("中转站拒绝了请求，请检查账户或密钥权限")
        return result.get("data")
    finally:
        conn.close()


def identity(token, username):
    user = api(token, "user/self")
    if not username or user["username"] != username:
        raise Failure("登录账户已更换，请重新确认")
    return {"username": username, "email": user.get("email") or ""}


def find_key(token):
    items = api(token, "token/search?keyword=Quick%20Ask%20Desktop")["items"]
    return max((item["id"] for item in items if item["name"] == NAME and item["status"] == 1
                and (item["expired_time"] == -1 or item["expired_time"] > time.time())), default=None)


def provision(token, username):
    # Check the session again on redemption. Match the native password flow.
    profile = identity(token, username)
    key_id = find_key(token)
    if not key_id:
        api(token, "token/", {"name": NAME, "expired_time": int(time.time()) + 90 * 86400,
                             "unlimited_quota": True, "remain_quota": 0, "model_limits_enabled": False})
        key_id = find_key(token)
    if not isinstance(key_id, int):
        raise Failure("无法创建桌面密钥")
    key = api(token, f"token/{key_id}/key", {})["key"]
    if not key or "*" in key:
        raise Failure("无法读取桌面密钥")
    return {"profile": profile, "key": "sk-" + key.removeprefix("sk-")}


class Handler(BaseHTTPRequestHandler):
    timeout = 6

    def log_message(self, *_):
        pass

    def reply(self, status, **fields):
        payload = json.dumps({"success": status == 200, **fields}).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)

    def do_POST(self):
        try:
            # Caddy overwrites this header with the same visitor IP as /api/*.
            visitor.set(str(ipaddress.ip_address(self.headers.get("X-Real-IP", "127.0.0.1"))))
            size = int(self.headers.get("Content-Length", "0"))
            if not 0 < size <= 1024 or self.headers.get_content_type() != "application/json":
                return self.reply(400)
            body = json.loads(self.rfile.read(size))
            if not isinstance(body, dict) or not all(isinstance(v, str) for v in body.values()):
                return self.reply(400)
            origin = self.headers.get("Origin")
            if self.path == "/desktop-auth/authorize":
                auth = self.headers.get("Authorization", "")
                if origin != ORIGIN or not re.fullmatch(r"Bearer [A-Za-z0-9._-]{1,4096}", auth):
                    return self.reply(403)
                if not PARAM.fullmatch(body["challenge"]):
                    return self.reply(400)
                token = auth[7:]
                identity(token, body["username"])
                result = {"code": issue(body["challenge"], token, body["username"])}
            elif self.path == "/desktop-auth/exchange":
                if origin is not None or not all(PARAM.fullmatch(body[k]) for k in ("code", "verifier")):
                    return self.reply(403)
                result = provision(*redeem(body["code"], body["verifier"]))
            else:
                return self.reply(404)
        except Failure as error:
            return self.reply(403, message=str(error))
        except (KeyError, ValueError, TypeError):
            return self.reply(400, message="登录数据无效，请重新登录")
        except (OSError, http.client.HTTPException):
            return self.reply(502, message="中转站连接失败，请稍后重试")
        self.reply(200, data=result)


class Server(ThreadingHTTPServer):
    def service_actions(self):
        expire()


if __name__ == "__main__":
    Server(("127.0.0.1", 13001), Handler).serve_forever()
