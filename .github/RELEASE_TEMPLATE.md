<!-- Fill from the CHANGELOG.md section of this version. Delete empty sections. -->
**Status:** alpha (0.x) · simulation only · not hard real-time · not hardware safety

## Summary
<!-- one or two sentences: what changed for a user or host -->

## Features
## Improvements
## Fixes
## Safety / Security
<!-- changes to guard, units, Untrusted/provenance, effect checks, C ABI memory safety; link tests -->
## Breaking changes
<!-- valid programs that stop working + SPEC version + DECISIONS entry -->

## Verification
- CI on the tagged commit: <run URL> (all jobs SUCCESS)
- Gate (`bash scripts/gate.sh` or `scripts\gate.cmd`): exit 0 (<tests summary>, safety suites 60/60)
- Assets: `sha256sum -c` OK and `--version` = X.Y.Z on win/linux/macos

Full changelog: CHANGELOG.md · Known limits: KNOWN_ISSUES.md
