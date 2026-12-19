import subprocess
import unittest
from pathlib import Path


class PortScriptTest(unittest.TestCase):
    def test_missing_arguments_print_usage(self):
        path = Path(__file__).with_name("find-polluter.sh")
        done = subprocess.run(
            ["bash", str(path)],
            check=False,
            capture_output=True,
            text=True,
        )
        self.assertEqual(done.returncode, 1)
        self.assertIn("Usage", done.stdout)


if __name__ == "__main__":
    unittest.main()
