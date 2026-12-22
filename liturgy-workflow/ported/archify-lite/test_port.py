import re
import unittest
from pathlib import Path

SKILL_PATH = Path(__file__).with_name("SKILL.md")

IMPERATIVE_VERBS = {
    "Read",
    "Select",
    "Write",
    "Verify",
    "Project",
    "Publish",
}


class ArchifyLiteSkillTest(unittest.TestCase):
    def setUp(self):
        self.text = SKILL_PATH.read_text(encoding="utf-8")
        self.lines = self.text.splitlines()

    def test_frontmatter_and_sections(self):
        self.assertTrue(self.text.startswith("---\nname: archify-lite\n"))
        self.assertIn("## Why this exists", self.text)
        self.assertIn("## Formal Contract", self.text)
        self.assertIn("## Steps", self.text)
        self.assertIn("## Done when:", self.text)
        self.assertLess(
            self.text.index("## Why this exists"),
            self.text.index("## Steps"),
        )
        self.assertLess(
            self.text.index("## Steps"),
            self.text.index("## Done when:"),
        )

    def test_formal_contract_symbols_targets_and_presets(self):
        for symbol in (":=", "∀", "⇒", "⊥", "≺", "∅", "≡"):
            self.assertIn(symbol, self.text)
        for needle in (
            "SheetItem[]",
            "image/svg+xml",
            "html-in-canvas",
            'sandbox="allow-scripts"',
            "gh-pages",
            "6 KB",
            "https://github.com/tt-a1i/archify",
            "Apache-2.0",
            "AGENTS.md",
            "liturgy-workflow/README.md",
            "liturgy-workflow/rules/",
        ):
            self.assertIn(needle, self.text)
        for preset in (
            "editorial",
            "classic",
            "signal-flow",
            "blueprint",
            "sketch",
            "pastel",
            "playbook",
            "notebook",
        ):
            self.assertIn(preset, self.text)
        for diagram_type in (
            "architecture",
            "workflow",
            "sequence",
            "dataflow",
            "lifecycle",
        ):
            self.assertIn(diagram_type, self.text)

    def test_steps_follow_ste_orwell_rules(self):
        step_pattern = re.compile(r"^(\d+)\.\s+(.*)$")
        steps = []
        for idx, line in enumerate(self.lines):
            match = step_pattern.match(line)
            if not match:
                continue
            num = int(match.group(1))
            sentence = match.group(2).strip()
            steps.append((num, idx, sentence))
            words = sentence.split()
            self.assertLessEqual(
                len(words),
                20,
                f"step {num} exceeds 20 words ({len(words)}): {sentence}",
            )
            self.assertIn(
                words[0],
                IMPERATIVE_VERBS,
                f"step {num} must start with an imperative verb: {sentence}",
            )
            self.assertTrue(
                sentence.endswith("."),
                f"step {num} must end with a period: {sentence}",
            )
            self.assertEqual(
                len(re.findall(r"\.\s+[A-Z]", sentence)),
                0,
                f"step {num} must be a single sentence: {sentence}",
            )
            self.assertLess(idx + 1, len(self.lines))
            why_line = self.lines[idx + 1].strip()
            self.assertTrue(
                why_line.startswith("Why: "),
                f"step {num} must be followed immediately by a Why: line",
            )
        self.assertEqual([num for num, _, _ in steps], list(range(1, len(steps) + 1)))
        self.assertGreaterEqual(len(steps), 8)

    def test_warnings_precede_the_step_they_guard(self):
        warning_indices = [
            idx for idx, line in enumerate(self.lines) if line.startswith("Warning:")
        ]
        self.assertGreaterEqual(len(warning_indices), 2)
        for idx in warning_indices:
            next_non_empty = next(
                (line for line in self.lines[idx + 1 :] if line.strip()),
                "",
            )
            self.assertRegex(
                next_non_empty,
                r"^\d+\.\s+",
                f"Warning at line {idx + 1} must precede a numbered step",
            )


if __name__ == "__main__":
    unittest.main()
