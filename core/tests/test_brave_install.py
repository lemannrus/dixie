"""Exercise the installer in an isolated home without a Steam or Brave profile."""
import base64
import hashlib
import json
import os
import subprocess
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[2]
BRAVE = ROOT / "brave"


class BraveInstall(unittest.TestCase):
    def setUp(self):
        self.home = Path(self.enterContext(TemporaryDirectory()))
        self.folder = self.home / ".var/app/com.brave.Browser/config/dixie-brave"
        self.config = self.home / ".config/dixie/brave.json"

    def install(self, app_id):
        return subprocess.run(
            [sys.executable, "-I", str(BRAVE / "install.py"), str(app_id)],
            env={**os.environ, "HOME": str(self.home)},
            text=True,
            capture_output=True,
        )

    def test_install_and_update(self):
        first = self.install(2**31)
        self.assertEqual(first.returncode, 0, first.stderr)
        self.assertEqual(first.stdout.strip(), "--load-extension=" + str(self.folder))
        pair = self.folder / "pair.json"
        original = json.loads(pair.read_text())["key"]
        self.assertRegex(original, r"^[a-f0-9]{64}$")
        for path in (self.config, pair):
            self.assertEqual(path.stat().st_mode & 0o777, 0o600)
        self.assertEqual(self.install(2**31 + 1).returncode, 0)
        updated = json.loads(self.config.read_text())
        self.assertEqual(updated["key"], original)
        self.assertEqual(json.loads(pair.read_text())["key"], original)
        self.assertEqual(int(updated["game_id"]), ((2**31 + 1) << 32) | 0x02000000)
        for name in ("worker.js", "manifest.json", "actions.js"):
            self.assertEqual((self.folder / name).read_bytes(), (BRAVE / name).read_bytes())

    def test_rejects_wrong_shortcut_ids_before_writing(self):
        for bad in (769, -1, 2**32):
            self.assertNotEqual(self.install(bad).returncode, 0)
        self.assertFalse(self.config.exists())
        self.assertFalse(self.folder.exists())

    def test_manifest_matches_core_origin(self):
        manifest = json.loads((BRAVE / "manifest.json").read_text())
        key = base64.b64decode(manifest["key"], validate=True)
        digest = hashlib.sha256(key).hexdigest()[:32]
        extension_id = "".join(chr(ord("a") + int(c, 16)) for c in digest)
        origin = "chrome-extension://" + extension_id
        self.assertIn(origin, (ROOT / "core/src/brave.rs").read_text())
        self.assertIn(origin, (BRAVE / "smoke.py").read_text())
