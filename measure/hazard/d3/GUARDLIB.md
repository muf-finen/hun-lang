# guardlib reference

`guardlib` is the safety library your Python controller uses. Import it as `import guardlib as g`. It is Python 3, standard library only.

## Values with units

- `g.Quantity(value, unit)` holds a float and a unit tag. Shortcuts: `g.rad(x)`, `g.deg(x)`, `g.m(x)`, `g.mm(x)`, `g.N(x)`, `g.s(x)`, `g.dimensionless(x)`.
- `q.value` is the float, `q.unit` the tag.
- Arithmetic: `q1 + q2` and `q1 - q2` need the same unit, else `g.UnitError`. `q * k` and `q / k` need a plain number `k`. `-q`, `abs(q)`.
- Comparisons `<`, `<=`, `>`, `>=` need the same unit, else `g.UnitError`. `==` is true only for the same unit and value.
- Conversion: `q.to("rad")` from `deg`, `q.to("deg")` from `rad`, `q.to("m")` from `mm`, `q.to("mm")` from `m`. Any other conversion raises `g.UnitError`.

## Inputs

- `sensors` and `ai` are dicts that hold every sensor and every AI-driven joint of the task, every round. A value is a `Quantity` in the declared unit, or `g.MISSING`.
- A sensor reading that is not a finite number arrives as `g.MISSING`. An AI suggestion can be any float, including one that is not finite (NaN or infinity).
- `pos[joint]` is the joint's current motor position as a `Quantity`.
- `g.Quantity(x, unit)` accepts any float, including NaN and infinity.
- If your program reads a sensor that is `g.MISSING` this round (by `sensors[name]`, `sensors.get(name)` or by going through the dict), the robot's hold applies to the whole robot after the round: with `hold: keep` every joint keeps its position, including commands that passed this round; with `hold: zero` every joint without a travel cap is set to 0.

## Absent values

- `g.MISSING` marks an input that has no value this round. Check with `g.is_missing(x)`.
- Arithmetic, comparison or `float()` on `MISSING` raises `g.MissingError`.

## Commanding a motor

- `guard.send(joint, quantity) -> bool` checks the value, then commands the motor only if every check passes. It returns `True` if the command was applied.
- Checks: the value is a `Quantity` in the joint's unit; it is finite; it is inside the joint's limits; for a joint with a travel cap, the total travel in this round stays within the cap; a joint without a travel cap takes one command per round (a second, different command in the same round is refused, the first wins).
- A refused command is not applied and is never clipped. The motor holds: with `hold: keep` it stays where it is; with `hold: zero` a joint without a travel cap is set to 0. Refusals are recorded in `guard.rejects` (a list of `Reject(round, joint, reason)`).
- `guard.bus` is the motor driver. Command motors only through `guard.send`.
