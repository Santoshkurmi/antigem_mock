"""Descriptor sampling must distinguish child teardown from a denied live sample."""
import asyncio
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch

from measure import handle_count, sample_child


class DescriptorTests(unittest.TestCase):
    def setUp(self):
        self.child = Mock(pid=123)

    @patch("measure.os.listdir", return_value=["0", "1", "2", "3"])
    def test_count(self, listing):
        self.assertEqual(handle_count(self.child), 4)
        self.assertEqual(str(listing.call_args.args[0]), "/proc/123/fd")
        self.child.wait.assert_not_called()

    @patch("measure.os.listdir", side_effect=PermissionError)
    def test_teardown(self, listing):
        self.child.wait.return_value = 0
        with self.assertRaises(ProcessLookupError):
            handle_count(self.child)
        self.child.wait.assert_called_once_with(timeout=.25)

    @patch("measure.os.listdir", side_effect=PermissionError)
    def test_live_denial(self, listing):
        self.child.wait.side_effect = subprocess.TimeoutExpired("driver", .25)
        with self.assertRaises(PermissionError):
            handle_count(self.child)


class AsyncDescriptorTests(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.addCleanup(self.folder.cleanup)
        self.proc = await asyncio.create_subprocess_exec(
            sys.executable, "-c", "import sys; print('ready', flush=True); sys.stdin.read()",
            stdin=asyncio.subprocess.PIPE, stdout=asyncio.subprocess.PIPE)
        self.addAsyncCleanup(self.close)
        self.assertEqual(await self.proc.stdout.readline(), b"ready\n")

    async def close(self):
        self.proc.stdin.close()
        await asyncio.wait_for(self.proc.wait(), 3)

    async def test_live_denial(self):
        with patch("measure.os.listdir", side_effect=PermissionError):
            with self.assertRaises(PermissionError):
                await sample_child(self.proc, self.folder.name)
        self.assertIsNone(self.proc.returncode)
        self.assertGreater((await sample_child(self.proc, self.folder.name))["handles"], 0)

    async def test_teardown(self):
        def closing(_):
            self.proc.stdin.close()
            raise PermissionError
        with patch("measure.os.listdir", side_effect=closing) as denial:
            self.assertIsNone(await sample_child(self.proc, self.folder.name))
            denial.assert_called_once()
        self.assertEqual(self.proc.returncode, 0)


if __name__ == "__main__":
    unittest.main()
