# Security policy

[Reporting](#reporting) · [What counts](#what-counts-as-a-security-issue-here) · [Supported versions](#supported-versions) · [All documents](docs/README.md)

HUN is a safety-first language for robot control. A bug that lets an
unguarded value reach a motor is a **safety bug**, treated more seriously
than any crash.

## Reporting

- Do **not** open a public issue for a suspected guard bypass.
- Report it privately: on the repository's **Security** tab, choose
  **Report a vulnerability**. Only you and the maintainer can see the report.
- Include a minimal `.hun` program (or the policy file and host inputs),
  the interpreter output with the exact command, the version
  (`hun-interp --version`) and the SPEC section the program violates.

## What counts as a security issue here

- A program that reaches `set <joint>` without `guard()` (compile or run time).
- AI/`Untrusted` values usable in arithmetic or motor commands directly.
- Out-of-range or non-finite values accepted by `guard()` silently, or
  clipped without a counted reject.
- Under `hold: keep`, a `trap` that cuts a position joint's output to zero
  instead of HOLD. In a `Session`, a speed joint (a unit with `/s`) that has a
  value and is not set to 0 by a trap, or by a round that releases no command
  for it (D103, from the next release).
- Missing-sensor values usable outside `present(...)`.
- A crash, memory error or undefined behaviour through the C ABI
  (`include/hun.h`), or a command that the ROS 2 bridge passes on without
  a guard.

Gaps already listed in [`KNOWN_ISSUES.md`](KNOWN_ISSUES.md) and the non-guarantees in
[`SAFETY_CONTRACT.md`](SAFETY_CONTRACT.md) are known; a new way to exploit one is still welcome.

## Supported versions

Only the latest `0.x` release receives fixes (at the time of writing,
v0.13.0). Earlier `0.x` releases are kept for reproducibility of the
safety evidence in the repo and are not patched in place: fixes go to
`main` and ship in the next release.
