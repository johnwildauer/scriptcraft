# Software Forge

`.forge/` holds the durable understanding of this repository: what the product does (requirements) and how it is built (blueprints). It describes the current state of master.

## Directory map

| Directory | Purpose |
|---|---|
| [`project-manifest.md`](project-manifest.md) | Project intent, product/engineering constraints, working policy, open decisions, documentation map. |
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
