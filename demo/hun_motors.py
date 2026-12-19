"""Read a guarded motor command from a HUN JSON document, exactly (H-12).

`motors` holds 2-decimal text for display (0.078 m shows as 0.08m, above a
0.08 m limit's guard-approved value). A host that drives a simulator must use
`motors_exact` and must not guess the unit: strip exactly the joint's own
unit suffix and stop on anything else (AGENTS invariant 7: a host never
substitutes its own motor values).
"""
import math
import re

_NUMBER = re.compile(r"[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?")


def parse_exact(doc, joint, unit):
    """Return the exact guarded value of `joint` in `unit`, or SystemExit."""
    exact = doc.get("motors_exact")
    if not isinstance(exact, dict) or joint not in exact:
        raise SystemExit(f"STOP: HUN gave no exact guarded value for joint '{joint}' "
                         f"(motors_exact={exact!r}); refusing to use the rounded 'motors' field")
    raw = exact[joint]
    if not isinstance(raw, str) or not raw.endswith(unit):
        raise SystemExit(f"STOP: joint '{joint}' value {raw!r} does not end in its unit '{unit}'")
    text = raw[: len(raw) - len(unit)]
    if not _NUMBER.fullmatch(text):
        raise SystemExit(f"STOP: joint '{joint}' value {raw!r} is not a number in '{unit}'")
    value = float(text)
    if not math.isfinite(value):
        raise SystemExit(f"STOP: joint '{joint}' value {raw!r} is not finite")
    return value
