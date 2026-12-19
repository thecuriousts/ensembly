# Web/UI application reference

This profile specializes the generic SDLC core for Web/UI products. Load [sdlc-core.md](sdlc-core.md) first. Screen language here maps onto `Surface_n`.

## Phase 1 — Design-first single-viewport Screen 1

Never design or build all screens at once.

1. Scope to Screen 1 only. Center it on the single most frequent user action.
2. Design-first pass before coding: simplicity, spacing rhythm, alignment, few new controls, one focal point.
3. Single-viewport discipline: every important interactive anchor fits in the first viewport without scrolling.
4. Worked-out examples sit on Screen 1 so a newcomer sees a finished result before committing effort.
5. Write Screen 1 BDD specs first.

## Phase 2 — `Screen_{n+1}` by demand

Screen 2 exists only when Screen 1's primary action demands it. Map the transition matrix (commit, refresh, back/reset, undo, start over, double-submit) onto state machine `M` before code.

## Phase 3 — Empty-view vivid CTA + worked examples

1. One unmistakable next step on every empty view, with deliberate color and placement.
2. Zero dead ends: no blank box, no passive "No items yet".
3. Pair the CTA with a worked example or preview.

## Phase 4 — `desktop ⊥ tablet ⊥ mobile`

Treat desktop, tablet, and mobile as distinct surfaces.

- Desktop: pointer precision, keyboard shortcuts, spatial layout.
- Tablet: pen/touch ergonomics, split or focused canvas, generous targets.
- Mobile: thumb-first, single-action flows, stripped chrome.

Responsive checks run at 1280 / 390 / 360 / 320 px in light and dark. Ship the primary form-factor first. Do not squeeze one layout onto every width.

## Taste spec and visual references

Write a short taste spec: type scale, spacing rhythm, color roles, and motion limits. Collect visual references before coding Screen 1. New chrome must match that spec.

## Micro-interactions

Core actions acknowledge press, pending, success, and failure within one frame budget. Honor `prefers-reduced-motion`. Do not block the primary action on decorative motion.

## Accessibility

- Full keyboard navigation for the core flow and visible focus rings.
- Predictable focus across view transitions and modals.
- Sufficient contrast in light and dark modes.

## Visual screenshot sign-off

Capture Screen 1 and each demanded `Screen_{n+1}` at the four widths in light and dark. A human signs the screenshots before Phase 7 subtraction. A passing unit test does not replace that sign-off.

## Phase 6 UI notes

Route streaming and runtime error paths through `adaptate` so agent streams fail cleanly without locking controls. Keep a11y, privacy, and schema versioning on the same hardening list as the generic core.
