# Changelog

All notable changes to HUN. Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/);
versioning before 1.0 is `0.x.y` (SPEC versions are tracked separately in `SPEC*.md`).

## [Unreleased]

### Changed (B23–B31, 2026-12-13, branch hermes/long-term)
- Typed-HIR is now the sole compile gate (AST checker removed from the
  pipeline, code kept for differential/rollback — DECISIONS D15).
  Evidence: dual-layer mutation 5/5 killed, no-AST experiment 0 leaks,
  differential green multiple rounds.
- CI now also triggers on `hermes/long-term` (was main-only).
- MuJoCo: multi-position measured (friction 5/5, median +0.066 m);
  Y-axis negative control (friction 0/4 off-plane — planar arm);
  pick3 base-rotation demo in progress (trajectory not yet passing).
- Property harness: 1,200 structured random programs, 0 invariant
  violations (`scripts/property_smoke.py`).


### Known limitations (measured, not hidden)
- Friction grasp is parameter-sensitive (grip 0.02 + ramped lift measured
  twice at +0.066 m; stronger pinch squeezes the cube out). Weld mode
  (+0.184 m) remains the robust default; both are disclosed in
  `demo/mujoco_pick2.py`.
- GitHub Pages needs a one-time manual enable (Settings → Pages → GitHub
  Actions); the workflow token cannot create the site. See README
  "Documentation & deployment".

## [0.2.0] - 2026-12-12

### Added
- Multi-platform release workflow (Windows/Linux/macOS x86-64 binaries + SHA-256).
- GitHub Pages docs site source (`docs/index.html`) + Pages workflow.
- MuJoCo demo slice 2: vertical IK descent, symmetric tendon pinch, weld
  grasp lift (+0.236 m measured), with storyboard render (`demo/pick2_sheet.png`,
  regenerable via `demo/render_pick2.py`).

### Changed
- README: demo picture, deployment section.

## [0.1.0] - 2026-12-12

### Added
- HUN language v0.2: lexer, parser, unit/safety checker, interpreter (Rust, std only).
- Safety-first core: units as types, `guard()` as the only motor path,
  `Untrusted<T>` AI proposals, HOLD-on-stop, reflex/think split.
- Two independent safety suites (dangerous 20 rejected, safe 10 accepted each).
- MuJoCo bridge slice 1 (`demo/mujoco_pick.py`).
- CI safety gates on GitHub Actions. MIT license.
