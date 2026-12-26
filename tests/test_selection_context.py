import json
from pathlib import Path
import sqlite3
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))
from selection_context import current_rollout, selection_context, MAX_NEARBY

THREAD = "01234567-1234-2345-3456-a0123456789b"
OTHER = "01234567-1234-2345-3456-a0123456789c"


def message(role, text, phase=None):
    content = [{"type": "input_text" if role == "user" else "output_text", "text": text}]
    return {"type": "response_item", "payload": {
        "type": "message", "role": role, "phase": phase, "content": content}}


def write(path, *items):
    path.write_text("".join(json.dumps(item, ensure_ascii=False) + "\n" for item in items))


class ContextTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.home = Path(tmp.name)
        sessions = self.home / "sessions"
        sessions.mkdir()
        self.path = sessions / f"rollout-date-{THREAD}.jsonl"
        self.other = sessions / f"rollout-date-{OTHER}.jsonl"
        write(self.path, message("user", "如何判断系统稳定？"),
              message("assistant", "看传递函数的**极点**。", "final_answer"))
        write(self.other, message("assistant", "地球南北极点"))
        self.settings = sqlite3.connect(self.home / ".codex-global-state.sqlite")
        self.addCleanup(self.settings.close)
        self.settings.execute("CREATE TABLE settings (scope, key, value)")
        self.settings.executemany("INSERT INTO settings VALUES (?, ?, ?)", [
            ("electron-owner-atoms:other", "desktop-last-route-v1", json.dumps({"route": "/local/" + OTHER})),
            ("electron-owner-atoms:active", "desktop-last-route-v1", json.dumps({"route": "/local/" + THREAD})),
            ("global", "electron-renderer-content-owner", json.dumps("active")),
        ])
        self.settings.commit()
        self.db = sqlite3.connect(self.home / "state_5.sqlite")
        self.addCleanup(self.db.close)
        self.db.execute("CREATE TABLE threads (id, rollout_path, archived)")
        self.db.executemany("INSERT INTO threads VALUES (?, ?, 0)",
                            [(THREAD, str(self.path)), (OTHER, str(self.other))])
        self.db.commit()

    def test_active_owner_only_and_frozen_source(self):
        source = current_rollout(self.home)
        self.assertEqual(source, self.path)
        self.settings.execute("UPDATE settings SET value=? WHERE scope='global'", (json.dumps("other"),))
        self.settings.commit()
        self.assertEqual(current_rollout(self.home), self.other)
        ctx = selection_context(source, "极点")
        self.assertIn("传递函数", ctx["nearby"])
        self.assertIn("稳定", ctx["conversation"])
        self.assertEqual(selection_context(source, "地球"), {})

    def test_unavailable_or_nonlocal_route(self):
        for route in ("/cloud/" + THREAD, "/settings", "/local/../" + THREAD, None):
            self.settings.execute("UPDATE settings SET value=? WHERE scope='electron-owner-atoms:active'",
                                  (json.dumps({"route": route}),))
            self.settings.commit()
            self.assertIsNone(current_rollout(self.home))
        self.assertIsNone(current_rollout(self.home / "missing"))
        self.assertEqual(selection_context(None, "极点"), {})

    def test_archived_and_unsafe_paths(self):
        outside = self.home / self.path.name
        outside.touch()
        for path, archived in ((outside, 0), (self.other, 0), (self.path, 1)):
            self.db.execute("UPDATE threads SET rollout_path=?, archived=? WHERE id=?",
                            (str(path), archived, THREAD))
            self.db.commit()
            self.assertIsNone(current_rollout(self.home))

    def test_only_displayed_messages(self):
        write(self.path, message("user", "真正的问题"),
              message("user", "<environment_context>HIDDEN</environment_context>"),
              message("user", "# AGENTS.md instructions HIDDEN"),
              message("developer", "HIDDEN"), message("system", "HIDDEN"),
              message("assistant", "HIDDEN", "analysis"),
              {"type": "response_item", "payload": {"type": "function_call_output", "output": "HIDDEN"}},
              message("assistant", "答案里有 [相关文档](file:///HIDDEN)"),
              message("assistant", "后来才有的消息"))
        with self.path.open("a") as stream:
            stream.write('{"type": "response_item","payload":{"type":"message"')
        ctx = selection_context(self.path, "相关文档")
        self.assertEqual(ctx, {"conversation": "用户：真正的问题", "nearby": "答案里有 相关文档"})
        self.assertEqual(selection_context(self.path, "HIDDEN"), {})

    def test_markdown_and_long_middle(self):
        write(self.path, message("user", "问题"),
              message("assistant", "头" * 7000 + "左侧 **精确**\n匹配 右侧" + "尾" * 6000))
        ctx = selection_context(self.path, "精确 匹配")
        self.assertLessEqual(len(ctx["nearby"]), MAX_NEARBY)
        self.assertIn("左侧 精确 匹配 右侧", ctx["nearby"])

    def test_latest_match_and_no_later_turns(self):
        write(self.path, message("assistant", "旧极点"), message("user", "新问题"),
              message("assistant", "新极点"), message("user", "后续问题"))
        self.assertEqual(selection_context(self.path, "极点"),
                         {"nearby": "新极点", "conversation": "用户：新问题"})
        self.path.unlink()
        self.assertEqual(selection_context(self.path, "极点"), {})


if __name__ == "__main__":
    unittest.main()
