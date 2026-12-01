# Software Forge

`.forge/` holds the durable understanding of this repository: what the product does (requirements) and how it is built (blueprints). It describes the current state of master.

## Directory map

| Directory | Purpose |
|---|---|
| [`project-manifest.md`](project-manifest.md) | Durable project state: intake answers, involvement level, repository baseline, working agreement, project policy, roadmap, and revision history. |
| [`requirements/`](requirements/) | Durable product intent, user-facing capabilities, and testable acceptance criteria. |
| [`blueprints/`](blueprints/) | Durable technical context, architecture, component behavior, contracts, and feature composition. |

Templates: each folder's `*-slug.md`.

## Writing rules (all .forge docs)
- True now, present tense. No history, dates, WO/phase/initiative refs, `.plan/` links.
- Only what code can't tell in <1 min: intent, boundaries, invariants, locations, rationale.
- No hedging or disclaimers. Cite `path` or `path::symbol`, never line numbers.
- Omit empty sections. Delete decisions once superseded.
- Size caps (soft): overview ≤60 lines · technical-context ≤150 · requirements / component / feature ≤80 · container ≤60.
- New doc → copy folder's `*-slug.md`, delete `<!-- -->` comments. Templates are never edited in place unless the task targets them.

## Doc tiers (use only what earns its place)
- Always: `project-manifest.md`, `requirements/product-overview.md`, `blueprints/technical-context.md`, feature requirements.
- **Component blueprint** — capability used by ≥2 features, or owns rules other code must respect. Else describe it in its one feature blueprint.
- **Feature blueprint** — feature spans ≥2 components or has a non-obvious flow. Else requirements doc + `Code:` line with entry points.
- **Container blueprint** — ≥2 runnable/deployable units, or non-trivial runtime/distribution (packaging, signing, platform adapters). Else a Runtime section in technical-context.
- Typical growth: small tool = no blueprints → shared capabilities = components → multiple runtimes = containers.

## Beat Board initiative

- **User-facing behavior:** [`requirements/features/beat-board.md`](requirements/features/beat-board.md), with lifecycle, workspace, screenplay-editing, page-layout, settings, and export boundaries linked from that feature.
- **Technical composition:** [`blueprints/features/beat-board.md`](blueprints/features/beat-board.md), supported by the Document Model, Editing Session, FDX Preservation and Storage, Command Contract, Desktop Adapters, Layout and Pagination, User Settings, desktop container, and [technical context](blueprints/technical-context.md).
- **Execution and user handoff:** [approved plan and work-order guide](../.plan/2026-11-24-beat-board/beat-board.md); [unexecuted user-owned review worksheet](../.plan/2026-11-24-beat-board/final-user-review.md). The worksheet is not acceptance evidence.

## ScriptNotes initiative

- **User-facing behavior:** [ScriptNotes requirements](requirements/features/script-notes.md), alongside its native-document lifecycle and export boundaries.
- **Technical composition:** [ScriptNotes blueprint](blueprints/features/script-notes.md), with the current integration map in [technical context](blueprints/technical-context.md).
- **Execution and user handoff:** [ScriptNotes work-order plan](../.plan/2026-11-25-script-notes/work-orders/README.md); [unchecked, user-owned review worksheet](../.plan/2026-11-25-script-notes/final-user-review.md). The worksheet is unexecuted and is not acceptance evidence.

## Alt Dialogue initiative

- **User-facing behavior:** [Alt Dialogue requirements](requirements/features/alt-dialogue.md), alongside the linked screenplay-editing, dual-dialogue, and native-document lifecycle boundaries.
- **Technical composition:** [Alt Dialogue blueprint](blueprints/features/alt-dialogue.md), with the current source map in [technical context](blueprints/technical-context.md).
- **Execution and user handoff:** [Alt Dialogue execution guide](../.plan/2026-11-26-alt-dialogue/investigation.md); [unchecked, user-owned review worksheet](../.plan/2026-11-26-alt-dialogue/final-user-review.md). The worksheet is a handoff, not evidence.
