# Material decisions (higher-order-decision-architect)

## Executive verdict

Ship a **greenfield Node ESM swarm control plane** with pure prioritization/balance/privacy units and a looper-shaped day loop; keep full persona local-only. (Historical webpack SPA removed 2026-07-30 — was never the product.)

## Critical area

Privacy vs usefulness: the swarm must use rich private context without ever making private data commit-eligible.

## First principles

- Control plane ≠ chatty agent transcript; artifact must be auditable.
- Capacity (family + health) is the scarce resource; scheduling is the product.
- Default-deny is cheaper than scrubbing after a leak.

## Consequence chain (summary)

| Order | Effect | P | Impact |
|-------|--------|---|--------|
| 1 | Runnable daily plan from persona | high | H |
| 2 | Agents reuse plan for weekend delegation | med | H |
| 3 | Accidental private commit if ignore fails | low | H → mitigated by gitignore + classifier + docs |
| 3+ | Harmonious multi-area life OS mesh | med | H (2036 thrive) |

## Inversion / pre-mortem

- Fail: “upgrade legacy webpack app” thrash → **refused**.
- Fail: unattended email/bank → **non-goal**; HITL only.
- Fail: public persona contains DNA/debt/family medical → scrubbed projection only.

## Thrive ascent (2036)

North star: operator’s responsibilities stay in **harmonious balance** via a durable local swarm kernel; bridges (life-os, collab-finder, Grok skills) evolve.

| Refuse | Build toward |
|--------|----------------|
| Legacy SPA as product | Testable day-loop control plane |
| Pushing private llm/data | Public code + projection + events |
| Infinite ReAct autonomy | Looper budgets + HITL |

**Iron-peak:** `classifyItem` + `runDayLoop` + daily plan schema.

**Near-term confidence:** 80%. **Thrive bet:** 70%.

## Immediate actions (done in this goal)

1. Global looper for Grok  
2. Persona full + public projection  
3. Swarm entry + tests + privacy ignore  

## Eve host decision (2026-07-13)

**Verdict:** Treat [Vercel Eve](https://vercel.com/eve) as the **production remote bridge** (channels + approval + schedules), not a kernel rewrite and **not a disposable prototype**.

| Decision | Rationale |
|----------|-----------|
| **Adopt** Eve for channels + tool approval + cron schedules | Production remote operator surface: communication, approve/deny, cadence ([EVE-FIT.md](EVE-FIT.md)) |
| **Adapt** tools that call pure ensembly modules / CLI | Kernel stays tested and offline-capable; Eve owns durable UX |
| **Refuse** full persona / vault on Vercel Eve by default | Privacy default-deny + sovereignty gist |
| **Refuse** rewriting day/privacy/realm into Eve-only prompts | Iron-peak stays pure Node ESM |
| **Refuse** game sim on Eve | WASM world is local/desktop host |
| **Refuse** “prototype theater” | When Eve ships, it ships production-grade for real life use |

**Order:** CLI + game must already be daily-grade; Eve bridge is the next production host for remote life ops — built once, hardened, privacy-reviewed. Confidence: 85%.

## Product seriousness (2026-07-13)

**Verdict:** ensembly is **production life infrastructure** for operator growth — not a hobby demo.

Binding: [AGENTS.md](../AGENTS.md) · [PRODUCT-CHARTER.md](PRODUCT-CHARTER.md)

| Refuse | Build toward |
|--------|----------------|
| Joke UX, fake polish, throwaway stubs | Fun Game of Peram that tells the truth |
| “MVP then rewrite” | Day-0 production paths + tests + privacy |
| Feature tourism | Impact on real days and capacity |

## Operator actionability (2026-07-13)

**Verdict:** Kernel IR was solid; **last-mile act** (one next physical, one next auth, machine status, body claim/complete, watch panel) was the gap. Critique + shipped fixes: [FOUNDATION-CRITIQUE.md](FOUNDATION-CRITIQUE.md).

## life-os vs ensembly boundary (2026-07-13)

**Verdict:** The **life-os vault** (`$LIFEOS`) is the **clustered Projects/Areas vault** (started-and-organized portfolio memory). **ensembly** is the **digital clone / continuous friction swarm** (data, hooks/connectors trajectory, human as intermittent **pair** for physical + HITL). **Refuse** merging vault into product git; **refuse** treating life-os as runtime clone. Continuous connectors = ensembly trajectory, not vault duty. Experiment/archive satellites freely.

Full law: [LIFE-OS-BOUNDARY.md](LIFE-OS-BOUNDARY.md) · Binding entry: [../AGENTS.md](../AGENTS.md)

## Clone as copilot (2026-07-13)

**Verdict:** Digital clone is **free to copilot life-os portfolio projects**. Maintains **internal** ideas/schedule (`private/clone/`); **phase 1** = human oversees proposals, then clone **opens PRs**. Human remains merge authority, capacity veto, physical + HITL. Not unattended external mutate.

Law: [CLONE-COPILOT.md](CLONE-COPILOT.md)

## Activity / log storage foundation (2026-07-13)

**Executive verdict:** One local writer, one durable source of truth. **SQLite file** under gitignored `data/local/` is the durable SoT for activities and logs; **in-memory** is the same port for tests and hot session; **refuse** multi-master sync and cloud/DB-as-vault.

### Options considered

| Option | Role for activities/logs | Day-0 verdict |
|--------|--------------------------|---------------|
| **SQLite** (local file, `node:sqlite`) | Durable audit stream, zero server, WAL, survives reopen | **Adopt as SoT** |
| **In-memory** | Tests, ephemeral session buffer, same port API | **Adopt as adapter** |
| **Postgres** | Multi-user server DB | **Refuse as SoT** — ops weight, always-on, overkill for one operator |
| **MongoDB** | Document cloud/local server | **Refuse as SoT** — second runtime, sync temptation, privacy surface |
| **Graph DB** (Neo4j etc.) | Relationship queries | **Refuse as SoT** — day/graph relationships stay **Graph IR JSON**; no second query engine |
| **Redis / etc.** | Cache/queue | **Refuse as SoT** — ephemeral by design |
| **Browser IndexedDB** | Client cache for game host | **Mirror-only later** — never authoritative for private vault |
| **Multi-writer CRDT sync** | Multi-device conflict merge | **Refuse day-0** — latency + headache; scale later via **export/replica** of event stream, not dual live writers |

### First principles

- Privacy default-deny: durable private activity must live under **gitignored** local paths only.
- Kernel stays pure: control plane talks to a **storage port** (`append` / `list` / `close`), not vendor clients.
- Append-oriented IR compounds into surplus (audit → review → better steering) without blocking the main loop.
- One SoT kills sync drama: hosts may **export redacted IR**; they do not own a second private authority.

### Consequence chain

| Order | Effect | P | Impact |
|-------|--------|---|--------|
| 1 | Activities/logs survive process restart | high | H |
| 2 | Tests run without server DB credentials | high | H |
| 3 | Accidental dual-write to cloud vault | low if refused | H (mitigated by refuse + gitignore) |
| 3+ | Export/replica path for remote digests / desktop | med | H (2036 thrive) |

### Inversion / pre-mortem

- Fail: Mongo + SQLite dual SoT “for flexibility” → desync, privacy leaks → **refused**.
- Fail: IndexedDB as operator truth in browser-only mode → unreadable from CLI/agents → **refused**.
- Fail: Blocking the turn loop on DB errors → degrade with best-effort later; foundation keeps port narrow so callers can wrap.

### Thrive ascent (2036)

| Refuse | Build toward |
|--------|----------------|
| Multi-master activity vaults | Single local SQLite + versioned activity IR |
| Graph DB for day map | Graph IR JSON + optional export |
| Eve/cloud as vault | Redacted turn/activity digests only |
| Schema thrash every host | Stable `activity_events` + schema_migrations |

**Iron-peak:** versioned **activity/log IR** + port (`append`/`list`) + local SQLite file.  
**Ship path:** `src/activity/*` · default file `data/local/activity.sqlite` · CLI `activity` / `log`.  
**Near-term confidence:** 88%. **Thrive bet:** 80%.

## Premflow between life-os and ensembly (2026-07-13)

**Verdict:** **One filesystem SoT** for notes/tasks/journal/pomo: `~/.premflow/`. Views: premflow CLI, ensembly `flow` wrapper, life-os `Projects/premflow/capture` symlink. Day/HITL stays ensembly; portfolio frontmatter stays life-os. Refuse multi-master DBs and dual-live `todo.txt` copies.

Full law: [PREMFLOW-FIT.md](PREMFLOW-FIT.md). Ship: `src/premflow/*`, `node bin/swarm.js flow`, `npm run flow:link`.

## Life progress dashboard (2026-07-13)

**Verdict:** **Dashboard IR v1** (pure stats + rule-based insights + overview) projected to **static watch-family HTML** under `public/watch/dashboard.html`. Not a SPA, not the game center (world > chrome).

| Adopt | Refuse |
|-------|--------|
| Pure `buildDashboard` + CLI `dashboard` | React/Vite dashboard product |
| Insights with explicit `evidence` + steer | LLM pep-talk theater without data |
| Activity SQLite + turn/snapshot as sources | Dual SoT / cloud vault analytics |
| collab-finder **read-only later** | Writing collab-finder.db from ensembly |

**Ship:** `src/dashboard.js` · `npm run swarm:dashboard` · `public/watch/dashboard.{html,json}`  
**Near-term confidence:** 85%.

## Life-mirror play path + HITL digital-flow spine (2026-07-15)

**Verdict:** Game host must load a **life-derived** graph (operator turn IR beacons: next physical + next auth), not sample-only theater. **life-os** portfolio cards project into day candidates via pure IR (`src/lifeos/`). First digital flow class is **bill_pay / Bank**: activate → HITL pending → approve → **dry-run** execute hook (live bank mutate refused until explicit greenlight; never unattended).

| Adopt | Refuse |
|-------|--------|
| `buildPlayableGraphFromTurn` + beacons from real turn | Sample fixture as the only play surface |
| life-os `Projects/*/README` `next_action` projection | Merging vault into ensembly git |
| Digital-flow IR + injected executeHook (dry_run default) | Fake “Bank paid” UI without IR/HITL |
| `public/game/life-graph.json` local export (gitignored) | Unattended finance_transfer / bank API |

**Ship:** `src/play.js` · `src/digital-flow.js` · `src/lifeos/portfolio.js` · `node bin/swarm.js graph` · `digital-flow` · host `loadGraph` order life → watch → sample.  
**Near-term confidence:** 86%.

## Rust life-console restart (2026-07-15)

**Verdict:** **Iron-peak control** lives in **Rust `ensembly-kernel`**: typed day/turn/privacy/HITL/digital-flow + **tiered durable data** + native console trajectory. Node **Operator CLI** (`bin/swarm.js` + `src/*`) remains the live day/turn/graph/game-session host. Browser/WASM is an optional thin client; sample-graph is never product truth.

### Data plane (T0–T4)

| Tier | Store | Role |
|------|-------|------|
| **T0** | OS keyring | Unlock wrappers, connector tokens — never git, never plaintext SQLite |
| **T1** | SQLite (WAL, single-writer) | Wait snapshot, audit, flows, FocusPlan cache — crash-safe ops ledger |
| **T2** | PQ sealed vault (peram-vault law: ML-KEM-768 + AES-256-GCM) | High-sens blobs, recovery material — ciphertext SoT |
| **T3** | Content-addressed packs | Backups / media on operator volume |
| **T4** | Remote redacted views | Eve/Grok/share only after classifier |

### Threat model (design floor)

Stolen **laptop + network** access: disk theft without unlock must not yield vault plaintext; cloud sees redacted IR only; external mutate always HITL. Honest limit: unlocked session + malware-as-user cannot be fully defeated in pure software — minimize blast radius + audit + recovery.

### Polyglot / P2P / web3

| Welcome when better | Refuse |
|---------------------|--------|
| Rust kernel; premflow C capture SoT; life-os markdown portfolio; wealth-core math | Multi-language HITL SoTs |
| Encrypted backup packs; optional Shamir recovery shards; P2P sealed off-site **after** local backup green | On-chain life plaintext; multi-master CRDT for turn day-0; web3 as product personality |

### Host trajectory

1. **Now:** `ensembly` Rust CLI (compat alias `peram`) + kernel tests (parity with fixtures).  
2. **Next:** native console (Hyprland) — one window, evolving world from `rank_now`.  
3. **Later:** WASM thin client + Eve redacted approve bridge.

| Adopt | Refuse |
|-------|--------|
| `crates/ensembly-kernel` as control SoT | Expanding product features in Node `src/` |
| Backup/restore as tested product paths | “Backup = hope” |
| Vault bridge to peram-vault law | Reinventing crypto in the game loop |
| FocusPlan = rank_now(ContextFrame) | Sample-graph theater as daily surface |

**Ship path:** `crates/ensembly-kernel` · `cargo test -p ensembly-kernel` · `cargo run -p ensembly-kernel -- turn` · `cargo run -p ensembly-kernel -- runtime load --fixture fixtures/issue-1-runtime.json`  
**Near-term confidence:** 75%. **Thrive bet:** 85%.

---

## Issue #1 HITL/HOOTL runtime core (2026-07-24)

**Verdict:** Game surface excluded from the Issue #1 core. Control plane owns **life-state S**, directed **DepGraph G**, **CP + P** (PERT expected + basic Monte Carlo), typed **MsgBus**, declarative **triggers**, and basic **HOOTL agents** that claim only through G/CP. Physical beacons + auth gates remain HITL (“wait only for permission”). Formal law: [`arch-design/formal_problem_definition.AppGenMathPhyLang.md`](../arch-design/formal_problem_definition.AppGenMathPhyLang.md).

| Adopt | Refuse |
|-------|--------|
| Runtime SoT for S+G+CP in `ensembly-kernel` | Unity/game layer as prerequisite for prioritization |
| Agents claim via CP only | Free-form agent-to-agent chatter as coordination |
| CLI `runtime *` + durable `life_state` in T1 SQLite | Eisenhower-only prioritization as final SoT |
| Explainable CP reasons on FocusPlan | Opaque priority scores without graph path |

**Ship path:** `cargo run -p ensembly-kernel -- runtime load|status|tick|approve|deny|claim|complete` · `npm run peram -- runtime …` · `fixtures/issue-1-runtime.json` · `cargo test -p ensembly-kernel`  
**Approve id:** action id (e.g. `pay-rent`); optional `auth-` prefix is stripped — snapshot may still key `auth-*` internally.  
**Top-level gates:** `ensembly approve|deny|claim|complete` require durable `life_state` (after `runtime load`) and always go through Runtime + `save_runtime_pair`. No snapshot-only fallback — refuse loud if life_state missing.  
**Claim-via-CP:** `next_hootl_digital` returns only open digital HOOTL **on the CP path** (no off-path fallback). Direct `AgentWorker::claim` also requires CP path membership.  
**Auth/Physical off-CP surface (intentional asymmetry):** `next_auth_gate` / `next_physical_beacon` are **CP-first**, then fall back to earliest open Auth/Physical by id so HITL wait-state never hides a real gate. HOOTL agents remain Claim-via-CP only; Auth/Physical may surface off-CP. Do not make Auth/Physical CP-only without a product law change.  
**Tick honesty:** one HOOTL agent step per tick — claim **or** complete owned claim, never silent same-tick Done-as-exec.  
**Metrics:** honest `hootl_completed` / `hitl_surfaces` (edge-enter HitlWait) / `agent_failures` — no multi-axis C/E/E theater. MC samples default **0** (PERT σ always); set `mc_samples` when load needs Monte Carlo.  
**`--json` caveat:** stdout is JSON then a trailing `RUNTIME_OK …` line.  
**Remaining (not blocking this slice):** multi-agent conflict resolution at scale, adaptive/RL local policies, continuous outcome telemetry dashboards, Eve bridge for remote HITL.

---

## UncertaintyDive — process under epistemic emptiness (2026-07-30)

**Verdict:** Name and ship the operator’s belief — navigate **uncertain space** (space = new-era ocean) / black holes without trauma — as an inspectable control-plane process: **Prior → Probe → Simulate (CP+P) → Score → ActOrAsk**. v1 is pure + CLI (`runtime dive`); it does not mutate gates. Trauma = refuse auto Auth/Physical, Claim-via-CP, probe budget, one HOOTL step/tick (existing).

| Adopt | Refuse |
|-------|--------|
| `plan_dive` on G + CP → `DiveReport` IR | LLM as SoT for dive |
| Auth = black hole → ActOrAsk HITL only | Auto-approve Auth |
| Sparse/Empty digital on CP → Probe candidate | Unbounded probes |
| Simulate via existing PERT σ / optional MC | Parallel dive that bypasses MsgBus |

**Ship:** `crates/ensembly-kernel/src/uncertainty_dive.rs` · `runtime dive [--json] [--probe-budget N]` · quest note [`docs/thinking/uncertainty-space-quest.md`](thinking/uncertainty-space-quest.md)  
**Near-term:** close DOE loop (probe tick updates duration span) — spacemap **SN-9**; optional memory as Prior enrichment (never gates).

---

## Episodic memory layer — ensembly-memory fused from IntelliArch (2026-07-29)

**Verdict:** The IntelliArch prototype's local-first CRDT memory + coherence engine is adopted as a new crate `crates/ensembly-memory`, bridged into the kernel via `memory_sink`. The kernel runtime **records** what happened (applied bus messages, tick reports, graph loads) into a durable, mergeable episodic document; explicit `runtime reflect` runs coherence scoring, skill synthesis, and goal proposals over that trajectory. Origin: IntelliArch `tries/` (agent_memory + coherence_engine), ported synchronous to kernel discipline.

| Adopt | Refuse |
|-------|--------|
| Memory as **aux, never SoT**: kernel S/G/CP + approvals stay the only control truth | Memory influencing gates, priorities, or CP |
| Record **applied** messages only (append after success) | Logging attempts/intents as facts |
| Durable engine state (pattern counts, coherence history **inside** the CRDT doc) | Process-local learning lost per CLI run |
| Explicit `runtime reflect` (operator/cron driven) | Implicit reflection inside control ticks |
| Memory save failure → loud stderr warn, control op unaffected | Aux failure failing a committed control op |
| Explicit `--memory <path>` open failure → fatal (operator asked) | Silent degrade on explicit intent |
| `data/local/peram-memory.json` (gitignored, T1 privacy boundary) | Memory under `public/` or commit-eligible paths |

**Ship path:** `cargo test -p ensembly-memory` · `cargo run -p ensembly-kernel -- runtime load|tick|…` (records) · `cargo run -p ensembly-kernel -- runtime reflect [--json]` · flags `--memory <path>` / `--no-memory`  
**Merge law:** entry-level CRDT merge is idempotent and commutative; re-merging held state is a true no-op (stable hash). Concurrent CLI writers reconcile via `sync_and_save` (load-merge-persist, atomic tmp+rename).  
**Reflection contract:** skipped loudly below 5 trajectory entries; inference providers may augment coherence scoring and summaries **behind `InferenceProvider` trait** — deterministic Jaccard stays the default and the test oracle; unavailable or slow backends warn and fall back, never block reflect.  
**Remaining (trajectory, not live):** live `grok -p` enrich (P2b), full Grok ACP client loop (P2c/P3b), secondary adapters (opencode, pi, Ollama feature), peer-to-peer replica sync, memory-informed coach lines (read-only, gated). Trait + deterministic + read-only `ensembly-mcp` ship in SN-8 P2a/P4a.

---

## Multi-provider inference and delegation (2026-07-29)

**Verdict:** After episodic memory landed (SN-7), the next slices must treat **toolchains as abundant and swappable** — not standardize on Ollama. Local Ollama is slow on the operator machine; it must never be a hard dependency, default path, or CI requirement.

| Adopt | Refuse |
|-------|--------|
| `InferenceProvider` trait in `ensembly-agents`; **deterministic Jaccard** as default + test oracle | Ollama/`reqwest` in default `ensembly-memory` / `ensembly-agents` build |
| Optional adapter crates or feature flags per backend (`judge-ollama`, `judge-grok-mcp`, …) | One-vendor inference lock-in |
| Runtime selection: `PERAM_INFERENCE=deterministic\|ollama\|grok-mcp\|opencode-acp\|…` | Silent hang when a daemon is down |
| Unavailable/slow provider → stderr warn + deterministic fallback | Reflect or tick failure because a model host is offline |
| `DelegationBackend` trait for Human-Out-Of-The-Loop hands; **Grok Agent Client Protocol as first** adapter; opencode secondary | opencode as only delegation path |
| Grok Model Context Protocol / opencode Model Context Protocol as **clients** calling external hosts | Embedding cloud keys in repo |
| `ensembly-mcp` exposes Model Context Protocol server (`memory_*`, `swarm_banner`; `kernel_status` deferred); consumes external Model Context Protocol/Agent Client Protocol as providers | Shadow Model Context Protocol servers without operator approval |
| Tests: deterministic only; adapter tests behind `#[ignore]` or feature | CI requiring Ollama, Grok, or opencode running |

**Ship order:** P2a trait + deterministic → P3a recall → P4a MCP export (register into Grok) → **P2b Grok MCP + P2c/P3b Grok ACP** → P2d secondary adapters (opencode, pi, Ollama feature) → P5 peer-to-peer decision.

**Grok-first rationale (2026-07-29):** Official xAI docs — MCP via [`grok mcp add`](https://docs.x.ai/build/features/mcp-servers) / `.grok/config.toml`; ACP via [`grok agent stdio`](https://docs.x.ai/build/cli/headless-scripting#acp); headless inference via `grok -p --output-format json`. Export `ensembly-mcp`; dogfood Grok before Ollama. Never commit `XAI_API_KEY` or `~/.grok/mcp_credentials.json`.

---

## Hub constellation — hub-not-absorb + energy lock (2026-08-12)

**Verdict:** One daily-driver **hub experience** (ensembly), not one mega-repo. Satellites keep their SoTs; bridges carry typed/redacted IR only. Spacemap: [arch-design/hub-constellation.md](arch-design/hub-constellation.md).

| Adopt | Refuse |
|-------|--------|
| **A — hub-not-absorb** + cloud-deployable modules | Merge life-os / wealth-core / premflow / vault into ensembly git as one Life OS tree |
| Single-writer per SoT; fixture-first; dry-run default; HITL before external mutate | Dual-write ledgers; unattended bank/email; free-form chat/Bot → mark-paid |
| **Pain-order 2 → 3 → 1** (wealth practice → outbound nudge → ensembly hub habit) | Parallel feature builds on outbound + wealth bridge; constellation code during SN-HUB-1 |
| **Build-order after practice:** SN-HUB-3 → SN-HUB-2 → hub habit → SN-HUB-4 → SN-HUB-7 (one Bot) | Conflating pain-order with bridge-card order; multi-bot handoffs as v1 |
| Grok Bot (x.ai) = **outer swarm workers** (propose into hub) | Bot shared computer / cloud VM as day, T1, wealth, or premflow SoT |
| XChat via groxy outbound first; host-decrypt verb inbound later | Cloud-only decrypt of life cmds; Eve as parallel human inbox before NotifyPort |
| ensembly = sole authoritative **human inbox** for pending gates | Second pending store in XChat, Eve, or Bot chat |
| life-os = portfolio memory (D0 projection); premflow = D0 capture bytes | Vault as runtime clone or day kernel |

**Near-term energy (SN-HUB-1):** wealth-core board/brief lived practice; ensembly `turn` / `runtime status` only as optional status glance; no NotifyPort / wealth-HITL / Bot-bind / Eve / vault-T2 feature work until gates open per spacemap. Kernel/game cards stay in [coming-next.md](arch-design/coming-next.md) but stretch is energy-deferred while wealth primary holds.

**Confidence:** shape 90%; sequence under capacity scarcity 85%.

---

## Crate rename — `peram-*` → `ensembly-*` (2026-09-05)

**Verdict:** Drop the personal `peram-` package prefix. Workspace crates are **`ensembly-kernel`**, **`ensembly-memory`**, **`ensembly-agents`**. CLI primary bin is **`ensembly`** with a one-release **`peram`** alias. MCP primary bin is **`ensembly-mcp`** with a one-release **`peram-mcp`** alias. Do **not** use `actor-`. Domain vocab (pulse / gate / reconcile / wait-snapshot) is unchanged.

| Adopt | Refuse |
|-------|--------|
| Package + `crates/` dir rename to `ensembly-*` | Greenfield kernel rewrite to “make the rename cleaner” |
| Cheap `[[bin]]` aliases + `default-run` | Breaking `cargo run -p ensembly-kernel -- …` by shipping two bins without a default |
| Fresh defaults `ensembly-ops.sqlite` / `ensembly-memory.json`; discover legacy `peram-*` if that is the only file | Silent in-place rename or copy of the only live DB |
| Dual-read pack ids; new exports `ensembly-*-v1` | Break import of existing bot/laptop pulse packs |
| Vault write-side stays `peram-kernel-t2-v1:`; unseal dual-reads | Invalidate existing sealed backups |
| `ENSEMBLY_*` env primary; `PERAM_*` one-release aliases | Silent env rename that strands existing Grok/Cursor configs |
| `migrate-local-paths` copy-if-missing + pulse-pack resync | Dual-write ops on laptop and bot |

**Ship path:** [RENAME.md](../RENAME.md) · `cargo test -p ensembly-kernel` · `cargo test -p ensembly-memory` · `cargo build -p ensembly-agents --bin ensembly-mcp`  
**Law tests preserved:** Issue #12 fixture dogfood + no-G reconcile (`reconcile_fixture_empty_store_does_not_write_g`).

---

## Memory supersession (2026-11-09)

**Verdict:** Supersession is an explicit freshness link, not a similarity hit and not a silent overwrite. The old trace or context value stays as archive. The live pulse hides it. Raw logs are not deleted.

| Adopt | Refuse |
|-------|--------|
| `ensembly pulse supersede OLD NEW` records source, event time, reason, and the configured writer identity, then sets `superseded_by` | Deleting the old row, or inventing `nat_key-2` with no link |
| `pulse list` shows `kind = memory` and `superseded_by` empty; `pulse history` reads the chain | Treating a near snippet as the current fact |
| `pulse conflict resolve` turns `open` or `not in the evidence` into `superseded by KEY` | A second writer retargeting a row that already has a successor |
| CRDT `set_context` keeps the prior value with an explicit link; merge unions those links and stays order-independent | Last-writer-wins that drops the previous preference |
| Intent, then pointer, then read-back, with the check and the pointer in one transaction. A refused admit rolls the new row back. Same request again is idempotent | A cycle, a self-link, an unknown key, or a committed trace with no link |

Essay: [Archive is not memory](https://captain.kingsparrow.space/articles/memory-issue/archive-not-memory). Pulse check and read stay read-only. One writer owns a given supersession.

## Canonical pulse pack (2026-11-13)

**Verdict:** One pulse pack format, `pulse-pack-v1` canon 1, checked the same way in Rust and Python. Spec: [spec/PULSE-PACK-SPEC.md](spec/PULSE-PACK-SPEC.md).

| Adopt | Refuse |
|-------|--------|
| The Python 13-field trace shape as canonical; `ensembly-pulse-pack-v1` and `peram-pulse-pack-v1` mapped on read | A third format, or rewriting old packs in place |
| Sorted keys, minimal escapes, integers only; `pack_sha256` and `content_sha256` over the canonical bytes | Floats in packs, last-wins duplicate keys |
| Shared golden vectors with a frozen manifest; Python and Rust must match byte for byte | Goldens edited by hand to make a test pass |
| Readers open `mode=ro` + `query_only`; tests prove every write fails | A read path that can create or migrate the store |
| `pulse admit` pins `verify_hash` to the snippet | A `tool-verified` row with no evidence pin |
| A small TLA+ model (`docs/spec/tla/`) checked with TLC; rules mapped to tests | Rules that live only in prose |
| `pulse check` warns on an unpinned tool-verified row (`db.evidence`) and a half-finished supersession (`db.supersession`) | A check that says ok while the model says the store is not |

## Export pack (2026-11-13)

**Verdict:** `evalbench export` writes one canonical-JSON file, `evalbench-export-v1`, holding the record view of the runs and the canonical pulse pack. flowingstack's `record-view` reads it.

| Adopt | Refuse |
|-------|--------|
| Export takes the commit the traces were recorded at, 40 lowercase hex, and refuses anything else | A commit taken from the working tree at export time |
| Pulse part goes through the E2 canonical checker; a store is opened `mode=ro` + `query_only` | An export that can write to, create or migrate a pulse store |
| A committed golden export; the CLI must reproduce it byte for byte | Golden exports edited by hand |
| `record-view` re-counts first passes from the rows and exits 1 on a mismatch | A viewer that trusts the stated score |
| Plugin manifest (`.claude-plugin/plugin.json`) in the flowingstack folder; the repo-root Claude marketplace file kept off the default branch until the owner says yes | Publishing a marketplace from the default branch without that yes |

## Opportunity-finder pack trust boundary (2026-11-14)

**Verdict:** `ensembly-opportunity-finder` is an in-repo, `publish = false` crate. The default kernel build does not link it. Job-hunt types and CLI surface compile only when `ensembly-kernel` is built with feature `opportunity-finder`.

| Adopt | Refuse |
|-------|--------|
| `KernelWriter` as the supported ledger write path for operators and harnesses | Treating `kernel-bridge` as a security boundary |
| `kernel-bridge` only when `ensembly-kernel` enables the optional dependency with `kernel-bridge` | Publishing `ensembly-opportunity-finder` to crates.io |
| `open_kernel_ledger_writer` + `LedgerWriter::open` as crate-private; compile-fail doctests for external callers | Documenting `attach_for_kernel` as a public construction API |
| Ledger writer still enforces seal, lock, append-only, and idempotency when opened via the bridge | A second divergent parse or write path for existing JSONL lines |

**Trust model:** Any local process that can open the operator's JSONL can write it. The kernel bridge encodes the architectural rule that pulse/ops paths go through `KernelWriter`, not a secrecy guarantee. Third-party crates must not enable `kernel-bridge` by default; in-tree `ensembly-kernel` enables it only with `opportunity-finder`.

## P2P, SHA-256 manifest, and root-hash anchor pattern (2026-12-23)

**Verdict:** Record the approved issue `#135` decision for self-hosted models and `T3` encrypted backup packs. Docs only; no build is authorized yet. Transport work stays gated behind `#104`, green local restore tests, and choosing the off-device backup location. KSP id: `KSP-TBD` (Linear over free issue limit). Approved 23 Dec 2026, 14:43 CET.

**Context:** Issue `#135` cited `docs/DECISIONS.md` lines `L187–L207`, `L199`, and `L206`. On current `master` those sections sit at `L185–L193` (`T0–T4` data plane), `L195–L197` (threat model and `malware-as-user` limit), and `L199–L204` (Polyglot/P2P/web3 table). `L204` welcomes encrypted backup packs, optional Shamir shards, and P2P sealed off-site after local backup is green, and refuses on-chain life plaintext, multi-master CRDT day-0, and web3 as product personality.

Existing crates already verify before load/unpack: `crates/ensembly-localmodel/src/manifest.rs` (40-char lowercase hex `revision`, official `repo`, SHA-256, header/JSON checks, `AuditedException`) and `crates/ensembly-bundle/` (`ensembly-portable-bundle-v1` + `*.parts.json`, no extra files, deterministic GNU tar split/join with `total_sha256`). Open bug `#104` currently breaks `bundle restore` path check (`crates/ensembly-bundle/src/path_safety.rs:135`) and `scripts/stranger-test.sh` on `mac-mini` (`/var` symlink).

### 1. Shared signed SHA-256 manifest (`T3` backups and `ensembly-localmodel`)

| Adopt | Defer | Refuse |
|-------|-------|--------|
| Keep both schemas separate with verify-first discipline, and wrap future `T3` encrypted packs with a ciphertext-only outer manifest (`encryption_scheme`, `ciphertext_sha256`, `bytes`, `created_at` — zero plaintext filenames/source metadata) | Manifest signing until the off-device backup target and key-recovery story are settled | Merging `ensembly-localmodel` and `ensembly-bundle` into one union schema (different invariants; avoids inventing a third format, matching Canonical pulse pack 2026-11-13) |

### 2. Runner binary hash pinning (`llama-server` / `onnxruntime`)

| Adopt | Defer | Refuse |
|-------|-------|--------|
| Future platform-keyed extension to `ensembly-localmodel` (no build yet): entries keyed by host alias + OS/arch (`linux-x86_64`, `mac-mini`/`darwin-arm64`) pinning `{ name, version, source_url, archive_sha256, bin_sha256 }`, plus `requirements.lock.txt` SHA-256 for in-process Python runtimes. Fail closed when declared; keep `default-features` clean and localhost-only. Closes the partial `llama.cpp` tarball digest gap (`9dfd0678...e9b`) | — | — |

### 3. Private/tailnet P2P transport for `T3` replicas

| Adopt | Defer | Refuse |
|-------|-------|--------|
| Tailnet-only Syncthing as default candidate (global discovery and public relays disabled). Strict ordering: `T2` encrypt → `T3` pack + ciphertext-only manifest → tailnet transport → verify SHA-256 → decrypt/restore. Re-evaluate Iroh only if direct in-binary Rust peer sync is later needed | Build until `#104` is fixed, local backup restore tests are green, and the off-device backup location is chosen | Public DHT BitTorrent v2 and IPFS for personal backups |

### 4. Optional 32-byte root-hash anchoring (OpenTimestamps / Rekor)

| Adopt | Defer | Refuse |
|-------|-------|--------|
| — | OpenTimestamps (optional salted `.ots` proof only if third-party timestamp proof is needed later for public releases or long-horizon archives) | Rekor for private backups (public permanent log; signer identity metadata exposure) and any on-chain plaintext or weights (per `docs/DECISIONS.md` Polyglot/P2P/web3 table) |

**Threat-model floor:** Hashes, P2P verification, and timestamp anchors prove **byte match to a committed root hash only** — not host integrity (`malware-as-user`), training honesty, or public-swarm metadata privacy.

## vowit commit provenance & multifactor tracing (2026-12-24)

**Verdict:** Approved 24 Dec 2026 for spec publication (`vowit/SPEC.md`) and the minimum core proof-of-work slice only (`crates/vowit`, `publish = false`, ephemeral test keys only). Out of scope for v1: `shrincs-exp` code, `Lineage-Ref`, real personal key issuance, `#104`, `Q9`, and any union schema with `ensembly-localmodel` or `ensembly-bundle`. Spec: [vowit/SPEC.md](../vowit/SPEC.md). Issue: `#137`. Decision: https://github.com/thecuriousts/ensembly/issues/137#issuecomment-8042357124. KSP id: `KSP-TBD` (Linear over free issue limit).

**Context:** Issue `#137` cites `p10ns11y/visualizer#174`, `thecuriousts/ensembly#135` / merged PR `#136` (`94b5bb2a`), and `p10ns11y/arch-machine/blob/234a7959725f5cb9fca629ee6231808368704923/arch-design/keeper.md`. Registry check (24 Dec 2026): `vowit` returned `404` on `crates.io` and `npm`; `probelabs/vow` is unrelated. `T2` remains `ML-KEM-768` + `AES-256-GCM` (`L191`). Threat floor remains `L195–L197`. PR `#136` ciphertext-only `T3` outer envelope is unchanged.

### 1. Algorithms (vs `SHRINCS`)

| Adopt | Defer | Refuse |
|-------|-------|--------|
| `T2` (`ML-KEM-768` + `AES-256-GCM`) for metadata encryption and hybrid `Ed25519` + stateless `ML-DSA-65` (FIPS 204: 1,952 B pk / 3,309 B sig; 5,261 B combined) as default for daily signing with separate sign and KEM keypairs | `SLH-DSA` (FIPS 205: `128s` 32 B pk / 7,856 B sig; `256s` 64 B pk / 29,792 B sig) to optional production offline root / key-event certs and PQC crate audit | `SHRINCS` (BIP 363 draft v0.2.0, numbered 15 Dec 2026) **for default/production** (allowed only as future opt-in single-host `shrincs-exp` lab profile; not built in v1) |

### 2. 3-tier keys & backup

| Adopt | Defer | Refuse |
|-------|-------|--------|
| Cold offline root, unique per-host daily keys (1-year expiry), ephemeral per-run / OIDC cloud/CI identity, annual temp-dir restore drill | Issuing real daily keys until `keeper` code checks (`k=2/n=3` in `§0` vs `DEFAULT_K=3` in `§7`, plus plaintext offline escrow file) and `visualizer#174` GPG/SSH key cleanup finish | Cloning daily keys across hosts or persistent personal keys in cloud/CI |

### 3. Public / private privacy boundary (`visualizer#174`)

| Adopt | Defer | Refuse |
|-------|-------|--------|
| Compact 1-line public trailers (`Provenance-Receipt`, `Provenance-Class`, `Provenance-Version`, optional rounded TZ band) plus ~3.4 KB hybrid sig in `refs/notes/vowit`, full context in `T2` ciphertext, ciphertext-only outer `T3` envelope (per `#136`). Existing `Co-authored-by` Gmail rule stays unchanged | `Lineage-Ref` | Raw hostnames, OS usernames, home paths, `100.x` IPs, cities/GPS, raw session IDs, binary paths, or prompts in public git/trailers/CI logs |

### 4. CI re-verification & threat floor

| Adopt | Defer | Refuse |
|-------|-------|--------|
| Local hooks + `vowit` wrapper for ergonomics, CI verify in `HOLD` shadow mode first (matching `visualizer#174` Phase 1) before `FAIL`, honest `malware-as-user` limit (`docs/DECISIONS.md` `L195–L197`), and `location` / `coarse_region` weight `0` for KDF, unlock, or trust (`keeper.md` §7) | Prompt-taint and geo/TZ anomaly engines to `visualizer#174` private verifier | Treating local hooks (`--no-verify`) or self-reported metadata as security guarantees |

### 5. Placement & phasing

| Adopt | Defer | Refuse |
|-------|-------|--------|
| `vowit/` at repo root for spec/schemas/vectors (matching `liturgy-workflow/`) and `crates/vowit` (`publish = false`, CLI `vowit`) for the Rust build, kept separate from `#104`, `Q9`, `ensembly-localmodel`, and `ensembly-bundle` | `shrincs-exp` build | Merging `vowit` into `ensembly-localmodel` or `ensembly-bundle` schemas |

### Opt-in `shrincs-exp` lab profile (spec only, not built in v1)

Verified pk + sig totals: `SHRINCS` stateful (v0.2.0, 15 Dec 2026) **596–4,663 B** (48 B pk + 548–4,615 B sig); `SHRINCS` stateless fallback **5,825 B** (48 B pk + 5,777 B sig); `ML-DSA-65` **5,261 B** (1,952 B pk + 3,309 B sig); `SLH-DSA-128s` **7,888 B** (32 B pk + 7,856 B sig).

| Scheme | pk | sig | pk + sig |
|--------|----|-----|----------|
| `SHRINCS` stateful | 48 B | 548–4,615 B | 596–4,663 B |
| `SHRINCS` stateless fallback | 48 B | 5,777 B | 5,825 B |
| `ML-DSA-65` | 1,952 B | 3,309 B | 5,261 B |
| `SLH-DSA-128s` | 32 B | 7,856 B | 7,888 B |

Lab / niche candidates (not v1 build):

1. Offline root / revocation certs (lab candidate only; production root stays deferred to FIPS 205 `SLH-DSA`, 32 B pk at `128s`).
2. Single-use cloud / agent-run keys (deleted after one short run).
3. `T3` backup Merkle-root anchor (lab only; PR `#136` `T3` anchor spec unchanged).
4. Air-gapped QR / NFC transport (smallest combined pk + sig on stateful path).
5. Short 48 B trust pin (note: for pubkey-only pins without a sig, `SLH-DSA-128s` is smaller at 32 B).
6. State-loss fallback drill (crash-mid-sign and restore fallback to stateless mode).

**Precision notes:** `SLH-DSA-128s` pk is 32 B < `SHRINCS` 48 B for pubkey-only pins. `SHRINCS` stateless fallback 5,825 B > `ML-DSA-65` 5,261 B. Production offline root stays deferred to FIPS 205 `SLH-DSA`. PR `#136` `T3` anchor spec is unchanged.

### Phase 2 extension: live & learned biomarkers (blocked)

- PLSI Privacy Guard: Phase 1 `PASS-WITH-CONDITIONS`; Phase 2 **blocked** until conditions below are verified in code + tests and reviewed again. Phase 1 keeps `biomarker_ext` as exact JSON `null`, with zero biomarker CLI flags, env vars, readers, or health-data dependencies. Spec: [vowit/SPEC.md](../vowit/SPEC.md) §11.
- GDPR Art. 9 (Sweden/EU + *Dataskyddslagen* SFS 2018:218): wearable/fitness readings and inferred baseline/drift states stay pseudonymised special-category data. Require separate, unbundled, revocable, off-by-default opt-in per host and source; owner `self`-only; zero employment-compliance use; explicit TTLs; zero raw wearable time series in git, envelopes, or `T3` packs.
- Art. 17: do not seal biomarker fields under the 1-year `kem_key_id` if that leaves unerased `T3`/escrow copies. Phase 2 must keep `biomarker_ext` host-local and out of `T3`/git, or seal it under a separate short-lived rotatable DEK excluded from `T3`, offline root escrow, and Shamir shards, plus a local erasure tombstone and purged learned weights.
- No public side channels: zero biomarker presence/state or soft `HOLD` in trailers, notes, outer envelopes, version/`alg_id` fields, or public CI statuses/logs/merge gates. Constant-length padded ciphertext. Coarse freshness buckets only. Owner-only `T2` keys.
- Hard-lock `cloud = Never` inside `vowit` (no `AskEach` / `KeepExisting` fallback). No routing through `ensembly-localmodel`, tailnet forwarding, or the shared bot computer. Loopback-only host-local runtime, `0600` encrypted local weights, synthetic test fixtures only, and no PLSI store reads/writes.

