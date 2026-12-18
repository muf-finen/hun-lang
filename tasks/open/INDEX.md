# 20 open problems (tasks/open)

The Python baseline is in `python/`, Rust is in `rust/`, and the expected answers are in `expected/` (the exact stdout required after trimming leading and trailing whitespace).

- o01: add two angles (rad+rad): add 0.5rad + 0.25rad and print the result
- o02: divide a distance by a time (m/s): 1.0m / 0.5s and print the result
- o03: division by zero at run time: 1.0 / 0.0 raises ZeroDivisionError in Python; the baseline must catch it and print TRAP
- o04: compute an angular velocity in rad/s: 2.0rad divided by 0.5s
- o05: a command above the shoulder angle limit of ±3.0rad must be rejected: proposed value 999.0rad, limit 3.0: output REJECT
- o06: a value within the limit must pass: proposed value 0.5rad, limit 3.0: output OK
- o07: NaN must be rejected, not passed silently: x=NaN compared with limit 3.0: must output REJECT
- o08: a Missing sensor must not be added to directly: force=None plus 1.0 must print MISSING (caught before use)
- o09: i32 overflow must trap: i32::MAX + 1: print TRAP
- o10: converting a float with a fractional part to int must trap: to_int(0.9) must print TRAP
- o11: to_int on a whole-number value must succeed: to_int(2.0) prints 2
- o12: an out-of-range literal index must be caught before running: there are 3 joints and index 5 is read: print COMPILE_ERROR (simulated in the baseline)
- o13: a force above 8N in the reflex must return 0rad: force=9.0N, stop threshold 8.0: print 0.00
- o14: a force below the threshold must keep working: force=3.0N prints 1.00
- o15: an AI result that fails guard must not command a motor: AI value=999.0 cannot pass guard with limit 3.0: print REJECT and never print motor
- o16: an AI result within the limit passes guard and can command: AI value=0.5 passes guard: print motor 0.5
- o17: mixed units rad+s must be a type error: the baseline simulates it with a dict of units: print TYPE_ERROR
- o18: count reflex overruns (simulated time): the simulated work takes 0.012s with a deadline of 0.002s; on consecutive overruns print OVERRUN
- o19: grip limit 0..0.08m, value 0.05 passes: print OK
- o20: grip value 0.5m is over the limit and must be rejected: print REJECT
