"""Bounded, read-only context lookup for the X11 companion."""
from contextlib import closing
import html
import json
import os
from pathlib import Path
import re
import sqlite3

MAX_SCAN = 16 * 1024 * 1024
MAX_NEARBY = 3200
ROUTE = re.compile(r"/local/([0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12})")
INJECTED = re.compile(r"^\s*(?:<[^>]+>|# (?:AGENTS\.md instructions|Context from my IDE setup))")


def _readonly(path):
    return closing(sqlite3.connect(path.as_uri() + "?mode=ro", uri=True, timeout=0.05))


def current_rollout(home=None):
    """Resolve only the active account's local route. Never guess from file dates."""
    try:
        home = Path(home or os.environ.get("CODEX_HOME") or Path.home() / ".codex").resolve()
        with _readonly(home / ".codex-global-state.sqlite") as db:
            row = db.execute("""
                SELECT json_extract(route.value, '$.route')
                FROM settings AS owner JOIN settings AS route
                  ON route.scope = 'electron-owner-atoms:' || json_extract(owner.value, '$')
                WHERE owner.scope = 'global' AND owner.key = 'electron-renderer-content-owner'
                  AND json_extract(owner.value, '$') != 'signed-out'
                  AND route.key = 'desktop-last-route-v1'
            """).fetchone()
        match = row and ROUTE.fullmatch(row[0] or "")
        if not match:
            return None
        thread = match[1]
        states = [p for p in home.glob("state_*.sqlite") if p.stem[6:].isdigit()]
        if not states:
            return None
        with _readonly(max(states, key=lambda p: int(p.stem[6:]))) as db:
            row = db.execute("SELECT rollout_path FROM threads WHERE id=? AND archived=0",
                             (thread,)).fetchone()
        if row:
            path = Path(row[0]).resolve()
            if (path.is_relative_to(home / "sessions")
                    and path.match(f"rollout-*-{thread}.jsonl") and path.is_file()):
                return path
    except (sqlite3.Error, OSError, RuntimeError, TypeError, ValueError):
        pass  # Older builds, transient locks and unavailable chats are selection-only.
    return None


def _messages(path):
    """Walk recent visible messages backwards, skipping tool data and partial lines."""
    with path.open("rb") as stream:
        start = max(0, stream.seek(0, os.SEEK_END) - MAX_SCAN)
        stream.seek(start)
        data = stream.read(MAX_SCAN)
    end = len(data)
    while end > 0:
        i = data.rfind(b"\n", 0, end)
        if i < 0 and start:
            break
        raw = data[i + 1:end]
        end = i
        if len(raw) > 1024 * 1024 or b'"response_item"' not in raw or b'"message"' not in raw:
            continue
        try:
            item = json.loads(raw)
        except (ValueError, RecursionError):
            continue
        if not isinstance(item, dict) or item.get("type") != "response_item":
            continue
        msg = item.get("payload")
        if not isinstance(msg, dict) or msg.get("type") != "message":
            continue
        role = msg.get("role")
        if role not in ("user", "assistant") or not isinstance(msg.get("content"), list):
            continue
        phase = msg.get("phase")
        if phase not in (None, "final_answer", "commentary"):
            continue
        kind = "input_text" if role == "user" else "output_text"
        parts = []
        for chunk in msg["content"]:
            if not isinstance(chunk, dict) or chunk.get("type") != kind:
                continue
            text = chunk.get("text")
            if not isinstance(text, str) or (role == "user" and INJECTED.match(text)):
                continue
            # Use rendered link labels, not hidden destinations or local file paths.
            parts.append(re.sub(r"!?\[([^\[\]\n]*)\]\([^\n)]*\)", r"\1", html.unescape(text)))
        text = "\n".join(parts).strip()
        if text:
            yield role, text, phase


def _excerpt(text, start, end):
    center = (start + end) // 2
    left = max(0, min(center - MAX_NEARBY // 2, len(text) - MAX_NEARBY))
    return text[left:left + MAX_NEARBY].strip()


def _locate(text, selection):
    pos = text.rfind(selection)
    if pos >= 0:
        return _excerpt(text, pos, pos + len(selection))
    # The X11 selection contains rendered text. Ignore Markdown styling and line wraps.
    plain = re.sub(r"\*\*|__|`+|~~", "", text)
    plain = " ".join(plain.split())
    needle = " ".join(selection.split())
    pos = plain.rfind(needle)
    if pos >= 0:
        return _excerpt(plain, pos, pos + len(needle))
    return None


def selection_context(path, selection):
    """Only send an excerpt if the selection occurs in this exact conversation."""
    if not path or not selection.strip():
        return {}
    try:
        messages = _messages(path)
        for _, text, _ in messages:
            nearby = _locate(text, selection.strip())
            if nearby is None:
                continue
            previous = []
            for speaker, body, phase in messages:
                if phase == "commentary":
                    continue
                label = "用户" if speaker == "user" else "助手"
                previous.append(f"{label}：{body[-1200:]}")
                if speaker == "user" or len(previous) >= 2:
                    break
            return {"nearby": nearby, "conversation": "\n".join(reversed(previous))}
    except OSError:
        pass
    return {}
