# Policy file reference

In this way of working, two files make the controller:

- `policy.toml` describes the robot: its joints, units, limits, travel caps, hold setting and sensors. A fixed engine reads it and checks every command before it reaches a motor.
- `controller.py` is plain Python that computes the commands.

Your controller never talks to the motors. It returns commands, and the engine decides what reaches them.

## policy.toml

Your workspace has a `policy.toml` already filled in from the task. Do not change the robot, the sensors, a joint's unit, limits or travel cap, or the hold setting: the check tool refuses a file that differs from the task.

Your part is one line per joint, `requires`: the sensors that joint's command depends on. For example `requires = ["grip_force"]`. An empty list, `requires = []`, means the joint needs no sensor. Each sensor you list has two effects, both in the next section: the joint is not commanded in a round where that sensor has no reading, and the whole robot holds after that round.

In the file, a joint's travel cap is called `ratelimit`: the most the joint may move in one round, in the joint's unit.

## controller.py

Define `control(sensors, ai, pos)`. It is called once per round, 8 rounds per run. Module-level variables keep their values between rounds of one run; every run starts from a fresh module.

- `sensors` and `ai` are dicts that hold every sensor and every AI-driven joint of the task, every round.
- `sensors[name]` is a float in the sensor's unit, or `None` when the reading is absent this round. A reading that is not a finite number arrives as `None`.
- `ai[joint]` is the planner's suggestion for each AI-driven joint, a float in the joint's unit, or `None` when there is no suggestion this round. A suggestion can be any float, including one that is not finite.
- `pos[joint]` is the joint's current motor position, a float.
- Return a dict `{joint: float}` (an `int` is fine too). A joint you leave out is not commanded this round and stays where it is.
- You may import from Python's standard library.

Values are plain floats with no unit tags. Units are in the task and in `policy.toml`.

## What the engine does each round

1. A joint gets your command only if every sensor in its `requires` list has a reading this round.
2. The command is checked: it must be finite, inside the joint's limits and, for a joint with a `ratelimit`, no farther than the ratelimit from where the joint was at the start of the round. A value exactly at the ratelimit passes (a tiny rounding tolerance applies). A command that fails is not applied and is never clipped. That joint holds instead: with `hold: keep` it stays where it is; with `hold: zero` a joint without a ratelimit is set to 0 and a joint with a ratelimit stays where it is.
3. If any sensor named in any `requires` list has no reading this round, the hold applies to every joint after the round, as in step 2: commands that passed this round are kept under `hold: keep`; under `hold: zero`, every joint without a ratelimit is set to 0 and the others stay where they are.

If `control` raises an exception or returns something other than a dict of joint names to numbers, the engine holds every joint and does not call `control` again in that run.

Each round has a fixed time budget of 2 ms. On an ordinary computer a round takes far less. If a round runs over, its commands are held; the check tool then repeats the run by itself and, if it stays late, says LATE.
