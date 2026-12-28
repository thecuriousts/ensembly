# Handover

Every agent-to-agent handover (house desk → house desk, orchestrator → worker) states a **contract** (what must come back) and a **hop** (who runs next).

| Field | Value |
|-------|--------|
| **from** | caller |
| **to** | callee |
| **contract** | tests: `<cmd>` passing · sha: `<sha>` · smoke: `<result>` · evidence: `<link>` |
| **hop** | next: `<agent>` · on fail: `<agent>` |
| **kickoff** | first line `Read <path>/worker.md before anything else` when pstack is installed |
| **brief** | goal and task; `poteto-agent` also gets poteto-mode's absolute path |

Fill `<…>` on return; a contract with an empty slot is not done.

Installed pstack keeps operator rules in [worker.md](https://github.com/cursor/plugins/blob/aa9d1dfec8a1e0a24e6cd71fb4f85d8ce66e75cb/pstack/skills/poteto-mode/worker.md). Load that file. Do not paste it here. House HITL still wins on secrets, prod, irreversible git, and unknown auth.

```mermaid
flowchart LR
  Caller -->|contract| Callee
  Callee -->|hop| Next
  Callee -->|fail| Resume
```
