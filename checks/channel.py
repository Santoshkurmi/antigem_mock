"""Release channel gates. Never use a real repository, release or installation."""
import hashlib
import os
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from release.channel import TARGETS, assemble, plan


class Channel(unittest.TestCase):
    previous = {"version":"0.1.9","changes":["Previous version"]}
    current = {"version":"0.1.10","changes":["One readable change"]}

    def test_initial_and_increase(self):
        self.assertEqual(plan(self.current, None), ("v0.1.10", False))
        self.assertEqual(plan(self.current, self.previous), ("v0.1.10", True))

    def test_invalid_or_reused_versions(self):
        for v in ["0.1.9", "0.1.8", "01.2.3", "1.0", "v1.0.0", "1.2.3-dev", "4294967296.0.0",
                  "1.0.2\npublish=true"]:
            with self.assertRaises(ValueError):
                plan(dict(self.current,version=v), self.previous)
        for notes in [[],["  "],["abc\n"],"hello",[1]]:
            with self.assertRaises(ValueError):
                plan(dict(self.current,changes=notes), self.previous)

    def test_downloads(self):
        cwd = Path.cwd()
        with tempfile.TemporaryDirectory() as root:
            try:
                os.chdir(root)
                Path("version.json").write_bytes((cwd/"version.json").read_bytes())
                folder = Path("downloads")
                folder.mkdir()
                for target in TARGETS:
                    (folder/("antigem-mock-"+target)).write_bytes(b"dummy")
                with self.assertRaises(ValueError):
                    assemble(folder)
                (folder/"NOTICES.txt").write_bytes(b"notice")
                assemble(folder)
                entries = (folder/"SHA256SUMS").read_text().splitlines()
                self.assertEqual(len(entries), 7)
                for entry in entries:
                    checksum,name = entry.split("  ")
                    self.assertEqual(checksum,hashlib.sha256((folder/name).read_bytes()).hexdigest())
                with self.assertRaises(ValueError):
                    assemble(folder)
            finally:
                os.chdir(cwd)

if __name__ == "__main__":
    unittest.main()
