# Playbook map

Expand only to pick a row. Bodies live in installed **pstack** (`skills/poteto-mode/playbooks/`) or the house skill named here.

Credit: playbook names from [pstack](https://github.com/cursor/plugins/tree/main/pstack) by Lauren Tan (MIT). Copyright (c) 2026 Lauren Tan. Snapshot `aa9d1dfec8a1e0a24e6cd71fb4f85d8ce66e75cb` (pstack 0.15.51)

| Playbook | pstack if installed | House fallback | Skip on Grok when |
|----------|---------------------|----------------|-------------------|
| investigation | `/how` `/why` + investigation.md | how · why · structured-repo-explore | — |
| bug-fix | bug-fix.md | reproduce; fix; VERIFY real cmds | — |
| perf-issue | perf-issue.md | measure baseline; then change | no metric |
| hillclimb | hillclimb.md | one metric; one commit per win | — |
| runtime-forensics | runtime-forensics.md | instrument live; diagnosis first | — |
| trace-forensics | trace-forensics.md | read the artifact; diagnosis first | no trace file |
| feature | feature.md | named data shape; CG Inner ≤7 | — |
| refactoring | refactoring.md | behavior-preserving; smallest diff | — |
| prototype | prototype.md | throwaway; observe; do not ship | — |
| visual-parity | visual-parity.md | browser/screenshot verify | no UI |
| authoring-a-skill | authoring-a-skill.md | portable-skill-author | — |
| eval | eval.md | preregister; control arm; blinded grade | mechanical fix |
| babysit | babysit.md | pr-babysit | — |
| shipping | shipping.md | tidy-commit-push; PR body is a picture, a before and an after, then door and blast radius | Graphite MWR / auto-land |
| opening-a-pr | opening-a-pr.md | tidy-commit-push; ready PR; human land | auto-land |
| autonomous-run | autonomous-run.md | CG budgets | “until morning” without HITL |
| autopilot-full | autopilot-full.md | one owner per PR; human merge | auto-merge |
| autopilot-stack | autopilot-stack.md | linear branches; human land | Graphite-only land |
| session-pickup | session-pickup.md | orchestrator resume (gap only) | — |
| pause-safely | pause-safely.md | write Card + leftover; stop | — |
| multi-phase-plan | multi-phase-plan.md | CG PLAN; HITL if large | — |
| worktree-cleanup | worktree-cleanup.md | git-worktrees | — |

## Skills (load, do not copy)

| pstack skill | House / note |
|--------------|----------------|
| poteto-mode | load if installed; else this map |
| poteto-help | name the skill or playbook; do not start the work |
| in-your-own-words | restate the goal before work |
| sharpen | rewrite the prompt deeper; do not do the task |
| reframe | expert words for the unnamed build; rewrite the ask |
| how / why | load if installed; else structured-repo-explore |
| recall | rebuild recent context from chats and the record |
| ketchup | this chat since the last user message |
| ketchup-video | ketchup as slides plus the waiting calls |
| teach | how + why, then one plain explanation |
| architect | architecture-synthesis |
| arena / swarm | concurrent-cli-agents |
| interrogate | review · adversarial-audit |
| tdd | failing test first when cheap; see [ub-mode.md](ub-mode.md) |
| typescript-best-practices | when editing `.ts`/`.tsx` |
| blast-radius | grep callers; run the proof |
| prove-it-works | VERIFY real cmds (adversarial-audit) |
| never-block-on-the-human | **override:** HITL on secrets/prod/irreversible/auth unknown |
| setup-pstack | writes `~/.cursor/rules/pstack-models.mdc`; see [models.md](models.md) |
| no-comments | strip narrating comments |
| no-prose | encode enforceable claims; prune leftover prose by eval |
| technical-writing | README/PR/commit: short, factual |
| unslop | load if installed; else short formal English |
| bro | restate the last reply in plain words |
| figure-it-out | CG PLAN + VERIFY when no playbook fits |
| show-me-your-work | decision trail for long or unattended work |
| reflect | session lessons into skill edits |
| correct | recurring mistakes into architecture, types, lint, tests |
| benchmark-checklist | vet a measured number before acting |
| create-verification-skill | project-local verify skill when none exists |
| maintain-verification-skill | bring the verify skill back in line with the app |
| create-formal-verification-skill | one property tests rarely reach |
| maintain-formal-verification-skill | rerun after the covered code changed |
| statechart | TLA+ chart or Lean 4 proof tree; mark gaps |
| automate-me / make-bot-ui / benny | skip |

## Principles (load the leaf, do not copy)

| Principle | When |
|-----------|------|
| principle-laziness-protocol | refactor, diff size, extra layers |
| principle-foundational-thinking | types and structures before logic |
| principle-redesign-from-first-principles | new requirement in an existing design |
| principle-attack-the-premise | two fixes failed the same check |
| principle-subtract-before-you-add | remove dead weight, then add |
| principle-minimize-reader-load | hard-to-trace code |
| principle-outcome-oriented-execution | rewrite with phase bounds |
| principle-experience-first | product or UX tradeoff |
| principle-exhaust-the-design-space | novel interaction, no precedent |
| principle-build-the-lever | non-trivial work; tool over hand edits |
| principle-model-the-domain | stateful or branching logic |
| principle-boundary-discipline | validation and adapters |
| principle-type-system-discipline | types and signatures |
| principle-make-operations-idempotent | retries and lifecycle |
| principle-migrate-callers-then-delete-legacy-apis | new API beside old callers |
| principle-separate-before-serializing-shared-state | concurrent writers |
| principle-prove-it-works | before declaring done |
| principle-fix-root-causes | debugging |
| principle-sequence-verifiable-units | multi-step work and stacks |
| principle-test-behavior-not-implementation | writing or keeping a test |
| principle-explain-the-number | before trusting a measurement |
| principle-guard-the-context-window | context filling up |
| principle-never-block-on-the-human | reversible work; house HITL still wins |
| principle-encode-lessons-in-structure | same instruction written twice |

## Models

Read [models.md](models.md). On Cursor, prefer `~/.cursor/rules/pstack-models.mdc` when present; else upstream setup-pstack defaults. On other hosts, map CG `fast` / `coding` / `deep` / `review` to pstack roles there.

Worker kickoff and hop: [handover.md](handover.md). Feature and bug-fix red test: [ub-mode.md](ub-mode.md)

## Cursor-only (name, do not emulate)

- Graphite `merge-when-ready`
- `cursor-team-kit` `/deslop`, `control-cli`, `control-ui` (use unslop / browser verify)
- Slack **benny** automations
- `/orchestrate` is not a pstack skill; another plugin may own that slash
