# Releasing HUN

[All documents](README.md)

HUN is **alpha (0.x)**: interpreter and simulation evidence only. It is not hard real-time and not
hardware safety. Never call a release "stable" or "1.0" until the M6 measured set passes
(`docs/M6_MEASUREMENT_CRITERIA.md` §5) and the owner decides so in `DECISIONS.md`.

## Versioning (SemVer, 0.x rules)

| Bump | When |
|---|---|
| `0.MINOR.0` | new language/runtime capability, any `SPEC.md` change, any C ABI (`include/hun.h`) behaviour change |
| `0.x.PATCH` | fixes, tests, docs only, no behaviour change a program or host can observe |
| Breaking | a currently valid program stops working: needs a new SPEC version **and** a `DECISIONS.md` entry (AGENTS.md invariant 8); list it under **Breaking changes** |

Batch merged work into one release. Do not tag every merge.

## Checklist (in order, every item required)

1. **main is green:** every job of `.github/workflows/ci.yml` is SUCCESS on the exact commit to tag
   (`gh run list --branch main`).
2. **Local gate on that commit:** `bash scripts/gate.sh` (Linux, macOS) or `scripts\gate.cmd`
   (Windows) exits 0. Save the output for the notes.
3. **Release PR merged:** bump `version` in `Cargo.toml` (`Cargo.lock` must follow;
   `scripts/gate_extra.py` checks it), add the `CHANGELOG.md` section, and update the version in
   README, `docs/index.html`, ROADMAP, KNOWN_ISSUES and SAFETY_CONTRACT. `scripts/gate_extra.py`
   fails until they match, and `python3 scripts/check_docs.py --count-tests --exact`, run on Linux as
   CI does, checks the test count. Rerun `scripts/bench.py` and label `docs/BENCHMARKS.md` with the version if the runtime
   changed.
4. **Tag (owner only):** `git tag vX.Y.Z <sha> && git push origin vX.Y.Z`, or create the release
   on GitHub with a new tag `vX.Y.Z` on that exact commit. Check the target commit before you
   publish. `.github/workflows/release.yml` then runs `gate` → `build` (win/linux/macos x86-64 +
   `.sha256`) → `release`. A red gate publishes nothing.
5. **Release notes, after the workflow has finished:** the `release` job writes a generic body
   and replaces any notes pasted before it ran (this happened on v0.11.0 and v0.12.0). Then
   replace that body with `.github/RELEASE_TEMPLATE.md`, filled from the CHANGELOG section
   (`gh release edit vX.Y.Z --notes-file notes.md`, or paste it on the release page).
6. **Verify the published assets:** download them, then
   `sha256sum -c hun-interp-<os>-x86_64.sha256` and `./hun-interp-<os>-x86_64 --version`
   must print `X.Y.Z`.

## Never

- Tag a commit whose CI or gate is not green.
- Edit frozen tests or `expected/*.json` during a release.
- Force-push, move or delete a published tag or release. Fix forward with a new PATCH.
