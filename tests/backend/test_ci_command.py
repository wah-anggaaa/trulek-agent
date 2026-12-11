"""Exercise the portable CI diagnostics wrapper using synthetic child processes."""
from pathlib import Path
import subprocess
import sys
import unittest

SCRIPT = Path(__file__).resolve().parents[2] / "scripts/ci-command.py"


class CiCommandTests(unittest.TestCase):
    def run_child(self, source):
        return subprocess.run([sys.executable, str(SCRIPT), "--title", "Synthetic check", "--",
                               sys.executable, "-c", source],
                              capture_output=True, text=True, encoding="utf-8")

    def test_success_has_no_error_annotation(self):
        result = self.run_child("print('success')")
        self.assertEqual(result.returncode, 0)
        self.assertIn("success", result.stdout)
        self.assertNotIn("::error", result.stdout)

    def test_failure_preserves_exit_and_escapes_multiline_detail(self):
        result = self.run_child("import sys; print('failure 50%'); print('second line'); sys.exit(7)")
        self.assertEqual(result.returncode, 7)
        self.assertIn("::error title=Synthetic check::failure 50%25%0Asecond line%0A", result.stdout)

    def test_failure_annotation_is_bounded(self):
        result = self.run_child("import sys; print('x' * 50000); sys.exit(1)")
        self.assertEqual(result.returncode, 1)
        annotations = [line for line in result.stdout.splitlines() if line.startswith("::error")]
        self.assertGreater(len(annotations), 1)
        self.assertLessEqual(sum(len(line.encode("utf-8")) for line in annotations), 30000)
        self.assertTrue(all(len(line.encode("utf-8")) < 4000 for line in annotations))

    def test_missing_command_fails_instead_of_silently_skipping(self):
        result = subprocess.run([sys.executable, str(SCRIPT), "--title", "Synthetic", "--",
                                 "trulek-no-such-ci-executable-29d7"], capture_output=True, text=True)
        self.assertEqual(result.returncode, 127)
        self.assertIn("::error title=Synthetic::", result.stdout)
