# Security Policy

HUN is a safety-first language for robot control. A bug that lets an
unguarded value reach a motor is a **safety bug**, treated more seriously
than any crash.

## Reporting

- Do **not** open a public issue for a suspected guard bypass.
- Contact the maintainer privately via GitHub: open a minimal private
  report through the repository's *Security* advisories if available, or
  contact **@muf-finen** through GitHub with subject `HUN security:`.
- Include: minimal `.hun` program, interpreter output, and which SPEC
  section (§) the program violates.

## What counts as a security issue here

- A program that reaches `set <joint>` without `guard()` (compile or run time).
- AI/`Untrusted` values usable in arithmetic or motor commands directly.
- Out-of-range or non-finite values accepted by `guard()` silently, or
  clipped without a counted reject.
- `trap` that cuts motor output to zero instead of HOLD when `hold: keep`.
- Missing-sensor values usable outside `present(...)`.

## Supported versions

Only the latest `0.x` release receives fixes (at the time of writing,
v0.11.0). Earlier `0.x` releases are kept for reproducibility of the
safety evidence in the repo and are not patched in place: fixes go to
`main` and ship in the next release.
