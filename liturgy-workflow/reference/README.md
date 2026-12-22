# Reference skills

This folder holds the default skill. The refresh prompt reads it and does not write it.

## Default

The shipped default is `liturgy-workflow`. That skill packages Liturgy Workflow, including the Validation Phase of layered verification. Full depth lives in `skills/liturgy-workflow/references/` and the worked overlay lives in `skills/liturgy-workflow/overlays/visualizer/`.

Refresh discovers other skills from harness roots and writes them into the index. It does not add those skills to this folder.

## Links inside a skill

Open skill files from `liturgy-workflow/SKILL.md` by the relative paths named in that file: `references/` and `overlays/visualizer/`.
