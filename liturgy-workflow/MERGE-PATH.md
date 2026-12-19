# Merge path

Liturgy chooses which skill a harness loads. The flow stack runs the work after that choice. This note records what each one owns, how they meet, and the proof that must exist before they share one path.

## What each owns today

| Piece | Where | Owns |
| --- | --- | --- |
| Liturgy Workflow | `liturgy-workflow/` | The skill to load. The walk is entry, precondition, next, summit proof, and a retry limit of 2. The route record goes to Ensembly memory. |
| Flowingstack | `marketplaces/cursor/flowingstack` | The ship path and its eighteen skills: flowingstack, intelli-route, route-rule, task-contract, eval-freeze, run-ledger, grill-rubric, doctor, record-view, pstack-map, aihero-map, tomato-loop, harvest, capture-sweep, capture-calendar, capture-chat, capture-mail, capture-pr. |
| Flow graph | [machine.ts](https://github.com/p10ns11y/visualizer/blob/ddfc687c68e83f19c629a9583ad88d0afd23a199/packages/core/src/flow/machine.ts) at `ddfc687` | `flowMachine` on XState 6.0.0-beta.5. Stage and mode run in parallel. Stages are asking, editing, choosing tools, building, and done. Live and paused sit under the first four stages. Mode is simple or advanced. |
| Liturgy crate | [packages/liturgy](https://github.com/p10ns11y/visualizer/blob/ddfc687c68e83f19c629a9583ad88d0afd23a199/packages/liturgy/README.md) in [pull request 14](https://github.com/p10ns11y/visualizer/pull/14) | A check of that graph. [Eval 1](https://github.com/p10ns11y/visualizer/blob/ddfc687c68e83f19c629a9583ad88d0afd23a199/docs/evidence/liturgy-eval-1.md) records 18 states and 60 transitions. The walker reads `on` targets. |

The visualizer main tree read for this note lists `packages/cli`, `packages/runner`, and `packages/sdk`. The graph and the crate stay the flow stack record at commit `ddfc687`.

## How they link

```mermaid
flowchart LR
  intent["intent"] --> liturgy["Liturgy Workflow"]
  liturgy --> skill["one skill"]
  skill --> flow["flowingstack skill"]
  flow --> graph["flowMachine walk"]
  graph --> record["route record"]
  record --> memory["ensembly memory"]
```

The default `layered verification` row names `liturgy-workflow` as the entry skill. The walk is `liturgy-workflow`. Refresh rebuilds other forests from discovered skills. `flowMachine` supplies the stage walk for a flowingstack node after that refresh. Ensembly stores the route record. This folder stays free of Ensembly imports.

## Proof before a merge

| Step | What must be true |
| --- | --- |
| 1 | Freeze the intent patterns in `rules/entries.tsv` as the sample set. |
| 2 | Walk these rules for each pattern. Write the skill ids in order. |
| 3 | Walk flowingstack from its entry skill for the same patterns. Write those skill ids. |
| 4 | Walk `flowMachine` from asking / live. Write the stage ids. |
| 5 | Save the three lists as one golden file. |
| 6 | Run the three walks again. The bytes must match the golden file. |

The flow stack keeps the ship path and the stage walk until that golden file matches.
