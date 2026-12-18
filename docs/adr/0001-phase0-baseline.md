# ADR 0001: Phase 0 Verified Baseline

**Date:** 2026-12-18  
**Status:** accepted

## Context

The 90-day plan requires a verified baseline before any changes. All claims in docs/README must trace to reproducible commands.

## Decision

1. Run `scripts\gate.cmd` from `hermes/long-term` branch on commit 231f961.
2. Record all numbers: test counts, safety suite results, corpus size.
3. Write `docs/STATE.md` as the single source of truth.
4. Move internal docs to `docs/internal/`, keep public docs in `docs/`.

## Consequences

- `docs/STATE.md` is the baseline for all future claims.
- Internal docs are no longer in the root or top-level `docs/`.
- Public docs remain: SPEC.md, DECISIONS.md, KNOWN_ISSUES.md, ROADMAP.md, README.md, CHANGELOG.md, SECURITY.md, CONTRIBUTING.md, CODE_OF_CONDUCT.md.
