"""Descriptor sampling must distinguish child teardown from a denied live sample."""
import subprocess
import unittest
from unittest.mock import Mock, patch

from measure import handle_count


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


if __name__ == "__main__":
    unittest.main()
