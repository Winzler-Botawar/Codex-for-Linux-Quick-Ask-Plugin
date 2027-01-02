"""Offline contract tests for the browser-to-desktop exchange."""
import base64
import hashlib
import secrets
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "deploy/new-api"))
import desktop_auth as auth


class Grants(unittest.TestCase):
    def setUp(self):
        self.verifier = secrets.token_urlsafe(32)
        digest = hashlib.sha256(self.verifier.encode()).digest()
        self.challenge = base64.urlsafe_b64encode(digest).decode().rstrip("=")
        self.code = auth.issue(self.challenge, "example", "alice")
        self.addCleanup(auth.grants.clear)

    def test_single_use(self):
        with self.assertRaises(auth.Failure):
            auth.redeem(self.code, secrets.token_urlsafe(32))
        self.assertEqual(auth.redeem(self.code, self.verifier), ("example", "alice"))
        with self.assertRaises(auth.Failure):
            auth.redeem(self.code, self.verifier)

    def test_timeout(self):
        with patch.object(auth.time, "monotonic", return_value=auth.grants[self.code][0]):
            with self.assertRaises(auth.Failure):
                auth.redeem(self.code, self.verifier)
            auth.expire()
            self.assertNotIn(self.code, auth.grants)

    @patch.object(auth, "api", return_value={"username": "bob"})
    def test_account_switch(self, api):
        with self.assertRaises(auth.Failure):
            auth.provision("example", "alice")
        api.assert_called_once_with("example", "user/self")

    @patch.object(auth, "api")
    def test_no_dashboard_token_and_reuse(self, api):
        api.side_effect = [{"username": "alice", "email": "a@example.org"},
                           {"items": [{"name": auth.NAME, "status": 1, "expired_time": -1, "id": 2},
                                      {"name": auth.NAME, "status": 1, "expired_time": 1, "id": 3}]},
                           {"key": "sample"}]
        result = auth.provision("example", "alice")
        api.assert_called_with("example", "token/2/key", {})
        self.assertEqual(result, {"profile": {"username": "alice", "email": "a@example.org"}, "key": "sk-sample"})


if __name__ == "__main__":
    unittest.main()
