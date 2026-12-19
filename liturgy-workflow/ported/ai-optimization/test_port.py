import importlib.util
import unittest
from pathlib import Path


def load():
    path = Path(__file__).with_name("context-sage.py")
    spec = importlib.util.spec_from_file_location("context_sage", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class PortScriptTest(unittest.TestCase):
    def test_a_named_source_file_scores_above_a_test_file(self):
        sage = load().ContextSage(Path("."))
        sage.set_query("reset password")
        source = sage._score_file(
            Path("src/auth/service.py"),
            "def reset_password():\n    return 1\n",
        )
        tests = sage._score_file(
            Path("tests/test_auth.py"),
            "def test_reset():\n    return 1\n",
        )
        self.assertGreater(source, tests)

    def test_the_port_says_harness(self):
        text = Path(__file__).with_name("context-sage.py").read_text(encoding="utf-8")
        self.assertNotIn("for AI IDEs", text)
        self.assertNotIn("for AI coding", text)
        self.assertIn("for a harness", text)


if __name__ == "__main__":
    unittest.main()
