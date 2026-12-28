# NOTICE

```mermaid
%%{init: {"theme": "base", "themeVariables": {"primaryColor": "#fff3bf", "primaryBorderColor": "#f08c00", "primaryTextColor": "#4a3000", "secondaryColor": "#d0ebff", "tertiaryColor": "#d3f9d8", "lineColor": "#1971c2", "fontFamily": "Inter"}}}%%
flowchart LR
  up["p10ns11y/plugins at pin"] --> sync["sync-from-upstream"] --> dest["vendored copy"]
  classDef task fill:#d3f9d8,stroke:#2f9e44,color:#0b3d17
  class up,sync,dest task
```

Pstack map snapshot: [cursor/plugins](https://github.com/cursor/plugins/tree/aa9d1dfec8a1e0a24e6cd71fb4f85d8ce66e75cb/pstack) `aa9d1dfec8a1e0a24e6cd71fb4f85d8ce66e75cb`. Copyright (c) 2026 Lauren Tan. MIT. Bodies stay upstream.

| Repo | Commit | Path | Dest |
|---|---|---|---|
| p10ns11y/plugins | `be043b2ee1f7e52b441837b0aa0dfe13d634c724` | tstack/skills/capture-calendar | skills/capture-calendar |
| p10ns11y/plugins | `be043b2ee1f7e52b441837b0aa0dfe13d634c724` | tstack/skills/capture-chat | skills/capture-chat |
| p10ns11y/plugins | `be043b2ee1f7e52b441837b0aa0dfe13d634c724` | tstack/skills/capture-mail | skills/capture-mail |
| p10ns11y/plugins | `be043b2ee1f7e52b441837b0aa0dfe13d634c724` | tstack/skills/capture-pr | skills/capture-pr |
| p10ns11y/plugins | `be043b2ee1f7e52b441837b0aa0dfe13d634c724` | tstack/skills/capture-sweep | skills/capture-sweep |
| p10ns11y/plugins | `be043b2ee1f7e52b441837b0aa0dfe13d634c724` | tstack/skills/harvest | skills/harvest |
| p10ns11y/plugins | `be043b2ee1f7e52b441837b0aa0dfe13d634c724` | tstack/skills/tomato-loop | skills/tomato-loop |
| p10ns11y/plugins | `be043b2ee1f7e52b441837b0aa0dfe13d634c724` | pstack-map/skills/pstack-map | skills/pstack-map |
| p10ns11y/plugins | `be043b2ee1f7e52b441837b0aa0dfe13d634c724` | aihero-map/skills/aihero-map | skills/aihero-map |
| p10ns11y/plugins | `be043b2ee1f7e52b441837b0aa0dfe13d634c724` | intelli-route/AGENTS.md | skills/intelli-route/AGENTS.md |
| p10ns11y/plugins | `be043b2ee1f7e52b441837b0aa0dfe13d634c724` | intelli-route/bin/route | skills/intelli-route/bin/route |
| p10ns11y/plugins | `be043b2ee1f7e52b441837b0aa0dfe13d634c724` | tstack/bin | bin |
| p10ns11y/plugins | `be043b2ee1f7e52b441837b0aa0dfe13d634c724` | tstack/connectors | connectors |
| p10ns11y/plugins | `be043b2ee1f7e52b441837b0aa0dfe13d634c724` | tstack/references/cards.md | references/cards.md |
| p10ns11y/plugins | `be043b2ee1f7e52b441837b0aa0dfe13d634c724` | tstack/references/state.md | references/state.md |
| p10ns11y/plugins | `be043b2ee1f7e52b441837b0aa0dfe13d634c724` | intelli-route/manifest.json | skills/intelli-route/manifest.json |
| p10ns11y/plugins | `be043b2ee1f7e52b441837b0aa0dfe13d634c724` | intelli-route/README.md | skills/intelli-route/README.md |

| Dest | From | To |
|---|---|---|
| skills/capture-sweep/SKILL.md | `](../../../flows/specs/capture-sweep.md)` | `](https://github.com/p10ns11y/plugins/blob/be043b2ee1f7e52b441837b0aa0dfe13d634c724/flows/specs/capture-sweep.md)` |
| skills/capture-sweep/SKILL.md | `](../../../flows/portable/capture-sweep.md)` | `](https://github.com/p10ns11y/plugins/blob/be043b2ee1f7e52b441837b0aa0dfe13d634c724/flows/portable/capture-sweep.md)` |
| skills/aihero-map/references/map.md | `](../../../../pstack-map/skills/pstack-map/references/map.md)` | `](../../pstack-map/references/map.md)` |
| skills/intelli-route/README.md | `](../pstack-map/skills/pstack-map/references/map.md)` | `](../pstack-map/references/map.md)` |
| skills/intelli-route/README.md | `](bot/intelli-route.md)` | `](https://github.com/p10ns11y/plugins/blob/be043b2ee1f7e52b441837b0aa0dfe13d634c724/intelli-route/bot/intelli-route.md)` |
| skills/tomato-loop/SKILL.md | `- Pick: **mission-map** ranks by impact; the top repo Do goes to **pstack-map** for handoff.` | `- Pick: **mission-map** ranks by impact; the top repo Do goes to **pstack-map** for handoff. Engineering PR loads craft then ub-mode, CRAP max 6, and each commit states why, what, and proof.` |
| skills/tomato-loop/SKILL.md | `- Invariants go on the earliest layer: **trust-stack**. SI owns the write: **si**.` | `- Invariants go on the earliest layer: **trust-stack**. SI owns the write: **si**. Capture reads use capture-sweep, capture-mail, capture-calendar, capture-chat, and capture-pr.` |
| skills/pstack-map/SKILL.md | `*` | `overlays/pstack-map/SKILL.md` |
| skills/pstack-map/references/map.md | `*` | `overlays/pstack-map/references/map.md` |
| skills/pstack-map/references/models.md | `*` | `overlays/pstack-map/references/models.md` |
| skills/pstack-map/references/handover.md | `*` | `overlays/pstack-map/references/handover.md` |
| skills/pstack-map/references/ub-mode.md | `*` | `overlays/pstack-map/references/ub-mode.md` |
