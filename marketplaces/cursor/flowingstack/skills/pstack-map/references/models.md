# Model resolution

Playbook bodies stay upstream. This file is only for **which model** each pstack role uses.

## Cursor (Task `model` slugs)

| Step | Rule |
|------|------|
| live rule | if `~/.cursor/rules/pstack-models.mdc` exists, read role lines and `# budget`; do not rewrite that file |
| fallback | else upstream [setup-pstack step 5](https://github.com/cursor/plugins/blob/main/pstack/skills/setup-pstack/SKILL.md) or the snapshot below |
| slug check | never pass an unconfirmed slug; `inherit-parent` and `auto` are always valid |
| old rule | no `# defaults: 3` means keep honoring lines and tell the user once to rerun `/setup-pstack` |
| retired roles | drop `hardest tasks`, `architect runners`, `reflect tooling`, `why investigators`, `how explorer`, `how explainer`, `why synthesizer`, `reflect judgment, divergent, synthesizer` on the next setup |

## Non-Cursor hosts (control-graph fallback)

Hosts without Cursor Task model lists keep four CG roles. Map each to a pstack role, then resolve the model from the steps above:

| CG role | pstack role |
|---------|-------------|
| fast | swarm workers |
| coding | feature, refactoring |
| deep | judgment and prose |
| review | interrogate reviewers |

| CG role | Meaning |
|---------|---------|
| deep | planner: keep the pool, strongest first |
| review | judge: one rung down the same family only if confirmed in session; else keep as-is |

## Snapshot fallback (pstack 0.15.51 · read 2026-12-04)

From [setup-pstack/SKILL.md](https://github.com/cursor/plugins/blob/aa9d1dfec8a1e0a24e6cd71fb4f85d8ce66e75cb/pstack/skills/setup-pstack/SKILL.md) at upstream commit `aa9d1dfec8a1e0a24e6cd71fb4f85d8ce66e75cb`. Re-check upstream when this drifts.

```
# defaults: 3
# budget: large (xhigh)
feature, refactoring: claude-opus-5-5-xhigh-fast
bug-fix: claude-opus-5-5-xhigh-fast
perf-issue: claude-opus-5-5-xhigh-fast
hillclimb: claude-opus-5-5-xhigh-fast
judgment and prose: claude-opus-5-5-xhigh-fast
arena runners: claude-fable-5-2-high, claude-opus-5-5-high-fast, gemini-4-neon-xhigh
arena cross-judge pool: claude-opus-5-5-high-fast, gemini-4-neon-xhigh
swarm workers: claude-opus-5-5-high-fast
interrogate reviewers: claude-fable-5-2-high, claude-opus-5-5-high-fast, gemini-4-neon-xhigh
```

| Budget | Effort |
|--------|--------|
| large | xhigh |
| medium | high |
| small | medium |

| Default | Rule |
|---------|------|
| ceiling | no role runs above `xhigh` |
| Opus 5.5 | always the `-fast` slug |
| code, prose, judgment | Opus first |
| panels | Fable and Gemini on review and design panels |
| poteto-agent | defaults to Opus 5.5; `inherit-parent` or `auto` omits `model` and spawns `generalPurpose` |

## Plan strong, judge cheap

Sakana MASS: upgrading the planner helps much more than upgrading the judge.

| Seat | Rule | Roles |
|------|------|-------|
| live file | `pstack-models.mdc` role lines win; lists below apply only on snapshot fallback or when the user asks | all |
| planner | keep each pool, strongest first | `feature, refactoring`, `bug-fix`, `perf-issue`, `hillclimb`, `judgment and prose` |
| judge | step each slug one rung down, same family (`xhigh` → `high`) only if this session confirms it | `arena cross-judge pool`, `interrogate reviewers` |
