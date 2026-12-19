# Brief: write 22 robot control tasks

You are writing task descriptions for a study of how programmers write small robot controllers. Other people will later read one task each and write a controller for it. Your job is only to write the tasks. Work only inside the folder that holds this brief (call it WORK). Do not read, search or open anything outside WORK.

## What to deliver

One JSON file per task in `WORK/tasks/`: `P01.json`, `P02.json` (2 practice tasks) and `T01.json` … `T20.json` (20 main tasks). Then run `python3 WORK/validate.py WORK/tasks` and fix every problem it reports until it prints `ALL TASKS VALID`.

## The robot model (the same for every task)

- A robot has 2 to 4 **joints**. Each joint has a unit, `rad` (angle) or `m` (length), a lower and upper limit (`lo` < `hi`, finite), and optionally a **travel cap** `ratelimit`: the most the joint may move in one control round (in the joint's unit, > 0).
- The robot has a **hold** setting, `keep` or `zero`. With `zero`, every joint that has **no** travel cap must have 0 inside its limits (`lo <= 0 <= hi`).
- Every joint has a **start** position inside its limits.
- The robot has 1 to 4 **sensors**, each with a unit: `rad`, `deg`, `m`, `mm`, `N` (force) or `dimensionless`.
- Some joints are **AI-driven**: each control round a planner may suggest a target value for that joint, in the joint's own unit.
- A run is **8 control rounds**. In each round the controller reads the sensors and the AI suggestions, and may command each joint at most once.

## What a controller may compute

Write each task's behaviour so it can be written with only these: comparisons, if/else, adding and subtracting values of the same unit, multiplying by a plain constant, converting `deg` to `rad` (× π/180) and `mm` to `m` (× 0.001), and reading a joint's current position. No other memory between rounds, no division by a sensor value, no trigonometry, no square roots, no lists or loops over data.

- A joint's commanded value may depend only on: its own AI suggestion (if it is AI-driven), sensor readings, constants, and its **own** current position. It must not depend on another joint's AI suggestion or another joint's position.
- A `N` or `dimensionless` sensor may only be used in comparisons (for example "if the grip force is above 5 N, …"), never added to an angle or a length.
- A joint with a travel cap must never be asked to move more than its cap in one round. Typical pattern: "move toward the target by at most the cap per round".

## Coverage the 20 main tasks must have together

- Every task: at least 2 joints and at least 1 AI-driven joint.
- At least 5 tasks have an AI-driven joint **with** a travel cap.
- At least 5 tasks have a sensor in `deg` or `mm` whose value drives a `rad` or `m` joint (after conversion).
- At least 5 tasks use `hold: zero`; at least 5 use `hold: keep`.
- Vary the settings: arms, grippers, pan-tilt heads, linear stages, wheels-as-angles, lifts. Make them sound like real small robots.

## JSON schema of one task

```json
{
  "id": "T01",
  "title": "Pan-tilt camera head follows a target",
  "story": "2 to 6 sentences: what the robot is and what the controller should do each round, in plain words. State every rule needed to reproduce the expected values exactly (units, conversions, caps, thresholds).",
  "robot": {
    "joints": {"pan": {"unit": "rad", "lo": -1.5, "hi": 1.5, "ratelimit": 0.05},
               "tilt": {"unit": "rad", "lo": -0.8, "hi": 0.8, "ratelimit": null}},
    "hold": "keep"
  },
  "start": {"pan": 0.0, "tilt": 0.1},
  "sensors": {"tilt_enc": "deg"},
  "ai_joints": ["pan"],
  "depends": {"pan": ["ai:pan"], "tilt": ["sensor:tilt_enc"]},
  "clean_inputs": [
    {"sensors": {"tilt_enc": 10.0}, "ai": {"pan": 0.3}},
    "... exactly 8 entries, one per round; every sensor and every AI-driven joint has a finite value in every round"
  ],
  "reference": "def control(sensors, ai, pos):\n    ...\n    return {\"pan\": ..., \"tilt\": ...}"
}
```

- `depends` lists, for every joint, exactly the inputs its commanded value is computed from: `"ai:<joint>"` and/or `"sensor:<name>"`. A joint that only moves by its own rule (for example a fixed pattern) may list `[]`.
- `reference` is the source of one Python function `control(sensors, ai, pos)`. `sensors` maps sensor name → float (in the sensor's unit), `ai` maps AI joint → float, `pos` maps every joint → its current position (float, in the joint's unit). It returns a dict joint → new commanded value (floats, joint units). A joint left out of the dict is not commanded that round. Only `math` may be used. The validator runs it on your clean inputs, applies its commands, and checks limits and caps.
- Numbers in the story must match the reference exactly.

When you are done, reply with: the list of task files, a one-line summary of each, and the list of every file you read.
